//! The holder preview and the scanner's one job at a time (SPEC 4).
//!
//! Preview scans the whole film area, turns it to landscape, finds the
//! frames and the film base, and keeps the result as the [`Holder`]. A
//! frame's render is a crop of it, converted like any open file.
//!
//! While a scan runs, its rows also paint a [`Live`] picture, which the page
//! fetches to show the holder appearing behind the lamp (SPEC 8).

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, OnceLock};

use std::path::PathBuf;

use anyhow::{Context, Result, bail};
use image::DynamicImage;
use rx_film::{Balance, Conversion, Stats};
use serde::{Deserialize, Serialize};

use crate::docs::{self, Render, Used, View};
use crate::export::{self, Format, Output, ScanInfo, Sidecar};
use crate::frames::{self, Found};
use crate::scanner::{Request, Scanner, Sink};

/// The preview's resolution: a 35 mm frame shows about 1100 px wide, and
/// the whole holder scans in under a minute.
pub const PREVIEW_DPI: u32 = 800;

/// The last preview.
pub struct Holder {
    /// Landscape, RGB, 16 bits, linear.
    pub rgb: Vec<u16>,
    pub width: usize,
    pub height: usize,
    pub dpi: u32,
    pub found: Found,
    /// The holder as the eye would see it, for the strip: a JPEG.
    pub display: Vec<u8>,
    /// Counts up with each preview, so the page knows a new one came.
    pub serial: u64,
}

/// The scanner's state, as the page polls it.
#[derive(Serialize, Clone, Default)]
pub struct Status {
    /// "preview" or "scan" while one runs; None when idle.
    pub job: Option<String>,
    /// Where the job is: "warming" (no rows yet: the lamp warming up),
    /// "scanning", "finding" (the frames, after a preview), "writing"
    /// (the files, after a scan).
    pub phase: Option<String>,
    /// 0 to 1: the share of rows scanned.
    pub progress: f64,
    /// The live picture's size (landscape), once rows come.
    pub live: Option<[usize; 2]>,
    /// The last job's failure, until the next job starts.
    pub error: Option<String>,
    /// The serial of the holder preview there is, if any.
    pub holder: Option<u64>,
    /// The files the last scan wrote, as they are written.
    pub files: Vec<String>,
}

/// The scanner and its one job.
pub struct Station {
    pub scanner: Box<dyn Scanner>,
    pub status: Mutex<Status>,
    pub cancel: AtomicBool,
    pub holder: Mutex<Option<Arc<Holder>>>,
    /// The running scan as it comes.
    pub live: Mutex<Option<Live>>,
}

impl Station {
    pub fn new(scanner: Box<dyn Scanner>) -> Station {
        Station {
            scanner,
            status: Mutex::new(Status::default()),
            cancel: AtomicBool::new(false),
            holder: Mutex::new(None),
            live: Mutex::new(None),
        }
    }

    /// Claim the scanner for a job; an error when one is running.
    pub fn begin(&self, job: &str) -> Result<()> {
        let mut st = self.status.lock().unwrap();
        if let Some(j) = &st.job {
            bail!("The scanner is busy ({j}).");
        }
        st.job = Some(job.to_string());
        st.phase = Some("warming".into());
        st.progress = 0.0;
        st.live = None;
        st.error = None;
        st.files.clear();
        self.cancel.store(false, Ordering::Relaxed);
        Ok(())
    }

    fn end(&self, error: Option<String>) {
        let mut st = self.status.lock().unwrap();
        st.job = None;
        st.phase = None;
        st.error = error;
    }

    /// Run a preview of the film holder (blocking: call on its own thread
    /// after [`Station::begin`]).
    pub fn preview(&self, format: frames::Format) {
        let result = self.preview_inner(format);
        self.end(result.err().map(|e| format!("{e:#}")));
    }

    fn preview_inner(&self, format: frames::Format) -> Result<()> {
        let req = Request {
            film: true,
            dpi: PREVIEW_DPI,
            area: None,
        };
        let mut gather = Gather::new(self);
        self.scanner.scan(&req, &mut gather, &self.cancel)?;
        if gather.rows < gather.height || gather.height == 0 {
            bail!("The scan ended early.");
        }
        self.status.lock().unwrap().phase = Some("finding".into());
        let (rgb, width, height) = frames::to_landscape(&gather.rgb, gather.width, gather.height);
        let found = frames::detect(&rgb, width, height, req.dpi, format);
        let display = display(&rgb, width, height)?;
        let serial = self
            .holder
            .lock()
            .unwrap()
            .as_ref()
            .map_or(1, |h| h.serial + 1);
        *self.holder.lock().unwrap() = Some(Arc::new(Holder {
            rgb,
            width,
            height,
            dpi: req.dpi,
            found,
            display,
            serial,
        }));
        self.status.lock().unwrap().holder = Some(serial);
        Ok(())
    }
}

/// A scan of the frames kept (SPEC 6): where to write, what, and each
/// frame's box, name and settings.
pub struct ScanJob {
    pub folder: PathBuf,
    pub output: Output,
    pub format: Format,
    pub dpi: u32,
    pub frames: Vec<JobFrame>,
}

pub struct JobFrame {
    pub area: Area,
    /// Its strip on the holder, for the strip's film base.
    pub strip: usize,
    pub name: String,
    pub render: Render,
    /// The frames of its roll, for Balance Roll.
    pub roll: Vec<Area>,
}

impl Station {
    /// Scan the job's frames and write them (blocking: call on its own
    /// thread after [`Station::begin`]).
    pub fn scan_frames(&self, job: ScanJob) {
        let result = self.scan_inner(job);
        self.end(result.err().map(|e| format!("{e:#}")));
    }

    fn scan_inner(&self, job: ScanJob) -> Result<()> {
        let holder = self
            .holder
            .lock()
            .unwrap()
            .clone()
            .context("Preview the holder first.")?;
        if job.frames.is_empty() {
            bail!("No frames to scan.");
        }
        // Each frame's conversion as the screen showed it: measured on the
        // preview, so the scan comes out as it looked.
        let convs = job
            .frames
            .iter()
            .map(|f| {
                holder
                    .resolve(&f.area, Some(f.strip), &f.render.conversion, &f.roll)
                    .map(|cut| cut.conversion)
            })
            .collect::<Result<Vec<Conversion>>>()?;
        // One pass over all the frames, with a millimeter to spare.
        let rects: Vec<[f64; 4]> = job
            .frames
            .iter()
            .map(|f| holder.glass_mm(&f.area))
            .collect();
        let area = union_mm(&rects, 1.0, holder.glass_size_mm());
        let req = Request {
            film: true,
            dpi: job.dpi,
            area: Some(area),
        };
        let mut gather = Gather::new(self);
        self.scanner.scan(&req, &mut gather, &self.cancel)?;
        if gather.rows < gather.height || gather.height == 0 {
            bail!("The scan ended early.");
        }
        {
            let mut st = self.status.lock().unwrap();
            st.phase = Some("writing".into());
            st.progress = 0.0;
        }

        let n = job.frames.len();
        for (i, (frame, rect)) in job.frames.iter().zip(&rects).enumerate() {
            if self.cancel.load(Ordering::Relaxed) {
                bail!("Canceled after {i} of {n} frames; those are written.");
            }
            let (rgb, w, h) = cut(&gather, area, *rect).context("a frame outside the scan")?;
            // Strips across, as the preview shows them.
            let (rgb, w, h) = frames::to_landscape(&rgb, w, h);
            let files = job.output.files(&frame.name, job.format);
            let path = |f: &String| job.folder.join(f);
            let put = |f: &String, img: &DynamicImage| -> Result<()> {
                export::write_picture(&path(f), img)?;
                self.status.lock().unwrap().files.push(f.clone());
                Ok(())
            };
            if !files.negative.is_empty() {
                let img = image::ImageBuffer::<image::Rgb<u16>, _>::from_raw(
                    w as u32,
                    h as u32,
                    rgb.clone(),
                )
                .expect("sized");
                let img = docs::orient(
                    DynamicImage::ImageRgb16(img),
                    frame.render.turns,
                    frame.render.flip,
                );
                // The TIFF keeps the scan's linear numbers. A JPEG has 8
                // bits, too few for linear light, so it is gamma-encoded,
                // as the screen shows the negative.
                for f in &files.negative {
                    if f.ends_with(".jpg") {
                        let eye = docs::for_the_eye(img.as_rgb16().expect("16 bits").as_raw());
                        let eye = image::ImageBuffer::<image::Rgb<u16>, _>::from_raw(
                            img.width(),
                            img.height(),
                            eye,
                        )
                        .expect("sized");
                        put(f, &DynamicImage::ImageRgb16(eye))?;
                    } else {
                        put(f, &img)?;
                    }
                }
            }
            if !files.positive.is_empty() {
                let mut render = frame.render.clone();
                render.negative = false;
                render.conversion = convs[i].clone();
                let stats = Stats::of(&rgb, w, h);
                let view = View {
                    rgb: &rgb,
                    width: w,
                    height: h,
                    stats: &stats,
                };
                let pos = docs::convert_view(&view, &render)?;
                for f in &files.positive {
                    put(f, &pos)?;
                }
                if let Some(side) = &files.sidecar {
                    let car = Sidecar {
                        version: export::SIDECAR_VERSION,
                        scanrx: env!("CARGO_PKG_VERSION").into(),
                        // The negative's TIFF when there is one: the file
                        // to convert again from.
                        negative: files
                            .negative
                            .iter()
                            .find(|f| f.ends_with(".tif"))
                            .or(files.negative.first())
                            .cloned(),
                        scan: ScanInfo {
                            dpi: job.dpi,
                            frame_mm: *rect,
                            raw: "film unit, Positive Film, 16 bits, gamma 1.0, identity color matrix".into(),
                        },
                        turns: render.turns,
                        flip: render.flip,
                        conversion: render.conversion.clone(),
                    };
                    export::write_text(&path(side), &toml::to_string(&car)?)?;
                    self.status.lock().unwrap().files.push(side.clone());
                }
            }
            self.status.lock().unwrap().progress = (i + 1) as f64 / n as f64;
        }
        Ok(())
    }
}

/// The smallest area holding every rect, `margin` mm bigger each way,
/// kept on the glass (`size`: its width and height in mm).
fn union_mm(rects: &[[f64; 4]], margin: f64, size: [f64; 2]) -> [f64; 4] {
    let l = rects.iter().map(|r| r[0]).fold(f64::MAX, f64::min) - margin;
    let t = rects.iter().map(|r| r[1]).fold(f64::MAX, f64::min) - margin;
    let r = rects.iter().map(|r| r[0] + r[2]).fold(f64::MIN, f64::max) + margin;
    let b = rects.iter().map(|r| r[1] + r[3]).fold(f64::MIN, f64::max) + margin;
    let (l, t) = (l.max(0.0), t.max(0.0));
    let (r, b) = (r.min(size[0]), b.min(size[1]));
    [l, t, r - l, b - t]
}

/// The pixels of `rect` (mm on the glass) in a scan of `area` (mm): by
/// shares of the area, so a scan a little bigger or smaller than asked
/// still lines up.
fn cut(scan: &Gather, area: [f64; 4], rect: [f64; 4]) -> Option<(Vec<u16>, usize, usize)> {
    let (sw, sh) = (scan.width as f64, scan.height as f64);
    let x0 = (((rect[0] - area[0]) / area[2]) * sw)
        .round()
        .clamp(0.0, sw) as usize;
    let y0 = (((rect[1] - area[1]) / area[3]) * sh)
        .round()
        .clamp(0.0, sh) as usize;
    let x1 = (((rect[0] + rect[2] - area[0]) / area[2]) * sw)
        .round()
        .clamp(0.0, sw) as usize;
    let y1 = (((rect[1] + rect[3] - area[1]) / area[3]) * sh)
        .round()
        .clamp(0.0, sh) as usize;
    if x1 <= x0 + 8 || y1 <= y0 + 8 {
        return None;
    }
    let (w, h) = (x1 - x0, y1 - y0);
    let mut out = Vec::with_capacity(w * h * 3);
    for y in y0..y1 {
        out.extend_from_slice(&scan.rgb[(y * scan.width + x0) * 3..(y * scan.width + x1) * 3]);
    }
    Some((out, w, h))
}

/// A scan's rows kept as they come, painted into the live picture, with
/// the progress in the status.
struct Gather<'a> {
    station: &'a Station,
    rgb: Vec<u16>,
    width: usize,
    height: usize,
    rows: usize,
}

impl<'a> Gather<'a> {
    fn new(station: &'a Station) -> Self {
        Gather {
            station,
            rgb: Vec::new(),
            width: 0,
            height: 0,
            rows: 0,
        }
    }
}

impl Sink for Gather<'_> {
    fn start(&mut self, width: usize, height: usize) {
        (self.width, self.height) = (width, height);
        self.rgb = Vec::with_capacity(width * height * 3);
        let live = Live::new(width, height);
        let mut st = self.station.status.lock().unwrap();
        st.phase = Some("scanning".into());
        st.live = Some([live.width, live.height]);
        *self.station.live.lock().unwrap() = Some(live);
    }

    fn rows(&mut self, rgb: &[u16]) {
        let n = rgb.len() / (self.width * 3).max(1);
        if let Some(live) = self.station.live.lock().unwrap().as_mut() {
            live.paint(self.rows, rgb);
        }
        self.rgb.extend_from_slice(rgb);
        self.rows += n;
        self.station.status.lock().unwrap().progress = self.rows as f64 / self.height.max(1) as f64;
    }
}

/// Linear light to 8-bit gamma 2.2, for pictures meant for the eye.
fn encode8() -> &'static [u8] {
    static TABLE: OnceLock<Vec<u8>> = OnceLock::new();
    TABLE.get_or_init(|| {
        (0..65536u32)
            .map(|i| ((i as f64 / 65535.0).powf(1.0 / 2.2) * 255.0).round() as u8)
            .collect()
    })
}

/// The scan as it comes: turned to landscape like the holder, shrunk to
/// about 2000 px across, gamma-encoded, black where the lamp hasn't been.
pub struct Live {
    pub width: usize,
    pub height: usize,
    /// One live pixel for every `step` scanned ones, each way.
    step: usize,
    /// The scan's own width (portrait).
    scan_width: usize,
    rgb: Vec<u8>,
}

impl Live {
    fn new(scan_width: usize, scan_height: usize) -> Live {
        // Landscape: the scan's rows run across.
        let step = scan_height.max(scan_width).div_ceil(2000).max(1);
        let (width, height) = (scan_height / step, scan_width / step);
        Live {
            width,
            height,
            step,
            scan_width,
            rgb: vec![0; width * height * 3],
        }
    }

    /// Paint scan rows from `first` on. Scan row y becomes column y / step;
    /// along it, scan column x lands at row (scan_width - 1 - x) / step, as
    /// in `frames::to_landscape`.
    fn paint(&mut self, first: usize, rgb: &[u16]) {
        let enc = encode8();
        let row_len = self.scan_width * 3;
        for (i, row) in rgb.chunks_exact(row_len).enumerate() {
            let y = first + i;
            if !y.is_multiple_of(self.step) || y / self.step >= self.width {
                continue;
            }
            let x2 = y / self.step;
            for y2 in 0..self.height {
                let x = self.scan_width - 1 - y2 * self.step;
                let dst = (y2 * self.width + x2) * 3;
                for c in 0..3 {
                    self.rgb[dst + c] = enc[row[x * 3 + c] as usize];
                }
            }
        }
    }

    /// The live picture now, as a JPEG.
    pub fn jpeg(&self) -> Result<Vec<u8>> {
        let img =
            image::RgbImage::from_raw(self.width as u32, self.height as u32, self.rgb.clone())
                .expect("sized");
        docs::jpeg(&DynamicImage::ImageRgb8(img))
    }
}

/// The holder for the strip: gamma-encoded so a linear scan isn't black
/// (a table, not a power per sample), 2000 px wide at most.
fn display(rgb: &[u16], width: usize, height: usize) -> Result<Vec<u8>> {
    let enc = encode8();
    let bytes: Vec<u8> = rgb.iter().map(|&v| enc[v as usize]).collect();
    let img = DynamicImage::ImageRgb8(
        image::RgbImage::from_raw(width as u32, height as u32, bytes).expect("sized"),
    );
    docs::jpeg(&img.thumbnail(2000, 2000))
}

/// A frame of the preview, cut out and ready to convert: its pixels, their
/// statistics, and the conversion with everything it leaves to the picture
/// filled in.
pub struct Cut {
    pub rgb: Vec<u16>,
    pub width: usize,
    pub height: usize,
    pub stats: Stats,
    pub conversion: Conversion,
}

/// One frame of the contact view (the Holder view's positives in place).
#[derive(Deserialize)]
pub struct ContactFrame {
    pub area: Area,
    pub strip: Option<usize>,
    #[serde(flatten)]
    pub render: Render,
    #[serde(default)]
    pub roll: Vec<Area>,
}

/// A box on the holder: shares of its width and height.
#[derive(Debug, Clone, Copy, Deserialize)]
pub struct Area {
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
}

impl Holder {
    /// The scanner's glass this preview covers, in mm: width, height (the
    /// glass's own orientation, strips running down).
    fn glass_size_mm(&self) -> [f64; 2] {
        let mm = 25.4 / self.dpi as f64;
        // The preview was turned to landscape: its height is the glass's width.
        [self.height as f64 * mm, self.width as f64 * mm]
    }

    /// A box on the (landscape) preview as left, top, width, height in mm
    /// on the glass. Undoes `frames::to_landscape`: landscape column x is
    /// glass row x; landscape row y is glass column (width - 1 - y).
    pub fn glass_mm(&self, a: &Area) -> [f64; 4] {
        let [gw, gh] = self.glass_size_mm();
        [(1.0 - (a.y + a.h)) * gw, a.x * gh, a.h * gw, a.w * gh]
    }

    /// The pixels inside `a`, with their size.
    fn crop(&self, a: &Area) -> Option<(Vec<u16>, usize, usize)> {
        let x0 = (a.x.clamp(0.0, 1.0) * self.width as f64) as usize;
        let y0 = (a.y.clamp(0.0, 1.0) * self.height as f64) as usize;
        let x1 = ((a.x + a.w).clamp(0.0, 1.0) * self.width as f64) as usize;
        let y1 = ((a.y + a.h).clamp(0.0, 1.0) * self.height as f64) as usize;
        if x1 <= x0 + 8 || y1 <= y0 + 8 {
            return None;
        }
        let (w, h) = (x1 - x0, y1 - y0);
        let mut out = Vec::with_capacity(w * h * 3);
        for y in y0..y1 {
            out.extend_from_slice(&self.rgb[(y * self.width + x0) * 3..(y * self.width + x1) * 3]);
        }
        Some((out, w, h))
    }

    /// The statistics of the frames in `roll` together; None for none.
    fn roll_stats(&self, roll: &[Area]) -> Option<Stats> {
        let mut all: Option<Stats> = None;
        for (rgb, w, h) in roll.iter().filter_map(|a| self.crop(a)) {
            let s = Stats::of(&rgb, w, h);
            match &mut all {
                Some(t) => t.merge(&s),
                None => all = Some(s),
            }
        }
        all
    }

    /// The frame in `a`, with its conversion as it runs: the film base (its
    /// strip's, found in its gaps, unless set; 1 is the top strip) and each
    /// channel's ends (the frame's own, or with Balance Roll those of the
    /// frames in `roll`).
    pub fn resolve(
        &self,
        a: &Area,
        strip: Option<usize>,
        conv: &Conversion,
        roll: &[Area],
    ) -> Result<Cut> {
        let Some((rgb, width, height)) = self.crop(a) else {
            bail!("That frame is too small to show.");
        };
        let mut conv = conv.clone();
        if conv.base.is_none() {
            conv.base = strip
                .and_then(|s| self.found.bases.get(s.checked_sub(1)?).copied())
                .flatten();
        }
        let stats = Stats::of(&rgb, width, height);
        let roll = match conv.balance {
            Balance::Roll => self.roll_stats(roll),
            Balance::Frame => None,
        };
        let conversion = rx_film::resolve_in_roll(&conv, &stats, roll.as_ref());
        Ok(Cut {
            rgb,
            width,
            height,
            stats,
            conversion,
        })
    }

    /// Render the frame in `a` with these settings, and say what the
    /// conversion used.
    pub fn render(
        &self,
        a: &Area,
        r: &Render,
        strip: Option<usize>,
        roll: &[Area],
    ) -> Result<(Vec<u8>, Used)> {
        let cut = self.resolve(a, strip, &r.conversion, roll)?;
        let r = Render {
            conversion: cut.conversion,
            ..r.clone()
        };
        let jpg = docs::render_view(
            &View {
                rgb: &cut.rgb,
                width: cut.width,
                height: cut.height,
                stats: &cut.stats,
            },
            &r,
        )?;
        Ok((jpg, Used::of(&r.conversion)))
    }

    /// The holder as the eye sees it, each frame of `frames` shown as its
    /// positive in its box (SPEC 8, the Holder view). A frame turned upside
    /// down or flipped shows so; quarter turns are left out, as the frame
    /// wouldn't fit its box.
    pub fn contact(&self, frames: &[ContactFrame]) -> Result<Vec<u8>> {
        use image::imageops::{self, FilterType};
        let mut sheet = image::load_from_memory(&self.display)?.to_rgb8();
        let (sw, sh) = (sheet.width(), sheet.height());
        for f in frames {
            let Ok(cut) = self.resolve(&f.area, f.strip, &f.render.conversion, &f.roll) else {
                continue;
            };
            // The box on the sheet, in its pixels.
            let x0 = ((f.area.x.clamp(0.0, 1.0) * sw as f64).round() as u32).min(sw);
            let y0 = ((f.area.y.clamp(0.0, 1.0) * sh as f64).round() as u32).min(sh);
            let bw = ((f.area.w * sw as f64).round() as u32).min(sw - x0);
            let bh = ((f.area.h * sh as f64).round() as u32).min(sh - y0);
            if bw < 2 || bh < 2 {
                continue;
            }
            // Made small first, then converted with the tables of the
            // whole frame, so it matches the frame's own render.
            let whole = image::ImageBuffer::<image::Rgb<u16>, _>::from_raw(
                cut.width as u32,
                cut.height as u32,
                cut.rgb,
            )
            .expect("sized");
            let small = imageops::resize(&whole, bw, bh, FilterType::Triangle);
            let mut out = vec![0u16; small.len()];
            rx_film::prepare(&cut.conversion, &cut.stats).apply(small.as_raw(), &mut out);
            let mut pos =
                image::ImageBuffer::<image::Rgb<u16>, _>::from_raw(bw, bh, out).expect("sized");
            if f.render.turns % 4 == 2 {
                pos = imageops::rotate180(&pos);
            }
            if f.render.flip {
                pos = imageops::flip_horizontal(&pos);
            }
            for (x, y, p) in pos.enumerate_pixels() {
                let px = p.0.map(|v| ((v as u32 * 255 + 32767) / 65535) as u8);
                sheet.put_pixel(x0 + x, y0 + y, image::Rgb(px));
            }
        }
        docs::jpeg(&DynamicImage::ImageRgb8(sheet))
    }

    /// The film base's color around a point of the holder.
    pub fn sample(&self, x: f64, y: f64, gamma: f64) -> [f64; 3] {
        rx_film::sample_base(&self.rgb, self.width, self.height, x, y, gamma)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A scanner that hands back a plain gray picture, slowly enough to be
    /// canceled, or fails.
    struct Fake {
        fail: bool,
    }
    impl Scanner for Fake {
        fn scan(&self, _req: &Request, sink: &mut dyn Sink, cancel: &AtomicBool) -> Result<()> {
            if self.fail {
                bail!("The film unit didn't start.");
            }
            let (w, h) = (100, 300);
            sink.start(w, h);
            // Half, then the check for cancel, then the rest.
            sink.rows(&vec![30000; w * h / 2 * 3]);
            if cancel.load(Ordering::Relaxed) {
                bail!("Canceled");
            }
            sink.rows(&vec![30000; w * h / 2 * 3]);
            Ok(())
        }
    }

    #[test]
    fn a_preview_becomes_the_holder() {
        let st = Station::new(Box::new(Fake { fail: false }));
        st.begin("preview").unwrap();
        // One job at a time.
        assert!(st.begin("preview").is_err());
        st.preview(frames::Format::Mm35);
        let status = st.status.lock().unwrap().clone();
        assert_eq!(status.job, None);
        assert_eq!(status.holder, Some(1));
        assert_eq!(status.progress, 1.0);
        // The live picture: landscape, the scan's shape.
        assert_eq!(status.live, Some([300, 100]));
        let live = st.live.lock().unwrap();
        assert_eq!(&live.as_ref().unwrap().jpeg().unwrap()[..2], &[0xff, 0xd8]);
        let h = st.holder.lock().unwrap().clone().unwrap();
        // Turned to landscape.
        assert_eq!((h.width, h.height), (300, 100));
        let area = Area {
            x: 0.1,
            y: 0.1,
            w: 0.5,
            h: 0.5,
        };
        let (jpg, used) = h.render(&area, &Render::default(), Some(1), &[]).unwrap();
        assert_eq!(&jpg[..2], &[0xff, 0xd8]);
        assert!(used.ends.is_some(), "the render says its ends");

        // Balance Roll: the ends come from the roll's frames together.
        let other = Area { x: 0.6, ..area };
        let mut roll = Render::default();
        roll.conversion.balance = Balance::Roll;
        let both = [area, other];
        let a = h.resolve(&area, None, &roll.conversion, &both).unwrap();
        let b = h.resolve(&other, None, &roll.conversion, &both).unwrap();
        assert_eq!(
            a.conversion.ends, b.conversion.ends,
            "one roll, one set of ends"
        );

        // The contact view: the holder's picture, frames in place.
        let sheet = h
            .contact(&[ContactFrame {
                area,
                strip: Some(1),
                render: Render::default(),
                roll: vec![],
            }])
            .unwrap();
        let img = image::load_from_memory(&sheet).unwrap();
        let shown = image::load_from_memory(&h.display).unwrap();
        assert_eq!(
            (img.width(), img.height()),
            (shown.width(), shown.height()),
            "the size the holder shows at"
        );
    }

    /// A fake scanner that serves a known portrait picture, cut to the
    /// requested area at its own dpi.
    struct Picture {
        rgb: Vec<u16>,
        width: usize,
        height: usize,
        dpi: u32,
    }
    impl Scanner for Picture {
        fn scan(&self, req: &Request, sink: &mut dyn Sink, _cancel: &AtomicBool) -> Result<()> {
            let [l, t, w, h] = req.area.unwrap_or([0.0, 0.0, 1e9, 1e9]);
            let px = |mm: f64| (mm / 25.4 * self.dpi as f64).round() as usize;
            let (x0, y0) = (px(l).min(self.width), px(t).min(self.height));
            let (x1, y1) = ((x0 + px(w)).min(self.width), (y0 + px(h)).min(self.height));
            sink.start(x1 - x0, y1 - y0);
            for y in y0..y1 {
                sink.rows(&self.rgb[(y * self.width + x0) * 3..(y * self.width + x1) * 3]);
            }
            Ok(())
        }
    }

    #[test]
    fn a_scan_cuts_each_frame_where_the_preview_showed_it() {
        // A portrait "glass" 100 x 300 px at 800 dpi (a preview's), gray, with one bright
        // block: rows 100..160, columns 20..50.
        let (w, h) = (100, 300);
        let mut rgb = vec![10000u16; w * h * 3];
        for y in 100..160 {
            for x in 20..50 {
                rgb[(y * w + x) * 3..][..3].copy_from_slice(&[60000; 3]);
            }
        }
        let st = Station::new(Box::new(Picture {
            rgb,
            width: w,
            height: h,
            dpi: PREVIEW_DPI,
        }));
        st.begin("preview").unwrap();
        st.preview(frames::Format::Mm35);
        let holder = st.holder.lock().unwrap().clone().unwrap();
        // In the landscape preview the block is columns 100..160 and rows
        // (100 - 50)..(100 - 20) = 50..80.
        let area = Area {
            x: 100.0 / 300.0,
            y: 50.0 / 100.0,
            w: 60.0 / 300.0,
            h: 30.0 / 100.0,
        };
        let mm = holder.glass_mm(&area);
        let want = [20.0, 100.0, 30.0, 60.0].map(|p| p * 25.4 / 800.0);
        for (a, b) in mm.iter().zip(want) {
            assert!((a - b).abs() < 1e-9, "{mm:?} vs {want:?}");
        }

        let tmp = tempfile::tempdir().unwrap();
        st.begin("scan").unwrap();
        st.scan_frames(ScanJob {
            folder: tmp.path().to_path_buf(),
            output: Output::Both,
            format: Format::Tiff,
            dpi: PREVIEW_DPI,
            frames: vec![JobFrame {
                area,
                strip: 1,
                name: "T-1-1".into(),
                render: Render::default(),
                roll: vec![],
            }],
        });
        let status = st.status.lock().unwrap().clone();
        assert_eq!(status.error, None);
        assert_eq!(
            status.files,
            ["T-1-1-negative.tif", "T-1-1.tif", "T-1-1.scanrx.toml"]
        );
        // The negative is the block, turned to landscape (60 wide, 30
        // tall): give or take a pixel at its edges, as millimeters round to
        // pixels on the scanner too.
        let neg = image::open(tmp.path().join("T-1-1-negative.tif"))
            .unwrap()
            .to_rgb16();
        assert!(
            neg.width().abs_diff(60) <= 1 && neg.height().abs_diff(30) <= 1,
            "{}x{}",
            neg.width(),
            neg.height()
        );
        let bright = neg.pixels().filter(|p| p.0 == [60000; 3]).count() as f64;
        assert!(bright / (neg.width() * neg.height()) as f64 > 0.95);
        let side = std::fs::read_to_string(tmp.path().join("T-1-1.scanrx.toml")).unwrap();
        assert!(
            side.contains("version = 2") && side.contains("negative = \"T-1-1-negative.tif\""),
            "{side}"
        );

        // Again: every file exists, so the first write fails and nothing changes.
        st.begin("scan").unwrap();
        st.scan_frames(ScanJob {
            folder: tmp.path().to_path_buf(),
            output: Output::AsIs,
            format: Format::Tiff,
            dpi: PREVIEW_DPI,
            frames: vec![JobFrame {
                area,
                strip: 1,
                name: "T-1-1".into(),
                render: Render::default(),
                roll: vec![],
            }],
        });
        assert!(
            st.status
                .lock()
                .unwrap()
                .error
                .as_deref()
                .unwrap_or("")
                .contains("already exists")
        );
    }

    #[test]
    fn live_paints_rows_as_landscape_columns() {
        // A portrait scan 3 wide, 4 tall: rows become columns, left to right.
        let mut live = Live::new(3, 4);
        assert_eq!((live.width, live.height), (4, 3));
        // Row 0 bright, then nothing yet.
        live.paint(0, &[65535; 9]);
        let px = |l: &Live, x: usize, y: usize| l.rgb[(y * l.width + x) * 3];
        assert_eq!(
            (0..3).map(|y| px(&live, 0, y)).collect::<Vec<_>>(),
            vec![255; 3]
        );
        assert_eq!(px(&live, 1, 0), 0);
        // Row 1: its first scan column lands on the bottom row.
        live.paint(1, &[65535, 65535, 65535, 0, 0, 0, 0, 0, 0]);
        assert_eq!(
            [px(&live, 1, 0), px(&live, 1, 1), px(&live, 1, 2)],
            [0, 0, 255]
        );
    }

    #[test]
    fn a_failure_is_reported_and_frees_the_scanner() {
        let st = Station::new(Box::new(Fake { fail: true }));
        st.begin("preview").unwrap();
        st.preview(frames::Format::Mm35);
        let status = st.status.lock().unwrap().clone();
        assert!(status.error.unwrap().contains("film unit"));
        assert!(st.begin("preview").is_ok());
    }
}
