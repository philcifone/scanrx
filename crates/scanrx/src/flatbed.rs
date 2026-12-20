//! Pages on the flatbed (SPEC 4.2): a preview of the whole glass, and a scan
//! of one page on it, written as a picture.
//!
//! A page is scanned raw, as film is (16 bits, linear, identity matrix), and
//! made into color here ([`develop`]): the profile's color matrix, its
//! white, the sRGB curve. Nothing in it is guessed from the page, so the
//! same page scans the same every time, and old paper stays the color it
//! is; unless Paper white is asked for, which balances to the page's own
//! paper, measured on the preview ([`Glass::white`]). There is no project for a page: with no negative to convert again,
//! the picture is the whole result.

use crate::sync::Grab;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::OnceLock;
use std::sync::atomic::Ordering;

use anyhow::{Context, Result, bail};
use image::DynamicImage;
use serde::{Deserialize, Serialize};

use crate::export::{self, Format, Output};
use crate::holder::{Area, Gather, Station};
use crate::profile::{ACTIVE, PageColor};
use crate::scanner::Request;

/// How a page comes out.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum Tone {
    #[default]
    Color,
    /// One channel, the page's luminance: smaller files, for text.
    Gray,
}

/// The last preview of the glass: the whole flatbed at the profile's
/// preview resolution, upright as the glass lies (its top is the end the
/// lamp starts from, by the hinge).
pub struct Glass {
    /// RGB, 16 bits, raw (linear, identity matrix).
    pub rgb: Vec<u16>,
    pub width: usize,
    pub height: usize,
    pub dpi: u32,
    /// Counts up with each preview, so the page knows a new one came.
    pub serial: u64,
}

impl Glass {
    /// The glass this preview covers, in mm: width, height.
    pub fn size_mm(&self) -> [f64; 2] {
        let mm = 25.4 / self.dpi as f64;
        [self.width as f64 * mm, self.height as f64 * mm]
    }

    /// A box on the preview (shares of its width and height) as left, top,
    /// width, height in mm on the glass, kept on it.
    pub fn area_mm(&self, a: &Area) -> [f64; 4] {
        let [gw, gh] = self.size_mm();
        let l = a.x.clamp(0.0, 1.0);
        let t = a.y.clamp(0.0, 1.0);
        let r = (a.x + a.w).clamp(l, 1.0);
        let b = (a.y + a.h).clamp(t, 1.0);
        [l * gw, t * gh, (r - l) * gw, (b - t) * gh]
    }

    /// The pixels in `area` (all of the glass for None), with their size.
    fn cut(&self, area: Option<&Area>) -> Result<(Vec<u16>, usize, usize)> {
        Ok(match area {
            Some(a) => crate::docs::crop(&self.rgb, self.width, self.height, a)
                .context("That box is too small to show.")?,
            None => (self.rgb.clone(), self.width, self.height),
        })
    }

    /// The white each channel is scaled from, as linear light after the
    /// matrix: the profile's, the same for all three; or, with `paper`,
    /// the paper of the page in `area`, measured here so the scan comes
    /// out as the preview showed it.
    pub fn white(&self, color: &PageColor, paper: bool, area: Option<&Area>) -> Result<[f64; 3]> {
        if !paper {
            return Ok([color.white; 3]);
        }
        let (rgb, _, _) = self.cut(area)?;
        Ok(paper_white(&rgb, color))
    }

    /// The preview as the page will come out, or the box `area` of it: a
    /// JPEG, 2000 px on its long side at most.
    pub fn image(&self, tone: Tone, paper: bool, area: Option<&Area>) -> Result<Vec<u8>> {
        let color = &ACTIVE.page_color;
        let white = self.white(color, paper, area)?;
        let (mut rgb, w, h) = self.cut(area)?;
        develop(&mut rgb, color, white, tone);
        let img = DynamicImage::ImageRgb16(
            image::ImageBuffer::from_raw(w as u32, h as u32, rgb).expect("sized"),
        );
        crate::docs::jpeg(&img.thumbnail(2000, 2000))
    }
}

/// The share of a page's samples brighter than its paper: specks of glare
/// and dust, left out when Paper white measures it.
const PAPER_CLIP: f64 = 0.005;

/// A page's paper as linear light after the matrix, per channel: the near
/// top of each, leaving out [`PAPER_CLIP`]. Its brightest part is taken
/// for the paper: a picture with no paper showing balances to its
/// brightest part instead.
pub fn paper_white(rgb: &[u16], color: &PageColor) -> [f64; 3] {
    let m = color.matrix;
    let mut ch: [Vec<f32>; 3] = Default::default();
    for px in rgb.chunks_exact(3) {
        let v: [f64; 3] = std::array::from_fn(|c| px[c] as f64 / u16::MAX as f64);
        for (c, out) in ch.iter_mut().enumerate() {
            out.push((m[c * 3] * v[0] + m[c * 3 + 1] * v[1] + m[c * 3 + 2] * v[2]) as f32);
        }
    }
    ch.map(|mut v| {
        if v.is_empty() {
            return color.white;
        }
        let at = (((v.len() - 1) as f64) * (1.0 - PAPER_CLIP)).round() as usize;
        let (_, nth, _) = v.select_nth_unstable_by(at, f32::total_cmp);
        // Never so dark that the page is all blown out.
        (*nth as f64).clamp(0.05, 1.0)
    })
}

/// Turn a raw flatbed scan (RGB, 16 bits, linear) into the page's color in
/// place: sRGB at 16 bits. Each pixel's channels are mixed by `color`'s
/// matrix, each scaled so `white` is white, and encoded with the sRGB
/// curve; Gray keeps their luminance in all three.
pub fn develop(rgb: &mut [u16], color: &PageColor, white: [f64; 3], tone: Tone) {
    // The matrix with each row's white folded in, on samples from 0 to
    // 65535: the result is linear light from 0 to 1.
    let mut m = [0f32; 9];
    for (i, v) in color.matrix.iter().enumerate() {
        m[i] = (v / (white[i / 3].max(1e-3) * u16::MAX as f64)) as f32;
    }
    let encode = srgb16();
    let put = |l: f32| encode[(l.clamp(0.0, 1.0) * u16::MAX as f32).round() as usize];
    for px in rgb.chunks_exact_mut(3) {
        let [r, g, b] = [px[0] as f32, px[1] as f32, px[2] as f32];
        let lin = [
            m[0] * r + m[1] * g + m[2] * b,
            m[3] * r + m[4] * g + m[5] * b,
            m[6] * r + m[7] * g + m[8] * b,
        ];
        match tone {
            Tone::Color => {
                px[0] = put(lin[0]);
                px[1] = put(lin[1]);
                px[2] = put(lin[2]);
            }
            Tone::Gray => {
                // Rec. 709 luminance, sRGB's own weights, on linear light.
                let y = put(0.2126 * lin[0] + 0.7152 * lin[1] + 0.0722 * lin[2]);
                px.copy_from_slice(&[y, y, y]);
            }
        }
    }
}

/// Linear light (as a 16-bit index) to an sRGB-encoded 16-bit sample.
fn srgb16() -> &'static [u16] {
    static TABLE: OnceLock<Vec<u16>> = OnceLock::new();
    TABLE.get_or_init(|| {
        (0..65536u32)
            .map(|i| {
                let l = i as f64 / 65535.0;
                let s = if l <= 0.003_130_8 {
                    12.92 * l
                } else {
                    1.055 * l.powf(1.0 / 2.4) - 0.055
                };
                (s * 65535.0).round() as u16
            })
            .collect()
    })
}

/// A page to scan: where to write it, what, and its box on the glass.
pub struct PageJob {
    pub folder: PathBuf,
    pub name: String,
    pub format: Format,
    pub dpi: u32,
    /// The page's box on the glass preview.
    pub area: Area,
    pub tone: Tone,
    /// Balance to the page's own paper rather than the profile's white.
    pub paper: bool,
    /// Quarter turns clockwise, for a page laid sideways.
    pub turns: u8,
}

/// The smallest page scanned, in mm each way: anything less is a slip of
/// the finger.
const MIN_MM: f64 = 5.0;

impl Station {
    /// Preview the whole glass (blocking: call on its own thread after
    /// [`Station::begin`] with "flatbed-preview").
    pub fn flatbed_preview(&self) {
        note!("flatbed preview started");
        self.run("flatbed preview", || {
            self.flatbed_preview_inner()?;
            Ok("the glass previewed".into())
        });
    }

    fn flatbed_preview_inner(&self) -> Result<()> {
        let req = Request {
            film: false,
            dpi: ACTIVE.page_preview_dpi,
            area: None,
        };
        let mut gather = Gather::upright(self);
        self.scanner.scan(&req, &mut gather, &self.cancel)?;
        if gather.rows < gather.height || gather.height == 0 {
            bail!("The scan ended early.");
        }
        let serial = self.flatbed.grab().as_ref().map_or(1, |g| g.serial + 1);
        *self.flatbed.grab() = Some(Arc::new(Glass {
            rgb: std::mem::take(&mut gather.rgb),
            width: gather.width,
            height: gather.height,
            dpi: req.dpi,
            serial,
        }));
        self.status.grab().flatbed = Some(serial);
        Ok(())
    }

    /// Where on the glass `job` scans, in mm; an error before a preview or
    /// for a box too small.
    pub fn page_mm(&self, job: &PageJob) -> Result<[f64; 4]> {
        let glass = self
            .flatbed
            .grab()
            .clone()
            .context("Preview the glass first.")?;
        let rect = glass.area_mm(&job.area);
        if rect[2] < MIN_MM || rect[3] < MIN_MM {
            bail!("That box is too small to scan.");
        }
        Ok(rect)
    }

    /// What a scan of `job` needs (SPEC 6, Room): the page held in memory
    /// as it comes, and its pictures on disk. None before a preview.
    pub fn page_needs(&self, job: &PageJob) -> Option<crate::room::Needs> {
        let rect = self.page_mm(job).ok()?;
        let px = job.dpi as f64 / 25.4;
        let size = (rect[2] * px) as u64 * (rect[3] * px) as u64;
        Some(crate::room::Needs::of(&[size], Output::Picture, job.format))
    }

    /// Scan the page and write it (blocking: call on its own thread after
    /// [`Station::begin`] with "flatbed-scan").
    pub fn scan_page(&self, job: PageJob) {
        note!(
            "page scan started: {} at {} dpi into {}",
            job.name,
            job.dpi,
            job.folder.display()
        );
        self.run("page scan", || {
            self.scan_page_inner(job)?;
            let files = self.status.grab().files.clone();
            Ok(format!("written: {}", files.join(", ")))
        });
    }

    fn scan_page_inner(&self, job: PageJob) -> Result<()> {
        let rect = self.page_mm(&job)?;
        // The white as the preview showed it, before the lamp moves.
        let color = &ACTIVE.page_color;
        let white = self
            .flatbed
            .grab()
            .clone()
            .context("Preview the glass first.")?
            .white(color, job.paper, Some(&job.area))?;
        let req = Request {
            film: false,
            dpi: job.dpi,
            area: Some(rect),
        };
        // In memory, not spooled: the page is written whole, so it is held
        // whole anyway, and is made into color where it lies.
        let mut gather = Gather::upright(self);
        self.scanner.scan(&req, &mut gather, &self.cancel)?;
        if gather.rows < gather.height || gather.height == 0 {
            bail!("The scan ended early.");
        }
        {
            let mut st = self.status.grab();
            st.phase = Some("writing".into());
            st.progress = 0.0;
        }
        if self.cancel.load(Ordering::Relaxed) {
            bail!("Canceled");
        }
        let (w, h) = (gather.width as u32, gather.height as u32);
        let mut rgb = std::mem::take(&mut gather.rgb);
        develop(&mut rgb, color, white, job.tone);
        let img = DynamicImage::ImageRgb16(image::ImageBuffer::from_raw(w, h, rgb).expect("sized"));
        let img = crate::docs::orient(img, job.turns, false);
        // Gray as one channel: a third of the size, and read as gray.
        let img = match job.tone {
            Tone::Color => img,
            Tone::Gray => DynamicImage::ImageLuma16(img.to_luma16()),
        };
        let files = Output::Picture.files(&job.name, job.format).pictures;
        let n = files.len();
        for (i, f) in files.iter().enumerate() {
            export::write_picture(&job.folder.join(f), &img)?;
            let mut st = self.status.grab();
            st.files.push(f.clone());
            st.progress = (i + 1) as f64 / n as f64;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::scanner::{Scanner, Sink};
    use std::sync::atomic::AtomicBool;

    const COLOR: PageColor = PageColor {
        matrix: [1.2, -0.1, -0.1, -0.1, 1.2, -0.1, -0.1, -0.1, 1.2],
        white: 0.5,
    };

    fn raw(l: f64) -> u16 {
        (l * 65535.0).round() as u16
    }

    #[test]
    fn white_becomes_white_and_gray_stays_gray() {
        // The white, a mid gray, black, and a pure red sample.
        let mut px = vec![
            raw(0.5),
            raw(0.5),
            raw(0.5),
            raw(0.1),
            raw(0.1),
            raw(0.1),
            0,
            0,
            0,
            raw(0.4),
            0,
            0,
        ];
        develop(&mut px, &COLOR, [COLOR.white; 3], Tone::Color);
        assert_eq!(&px[..3], &[65535; 3], "the white is white");
        assert!(px[3] == px[4] && px[4] == px[5], "gray stays gray");
        // 0.1 of 0.5 is 0.2 linear: about 0.48 in sRGB.
        assert!((px[3] as f64 / 65535.0 - 0.4845).abs() < 0.002);
        assert_eq!(&px[6..9], &[0; 3]);
        // The matrix: red gains, and green and blue lose (clipped at 0).
        assert!(px[9] > raw(0.8) && px[10] == 0 && px[11] == 0);
    }

    #[test]
    fn gray_is_the_luminance() {
        let mut px = vec![raw(0.4), 0, 0, raw(0.5), raw(0.5), raw(0.5)];
        develop(&mut px, &COLOR, [COLOR.white; 3], Tone::Gray);
        assert!(px[0] == px[1] && px[1] == px[2]);
        assert!(px[0] > 0 && px[0] < 30000, "red is a dark gray");
        assert_eq!(&px[3..], &[65535; 3]);
    }

    /// A fake flatbed: a portrait glass at 100 dpi, paper white (0.92, the
    /// V600 profile's white) with a dark block, cut to the requested area
    /// and scaled to the requested resolution.
    struct Bed;
    impl Scanner for Bed {
        fn scan(&self, req: &Request, sink: &mut dyn Sink, _cancel: &AtomicBool) -> Result<()> {
            assert!(!req.film, "a page is scanned on the flatbed");
            let [gw, gh] = [100.0 * 25.4 / 100.0, 150.0 * 25.4 / 100.0];
            let [l, t, w, h] = req.area.unwrap_or([0.0, 0.0, gw, gh]);
            let px = |mm: f64| (mm / 25.4 * req.dpi as f64).round() as usize;
            let (sw, sh) = (px(w), px(h));
            sink.start(sw, sh);
            for y in 0..sh {
                let mut row = Vec::with_capacity(sw * 3);
                for x in 0..sw {
                    // Back to mm on the glass: the block is 10..20 mm across.
                    let mx = l + (x as f64 + 0.5) * 25.4 / req.dpi as f64;
                    let my = t + (y as f64 + 0.5) * 25.4 / req.dpi as f64;
                    let dark = (10.0..20.0).contains(&mx) && (10.0..20.0).contains(&my);
                    row.extend_from_slice(&[if dark { 2000 } else { 60292 }; 3]);
                }
                sink.rows(&row);
            }
            Ok(())
        }
    }

    #[test]
    fn a_page_is_previewed_then_scanned_into_a_new_picture() {
        let st = Station::new(Box::new(Bed));
        // A scan before a preview is refused.
        let area = Area {
            x: 0.1,
            y: 0.1,
            w: 0.5,
            h: 0.4,
        };
        let dir = tempfile::tempdir().unwrap();
        let job = |name: &str| PageJob {
            folder: dir.path().to_path_buf(),
            name: name.into(),
            format: Format::Both,
            dpi: 400,
            area,
            tone: Tone::Color,
            paper: false,
            turns: 0,
        };
        assert!(st.page_mm(&job("p")).is_err());

        st.begin("flatbed-preview").unwrap();
        st.flatbed_preview();
        let status = st.status.grab().clone();
        assert_eq!((status.job, status.error), (None, None));
        assert_eq!(status.flatbed, Some(1));
        let glass = st.flatbed.grab().clone().unwrap();
        // Upright, as the glass lies: taller than wide, live too.
        assert!(glass.height > glass.width);
        assert_eq!(status.live, Some([glass.width, glass.height]));
        assert_eq!(
            &glass.image(Tone::Color, false, None).unwrap()[..2],
            &[0xff, 0xd8]
        );

        st.begin("flatbed-scan").unwrap();
        st.scan_page(job("page"));
        let status = st.status.grab().clone();
        assert_eq!(status.error, None);
        assert_eq!(status.files, ["page.tif", "page.jpg"]);
        let tif = image::open(dir.path().join("page.tif")).unwrap();
        // Half the width and 0.4 of the height of a 25.4 x 38.1 mm glass, at
        // 400 dpi: 200 x 240 px.
        assert_eq!((tif.width(), tif.height()), (200, 240));
        let tif = tif.to_rgb16();
        // Paper white is white; the dark block (10..20 mm from the glass's
        // corner, so from about 7.5 mm into the page) is dark.
        assert!(tif.get_pixel(10, 10).0.iter().all(|&v| v > 65000));
        assert!(tif.get_pixel(150, 120).0.iter().all(|&v| v < 30000));

        // Never over a file that's there.
        st.begin("flatbed-scan").unwrap();
        st.scan_page(job("page"));
        assert!(
            st.status
                .grab()
                .error
                .as_deref()
                .unwrap()
                .contains("exists")
        );

        // Gray, turned a quarter: one channel, the other way round.
        st.begin("flatbed-scan").unwrap();
        st.scan_page(PageJob {
            tone: Tone::Gray,
            turns: 1,
            format: Format::Tiff,
            ..job("gray")
        });
        assert_eq!(st.status.grab().error, None);
        let gray = image::open(dir.path().join("gray.tif")).unwrap();
        assert_eq!(gray.color(), image::ColorType::L16);
        assert_eq!((gray.width(), gray.height()), (240, 200));
    }

    #[test]
    fn paper_white_makes_cream_paper_white() {
        // Cream paper (warm, darker than the white), with a little dark
        // print and one speck of glare brighter than the paper.
        let cream = [raw(0.40), raw(0.36), raw(0.30)];
        let mut page: Vec<u16> = (0..1000).flat_map(|_| cream).collect();
        page.extend([raw(0.05); 300]);
        page.extend([raw(0.99); 3]);
        let white = paper_white(&page, &COLOR);
        let mut px = cream.to_vec();
        develop(&mut px, &COLOR, white, Tone::Color);
        assert!(px.iter().all(|&v| v > 65000), "the paper is white: {px:?}");
        // The fixed white keeps it cream: warm, and not white.
        let mut fixed = cream.to_vec();
        develop(&mut fixed, &COLOR, [COLOR.white; 3], Tone::Color);
        assert!(fixed[0] > fixed[2] && fixed[2] < 60000, "{fixed:?}");
    }

    #[test]
    fn a_box_maps_to_mm_on_the_glass() {
        let glass = Glass {
            rgb: vec![0; 200 * 400 * 3],
            width: 200,
            height: 400,
            dpi: 200,
            serial: 1,
        };
        assert_eq!(glass.size_mm(), [25.4, 50.8]);
        let mm = glass.area_mm(&Area {
            x: 0.5,
            y: 0.25,
            w: 0.9,
            h: 0.5,
        });
        // Kept on the glass: the width stops at its edge.
        assert_eq!(mm, [12.7, 12.7, 12.7, 25.4]);
    }
}
