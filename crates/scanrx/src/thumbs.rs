//! Open's thumbnails (SPEC 5, Open), copied from glitchRx's
//! `crates/glitchrx-serve/src/thumbs.rs` and the TIFF reader in its
//! `peek.rs`, narrowed to what ScanRx opens. Read those before changing
//! this.
//!
//! - **An uncompressed TIFF is never read whole.** Every row sits at a
//!   known offset, so only the rows a thumbnail needs are read: a few MB of
//!   a 500 MB strip scan, instead of all of it.
//! - **A project shows its stored preview** (`preview.jpg`), the positive.
//! - **Anything else** (PNG, JPEG, a compressed or tiled TIFF) is decoded
//!   whole and scaled down, as when it is opened.
//! - **As it is:** a thumbnail shows the file's own pixels, so a negative
//!   looks like a negative and a scan converted elsewhere like a positive.
//!   Only a linear file (one ScanRx wrote) is gamma-encoded for the eye, or
//!   it would show nearly black.
//! - **Kept on disk** (`~/.cache/scanrx/thumbs`), named for the file's path,
//!   size and modification time, so a folder shown once comes back at once
//!   and a changed file gets a new thumbnail. They can always be made
//!   again: cache, not data.
//! - **A few at a time** ([`AT_ONCE`]), in the order asked; a request the
//!   page drops gives up its place before any work is done.

use std::fs::{self, File};
use std::hash::{Hash, Hasher};
use std::io::{self, Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use image::{DynamicImage, ImageBuffer, Rgb};
use tokio::sync::Semaphore;

/// The box a thumbnail fits in, in pixels: sharp in Open's two-column grid
/// on a phone, and in its wider grid on a computer.
pub const SIDE: u32 = 640;
/// Thumbnails made at once. A strip read whole can take a GB of memory, so
/// fewer than glitchRx's four.
const AT_ONCE: usize = 2;
/// Raised when thumbnails are made differently, so old ones are not served;
/// raise it in the page's `fileThumbUrl` too (web/src/lib/api.ts), for the
/// browsers' own copies.
const VERSION: u32 = 3;
/// A kept thumbnail not shown for this long is removed at startup.
const KEEP_FOR: Duration = Duration::from_secs(90 * 24 * 60 * 60);
/// A thumbnail's file is touched when shown, at most this often, so the
/// sweep above keeps what is in use.
const TOUCH_AFTER: Duration = Duration::from_secs(24 * 60 * 60);

/// `$XDG_CACHE_HOME/scanrx/thumbs`, or `~/.cache/scanrx/thumbs`.
pub fn default_dir() -> Option<PathBuf> {
    let base = std::env::var_os("XDG_CACHE_HOME")
        .map(PathBuf::from)
        .filter(|p| p.is_absolute())
        .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".cache")))?;
    Some(base.join("scanrx").join("thumbs"))
}

/// Makes and keeps Open's thumbnails.
pub struct Thumbs {
    /// Where they are kept; none keeps nothing (tests).
    dir: Option<PathBuf>,
    /// The turns for making one. Tokio's semaphore is fair: first come,
    /// first served.
    gate: Semaphore,
}

impl Default for Thumbs {
    fn default() -> Thumbs {
        Thumbs {
            dir: None,
            gate: Semaphore::new(AT_ONCE),
        }
    }
}

impl Thumbs {
    /// Keep thumbnails in `dir` (made on the first one), and sweep out old
    /// ones in the background.
    pub fn in_dir(dir: PathBuf) -> Thumbs {
        let swept = dir.clone();
        std::thread::spawn(move || sweep(&swept, KEEP_FOR));
        Thumbs {
            dir: Some(dir),
            ..Thumbs::default()
        }
    }

    /// A JPEG thumbnail of the file at `path` (canonical, openable).
    pub async fn get(&self, path: PathBuf) -> Result<Vec<u8>, String> {
        // Kept already: no turn needed.
        let kept = self.dir.as_ref().map(|d| d.join(name_for(&path)));
        if let Some(file) = kept.clone() {
            let hit = tokio::task::spawn_blocking(move || read_kept(&file))
                .await
                .map_err(|e| e.to_string())?;
            if let Some(bytes) = hit {
                return Ok(bytes);
            }
        }
        // A request dropped while it waits gives up its place here.
        let _turn = self.gate.acquire().await.map_err(|e| e.to_string())?;
        tokio::task::spawn_blocking(move || {
            let jpeg = make(&path).map_err(|e| format!("{e:#}"))?;
            if let Some(file) = kept {
                // A cache that cannot be written only costs speed.
                let _ = keep(&file, &jpeg);
            }
            Ok(jpeg)
        })
        .await
        .map_err(|e| e.to_string())?
    }
}

/// The kept file's name: a hash of the path, size, modification time and
/// [`VERSION`], under a folder of its first two hex digits (256 folders,
/// so none grows huge). std's hasher, not glitchRx's blake3: a new Rust
/// may hash differently, which only means thumbnails are made again.
fn name_for(path: &Path) -> PathBuf {
    let mut h = std::hash::DefaultHasher::new();
    VERSION.hash(&mut h);
    path.hash(&mut h);
    if let Ok(meta) = fs::metadata(path) {
        meta.len().hash(&mut h);
        let mtime = meta
            .modified()
            .ok()
            .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
            .map_or(0, |d| d.as_nanos());
        mtime.hash(&mut h);
    }
    let hex = format!("{:016x}", h.finish());
    PathBuf::from(&hex[..2]).join(format!("{hex}.jpg"))
}

/// A kept thumbnail, touched if it has not been for a day.
fn read_kept(file: &Path) -> Option<Vec<u8>> {
    let bytes = fs::read(file).ok()?;
    let now = SystemTime::now();
    let stale = fs::metadata(file)
        .and_then(|m| m.modified())
        .is_ok_and(|t| now.duration_since(t).is_ok_and(|age| age > TOUCH_AFTER));
    if stale && let Ok(f) = File::options().write(true).open(file) {
        let _ = f.set_modified(now);
    }
    Some(bytes)
}

/// Write a thumbnail beside its final name, then rename it into place, so
/// a reader never sees half a file.
fn keep(file: &Path, jpeg: &[u8]) -> io::Result<()> {
    let folder = file.parent().ok_or_else(|| io::Error::other("no folder"))?;
    fs::create_dir_all(folder)?;
    let tmp = folder.join(format!(".tmp-{}", std::process::id()));
    fs::write(&tmp, jpeg)?;
    fs::rename(&tmp, file)
}

/// Remove kept thumbnails older than `age`, and any temporary file a crash
/// left behind.
fn sweep(dir: &Path, age: Duration) {
    let Ok(folders) = fs::read_dir(dir) else {
        return;
    };
    let now = SystemTime::now();
    for folder in folders.flatten() {
        let Ok(files) = fs::read_dir(folder.path()) else {
            continue;
        };
        for f in files.flatten() {
            let old = f
                .metadata()
                .and_then(|m| m.modified())
                .is_ok_and(|t| now.duration_since(t).is_ok_and(|a| a > age));
            if old {
                let _ = fs::remove_file(f.path());
            }
        }
    }
}

/// Make a thumbnail, reading as little of the file as it can.
pub fn make(path: &Path) -> anyhow::Result<Vec<u8>> {
    if crate::project::is_project_file(path) {
        let preview = crate::project::preview_of(path)?;
        let img = image::load_from_memory(&preview)?;
        return crate::docs::jpeg(&img.thumbnail(SIDE, SIDE));
    }
    let ext = path
        .extension()
        .map(|e| e.to_string_lossy().to_ascii_lowercase())
        .unwrap_or_default();
    let sampled = if ext == "tif" || ext == "tiff" {
        sampled_tiff(path, SIDE as usize).ok()
    } else {
        None
    };
    let (img, sixteen) = match sampled {
        Some((img, orientation)) => (orient(img, orientation), true),
        None => {
            let img = image::ImageReader::open(path)?
                .with_guessed_format()?
                .decode()?;
            let sixteen = !matches!(
                img.color(),
                image::ColorType::L8
                    | image::ColorType::La8
                    | image::ColorType::Rgb8
                    | image::ColorType::Rgba8
            );
            (img.thumbnail(SIDE, SIDE), sixteen)
        }
    };
    // A linear file shows for the eye, as the page shows its Original.
    let linear = crate::source::guess(path, None, sixteen) == Some(1.0);
    let img = if linear {
        let rgb = img.to_rgb16();
        let (w, h) = rgb.dimensions();
        let eye = crate::docs::for_the_eye(rgb.as_raw());
        DynamicImage::ImageRgb16(ImageBuffer::from_raw(w, h, eye).expect("sized"))
    } else {
        img
    };
    crate::docs::jpeg(&img)
}

/// Turn a picture as a TIFF's Orientation tag says (1 to 8).
fn orient(img: DynamicImage, orientation: u8) -> DynamicImage {
    match image::metadata::Orientation::from_exif(orientation) {
        Some(o) => {
            let mut img = img;
            img.apply_orientation(o);
            img
        }
        None => img,
    }
}

// ---- A TIFF read a few rows at a time (glitchRx's peek.rs) ----------------

/// The most rows of a TIFF read for each row of the thumbnail.
const ROWS_EACH: usize = 4;
/// The largest table read from a file's header; more is a damaged one.
const MAX_READ: u64 = 64 << 20;

/// Fail with `msg` unless `ok`.
fn ensure(ok: bool, msg: &str) -> io::Result<()> {
    if ok {
        Ok(())
    } else {
        Err(io::Error::other(msg.to_string()))
    }
}

/// Read `len` bytes at `off`, if they lie inside the file.
fn read_at(f: &mut File, off: u64, len: u64) -> io::Result<Vec<u8>> {
    let size = f.metadata()?.len();
    ensure(
        len <= MAX_READ && off.saturating_add(len) <= size,
        "out of range",
    )?;
    f.seek(SeekFrom::Start(off))?;
    let mut buf = vec![0u8; len as usize];
    f.read_exact(&mut buf)?;
    Ok(buf)
}

/// A small picture of an uncompressed TIFF, made from the rows it needs,
/// each averaged over the band it covers. Only plain files: one image of
/// 8- or 16-bit RGB or gray, in strips, unsigned, samples together.
/// Anything else is an `Err`, and the caller reads the file whole. Kept
/// at 16 bits (glitchRx keeps 8), so a linear scan's shadows survive the
/// gamma it is shown with. Returns the picture and its orientation.
fn sampled_tiff(path: &Path, side: usize) -> io::Result<(DynamicImage, u8)> {
    let mut t = Tiff::open(path)?;
    let d = t.ifd(t.first)?;
    ensure(t.one(&d, COMPRESSION)?.unwrap_or(1) == 1, "compressed")?;
    ensure(d.get(TILE_WIDTH).is_none(), "tiled")?;
    ensure(t.one(&d, PLANAR)?.unwrap_or(1) == 1, "planar")?;
    ensure(
        t.one(&d, SAMPLE_FORMAT)?.unwrap_or(1) == 1,
        "not unsigned integers",
    )?;
    let w = t.one(&d, WIDTH)?.unwrap_or(0) as usize;
    let h = t.one(&d, HEIGHT)?.unwrap_or(0) as usize;
    ensure(w > 0 && h > 0, "no size")?;
    let spp = t.one(&d, SAMPLES_PER_PIXEL)?.unwrap_or(1) as usize;
    let photometric = t.one(&d, PHOTOMETRIC)?.unwrap_or(u64::MAX);
    ensure(
        (photometric == 2 && spp >= 3) || (photometric == 1 && spp >= 1),
        "not RGB or gray",
    )?;
    let bits = match d.get(BITS_PER_SAMPLE) {
        Some(e) => t.values(e)?,
        None => vec![1],
    };
    ensure(
        bits.iter().all(|&b| b == bits[0]) && matches!(bits[0], 8 | 16),
        "not 8 or 16 bits",
    )?;
    let bytes = (bits[0] / 8) as usize;
    let rows_per_strip = t
        .one(&d, ROWS_PER_STRIP)?
        .unwrap_or(h as u64)
        .clamp(1, h as u64) as usize;
    let offsets = match d.get(STRIP_OFFSETS) {
        Some(e) => t.values(e)?,
        None => Vec::new(),
    };
    ensure(
        offsets.len() == h.div_ceil(rows_per_strip),
        "strips do not cover the picture",
    )?;
    let row_bytes = w * spp * bytes;
    let orientation = t.orientation(&d);

    // The thumbnail's size: inside the box, never larger than the file.
    let (ow, oh) = if w <= side && h <= side {
        (w, h)
    } else if w >= h {
        (side, (h * side / w).max(1))
    } else {
        ((w * side / h).max(1), side)
    };
    // A sample's value, scaled to 16 bits.
    let le = t.le;
    let sample = |px: &[u8], i: usize| -> u64 {
        if bytes == 1 {
            px[i] as u64 * 257
        } else if le {
            u16::from_le_bytes([px[2 * i], px[2 * i + 1]]) as u64
        } else {
            u16::from_be_bytes([px[2 * i], px[2 * i + 1]]) as u64
        }
    };
    // Rows read for each row made, spread through the band it covers.
    let k = (h / oh).clamp(1, ROWS_EACH);
    let mut row = vec![0u8; row_bytes];
    let mut sums = vec![0u64; ow * 3];
    let mut counts = vec![0u64; ow];
    let mut rgb = Vec::with_capacity(ow * oh * 3);
    for oy in 0..oh {
        sums.fill(0);
        counts.fill(0);
        for j in 0..k {
            let r = ((oy * 2 * k + 2 * j + 1) * h / (2 * k * oh)).min(h - 1);
            let off = offsets[r / rows_per_strip] + ((r % rows_per_strip) * row_bytes) as u64;
            ensure(
                off.saturating_add(row_bytes as u64) <= t.len,
                "row out of range",
            )?;
            t.f.seek(SeekFrom::Start(off))?;
            t.f.read_exact(&mut row)?;
            for ox in 0..ow {
                // Add up the pixels this column covers.
                let x0 = ox * w / ow;
                let x1 = ((ox + 1) * w / ow).max(x0 + 1);
                for x in x0..x1 {
                    let px = &row[x * spp * bytes..];
                    for c in 0..3 {
                        // Gray has one sample: it stands for all three.
                        let s = if photometric == 1 { 0 } else { c };
                        sums[ox * 3 + c] += sample(px, s);
                    }
                }
                counts[ox] += (x1 - x0) as u64;
            }
        }
        for ox in 0..ow {
            let n = counts[ox];
            rgb.extend((0..3).map(|c| ((sums[ox * 3 + c] + n / 2) / n) as u16));
        }
    }
    let buf: ImageBuffer<Rgb<u16>, Vec<u16>> =
        ImageBuffer::from_raw(ow as u32, oh as u32, rgb).expect("sized");
    Ok((DynamicImage::ImageRgb16(buf), orientation))
}

// The TIFF tags read here.
const WIDTH: u16 = 0x0100;
const HEIGHT: u16 = 0x0101;
const BITS_PER_SAMPLE: u16 = 0x0102;
const COMPRESSION: u16 = 0x0103;
const PHOTOMETRIC: u16 = 0x0106;
const STRIP_OFFSETS: u16 = 0x0111;
const ORIENTATION: u16 = 0x0112;
const SAMPLES_PER_PIXEL: u16 = 0x0115;
const ROWS_PER_STRIP: u16 = 0x0116;
const PLANAR: u16 = 0x011C;
const TILE_WIDTH: u16 = 0x0142;
const SAMPLE_FORMAT: u16 = 0x0153;

/// One directory entry: its type, count, and the four bytes that hold the
/// value itself or, when it is larger, where it is.
#[derive(Clone, Copy)]
struct Entry {
    kind: u16,
    count: u32,
    raw: [u8; 4],
}

/// One image file directory: its entries.
struct Ifd {
    entries: Vec<(u16, Entry)>,
}

impl Ifd {
    fn get(&self, tag: u16) -> Option<Entry> {
        self.entries
            .iter()
            .find(|(t, _)| *t == tag)
            .map(|&(_, e)| e)
    }
}

/// A classic (not Big) TIFF file, read by seeking: never whole.
struct Tiff {
    f: File,
    /// Little-endian ("II") or big ("MM").
    le: bool,
    len: u64,
    /// The first directory's offset.
    first: u64,
}

impl Tiff {
    fn open(path: &Path) -> io::Result<Tiff> {
        let mut f = File::open(path)?;
        let len = f.metadata()?.len();
        let mut head = [0u8; 8];
        f.read_exact(&mut head)?;
        let le = match &head[..4] {
            b"II*\0" => true,
            b"MM\0*" => false,
            _ => return Err(io::Error::other("not a classic TIFF file")),
        };
        let mut t = Tiff {
            f,
            le,
            len,
            first: 0,
        };
        t.first = t.u32(&head[4..8]) as u64;
        Ok(t)
    }

    fn u16(&self, b: &[u8]) -> u16 {
        let b = [b[0], b[1]];
        if self.le {
            u16::from_le_bytes(b)
        } else {
            u16::from_be_bytes(b)
        }
    }

    fn u32(&self, b: &[u8]) -> u32 {
        let b = [b[0], b[1], b[2], b[3]];
        if self.le {
            u32::from_le_bytes(b)
        } else {
            u32::from_be_bytes(b)
        }
    }

    /// The directory at `off`: a count, then that many 12-byte entries.
    fn ifd(&mut self, off: u64) -> io::Result<Ifd> {
        let count = read_at(&mut self.f, off, 2)?;
        let n = self.u16(&count) as u64;
        ensure(n > 0 && n < 1024, "implausible directory")?;
        let body = read_at(&mut self.f, off + 2, n * 12)?;
        let entries = body
            .chunks_exact(12)
            .map(|e| {
                let entry = Entry {
                    kind: self.u16(&e[2..4]),
                    count: self.u32(&e[4..8]),
                    raw: [e[8], e[9], e[10], e[11]],
                };
                (self.u16(&e[0..2]), entry)
            })
            .collect();
        Ok(Ifd { entries })
    }

    /// An entry's values, for the integer types (BYTE, SHORT, LONG, IFD):
    /// from the entry itself when they fit in four bytes, else from where
    /// it points.
    fn values(&mut self, e: Entry) -> io::Result<Vec<u64>> {
        let size: usize = match e.kind {
            1 => 1,
            3 => 2,
            4 | 13 => 4,
            _ => return Err(io::Error::other("not an integer tag")),
        };
        let n = e.count as usize;
        ensure(
            n > 0 && (n as u64) * (size as u64) <= MAX_READ,
            "implausible count",
        )?;
        let bytes = if n * size <= 4 {
            e.raw[..n * size].to_vec()
        } else {
            let at = self.u32(&e.raw) as u64;
            read_at(&mut self.f, at, (n * size) as u64)?
        };
        Ok(bytes
            .chunks_exact(size)
            .map(|b| match size {
                1 => b[0] as u64,
                2 => self.u16(b) as u64,
                _ => self.u32(b) as u64,
            })
            .collect())
    }

    /// A tag's first value, if the directory has it.
    fn one(&mut self, d: &Ifd, tag: u16) -> io::Result<Option<u64>> {
        match d.get(tag) {
            Some(e) => Ok(self.values(e)?.first().copied()),
            None => Ok(None),
        }
    }

    /// The directory's orientation (1 to 8), 1 when it has none.
    fn orientation(&mut self, d: &Ifd) -> u8 {
        match self.one(d, ORIENTATION) {
            Ok(Some(o @ 1..=8)) => o as u8,
            _ => 1,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A 16-bit RGB TIFF written by `image`: uncompressed, in strips.
    fn tiff16(path: &Path, w: u32, h: u32, value: impl Fn(u32, u32) -> u16) {
        let buf = ImageBuffer::<Rgb<u16>, _>::from_fn(w, h, |x, y| {
            let v = value(x, y);
            Rgb([v, v / 2, v / 4])
        });
        DynamicImage::ImageRgb16(buf).save(path).unwrap();
    }

    #[test]
    fn an_uncompressed_tiff_is_read_a_few_rows_at_a_time() {
        let dir = tempfile::tempdir().unwrap();
        let p = dir.path().join("strip.tif");
        // A wide strip: left half dark, right half light.
        tiff16(&p, 1200, 200, |x, _| if x < 600 { 1000 } else { 60000 });
        let (img, orientation) = sampled_tiff(&p, 320).unwrap();
        assert_eq!(orientation, 1);
        assert_eq!((img.width(), img.height()), (320, 53));
        let rgb = img.to_rgb16();
        // Each half keeps its value, the channels apart.
        assert_eq!(rgb.get_pixel(10, 20).0, [1000, 500, 250]);
        assert_eq!(rgb.get_pixel(310, 20).0, [60000, 30000, 15000]);
    }

    #[test]
    fn a_thumbnail_is_a_jpeg_within_its_box() {
        let dir = tempfile::tempdir().unwrap();
        let p = dir.path().join("frame.tif");
        tiff16(&p, 1200, 1800, |_, y| (y * 35) as u16);
        let jpeg = make(&p).unwrap();
        let img = image::load_from_memory(&jpeg).unwrap();
        assert_eq!((img.width(), img.height()), (426, 640));
    }

    #[test]
    fn a_png_is_read_whole() {
        let dir = tempfile::tempdir().unwrap();
        let p = dir.path().join("frame.png");
        image::RgbImage::from_pixel(1600, 800, Rgb([200, 100, 50]))
            .save(&p)
            .unwrap();
        let img = image::load_from_memory(&make(&p).unwrap()).unwrap();
        assert_eq!((img.width(), img.height()), (640, 320));
    }

    #[tokio::test]
    async fn a_thumbnail_is_kept_and_a_changed_file_gets_a_new_one() {
        let dir = tempfile::tempdir().unwrap();
        let p = dir.path().join("frame.png");
        image::RgbImage::from_pixel(64, 48, Rgb([1, 2, 3]))
            .save(&p)
            .unwrap();
        let cache = dir.path().join("cache");
        let thumbs = Thumbs {
            dir: Some(cache.clone()),
            ..Thumbs::default()
        };
        let first = thumbs.get(p.clone()).await.unwrap();
        let kept = cache.join(name_for(&p));
        assert_eq!(fs::read(&kept).unwrap(), first);
        // A different file at the same path gets a different name.
        std::thread::sleep(Duration::from_millis(20));
        image::RgbImage::from_pixel(32, 32, Rgb([1, 2, 3]))
            .save(&p)
            .unwrap();
        assert_ne!(cache.join(name_for(&p)), kept);
    }

    #[test]
    fn the_sweep_removes_only_old_thumbnails() {
        let dir = tempfile::tempdir().unwrap();
        let folder = dir.path().join("ab");
        fs::create_dir_all(&folder).unwrap();
        let old = folder.join("old.jpg");
        let new = folder.join("new.jpg");
        fs::write(&old, b"x").unwrap();
        fs::write(&new, b"x").unwrap();
        let long_ago = SystemTime::now() - Duration::from_secs(100 * 24 * 60 * 60);
        File::options()
            .write(true)
            .open(&old)
            .unwrap()
            .set_modified(long_ago)
            .unwrap();
        sweep(dir.path(), KEEP_FOR);
        assert!(!old.exists());
        assert!(new.exists());
    }
}
