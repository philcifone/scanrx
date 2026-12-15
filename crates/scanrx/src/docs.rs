//! Open negatives (SPEC 5): each file is read once into a preview, a
//! downscaled 16-bit RGB copy that every live render works from. The full
//! picture isn't kept: export reads the file again (slice 3), so a 500 MB
//! strip scan doesn't sit in memory.

use std::collections::{BTreeMap, HashMap};
use std::io::Cursor;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::sync::atomic::{AtomicU64, Ordering};

use anyhow::{Context, Result};
use image::{DynamicImage, ImageFormat};
use rx_film::{Conversion, Stats};
use serde::{Deserialize, Serialize};

/// The long side of a preview, in pixels: sharp on a large screen, small
/// enough to render while a slider moves.
const PREVIEW_LONG: u32 = 1600;
/// The most memory one file's decoding may take: a 6400 dpi 120 strip at
/// 16 bits in color is about 3 GB.
const MAX_DECODE: u64 = 4 << 30;
/// The long side of a thumbnail in the top strip.
const THUMB_LONG: u32 = 320;

/// One open file.
pub struct Doc {
    pub name: String,
    /// Where it came from: export reads it again at full size (slice 3).
    #[allow(dead_code)]
    pub path: PathBuf,
    /// The file's own size.
    pub width: u32,
    pub height: u32,
    /// The preview: RGB, 16 bits a sample.
    pub rgb: Vec<u16>,
    pub pw: usize,
    pub ph: usize,
    pub stats: Stats,
    /// The thumbnail as a JPEG, the negative as it is.
    pub thumb: Vec<u8>,
}

/// What the browser learns about an open file.
#[derive(Serialize, Clone)]
pub struct DocInfo {
    pub id: u64,
    pub name: String,
    pub width: u32,
    pub height: u32,
}

/// Every open file, by id.
#[derive(Default)]
pub struct Docs {
    next: AtomicU64,
    open: Mutex<HashMap<u64, std::sync::Arc<Doc>>>,
}

impl Docs {
    pub fn add(&self, doc: Doc) -> DocInfo {
        let id = self.next.fetch_add(1, Ordering::Relaxed) + 1;
        let info = DocInfo {
            id,
            name: doc.name.clone(),
            width: doc.width,
            height: doc.height,
        };
        self.open
            .lock()
            .unwrap()
            .insert(id, std::sync::Arc::new(doc));
        info
    }

    pub fn get(&self, id: u64) -> Option<std::sync::Arc<Doc>> {
        self.open.lock().unwrap().get(&id).cloned()
    }

    pub fn close(&self, id: u64) -> bool {
        self.open.lock().unwrap().remove(&id).is_some()
    }
}

/// Read a file into a [`Doc`]. Slow for a big scan (seconds): run it on a
/// blocking thread.
pub fn read(path: &Path) -> Result<Doc> {
    let mut reader = image::ImageReader::open(path)
        .with_context(|| format!("opening {}", path.display()))?
        .with_guessed_format()?;
    // A whole 120 strip at 3200 dpi and 16 bits is over 500 MB, past the
    // decoder's default limit of 512 MB; allow up to MAX_DECODE.
    let mut limits = image::Limits::default();
    limits.max_alloc = Some(MAX_DECODE);
    reader.limits(limits);
    let img = reader
        .decode()
        .with_context(|| format!("reading {}", path.display()))?;
    let (width, height) = (img.width(), img.height());
    // `thumbnail` averages areas: fast on a huge scan, and fine for a
    // downscale (it isn't meant for enlarging).
    let small = if width.max(height) > PREVIEW_LONG {
        img.thumbnail(PREVIEW_LONG, PREVIEW_LONG)
    } else {
        img
    };
    let rgb16 = small.to_rgb16();
    let (pw, ph) = (rgb16.width() as usize, rgb16.height() as usize);
    let rgb = rgb16.into_raw();
    let stats = Stats::of(&rgb, pw, ph);
    let thumb = jpeg(
        &DynamicImage::ImageRgb16(
            image::ImageBuffer::from_raw(pw as u32, ph as u32, rgb.clone()).expect("sized"),
        )
        .thumbnail(THUMB_LONG, THUMB_LONG),
    )?;
    Ok(Doc {
        name: path
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default(),
        path: path.to_path_buf(),
        width,
        height,
        rgb,
        pw,
        ph,
        stats,
        thumb,
    })
}

/// A picture as an 8-bit JPEG, for the browser.
pub fn jpeg(img: &DynamicImage) -> Result<Vec<u8>> {
    let mut out = Cursor::new(Vec::new());
    DynamicImage::ImageRgb8(img.to_rgb8()).write_to(&mut out, ImageFormat::Jpeg)?;
    Ok(out.into_inner())
}

/// The adjustments after conversion, from photoRx's `rx-develop`. Each is
/// one of its tools' settings; 0 changes nothing.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Develop {
    pub exposure: f64,
    pub temperature: f64,
    pub tint: f64,
    pub highlights: f64,
    pub shadows: f64,
    pub whites: f64,
    pub blacks: f64,
}

impl Develop {
    /// The tools to run, in rx-develop's order, leaving out those at 0.
    fn tools(&self) -> Result<Vec<rx_develop::Prepared>> {
        let mut steps = Vec::new();
        let mut add = |id: &str, params: &[(&str, f64)]| -> Result<()> {
            if params.iter().all(|(_, v)| *v == 0.0) {
                return Ok(());
            }
            let given: BTreeMap<String, String> = params
                .iter()
                .map(|(k, v)| (k.to_string(), v.to_string()))
                .collect();
            steps.push(rx_develop::prepare(id, &given).map_err(|e| anyhow::anyhow!("{e}"))?);
            Ok(())
        };
        add("exposure", &[("exposure", self.exposure)])?;
        add(
            "lighting",
            &[
                ("highlights", self.highlights),
                ("shadows", self.shadows),
                ("whites", self.whites),
                ("blacks", self.blacks),
            ],
        )?;
        add(
            "whitebalance",
            &[("temperature", self.temperature), ("tint", self.tint)],
        )?;
        Ok(steps)
    }
}

/// What a render shows.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default)]
pub struct Render {
    pub conversion: Conversion,
    pub develop: Develop,
    /// Show the negative as it is, without converting.
    pub negative: bool,
    /// Quarter turns clockwise, 0 to 3, then a left-right flip.
    pub turns: u8,
    pub flip: bool,
}

/// A picture to render: RGB at 16 bits, its statistics, and its scale as
/// a share of the full picture (for tools that reach across pixels).
pub struct View<'a> {
    pub rgb: &'a [u16],
    pub width: usize,
    pub height: usize,
    pub stats: &'a Stats,
    pub scale: f64,
}

/// Render a doc's preview as a JPEG.
pub fn render(doc: &Doc, r: &Render) -> Result<Vec<u8>> {
    render_view(
        &View {
            rgb: &doc.rgb,
            width: doc.pw,
            height: doc.ph,
            stats: &doc.stats,
            scale: doc.pw as f64 / doc.width as f64,
        },
        r,
    )
}

/// Convert, develop, turn and encode a picture for the screen.
pub fn render_view(v: &View, r: &Render) -> Result<Vec<u8>> {
    jpeg(&develop_view(v, r)?)
}

/// Convert, develop and turn a picture, at 16 bits: what the screen shows
/// and what Export writes are made the same way. The negative (`negative`)
/// is gamma-encoded for the eye.
pub fn develop_view(v: &View, r: &Render) -> Result<DynamicImage> {
    let out = if r.negative {
        for_the_eye(v.rgb)
    } else {
        let mut out = vec![0u16; v.rgb.len()];
        rx_film::prepare(&r.conversion, v.stats).apply(v.rgb, &mut out);
        for step in r.develop.tools()? {
            step.apply(&mut out, v.width, v.height, v.scale);
        }
        out
    };
    let buf =
        image::ImageBuffer::<image::Rgb<u16>, _>::from_raw(v.width as u32, v.height as u32, out)
            .expect("sized");
    Ok(orient(DynamicImage::ImageRgb16(buf), r.turns, r.flip))
}

/// A negative as the eye would see it: linear light gamma-encoded, or a
/// linear scan shows nearly black.
pub fn for_the_eye(linear: &[u16]) -> Vec<u16> {
    let table: Vec<u16> = (0..65536u32)
        .map(|i| ((i as f64 / 65535.0).powf(1.0 / 2.2) * 65535.0).round() as u16)
        .collect();
    linear.iter().map(|i| table[*i as usize]).collect()
}

/// Quarter turns clockwise, then a left-right flip.
pub fn orient(img: DynamicImage, turns: u8, flip: bool) -> DynamicImage {
    let img = match turns % 4 {
        1 => img.rotate90(),
        2 => img.rotate180(),
        3 => img.rotate270(),
        _ => img,
    };
    if flip { img.fliph() } else { img }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_a_16_bit_gray_tiff_and_renders_it() {
        let tmp = tempfile::tempdir().unwrap();
        let path = tmp.path().join("neg.tif");
        // A 16-bit gray ramp, wider than a preview, as a B&W scan.
        let img = image::ImageBuffer::from_fn(2000, 300, |x, _| image::Luma([(x * 32) as u16]));
        DynamicImage::ImageLuma16(img).save(&path).unwrap();
        let doc = read(&path).unwrap();
        assert_eq!((doc.width, doc.height), (2000, 300));
        assert_eq!(doc.pw, PREVIEW_LONG as usize);
        assert_eq!(doc.name, "neg.tif");
        let r = Render {
            develop: Develop {
                exposure: 0.5,
                ..Default::default()
            },
            ..Default::default()
        };
        let jpg = render(&doc, &r).unwrap();
        assert_eq!(&jpg[..2], &[0xff, 0xd8], "a JPEG");
    }

    #[test]
    fn develop_leaves_out_tools_at_zero() {
        assert!(Develop::default().tools().unwrap().is_empty());
        let d = Develop {
            tint: 10.0,
            shadows: 20.0,
            ..Default::default()
        };
        assert_eq!(d.tools().unwrap().len(), 2);
    }
}
