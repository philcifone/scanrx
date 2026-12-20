//! The scanner (SPEC 4): a [`Scanner`] trait, and its one backend today,
//! SANE's own `scanimage` run as a child process, driven by a scanner
//! [`Profile`] (the model's specifics).
//!
//! Why a child process and not libsane linked in: the V600 runs through
//! Epson's closed-source plugin, and a crash in it then ends `scanimage`,
//! not ScanRx. Cancel is a kill. No unsafe bindings to keep. The cost is
//! a second or two to open the device on each scan, next to scans that
//! take 30 seconds and more.

use crate::sync::Grab;
use std::io::Read;
use std::process::{Command, Stdio};
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};

use anyhow::{Context, Result, bail};

use crate::profile::Profile;

/// What to scan.
#[derive(Debug, Clone)]
pub struct Request {
    /// The film unit (true) or the flatbed.
    pub film: bool,
    pub dpi: u32,
    /// Left, top, width, height in millimeters on the scanner's glass;
    /// None for all of it.
    pub area: Option<[f64; 4]>,
}

/// Where a scan goes as it comes: its size first, then its rows in order,
/// RGB at 16 bits, as the scanner gives them (portrait: the holder's
/// strips run down the picture).
pub trait Sink {
    fn start(&mut self, width: usize, height: usize);
    /// The next whole rows.
    fn rows(&mut self, rgb: &[u16]);
}

/// Something that scans into a sink. `cancel` set to true stops it with
/// an error.
pub trait Scanner: Send + Sync {
    fn scan(&self, req: &Request, sink: &mut dyn Sink, cancel: &AtomicBool) -> Result<()>;
}

/// A scanner through `scanimage`, as its profile says.
pub struct Scanimage {
    profile: &'static Profile,
    /// The SANE device name, found on first use.
    device: Mutex<Option<String>>,
}

impl Scanimage {
    pub fn new(profile: &'static Profile) -> Scanimage {
        Scanimage {
            profile,
            device: Mutex::new(None),
        }
    }

    /// The profile's device (`scanimage -L`), remembered once found.
    fn device(&self) -> Result<String> {
        let mut known = self.device.grab();
        if let Some(d) = known.as_ref() {
            return Ok(d.clone());
        }
        let out = Command::new("scanimage")
            .arg("-L")
            .output()
            .context("running scanimage (is sane installed?)")?;
        let text = String::from_utf8_lossy(&out.stdout);
        let Some(name) = self.profile.find_device(&text) else {
            bail!("{}", self.profile.missing);
        };
        *known = Some(name.clone());
        Ok(name)
    }
}

impl Scanner for Scanimage {
    fn scan(&self, req: &Request, sink: &mut dyn Sink, cancel: &AtomicBool) -> Result<()> {
        let device = self.device()?;
        let mut args = vec!["-d".to_string(), device];
        let p = self.profile;
        let source = if req.film { p.film } else { p.flatbed };
        args.extend(source.iter().map(|s| s.to_string()));
        args.extend(p.raw_options());
        args.extend(p.resolution_args(req.film, req.dpi));
        if let Some([l, t, w, h]) = req.area {
            for (flag, v) in [("-l", l), ("-t", t), ("-x", w), ("-y", h)] {
                args.extend([flag.to_string(), format!("{v:.2}")]);
            }
        }
        // PNM, not TIFF: a header, then the rows as the lamp passes them,
        // so they can be shown and kept as they come.
        args.push("--format=pnm".to_string());

        let mut child = Command::new("scanimage")
            .args(&args)
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .context("running scanimage")?;
        let mut stdout = child.stdout.take().expect("piped");
        let mut stderr = child.stderr.take().expect("piped");
        let child = Mutex::new(child);

        // stderr: any error, read on its own thread so the pipe never fills.
        let errors = std::thread::spawn(move || {
            let mut text = String::new();
            let _ = stderr.read_to_string(&mut text);
            text
        });

        // Cancel: a watcher kills scanimage, which ends its output, since
        // reading the output blocks (for half a minute while the lamp
        // warms). A scoped thread, so it may borrow `cancel`; it ends when
        // the read does.
        let done = AtomicBool::new(false);
        let read = std::thread::scope(|scope| {
            scope.spawn(|| {
                while !done.load(Ordering::Relaxed) {
                    if cancel.load(Ordering::Relaxed) {
                        let _ = child.grab().kill();
                        return;
                    }
                    std::thread::sleep(std::time::Duration::from_millis(100));
                }
            });
            let read = read_pnm(&mut stdout, sink);
            done.store(true, Ordering::Relaxed);
            read
        });
        let status = child.grab().wait()?;
        let err_text = errors.join().unwrap_or_default();
        if cancel.load(Ordering::Relaxed) {
            bail!("Canceled");
        }
        if !status.success() || read.is_err() {
            if err_text.trim().is_empty() {
                read?;
            }
            bail!("{}", explain(&err_text, req.film.then_some(p.film_failed)));
        }
        Ok(())
    }
}

/// Read a PNM (P6, 8 or 16 bits) from `r` into `sink`, a few rows at a
/// time as they arrive. 16-bit samples are big-endian.
pub fn read_pnm(r: &mut impl Read, sink: &mut dyn Sink) -> Result<()> {
    // The header: P6, width, height, maxval, each after whitespace or a
    // comment line, then exactly one whitespace byte.
    let mut tokens: Vec<String> = Vec::new();
    let mut tok = String::new();
    let mut byte = [0u8; 1];
    while tokens.len() < 4 {
        r.read_exact(&mut byte)
            .context("reading the scan's header")?;
        let c = byte[0] as char;
        if c == '#' && tok.is_empty() {
            // A comment: to the end of the line.
            while byte[0] != b'\n' {
                r.read_exact(&mut byte)?;
            }
        } else if c.is_ascii_whitespace() {
            if !tok.is_empty() {
                tokens.push(std::mem::take(&mut tok));
            }
        } else {
            tok.push(c);
        }
    }
    if tokens[0] != "P6" {
        bail!("the scan came as {}, not color", tokens[0]);
    }
    let width: usize = tokens[1].parse().context("the scan's width")?;
    let height: usize = tokens[2].parse().context("the scan's height")?;
    let maxval: u32 = tokens[3].parse().context("the scan's depth")?;
    let wide = maxval > 255;
    let row_bytes = width * 3 * if wide { 2 } else { 1 };
    sink.start(width, height);

    // Rows in small batches: about 16 at a time.
    const BATCH: usize = 16;
    let mut buf = vec![0u8; row_bytes * BATCH];
    let mut samples: Vec<u16> = Vec::with_capacity(width * 3 * BATCH);
    let mut left = height;
    while left > 0 {
        let n = left.min(BATCH);
        let bytes = &mut buf[..row_bytes * n];
        r.read_exact(bytes).context("reading the scan")?;
        samples.clear();
        if wide {
            samples.extend(
                bytes
                    .chunks_exact(2)
                    .map(|b| u16::from_be_bytes([b[0], b[1]])),
            );
        } else {
            // 8 bits stretched to 16: 255 becomes 65535.
            samples.extend(bytes.iter().map(|&b| b as u16 * 257));
        }
        sink.rows(&samples);
        left -= n;
    }
    Ok(())
}

/// A scanner that reads a scan from a file: for working on the app
/// without the lamp moving (`scanrx serve --fake-scan holder.tif`).
pub struct FileScanner {
    pub path: std::path::PathBuf,
    /// The resolution the file was scanned at.
    pub dpi: u32,
    /// What a flatbed scan reads instead (`--fake-page`); None reads the
    /// same file.
    pub page: Option<Box<FileScanner>>,
}

impl Scanner for FileScanner {
    fn scan(&self, req: &Request, sink: &mut dyn Sink, cancel: &AtomicBool) -> Result<()> {
        if !req.film
            && let Some(page) = &self.page
        {
            return page.scan(req, sink, cancel);
        }
        // No decode limit: a big fake strip is the point (it stands in for a
        // high-resolution pass).
        let mut reader = image::ImageReader::open(&self.path)
            .and_then(|r| r.with_guessed_format())
            .with_context(|| format!("reading {}", self.path.display()))?;
        reader.no_limits();
        let mut img = reader
            .decode()
            .with_context(|| format!("reading {}", self.path.display()))?
            .to_rgb16();
        // Part of the glass: cut from the file at its own resolution, then
        // sent at the request's (below).
        if let Some([l, t, w, h]) = req.area {
            let px = |mm: f64| (mm / 25.4 * self.dpi as f64).round().max(0.0) as u32;
            let (x, y) = (px(l).min(img.width() - 1), px(t).min(img.height() - 1));
            let (w, h) = (
                px(w).min(img.width() - x).max(1),
                px(h).min(img.height() - y).max(1),
            );
            img = image::imageops::crop_imm(&img, x, y, w, h).to_image();
        }
        let (sw, sh) = (img.width() as usize, img.height() as usize);
        // At the asked resolution, nearest pixel, a row at a time: a 3200
        // dpi pass over an 800 dpi file is as big as the scanner's own, and
        // nothing that big is held here.
        let scale = req.dpi as f64 / self.dpi as f64;
        let (w, h) = (
            ((sw as f64 * scale).round() as usize).max(1),
            ((sh as f64 * scale).round() as usize).max(1),
        );
        let src_x: Vec<usize> = (0..w)
            .map(|x| ((x as f64 / scale) as usize).min(sw - 1))
            .collect();
        let row = |y: usize, out: &mut Vec<u16>| {
            let sy = ((y as f64 / scale) as usize).min(sh - 1);
            let line = &img.as_raw()[sy * sw * 3..(sy + 1) * sw * 3];
            for &sx in &src_x {
                out.extend_from_slice(&line[sx * 3..sx * 3 + 3]);
            }
        };
        let wait = |ms: u64| -> Result<()> {
            if cancel.load(Ordering::Relaxed) {
                bail!("Canceled");
            }
            std::thread::sleep(std::time::Duration::from_millis(ms));
            Ok(())
        };
        // A short warm-up with no rows, as the V600's, then the rows in
        // about 40 steps, so the page's live view has something to show.
        for _ in 0..12 {
            wait(100)?;
        }
        sink.start(w, h);
        let step = h.div_ceil(40);
        let mut chunk = Vec::with_capacity(step * w * 3);
        for y0 in (0..h).step_by(step) {
            wait(60)?;
            chunk.clear();
            for y in y0..(y0 + step).min(h) {
                row(y, &mut chunk);
            }
            sink.rows(&chunk);
        }
        Ok(())
    }
}

/// scanimage's error as a person can act on it. iscan says "Invalid
/// argument" for a film scan it can't start, whatever the cause:
/// `film_failed` is what that most often means (None for the flatbed).
fn explain(stderr: &str, film_failed: Option<&str>) -> String {
    let raw = stderr.trim();
    if let Some(hint) = film_failed
        && raw.contains("Invalid argument")
    {
        return hint.to_string();
    }
    if raw.contains("Device busy") {
        return "The scanner is busy: another program may be using it.".to_string();
    }
    if raw.is_empty() {
        "The scan failed without a message from the scanner.".to_string()
    } else {
        format!("The scan failed: {}", raw.lines().last().unwrap_or(raw))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Collects what a scan sends.
    #[derive(Default)]
    struct Collect {
        size: (usize, usize),
        rgb: Vec<u16>,
        batches: usize,
    }
    impl Sink for Collect {
        fn start(&mut self, width: usize, height: usize) {
            self.size = (width, height);
        }
        fn rows(&mut self, rgb: &[u16]) {
            self.rgb.extend_from_slice(rgb);
            self.batches += 1;
        }
    }

    #[test]
    fn reads_a_16_bit_pnm_in_batches() {
        // 2 wide, 40 tall, with a comment in the header, as scanimage writes.
        let (w, h) = (2usize, 40usize);
        let mut bytes = format!("P6\n# SANE data follows\n{w} {h}\n65535\n").into_bytes();
        let want: Vec<u16> = (0..w * h * 3).map(|i| (i * 300) as u16).collect();
        for v in &want {
            bytes.extend_from_slice(&v.to_be_bytes());
        }
        let mut sink = Collect::default();
        read_pnm(&mut bytes.as_slice(), &mut sink).unwrap();
        assert_eq!(sink.size, (w, h));
        assert_eq!(sink.rgb, want);
        // 40 rows come in batches of 16: 16, 16, 8.
        assert_eq!(sink.batches, 3);
    }

    #[test]
    fn a_cut_off_pnm_is_an_error() {
        let mut bytes = b"P6 4 4 65535\n".to_vec();
        bytes.extend_from_slice(&[0u8; 10]);
        assert!(read_pnm(&mut bytes.as_slice(), &mut Collect::default()).is_err());
        assert!(read_pnm(&mut &b"P5 4 4 255\n"[..], &mut Collect::default()).is_err());
    }

    #[test]
    fn explains_the_film_unit() {
        assert!(
            explain(
                "scanimage: sane_start: Invalid argument",
                Some(crate::profile::V600.film_failed)
            )
            .contains("document mat")
        );
        assert!(explain("", None).contains("without a message"));
    }
}
