//! The scanner (SPEC 4): a [`Scanner`] trait, and its one backend today,
//! SANE's own `scanimage` run as a child process, driven by a scanner
//! [`Profile`] (the model's specifics).
//!
//! Why a child process and not libsane linked in: the V600 runs through
//! Epson's closed-source plugin, and a crash in it then ends `scanimage`,
//! not ScanRx. No unsafe bindings to keep. The cost is
//! a second or two to open the device on each scan, next to scans that
//! take 30 seconds and more.
//!
//! A scanner that won't open is given one more chance ([`once_more`]): its
//! remembered name is forgotten (a power cycle can bring it back at a new
//! USB address), it is reset on USB as `usbreset` does ([`usb_reset`]:
//! the V600's firmware can stop answering until then), and it is tried
//! again. Nothing is scanning then, and ScanRx is the scanner's one user
//! (SPEC 2), so the reset cuts into nothing. A scanner that is gone from
//! USB after that has stopped answering altogether, and only a power
//! cycle brings it back: [`NOT_RESPONDING`] says so.
//!
//! Cancel asks `scanimage` to stop (SIGTERM): it then cancels with the
//! driver, so the scanner is let go cleanly, as Ctrl-C would. Only if it
//! has not stopped after [`STOP_WITHIN`] is it killed. A kill in the
//! middle of the lamp's warm-up once left the V600's firmware hung, gone
//! from USB until it was turned off and on.
//!
//! A scanner that hangs (no data for [`SILENT_FOR`], while opening or
//! mid-scan) is stopped without a cancel: `scanimage` ignores SIGTERM
//! until the device is open, and the job would otherwise run until the
//! scanner is turned off, holding a closing window open with it. The scan
//! then fails with [`NOT_RESPONDING`], and is not tried again.

use crate::sync::Grab;
use std::io::Read;
use std::process::{Command, Stdio};
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};

use anyhow::{Context, Result, bail};

use crate::profile::Profile;

/// What a scanner that still won't open says, after one more try.
pub const NOT_RESPONDING: &str = "Scanner is not responding. Check hardware connections, power on/off the device, and try again.";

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

    /// The profile's device (`scanimage -L`), remembered once found, until
    /// it won't open ([`Scanimage::recover`]).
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
            return Err(Missing(self.profile.missing.to_string()).into());
        };
        *known = Some(name.clone());
        Ok(name)
    }

    /// The scanner wouldn't open: forget its name, to look it up again,
    /// and reset it on USB, when its name says where it is. A reset that
    /// can't be done (the address gone after a power cycle, no access) is
    /// only noted: looking it up again may be all it needed.
    fn recover(&self) {
        let Some(old) = self.device.grab().take() else {
            return;
        };
        let Some(node) = usb_node(&old) else {
            return;
        };
        match usb_reset(&node) {
            Ok(()) => {
                note!("the scanner didn't open: reset {}", node.display());
                // Its firmware back on its feet before it is asked again.
                std::thread::sleep(std::time::Duration::from_secs(3));
            }
            Err(e) => note!(
                "the scanner didn't open, and no reset of {}: {e}",
                node.display()
            ),
        }
    }

    /// One run of scanimage.
    fn scan_once(&self, req: &Request, sink: &mut dyn Sink, cancel: &AtomicBool) -> Result<()> {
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

        let ran = run_watched(
            Command::new("scanimage").args(&args),
            sink,
            cancel,
            SILENT_FOR,
        )?;
        // Hung (nothing for SILENT_FOR): stopped, and not tried again, as
        // a scanner that didn't open would be; its firmware needs a power
        // cycle, not a USB reset.
        if ran.hung {
            fault!(
                "scanimage sent nothing for {} s; stopped it",
                SILENT_FOR.as_secs()
            );
            bail!("{NOT_RESPONDING}");
        }
        let (status, read, err_text) = (ran.status, ran.read, ran.stderr);
        if cancel.load(Ordering::Relaxed) {
            bail!("Canceled");
        }
        if !status.success() || read.is_err() {
            if err_text.trim().is_empty() {
                read?;
            }
            // scanimage says this only when opening, before any rows: the
            // scan can be tried again. Busy is another program's, and is
            // left alone.
            if err_text.contains("open of device") && !err_text.contains("Device busy") {
                return Err(NotOpened(explain(&err_text, None)).into());
            }
            bail!("{}", explain(&err_text, req.film.then_some(p.film_failed)));
        }
        Ok(())
    }
}

impl Scanner for Scanimage {
    fn scan(&self, req: &Request, sink: &mut dyn Sink, cancel: &AtomicBool) -> Result<()> {
        once_more(
            || self.scan_once(req, sink, cancel),
            || self.recover(),
            cancel,
        )
    }
}

/// How long a scan may go with no data from `scanimage` (no header while
/// it opens and the lamp warms, or no rows mid-scan) before the scanner is
/// taken as hung and `scanimage` is stopped. Opening takes a second or two
/// and iscan gives the warm-up 60 s at most; a working V600 has sent its
/// first rows within 20 s here.
const SILENT_FOR: std::time::Duration = std::time::Duration::from_secs(180);

/// How long a hung `scanimage` has to stop after SIGTERM before it is
/// killed. Short: it ignores SIGTERM while opening (its handler only acts
/// on an open device), and a hung scanner has nothing left to protect.
const HUNG_STOP_WITHIN: std::time::Duration = std::time::Duration::from_secs(5);

/// How a watched run of `scanimage` ended.
struct Ran {
    status: std::process::ExitStatus,
    /// Reading its output into the sink.
    read: Result<()>,
    /// What it wrote to stderr.
    stderr: String,
    /// Stopped for sending nothing for `silent_for`.
    hung: bool,
}

/// Run `cmd` (a `scanimage`), reading its PNM into `sink`, and watch it:
/// a cancel asks it to stop (SIGTERM, killed after [`STOP_WITHIN`]), and
/// no data for `silent_for` stops it as hung (killed after
/// [`HUNG_STOP_WITHIN`]). An error only if it could not be started.
fn run_watched(
    cmd: &mut Command,
    sink: &mut dyn Sink,
    cancel: &AtomicBool,
    silent_for: std::time::Duration,
) -> Result<Ran> {
    let mut child = cmd
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .context("running scanimage")?;
    let stdout = child.stdout.take().expect("piped");
    let mut stderr = child.stderr.take().expect("piped");
    let child = Mutex::new(child);

    // stderr: any error, read on its own thread so the pipe never fills.
    let errors = std::thread::spawn(move || {
        let mut text = String::new();
        let _ = stderr.read_to_string(&mut text);
        text
    });

    // When data last came, in ms from the start: each read stamps it.
    let start = std::time::Instant::now();
    let last = std::sync::atomic::AtomicU64::new(0);
    let mut stdout = Stamped {
        inner: stdout,
        start,
        last: &last,
    };

    // The watcher: asks scanimage to stop on a cancel, or when it has sent
    // nothing for `silent_for`; either ends its output (reading blocks,
    // for half a minute while the lamp warms). A scoped thread, so it may
    // borrow; it ends when the read does.
    let done = AtomicBool::new(false);
    let hung = AtomicBool::new(false);
    let read = std::thread::scope(|scope| {
        scope.spawn(|| {
            let tick = std::time::Duration::from_millis(100);
            while !done.load(Ordering::Relaxed) {
                if cancel.load(Ordering::Relaxed) {
                    stop(&child, &done, STOP_WITHIN);
                    return;
                }
                let since = std::time::Duration::from_millis(last.load(Ordering::Relaxed));
                if start.elapsed().saturating_sub(since) > silent_for {
                    hung.store(true, Ordering::Relaxed);
                    stop(&child, &done, HUNG_STOP_WITHIN);
                    return;
                }
                std::thread::sleep(tick);
            }
        });
        let read = read_pnm(&mut stdout, sink);
        done.store(true, Ordering::Relaxed);
        read
    });
    let status = child.grab().wait()?;
    Ok(Ran {
        status,
        read,
        stderr: errors.join().unwrap_or_default(),
        hung: hung.load(Ordering::Relaxed),
    })
}

/// A reader that notes when data last came (ms since `start`).
struct Stamped<'a, R> {
    inner: R,
    start: std::time::Instant,
    last: &'a std::sync::atomic::AtomicU64,
}

impl<R: Read> Read for Stamped<'_, R> {
    fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
        let n = self.inner.read(buf)?;
        if n > 0 {
            let ms = self.start.elapsed().as_millis() as u64;
            self.last.store(ms, Ordering::Relaxed);
        }
        Ok(n)
    }
}

/// How long `scanimage` has to stop after a cancel before it is killed:
/// past the lamp's warm-up (about 30 s), which the driver may finish first.
const STOP_WITHIN: std::time::Duration = std::time::Duration::from_secs(60);

/// Stop a running `scanimage` gently: SIGTERM, which it answers by
/// cancelling with the driver; a kill only if it has not stopped (its
/// output ended, `done`) `within` ([`STOP_WITHIN`] on a cancel).
fn stop(child: &Mutex<std::process::Child>, done: &AtomicBool, within: std::time::Duration) {
    let pid = child.grab().id();
    // SAFETY: kill only sends a signal to the pid of our own child, which
    // has not been waited for (the reader waits only after this returns).
    unsafe { libc::kill(pid as libc::pid_t, libc::SIGTERM) };
    let until = std::time::Instant::now() + within;
    while std::time::Instant::now() < until {
        if done.load(Ordering::Relaxed) {
            return;
        }
        std::thread::sleep(std::time::Duration::from_millis(100));
    }
    fault!("scanimage did not stop when asked; killing it");
    let _ = child.grab().kill();
}

/// No scanner of the profile's on `scanimage -L`.
#[derive(Debug)]
struct Missing(String);

impl std::fmt::Display for Missing {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for Missing {}

/// A scan that failed because the scanner didn't open (scanimage's words,
/// explained): nothing was scanned, so it may be tried again.
#[derive(Debug)]
struct NotOpened(String);

impl std::fmt::Display for NotOpened {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for NotOpened {}

/// Run a scan, and when the scanner didn't open, `recover` it and run it
/// once more; still not opening, or gone from USB since (it was there a
/// moment ago, so its firmware has hung), [`NOT_RESPONDING`]. Canceled in
/// between, it stops there.
fn once_more(
    mut run: impl FnMut() -> Result<()>,
    recover: impl FnOnce(),
    cancel: &AtomicBool,
) -> Result<()> {
    let not_opened = |e: &anyhow::Error| e.downcast_ref::<NotOpened>().is_some();
    match run() {
        Err(e) if not_opened(&e) => note!("{e}"),
        done => return done,
    }
    recover();
    if cancel.load(Ordering::Relaxed) {
        bail!("Canceled");
    }
    let gone = |e: &anyhow::Error| e.downcast_ref::<Missing>().is_some();
    match run() {
        Err(e) if not_opened(&e) || gone(&e) => {
            note!("{e}");
            bail!("{NOT_RESPONDING}")
        }
        done => done,
    }
}

/// The USB device file of a SANE device whose name ends in its bus and
/// device numbers, as libusb backends' do (`epkowa:interpreter:001:005`
/// is `/dev/bus/usb/001/005`). None for any other name.
fn usb_node(device: &str) -> Option<std::path::PathBuf> {
    let mut parts = device.rsplit(':');
    let (dev, bus) = (parts.next()?, parts.next()?);
    let three = |s: &str| s.len() == 3 && s.bytes().all(|b| b.is_ascii_digit());
    (three(bus) && three(dev)).then(|| format!("/dev/bus/usb/{bus}/{dev}").into())
}

/// Reset a USB device as `usbreset` does: the kernel's USBDEVFS_RESET on
/// its device file, which takes no more access than scanning does (SANE
/// opens the same file to read and write). The device re-enumerates at the
/// same address. Linux only: elsewhere it can't, and says so.
#[cfg(target_os = "linux")]
fn usb_reset(node: &std::path::Path) -> std::io::Result<()> {
    use rustix::ioctl::{NoArg, ioctl, opcode};
    // _IO('U', 20), from <linux/usbdevice_fs.h>.
    const USBDEVFS_RESET: rustix::ioctl::Opcode = opcode::none(b'U', 20);
    let file = std::fs::OpenOptions::new().write(true).open(node)?;
    // SAFETY: USBDEVFS_RESET takes no argument and touches no memory of
    // ours; the file is a USB device file, open for the call's length.
    unsafe { ioctl(&file, NoArg::<USBDEVFS_RESET>::new()) }?;
    Ok(())
}

#[cfg(not(target_os = "linux"))]
fn usb_reset(_node: &std::path::Path) -> std::io::Result<()> {
    Err(std::io::Error::other("a USB reset is Linux only"))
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

    /// A scan's runs: each its result, in turn.
    fn runs(results: Vec<Result<()>>) -> impl FnMut() -> Result<()> {
        let mut results = results.into_iter();
        move || results.next().expect("no more runs than planned")
    }
    fn open_failed() -> Result<()> {
        Err(NotOpened(
            "The scan failed: scanimage: open of device epkowa:interpreter:001:005 failed: Error during device I/O".into(),
        )
        .into())
    }

    #[test]
    fn a_scanner_that_wont_open_is_recovered_and_tried_once_more() {
        let calm = AtomicBool::new(false);
        // It opens after the reset: the scan goes on.
        let mut recovered = 0;
        once_more(runs(vec![open_failed(), Ok(())]), || recovered += 1, &calm).unwrap();
        assert_eq!(recovered, 1);
        // Still not: one more try only, and what to do.
        let e = once_more(runs(vec![open_failed(), open_failed()]), || (), &calm).unwrap_err();
        assert_eq!(e.to_string(), NOT_RESPONDING);
        // Any other failure is told as it is, and never recovered.
        let mut recovered = 0;
        let e = once_more(
            runs(vec![Err(anyhow::anyhow!("The film unit didn't start."))]),
            || recovered += 1,
            &calm,
        )
        .unwrap_err();
        assert_eq!(
            (e.to_string().as_str(), recovered),
            ("The film unit didn't start.", 0)
        );
        // Canceled while it recovered: no second run.
        let canceled = AtomicBool::new(true);
        // Gone from USB after the reset: not "no scanner", but one that
        // stopped answering.
        let gone = || Err(Missing("No V600 found.".into()).into());
        let e = once_more(runs(vec![open_failed(), gone()]), || (), &calm).unwrap_err();
        assert_eq!(e.to_string(), NOT_RESPONDING);
        // Never there at all: said as it is, with no reset.
        let e = once_more(runs(vec![gone()]), || panic!("no reset"), &calm).unwrap_err();
        assert_eq!(e.to_string(), "No V600 found.");
        let e = once_more(runs(vec![open_failed()]), || (), &canceled).unwrap_err();
        assert_eq!(e.to_string(), "Canceled");
    }

    #[test]
    fn a_silent_scanimage_is_stopped_as_hung() {
        // Sends nothing, as a scanner hung in its open: stopped soon after
        // the silence, not left running for its 30 s.
        let calm = AtomicBool::new(false);
        let t = std::time::Instant::now();
        let ran = run_watched(
            Command::new("sh").args(["-c", "sleep 30"]),
            &mut Collect::default(),
            &calm,
            std::time::Duration::from_millis(300),
        )
        .unwrap();
        assert!(ran.hung);
        assert!(ran.read.is_err());
        assert!(t.elapsed() < std::time::Duration::from_secs(10));
    }

    #[test]
    fn a_scanimage_that_sends_is_not_hung() {
        let calm = AtomicBool::new(false);
        let mut sink = Collect::default();
        let ran = run_watched(
            Command::new("sh").args(["-c", "printf 'P6 1 1 255\\n'; sleep 0.5; printf 'abc'"]),
            &mut sink,
            &calm,
            std::time::Duration::from_secs(5),
        )
        .unwrap();
        assert!(!ran.hung && ran.status.success());
        ran.read.unwrap();
        assert_eq!(sink.size, (1, 1));
    }

    #[test]
    fn a_usb_device_name_says_its_device_file() {
        assert_eq!(
            usb_node("epkowa:interpreter:001:005"),
            Some("/dev/bus/usb/001/005".into())
        );
        assert_eq!(
            usb_node("epsonscan2:Perfection V600/GT-X820:esci2:usb:ES00A1:314"),
            None
        );
        assert_eq!(usb_node("net:host:epkowa"), None);
        assert_eq!(usb_node("005"), None);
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
