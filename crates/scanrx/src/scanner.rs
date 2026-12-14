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
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

use anyhow::{Context, Result, bail};

/// A picture from the scanner: RGB, 16 bits a sample, as the scanner
/// gave it (portrait: the holder's strips run down the picture).
pub struct Scan {
    pub rgb: Vec<u16>,
    pub width: usize,
    pub height: usize,
    pub dpi: u32,
}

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

/// Something that scans. `progress` is called with 0 to 1 as it goes;
/// `cancel` set to true stops it with an error.
pub trait Scanner: Send + Sync {
    fn scan(&self, req: &Request, progress: &dyn Fn(f64), cancel: &AtomicBool) -> Result<Scan>;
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
    fn scan(&self, req: &Request, progress: &dyn Fn(f64), cancel: &AtomicBool) -> Result<Scan> {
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
        args.extend(["--format=tiff", "-p"].map(String::from));

        let mut child = Command::new("scanimage")
            .args(&args)
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .context("running scanimage")?;

        // stderr: "Progress: 42.5%" lines, separated by \r, then any error.
        let mut stderr = child.stderr.take().expect("piped");
        let err_text = Arc::new(Mutex::new(String::new()));
        let (tx, rx) = std::sync::mpsc::channel::<f64>();
        let errs = err_text.clone();
        let reader = std::thread::spawn(move || {
            let mut buf = [0u8; 512];
            let mut line = String::new();
            while let Ok(n) = stderr.read(&mut buf) {
                if n == 0 {
                    break;
                }
                for ch in String::from_utf8_lossy(&buf[..n]).chars() {
                    if ch == '\r' || ch == '\n' {
                        if let Some(p) = parse_progress(&line) {
                            let _ = tx.send(p);
                        } else if !line.trim().is_empty() {
                            errs.lock().unwrap().push_str(line.trim());
                            errs.lock().unwrap().push('\n');
                        }
                        line.clear();
                    } else {
                        line.push(ch);
                    }
                }
            }
        });

        // stdout: the TIFF, read on its own thread so progress keeps coming.
        let mut stdout = child.stdout.take().expect("piped");
        let tiff = std::thread::spawn(move || {
            let mut bytes = Vec::new();
            stdout.read_to_end(&mut bytes).map(|_| bytes)
        });

        // Wait, passing progress on and watching for cancel.
        let status = loop {
            while let Ok(p) = rx.try_recv() {
                progress(p);
            }
            if cancel.load(Ordering::Relaxed) {
                let _ = child.kill();
                let _ = child.wait();
                bail!("Canceled");
            }
            if let Some(status) = child.try_wait()? {
                break status;
            }
            std::thread::sleep(std::time::Duration::from_millis(100));
        };
        let _ = reader.join();
        let bytes = tiff
            .join()
            .map_err(|_| anyhow::anyhow!("reading the scan"))??;
        if !status.success() || bytes.is_empty() {
            let msg = err_text.lock().unwrap().clone();
            bail!("{}", explain(&msg, req.film));
        }
        let img = image::load_from_memory_with_format(&bytes, image::ImageFormat::Tiff)
            .context("reading the scan")?
            .to_rgb16();
        Ok(Scan {
            width: img.width() as usize,
            height: img.height() as usize,
            rgb: img.into_raw(),
            dpi: req.dpi,
        })
    }
}

/// A scanner that reads a scan from a file: for working on the app
/// without the lamp moving (`scanrx serve --fake-scan holder.tif`).
pub struct FileScanner {
    pub path: std::path::PathBuf,
    /// The resolution the file was scanned at.
    pub dpi: u32,
}

impl Scanner for FileScanner {
    fn scan(&self, _req: &Request, progress: &dyn Fn(f64), cancel: &AtomicBool) -> Result<Scan> {
        // A few steps of progress, so the page's progress shows.
        for i in 1..=10 {
            if cancel.load(Ordering::Relaxed) {
                bail!("Canceled");
            }
            progress(i as f64 / 10.0);
            std::thread::sleep(std::time::Duration::from_millis(150));
        }
        let img = image::open(&self.path)
            .with_context(|| format!("reading {}", self.path.display()))?
            .to_rgb16();
        Ok(Scan {
            width: img.width() as usize,
            height: img.height() as usize,
            rgb: img.into_raw(),
            dpi: self.dpi,
        })
    }
}

/// "Progress: 42.5%" as 0.425.
fn parse_progress(line: &str) -> Option<f64> {
    let rest = line.trim().strip_prefix("Progress:")?;
    let pct: f64 = rest.trim().trim_end_matches('%').parse().ok()?;
    Some((pct / 100.0).clamp(0.0, 1.0))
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

    #[test]
    fn reads_progress() {
        assert_eq!(parse_progress("Progress: 42.5%"), Some(0.425));
        assert_eq!(parse_progress("Progress: 100.0%"), Some(1.0));
        assert_eq!(
            parse_progress("scanimage: sane_start: Invalid argument"),
            None
        );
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
