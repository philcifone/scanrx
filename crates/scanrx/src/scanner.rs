//! The scanner (SPEC 4): a [`Scanner`] trait, and its one backend today,
//! SANE's own `scanimage` run as a child process.
//!
//! Why a child process and not libsane linked in: the V600 runs through
//! Epson's closed-source plugin, and a crash in it then ends `scanimage`,
//! not ScanRx. Cancel is a kill. No unsafe bindings to keep. The cost is
//! a second or two to open the device on each scan, next to scans that
//! take 30 seconds and more.

use std::io::Read;
use std::process::{Command, Stdio};
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};

use anyhow::{Context, Result, bail};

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

/// The V600 through `scanimage` and the `epkowa` backend.
pub struct Scanimage {
    /// The SANE device name, found on first use.
    device: Mutex<Option<String>>,
}

impl Scanimage {
    pub fn new() -> Scanimage {
        Scanimage {
            device: Mutex::new(None),
        }
    }

    /// The epkowa device (`scanimage -L`), remembered once found.
    fn device(&self) -> Result<String> {
        let mut known = self.device.lock().unwrap();
        if let Some(d) = known.as_ref() {
            return Ok(d.clone());
        }
        let out = Command::new("scanimage")
            .arg("-L")
            .output()
            .context("running scanimage (is sane installed?)")?;
        let text = String::from_utf8_lossy(&out.stdout);
        let Some(name) = find_epkowa(&text) else {
            bail!("No V600 found. Is it on and plugged in, and is iscan installed?");
        };
        *known = Some(name.clone());
        Ok(name)
    }
}

/// The epkowa device's name in `scanimage -L`'s output:
/// "device `epkowa:interpreter:001:005' is a Epson ...".
fn find_epkowa(listing: &str) -> Option<String> {
    listing.lines().find_map(|l| {
        let start = l.find("`epkowa:")? + 1;
        let end = start + l[start..].find('\'')?;
        Some(l[start..end].to_string())
    })
}

/// The options that keep all the scanner's data (SPEC 4): 16 bits, linear,
/// an identity color matrix, nothing inverted.
fn raw_options() -> Vec<String> {
    let mut a: Vec<String> = [
        "--mode",
        "Color",
        "--depth",
        "16",
        "--gamma-correction",
        "User defined (Gamma=1.0)",
    ]
    .iter()
    .map(|s| s.to_string())
    .collect();
    for (i, v) in [1, 0, 0, 0, 1, 0, 0, 0, 1].iter().enumerate() {
        a.push(format!("--cct-{}", i + 1));
        a.push(v.to_string());
    }
    a
}

impl Scanner for Scanimage {
    fn scan(&self, req: &Request, sink: &mut dyn Sink, cancel: &AtomicBool) -> Result<()> {
        let device = self.device()?;
        let mut args = vec!["-d".to_string(), device];
        if req.film {
            // Film type Positive: iscan then hands over what it sees. Its
            // Negative mode inverts and adjusts, which ScanRx does itself.
            args.extend(
                [
                    "--source",
                    "Transparency Unit",
                    "--film-type",
                    "Positive Film",
                ]
                .map(String::from),
            );
        } else {
            args.extend(["--source", "Flatbed"].map(String::from));
        }
        args.extend(raw_options());
        args.extend(["--resolution".to_string(), req.dpi.to_string()]);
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
                        let _ = child.lock().unwrap().kill();
                        return;
                    }
                    std::thread::sleep(std::time::Duration::from_millis(100));
                }
            });
            let read = read_pnm(&mut stdout, sink);
            done.store(true, Ordering::Relaxed);
            read
        });
        let status = child.lock().unwrap().wait()?;
        let err_text = errors.join().unwrap_or_default();
        if cancel.load(Ordering::Relaxed) {
            bail!("Canceled");
        }
        if !status.success() || read.is_err() {
            if err_text.trim().is_empty() {
                read?;
            }
            bail!("{}", explain(&err_text, req.film));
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
}

impl Scanner for FileScanner {
    fn scan(&self, req: &Request, sink: &mut dyn Sink, cancel: &AtomicBool) -> Result<()> {
        let mut img = image::open(&self.path)
            .with_context(|| format!("reading {}", self.path.display()))?
            .to_rgb16();
        // Part of the glass: cut from the file at its own resolution (the
        // request's resolution is not imitated).
        if let Some([l, t, w, h]) = req.area {
            let px = |mm: f64| (mm / 25.4 * self.dpi as f64).round().max(0.0) as u32;
            let (x, y) = (px(l).min(img.width() - 1), px(t).min(img.height() - 1));
            let (w, h) = (
                px(w).min(img.width() - x).max(1),
                px(h).min(img.height() - y).max(1),
            );
            img = image::imageops::crop_imm(&img, x, y, w, h).to_image();
        }
        let (w, h) = (img.width() as usize, img.height() as usize);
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
        for chunk in img.as_raw().chunks(step * w * 3) {
            wait(60)?;
            sink.rows(chunk);
        }
        Ok(())
    }
}

/// scanimage's error as a person can act on it. iscan says "Invalid
/// argument" for a film scan it can't start, whatever the cause.
fn explain(stderr: &str, film: bool) -> String {
    let raw = stderr.trim();
    if film && raw.contains("Invalid argument") {
        return "The film unit didn't start. Take the white document mat out of the lid, \
                and check the holder sits in its slots."
            .to_string();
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

    #[test]
    fn finds_the_epkowa_device() {
        let listing = "device `epsonscan2:Perfection V600/GT-X820:esci2:usb:ES00A1:314' is a EPSON flatbed scanner\n\
                       device `epkowa:interpreter:001:005' is a Epson Perfection V600 Photo flatbed scanner\n";
        assert_eq!(
            find_epkowa(listing).as_deref(),
            Some("epkowa:interpreter:001:005")
        );
        assert_eq!(find_epkowa("No scanners were identified."), None);
    }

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
        assert!(explain("scanimage: sane_start: Invalid argument", true).contains("document mat"));
        assert!(explain("", false).contains("without a message"));
    }

    #[test]
    fn raw_options_keep_all_the_data() {
        let a = raw_options().join(" ");
        assert!(a.contains("--depth 16"));
        assert!(a.contains("Gamma=1.0"));
        assert!(a.contains("--cct-1 1 --cct-2 0"));
        assert!(a.contains("--cct-9 1"));
    }
}
