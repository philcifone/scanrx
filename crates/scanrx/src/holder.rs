//! The holder preview and the scanner's one job at a time (SPEC 4).
//!
//! Preview scans the whole film area, turns it to landscape, finds the
//! frames and the film base, and keeps the result as the [`Holder`]. A
//! frame's render is a crop of it, converted like any open file.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

use anyhow::{Result, bail};
use image::DynamicImage;
use rx_film::Stats;
use serde::{Deserialize, Serialize};

use crate::docs::{self, Render, View};
use crate::frames::{self, Found};
use crate::scanner::{Request, Scanner};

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
    /// "preview" while one runs; None when idle.
    pub job: Option<String>,
    /// 0 to 1.
    pub progress: f64,
    /// The last job's failure, until the next job starts.
    pub error: Option<String>,
    /// The serial of the holder preview there is, if any.
    pub holder: Option<u64>,
}

/// The scanner and its one job.
pub struct Station {
    pub scanner: Box<dyn Scanner>,
    pub status: Mutex<Status>,
    pub cancel: AtomicBool,
    pub holder: Mutex<Option<Arc<Holder>>>,
}

impl Station {
    pub fn new(scanner: Box<dyn Scanner>) -> Station {
        Station {
            scanner,
            status: Mutex::new(Status::default()),
            cancel: AtomicBool::new(false),
            holder: Mutex::new(None),
        }
    }

    /// Claim the scanner for a job; an error when one is running.
    pub fn begin(&self, job: &str) -> Result<()> {
        let mut st = self.status.lock().unwrap();
        if let Some(j) = &st.job {
            bail!("The scanner is busy ({j}).");
        }
        st.job = Some(job.to_string());
        st.progress = 0.0;
        st.error = None;
        self.cancel.store(false, Ordering::Relaxed);
        Ok(())
    }

    fn end(&self, error: Option<String>) {
        let mut st = self.status.lock().unwrap();
        st.job = None;
        st.error = error;
    }

    /// Run a preview of the film holder (blocking: call on its own thread
    /// after [`Station::begin`]).
    pub fn preview(&self) {
        let result = self.preview_inner();
        self.end(result.err().map(|e| format!("{e:#}")));
    }

    fn preview_inner(&self) -> Result<()> {
        let req = Request {
            film: true,
            dpi: PREVIEW_DPI,
            area: None,
        };
        let scan = self.scanner.scan(
            &req,
            &|p| self.status.lock().unwrap().progress = p,
            &self.cancel,
        )?;
        let (rgb, width, height) = frames::to_landscape(&scan.rgb, scan.width, scan.height);
        let found = frames::detect(&rgb, width, height, scan.dpi);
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
            dpi: scan.dpi,
            found,
            display,
            serial,
        }));
        self.status.lock().unwrap().holder = Some(serial);
        Ok(())
    }
}

/// The holder for the strip: gamma-encoded so a linear scan isn't black,
/// 2000 px wide at most.
fn display(rgb: &[u16], width: usize, height: usize) -> Result<Vec<u8>> {
    let enc: Vec<u16> = rgb
        .iter()
        .map(|&v| ((v as f64 / 65535.0).powf(1.0 / 2.2) * 65535.0) as u16)
        .collect();
    let img = DynamicImage::ImageRgb16(
        image::ImageBuffer::from_raw(width as u32, height as u32, enc).expect("sized"),
    );
    docs::jpeg(&img.thumbnail(2000, 2000))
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

    /// Render the frame in `a` with these settings. Without a film base
    /// of its own, a frame takes its strip's (1 at the top), when found.
    pub fn render(&self, a: &Area, r: &Render, strip: Option<usize>) -> Result<Vec<u8>> {
        let Some((rgb, w, h)) = self.crop(a) else {
            bail!("That frame is too small to show.");
        };
        let mut r = r.clone();
        if r.conversion.base.is_none() {
            r.conversion.base = strip
                .and_then(|s| self.found.bases.get(s.checked_sub(1)?).copied())
                .flatten();
        }
        let stats = Stats::of(&rgb, w, h);
        docs::render_view(
            &View {
                rgb: &rgb,
                width: w,
                height: h,
                stats: &stats,
                // Against a full scan at 3200 dpi.
                scale: self.dpi as f64 / 3200.0,
            },
            &r,
        )
    }

    /// The film base's color around a point of the holder.
    pub fn sample(&self, x: f64, y: f64, gamma: f64) -> [f64; 3] {
        rx_film::sample_base(&self.rgb, self.width, self.height, x, y, gamma)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::scanner::Scan;

    /// A scanner that hands back a plain gray picture, slowly enough to be
    /// canceled, or fails.
    struct Fake {
        fail: bool,
    }
    impl Scanner for Fake {
        fn scan(&self, req: &Request, progress: &dyn Fn(f64), cancel: &AtomicBool) -> Result<Scan> {
            if self.fail {
                bail!("The film unit didn't start.");
            }
            progress(0.5);
            if cancel.load(Ordering::Relaxed) {
                bail!("Canceled");
            }
            let (w, h) = (100, 300);
            Ok(Scan {
                rgb: vec![30000; w * h * 3],
                width: w,
                height: h,
                dpi: req.dpi,
            })
        }
    }

    #[test]
    fn a_preview_becomes_the_holder() {
        let st = Station::new(Box::new(Fake { fail: false }));
        st.begin("preview").unwrap();
        // One job at a time.
        assert!(st.begin("preview").is_err());
        st.preview();
        let status = st.status.lock().unwrap().clone();
        assert_eq!(status.job, None);
        assert_eq!(status.holder, Some(1));
        let h = st.holder.lock().unwrap().clone().unwrap();
        // Turned to landscape.
        assert_eq!((h.width, h.height), (300, 100));
        let jpg = h
            .render(
                &Area {
                    x: 0.1,
                    y: 0.1,
                    w: 0.5,
                    h: 0.5,
                },
                &Render::default(),
                Some(1),
            )
            .unwrap();
        assert_eq!(&jpg[..2], &[0xff, 0xd8]);
    }

    #[test]
    fn a_failure_is_reported_and_frees_the_scanner() {
        let st = Station::new(Box::new(Fake { fail: true }));
        st.begin("preview").unwrap();
        st.preview();
        let status = st.status.lock().unwrap().clone();
        assert!(status.error.unwrap().contains("film unit"));
        assert!(st.begin("preview").is_ok());
    }
}
