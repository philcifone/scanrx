//! Open negatives (SPEC 5): each file is read once into a preview, a
//! downscaled 16-bit RGB copy that every live render works from. The full
//! picture isn't kept: Save reads the file again, so a 500 MB strip scan
//! doesn't sit in memory. A project (`.snrx`, project.rs) opens as its
//! negative, with the conversion it was saved with.

use std::collections::HashMap;
use std::io::Cursor;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::sync::atomic::{AtomicU64, Ordering};

use anyhow::{Context, Result};
use image::{DynamicImage, ImageFormat};
use rx_film::{Conversion, Ends, Stats};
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
    /// Where it came from: Save reads it again at full size.
    pub path: PathBuf,
    /// The file's own size.
    pub width: u32,
    pub height: u32,
    /// The preview: RGB, 16 bits a sample.
    pub rgb: Vec<u16>,
    pub pw: usize,
    pub ph: usize,
    pub stats: Stats,
    /// The thumbnail as a JPEG: the negative as it is, or a project's
    /// positive.
    pub thumb: Vec<u8>,
    /// What a project was saved with; None for a plain file.
    pub project: Option<Saved>,
}

/// A project's facts, for the page: it starts the file with them.
#[derive(Serialize, Clone)]
pub struct Saved {
    pub conversion: Conversion,
    pub dpi: u32,
}

/// What the browser learns about an open file.
#[derive(Serialize, Clone)]
pub struct DocInfo {
    pub id: u64,
    pub name: String,
    pub width: u32,
    pub height: u32,
    pub project: Option<Saved>,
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
        self.put(id, doc)
    }

    /// Put a doc under `id`, replacing what was there (a project read
    /// again after Save).
    pub fn put(&self, id: u64, doc: Doc) -> DocInfo {
        let info = DocInfo {
            id,
            name: doc.name.clone(),
            width: doc.width,
            height: doc.height,
            project: doc.project.clone(),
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
    if crate::project::is_project_file(path) {
        return read_project(path);
    }
    let reader = image::ImageReader::open(path)
        .with_context(|| format!("opening {}", path.display()))?
        .with_guessed_format()?;
    let img = decode(reader).with_context(|| format!("reading {}", path.display()))?;
    let thumb = None;
    from_image(img, path, thumb, None)
}

/// A project: its negative, its positive's preview as the thumbnail, and
/// the conversion it was saved with.
fn read_project(path: &Path) -> Result<Doc> {
    let p = crate::project::read(path)?;
    let reader = image::ImageReader::new(Cursor::new(&p.negative)).with_guessed_format()?;
    let img = decode(reader).context("reading the project's negative")?;
    let thumb = crate::project::preview_of(path)
        .ok()
        .and_then(|b| image::load_from_memory(&b).ok())
        .map(|i| jpeg(&i.thumbnail(THUMB_LONG, THUMB_LONG)))
        .transpose()?;
    let saved = Saved {
        conversion: p.sidecar.conversion,
        dpi: p.sidecar.scan.dpi,
    };
    from_image(img, path, thumb, Some(saved))
}

/// Decode, allowing up to [`MAX_DECODE`]: a whole 120 strip at 3200 dpi and
/// 16 bits is over 500 MB, past the decoder's default limit of 512 MB.
fn decode<R: std::io::BufRead + std::io::Seek>(
    mut reader: image::ImageReader<R>,
) -> Result<DynamicImage> {
    let mut limits = image::Limits::default();
    limits.max_alloc = Some(MAX_DECODE);
    reader.limits(limits);
    Ok(reader.decode()?)
}

/// The preview, statistics and thumbnail of a decoded picture.
fn from_image(
    img: DynamicImage,
    path: &Path,
    thumb: Option<Vec<u8>>,
    project: Option<Saved>,
) -> Result<Doc> {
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
    let thumb = match thumb {
        Some(t) => t,
        None => jpeg(
            &DynamicImage::ImageRgb16(
                image::ImageBuffer::from_raw(pw as u32, ph as u32, rgb.clone()).expect("sized"),
            )
            .thumbnail(THUMB_LONG, THUMB_LONG),
        )?,
    };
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
        project,
    })
}

/// Save a project again (SPEC 6.1): its negative turned as the page turned
/// it, a positive made at full size with the page's settings, resolved on
/// the preview as the screen was, and its preview and conversion; written
/// over the project. Returns the project read again.
pub fn save_project(doc: &Doc, r: &Render, roll: Option<&Stats>) -> Result<Doc> {
    let p = crate::project::read(&doc.path)?;
    let reader = image::ImageReader::new(Cursor::new(&p.negative)).with_guessed_format()?;
    let neg = orient(
        decode(reader).context("reading the project's negative")?,
        r.turns,
        r.flip,
    );
    let neg = DynamicImage::ImageRgb16(neg.to_rgb16());
    let rgb = neg.as_rgb16().expect("16 bits");
    let (w, h) = (rgb.width() as usize, rgb.height() as usize);
    let stats = Stats::of(rgb.as_raw(), w, h);
    let conversion = rx_film::resolve_in_roll(&r.conversion, &doc.stats, roll);
    let pos = convert_view(
        &View {
            rgb: rgb.as_raw(),
            width: w,
            height: h,
            stats: &stats,
        },
        &Render {
            conversion: conversion.clone(),
            ..Render::default()
        },
    )?;
    let (turns, flip) =
        crate::project::compose((p.sidecar.turns, p.sidecar.flip), (r.turns, r.flip));
    let sidecar = crate::export::Sidecar {
        scanrx: env!("CARGO_PKG_VERSION").into(),
        turns,
        flip,
        conversion,
        ..p.sidecar
    };
    crate::project::write_over(
        &doc.path,
        &crate::project::Contents {
            name: &p.name,
            sidecar: &sidecar,
            negative: &neg,
            positive: &pos,
        },
    )?;
    read(&doc.path)
}

/// A picture as an 8-bit JPEG, for the browser.
pub fn jpeg(img: &DynamicImage) -> Result<Vec<u8>> {
    let mut out = Cursor::new(Vec::new());
    DynamicImage::ImageRgb8(img.to_rgb8()).write_to(&mut out, ImageFormat::Jpeg)?;
    Ok(out.into_inner())
}

/// What a render shows.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default)]
pub struct Render {
    pub conversion: Conversion,
    /// Show the negative as it is, without converting.
    pub negative: bool,
    /// Quarter turns clockwise, 0 to 3, then a left-right flip.
    pub turns: u8,
    pub flip: bool,
}

/// A picture to render: RGB at 16 bits and its statistics.
pub struct View<'a> {
    pub rgb: &'a [u16],
    pub width: usize,
    pub height: usize,
    pub stats: &'a Stats,
}

/// What a render used, for the page to show (Adjust's channel ends): the
/// film base and each channel's ends, as linear light.
#[derive(Debug, Clone, Serialize)]
pub struct Used {
    pub base: Option<[f64; 3]>,
    pub ends: Option<Ends>,
}

impl Used {
    pub fn of(c: &Conversion) -> Used {
        Used {
            base: c.base,
            ends: c.ends,
        }
    }
}

/// Render a doc's preview as a JPEG; `roll` is the roll's statistics, for
/// Balance Roll. Also says what the conversion used.
pub fn render(doc: &Doc, r: &Render, roll: Option<&Stats>) -> Result<(Vec<u8>, Used)> {
    let mut r = r.clone();
    r.conversion = rx_film::resolve_in_roll(&r.conversion, &doc.stats, roll);
    let jpg = render_view(
        &View {
            rgb: &doc.rgb,
            width: doc.pw,
            height: doc.ph,
            stats: &doc.stats,
        },
        &r,
    )?;
    Ok((jpg, Used::of(&r.conversion)))
}

/// Convert, turn and encode a picture for the screen.
pub fn render_view(v: &View, r: &Render) -> Result<Vec<u8>> {
    jpeg(&convert_view(v, r)?)
}

/// Convert and turn a picture, at 16 bits: what the screen shows and what
/// Scan writes are made the same way. The negative (`negative`) is
/// gamma-encoded for the eye.
pub fn convert_view(v: &View, r: &Render) -> Result<DynamicImage> {
    let out = if r.negative {
        for_the_eye(v.rgb)
    } else {
        let mut out = vec![0u16; v.rgb.len()];
        rx_film::prepare(&r.conversion, v.stats).apply(v.rgb, &mut out);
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
            conversion: Conversion {
                density: 0.1,
                ..Default::default()
            },
            ..Default::default()
        };
        let (jpg, used) = render(&doc, &r, None).unwrap();
        assert_eq!(&jpg[..2], &[0xff, 0xd8], "a JPEG");
        assert!(
            used.base.is_some() && used.ends.is_some(),
            "says what it used"
        );
    }
}
