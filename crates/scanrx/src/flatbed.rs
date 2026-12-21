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
//!
//! A page opened from a file (a scan made earlier, a page of prints kept
//! whole) is handled as a glass too ([`Glass::of_doc`]): its preview made
//! linear, with a color recipe that changes nothing, so the same boxes,
//! Paper white and Gray work on it, and its boxes are cut from the file at
//! full size ([`Station::export_pages`]).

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
/// lamp starts from, by the hinge). Or a page opened from a file, its
/// preview, as a glass of its own ([`Glass::of_doc`]).
pub struct Glass {
    /// RGB, 16 bits, linear: raw for the scanner (identity matrix).
    pub rgb: Vec<u16>,
    /// How its pixels become a page's color: the profile's for the
    /// scanner, [`PageColor::PICTURE`] for a file.
    pub color: PageColor,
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

    /// A page opened from a file, as a glass: its preview (the file's
    /// samples, encoded as `doc.source` says) made linear.
    pub fn of_doc(doc: &crate::docs::Doc) -> Glass {
        let mut rgb = doc.rgb.clone();
        to_linear(&mut rgb, doc.source);
        Glass {
            rgb,
            color: PageColor::PICTURE,
            width: doc.pw,
            height: doc.ph,
            dpi: doc.dpi.unwrap_or(ACTIVE.page_default_dpi),
            serial: 0,
        }
    }

    /// The white each channel is scaled from, as linear light after the
    /// matrix: the recipe's, the same for all three; or, with `paper`,
    /// the paper of the page in `area`, measured here so the scan comes
    /// out as the preview showed it.
    pub fn white(&self, paper: bool, area: Option<&Area>) -> Result<[f64; 3]> {
        if !paper {
            return Ok([self.color.white; 3]);
        }
        let (rgb, _, _) = self.cut(area)?;
        Ok(paper_white(&rgb, &self.color))
    }

    /// The glass as its pages will come out: a JPEG, 2000 px on its long
    /// side at most. With `paper`, each box of `boxes` is balanced to its
    /// own paper, as the scan balances it; the rest of the glass, and
    /// everything without `paper`, has the recipe's white.
    pub fn image(&self, tone: Tone, paper: bool, boxes: &[Area]) -> Result<Vec<u8>> {
        let color = &self.color;
        let mut rgb = self.rgb.clone();
        develop(&mut rgb, color, [color.white; 3], tone);
        if paper {
            for a in boxes {
                let Some([x0, y0, w, _]) = self.pixels(a) else {
                    continue;
                };
                let (mut cut, _, h) = self.cut(Some(a))?;
                let white = paper_white(&cut, color);
                develop(&mut cut, color, white, tone);
                for y in 0..h {
                    let at = ((y0 + y) * self.width + x0) * 3;
                    rgb[at..at + w * 3].copy_from_slice(&cut[y * w * 3..(y + 1) * w * 3]);
                }
            }
        }
        let img = DynamicImage::ImageRgb16(
            image::ImageBuffer::from_raw(self.width as u32, self.height as u32, rgb)
                .expect("sized"),
        );
        crate::docs::jpeg(&img.thumbnail(2000, 2000))
    }

    /// Where `a` is in the preview, in pixels (left, top, width, height),
    /// as `docs::crop` cuts it; None when too small to cut.
    fn pixels(&self, a: &Area) -> Option<[usize; 4]> {
        let (w, h) = (self.width as f64, self.height as f64);
        let x0 = (a.x.clamp(0.0, 1.0) * w) as usize;
        let y0 = (a.y.clamp(0.0, 1.0) * h) as usize;
        let x1 = ((a.x + a.w).clamp(0.0, 1.0) * w) as usize;
        let y1 = ((a.y + a.h).clamp(0.0, 1.0) * h) as usize;
        (x1 > x0 + 8 && y1 > y0 + 8).then_some([x0, y0, x1 - x0, y1 - y0])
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

/// A file's samples to linear light, in place, as `source` says they are
/// encoded (source.rs): 1.0 is linear already, 1.8 a plain power, and 2.2
/// or not saying is taken for sRGB, as every page ScanRx writes is.
fn to_linear(rgb: &mut [u16], source: Option<f64>) {
    let gamma = source.unwrap_or(2.2);
    if (gamma - 1.0).abs() < 0.05 {
        return;
    }
    let table: Vec<u16> = (0..65536u32)
        .map(|i| {
            let s = i as f64 / 65535.0;
            let l = if (gamma - 2.2).abs() < 0.05 {
                if s <= 0.040_45 {
                    s / 12.92
                } else {
                    ((s + 0.055) / 1.055).powf(2.4)
                }
            } else {
                s.powf(gamma)
            };
            (l * 65535.0).round() as u16
        })
        .collect();
    for v in rgb.iter_mut() {
        *v = table[*v as usize];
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

/// A scan of pages: one pass of the lamp over every box, each written as a
/// picture of its own.
pub struct PageJob {
    pub folder: PathBuf,
    pub format: Format,
    pub dpi: u32,
    pub tone: Tone,
    /// Balance each page to its own paper rather than the profile's white.
    pub paper: bool,
    /// Each page also joins the stack, for a PDF.
    pub stack: bool,
    pub pages: Vec<Page>,
}

/// A page waiting in the stack: its picture, and the resolution it was
/// scanned at (its size in the PDF).
#[derive(Debug, Clone, PartialEq)]
pub struct StackPage {
    pub path: PathBuf,
    pub dpi: u32,
}

/// One page of a scan: a print, a document, a box on the glass.
pub struct Page {
    pub name: String,
    /// Its box on the glass preview.
    pub area: Area,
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
        let mut gather = Gather::upright(self, None);
        self.scanner.scan(&req, &mut gather, &self.cancel)?;
        gather.finish()?;
        let serial = self.flatbed.grab().as_ref().map_or(1, |g| g.serial + 1);
        *self.flatbed.grab() = Some(Arc::new(Glass {
            rgb: std::mem::take(&mut gather.rgb),
            color: ACTIVE.page_color,
            width: gather.width,
            height: gather.height,
            dpi: req.dpi,
            serial,
        }));
        self.status.grab().flatbed = Some(serial);
        Ok(())
    }

    /// The glass preview and where on it each of `job`'s pages is, in mm;
    /// an error before a preview, with no pages, or for a box too small.
    pub fn pages_mm(&self, job: &PageJob) -> Result<(Arc<Glass>, Vec<[f64; 4]>)> {
        let glass = self
            .flatbed
            .grab()
            .clone()
            .context("Preview the glass first.")?;
        if job.pages.is_empty() {
            bail!("No pages to scan.");
        }
        let rects: Vec<[f64; 4]> = job.pages.iter().map(|p| glass.area_mm(&p.area)).collect();
        if rects.iter().any(|r| r[2] < MIN_MM || r[3] < MIN_MM) {
            bail!("A box is too small to scan.");
        }
        Ok((glass, rects))
    }

    /// What a scan of `job` needs (SPEC 6, Room): the pass, on disk or in
    /// memory, and each page's pictures. None before a preview.
    pub fn page_needs(&self, job: &PageJob) -> Option<crate::room::Needs> {
        let (glass, rects) = self.pages_mm(job).ok()?;
        let px = job.dpi as f64 / 25.4;
        let pixels = |r: &[f64; 4]| (r[2] * px) as u64 * (r[3] * px) as u64;
        let sizes: Vec<u64> = rects.iter().map(pixels).collect();
        let pass = pixels(&crate::holder::union_mm(&rects, 1.0, glass.size_mm()));
        let mut needs = crate::room::Needs::of(&sizes, Output::Picture, job.format);
        match &self.spool {
            Some(dir) => needs.spool = Some((dir.clone(), pass * crate::room::PIXEL)),
            None => needs.memory += pass * crate::room::PIXEL,
        }
        Some(needs)
    }

    /// Scan the pages and write them (blocking: call on its own thread
    /// after [`Station::begin`] with "flatbed-scan").
    pub fn scan_pages(&self, job: PageJob) {
        note!(
            "page scan started: {} pages at {} dpi into {}",
            job.pages.len(),
            job.dpi,
            job.folder.display()
        );
        self.run("page scan", || {
            self.scan_pages_inner(job)?;
            let files = self.status.grab().files.clone();
            Ok(format!("written: {}", files.join(", ")))
        });
    }

    fn scan_pages_inner(&self, job: PageJob) -> Result<()> {
        let (glass, rects) = self.pages_mm(&job)?;
        // Each page's white as the preview showed it, before the lamp moves.
        let color = &glass.color;
        let whites = job
            .pages
            .iter()
            .map(|p| glass.white(job.paper, Some(&p.area)))
            .collect::<Result<Vec<_>>>()?;
        // One pass over all the boxes, with a millimeter to spare.
        let area = crate::holder::union_mm(&rects, 1.0, glass.size_mm());
        let req = Request {
            film: false,
            dpi: job.dpi,
            area: Some(area),
        };
        let mut gather = Gather::upright(self, self.spool.clone());
        self.scanner.scan(&req, &mut gather, &self.cancel)?;
        gather.finish()?;
        {
            let mut st = self.status.grab();
            st.phase = Some("writing".into());
            st.progress = 0.0;
        }
        let n = job.pages.len();
        for (i, page) in job.pages.iter().enumerate() {
            if self.cancel.load(Ordering::Relaxed) {
                bail!("Canceled after {i} of {n} pages; those are written.");
            }
            let (mut rgb, w, h) = gather.piece(area, rects[i])?;
            develop(&mut rgb, color, whites[i], job.tone);
            self.write_page(&job, page, w, h, rgb, &mut |f| {
                self.status.grab().files.push(f.to_string())
            })?;
            self.status.grab().progress = (i + 1) as f64 / n as f64;
        }
        Ok(())
    }

    /// Write one page, its pixels made into its color already: turned,
    /// gray as one channel, each picture saying its resolution; and with
    /// `job.stack`, onto the stack. `done` hears each file written.
    fn write_page(
        &self,
        job: &PageJob,
        page: &Page,
        w: usize,
        h: usize,
        rgb: Vec<u16>,
        done: &mut dyn FnMut(&str),
    ) -> Result<()> {
        let img = DynamicImage::ImageRgb16(
            image::ImageBuffer::from_raw(w as u32, h as u32, rgb).expect("sized"),
        );
        let img = crate::docs::orient(img, page.turns, false);
        // Gray as one channel: a third of the size, and read as gray.
        let img = match job.tone {
            Tone::Color => img,
            Tone::Gray => DynamicImage::ImageLuma16(img.to_luma16()),
        };
        let files = Output::Picture.files(&page.name, job.format).pictures;
        for f in &files {
            export::write_picture(&job.folder.join(f), &img, Some(job.dpi))?;
            done(f);
        }
        // The stack takes the JPEG when there is one: it goes into the
        // PDF as it is.
        if job.stack
            && let Some(f) = files.iter().find(|f| f.ends_with(".jpg")).or(files.first())
        {
            self.stack.grab().push(StackPage {
                path: job.folder.join(f),
                dpi: job.dpi,
            });
        }
        Ok(())
    }

    /// Cut `job`'s pages from a file opened as a page (SPEC 4.2) and write
    /// them as a scan's are; their names. Each page's white is measured on
    /// the file's preview, as the glass's is, and its pixels cut from the
    /// file read again at full size. Slow for a big file: run it on a
    /// blocking thread.
    pub fn export_pages(&self, doc: &crate::docs::Doc, job: &PageJob) -> Result<Vec<String>> {
        if doc.project.is_some() {
            bail!("A project is film: open it with Film.");
        }
        if job.pages.is_empty() {
            bail!("No pages to export.");
        }
        let glass = Glass::of_doc(doc);
        let whites = job
            .pages
            .iter()
            .map(|p| glass.white(job.paper, Some(&p.area)))
            .collect::<Result<Vec<_>>>()?;
        let full = crate::docs::full_picture(doc)?;
        let (fw, fh) = (full.width() as usize, full.height() as usize);
        let mut written = Vec::new();
        for (page, white) in job.pages.iter().zip(whites) {
            let (mut rgb, w, h) = crate::docs::crop(full.as_raw(), fw, fh, &page.area)
                .context("A box is too small to export.")?;
            to_linear(&mut rgb, doc.source);
            develop(&mut rgb, &PageColor::PICTURE, white, job.tone);
            self.write_page(job, page, w, h, rgb, &mut |f| written.push(f.to_string()))?;
        }
        Ok(written)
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
            format: Format::Both,
            dpi: 400,
            tone: Tone::Color,
            paper: false,
            stack: false,
            pages: vec![Page {
                name: name.into(),
                area,
                turns: 0,
            }],
        };
        assert!(st.pages_mm(&job("p")).is_err());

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
            &glass.image(Tone::Color, true, &[area]).unwrap()[..2],
            &[0xff, 0xd8]
        );

        st.begin("flatbed-scan").unwrap();
        st.scan_pages(job("page"));
        let status = st.status.grab().clone();
        assert_eq!(status.error, None);
        assert_eq!(status.files, ["page.tif", "page.jpg"]);
        let tif = image::open(dir.path().join("page.tif")).unwrap();
        // Half the width and 0.4 of the height of a 25.4 x 38.1 mm glass, at
        // 400 dpi: 200 x 240 px, give or take the pixel a cut from the
        // pass rounds off.
        assert!((199..=200).contains(&tif.width()) && (239..=240).contains(&tif.height()));
        let tif = tif.to_rgb16();
        // Paper white is white; the dark block (10..20 mm from the glass's
        // corner, so from about 7.5 mm into the page) is dark.
        assert!(tif.get_pixel(10, 10).0.iter().all(|&v| v > 65000));
        assert!(tif.get_pixel(150, 120).0.iter().all(|&v| v < 30000));

        // Never over a file that's there.
        st.begin("flatbed-scan").unwrap();
        st.scan_pages(job("page"));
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
        let mut gray = job("gray");
        gray.pages[0].turns = 1;
        st.scan_pages(PageJob {
            tone: Tone::Gray,
            format: Format::Tiff,
            ..gray
        });
        assert_eq!(st.status.grab().error, None);
        let gray = image::open(dir.path().join("gray.tif")).unwrap();
        assert_eq!(gray.color(), image::ColorType::L16);
        assert!(gray.width() > gray.height(), "turned to landscape");
    }

    #[test]
    fn several_pages_come_from_one_pass_each_where_its_box_was() {
        // Spooled, as the server scans.
        let spool = tempfile::tempdir().unwrap();
        let st = Station::new(Box::new(Bed)).spooling(Some(spool.path().to_path_buf()));
        st.begin("flatbed-preview").unwrap();
        st.flatbed_preview();
        let dir = tempfile::tempdir().unwrap();
        // The glass is 25.4 x 38.1 mm; the dark block 10..20 mm each way.
        // One box on the block, one in the paper below it.
        let page = |name: &str, x, y| Page {
            name: name.into(),
            area: Area {
                x,
                y,
                w: 0.2,
                h: 0.15,
            },
            turns: 0,
        };
        st.begin("flatbed-scan").unwrap();
        st.scan_pages(PageJob {
            folder: dir.path().to_path_buf(),
            format: Format::Tiff,
            dpi: 200,
            tone: Tone::Color,
            paper: false,
            stack: true,
            pages: vec![page("dark", 0.5, 0.35), page("light", 0.1, 0.8)],
        });
        let status = st.status.grab().clone();
        assert_eq!(status.error, None);
        assert_eq!(status.files, ["dark.tif", "light.tif"]);
        let mean = |name: &str| {
            let img = image::open(dir.path().join(name)).unwrap().to_rgb16();
            // 0.2 of 25.4 mm by 0.15 of 38.1 mm at 200 dpi: 40 x 45 px,
            // give or take a pixel.
            let (w, h) = img.dimensions();
            assert!(w.abs_diff(40) <= 1 && h.abs_diff(45) <= 1, "{w} x {h}");
            img.pixels().map(|p| p.0[1] as f64).sum::<f64>() / (w * h) as f64
        };
        assert!(mean("dark.tif") < 30000.0);
        assert!(mean("light.tif") > 65000.0);
        // Both joined the stack, in order, with their resolution.
        let stack = st.stack.grab().clone();
        assert_eq!(
            stack,
            [
                StackPage {
                    path: dir.path().join("dark.tif"),
                    dpi: 200
                },
                StackPage {
                    path: dir.path().join("light.tif"),
                    dpi: 200
                },
            ]
        );
        // The spool is gone once written.
        assert_eq!(std::fs::read_dir(spool.path()).unwrap().count(), 0);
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

    /// A cream page saved as a picture (8-bit sRGB, as a JPEG is), with a
    /// dark block of print in its top half.
    fn cream_page(path: &std::path::Path) {
        let img = image::RgbImage::from_fn(200, 300, |x, y| {
            if (20..180).contains(&x) && (20..120).contains(&y) {
                image::Rgb([40, 40, 40])
            } else {
                image::Rgb([235, 222, 196])
            }
        });
        img.save(path).unwrap();
    }

    #[test]
    fn a_page_opened_from_a_file_is_cut_like_a_scan() {
        let dir = tempfile::tempdir().unwrap();
        let src = dir.path().join("sheet.png");
        cream_page(&src);
        let doc = crate::docs::read(&src).unwrap();
        let st = Station::new(Box::new(Bed));
        let job = |name: &str, tone, paper, turns| PageJob {
            folder: dir.path().to_path_buf(),
            format: Format::Tiff,
            dpi: 300,
            tone,
            paper,
            stack: true,
            pages: vec![Page {
                name: name.into(),
                // The bottom half: paper only.
                area: Area {
                    x: 0.0,
                    y: 0.5,
                    w: 1.0,
                    h: 0.5,
                },
                turns,
            }],
        };
        // As it is: the paper keeps its cream, at the file's full size.
        let files = st
            .export_pages(&doc, &job("as-is", Tone::Color, false, 0))
            .unwrap();
        assert_eq!(files, ["as-is.tif"]);
        let out = image::open(dir.path().join("as-is.tif"))
            .unwrap()
            .to_rgb16();
        assert_eq!(out.dimensions(), (200, 150));
        let [r, _, b] = out.get_pixel(100, 100).0;
        assert!(r > b + 5000 && r < 62000, "cream stays cream: {r} {b}");
        // Paper white: the paper comes out white; turned, gray, one channel.
        st.export_pages(&doc, &job("white", Tone::Gray, true, 1))
            .unwrap();
        let out = image::open(dir.path().join("white.tif")).unwrap();
        assert_eq!(out.color(), image::ColorType::L16);
        assert_eq!((out.width(), out.height()), (150, 200));
        assert!(out.to_luma16().get_pixel(75, 100).0[0] > 64000);
        // Each says its resolution, and joined the stack.
        assert_eq!(
            crate::docs::dpi_of(&dir.path().join("white.tif")),
            Some(300)
        );
        assert_eq!(st.stack.grab().len(), 2);
        // Never over a file.
        assert!(
            st.export_pages(&doc, &job("white", Tone::Gray, true, 1))
                .is_err()
        );
    }

    #[test]
    fn a_resolution_only_labels_an_exported_page() {
        // A file that says no resolution, exported once said to be 100 dpi
        // and once 1200: the same pixels both times, only the label differs.
        let dir = tempfile::tempdir().unwrap();
        let src = dir.path().join("sheet.png");
        cream_page(&src);
        let doc = crate::docs::read(&src).unwrap();
        assert_eq!(doc.dpi, None);
        let st = Station::new(Box::new(Bed));
        let job = |name: &str, dpi| PageJob {
            folder: dir.path().to_path_buf(),
            format: Format::Tiff,
            dpi,
            tone: Tone::Color,
            paper: false,
            stack: false,
            pages: vec![Page {
                name: name.into(),
                area: Area {
                    x: 0.1,
                    y: 0.1,
                    w: 0.8,
                    h: 0.8,
                },
                turns: 0,
            }],
        };
        st.export_pages(&doc, &job("low", 100)).unwrap();
        st.export_pages(&doc, &job("high", 1200)).unwrap();
        let low = image::open(dir.path().join("low.tif")).unwrap().to_rgb16();
        let high = image::open(dir.path().join("high.tif")).unwrap().to_rgb16();
        assert_eq!(low.dimensions(), high.dimensions());
        assert!(low.as_raw() == high.as_raw(), "the same pixels");
        assert_eq!(crate::docs::dpi_of(&dir.path().join("low.tif")), Some(100));
        assert_eq!(
            crate::docs::dpi_of(&dir.path().join("high.tif")),
            Some(1200)
        );
    }

    #[test]
    fn a_box_maps_to_mm_on_the_glass() {
        let glass = Glass {
            rgb: vec![0; 200 * 400 * 3],
            color: ACTIVE.page_color,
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
