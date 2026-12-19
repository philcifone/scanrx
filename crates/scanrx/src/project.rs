//! The ScanRx project, `.snrx` (SPEC 6.1): one file per frame holding the
//! scan, its conversion and the result, so the frame can be converted again
//! and photoRx can open its positive.
//!
//! The container is the family's (glitchRx SPEC 8.1, `.glrx`; photoRx SPEC
//! 15.5, `.phrx`), copied from glitchRx's `project.rs` and narrowed to these
//! entries, in this order:
//!
//! ```text
//! mimetype         first and uncompressed: what the file is, readable at a
//!                  fixed place in its first bytes (the OpenDocument trick)
//! project.toml     the manifest: format, version, the ScanRx that wrote it
//! conversion.toml  how the positive was made (the sidecar, version 2)
//! negative.tif     the negative as scanned, 16-bit linear, turned as the frame
//! positive.tif     the converted positive, 16-bit sRGB
//! preview.jpg      the positive, 1024 px on its long side
//! ```
//!
//! Reading takes only these entries, by exact name, into memory: nothing is
//! unpacked onto a disk, so names like `../x` can do no harm, and each entry
//! is capped by what is actually read, not what the zip claims. Writing
//! streams to a hidden file beside the target, then links it into place (a
//! new project) or renames it over the old one (Save).

use std::fs::File;
use std::io::{BufReader, Cursor, Read, Seek, Write};
use std::path::{Path, PathBuf};

use anyhow::{Context, Result, anyhow, bail};
use image::DynamicImage;
use serde::{Deserialize, Serialize};
use zip::write::SimpleFileOptions;
use zip::{CompressionMethod, DateTime, ZipArchive, ZipWriter};

use crate::export::Sidecar;

/// The file extension, without the dot.
pub const EXTENSION: &str = "snrx";
/// The `mimetype` entry: what a file manager reads to know the file.
pub const MIMETYPE: &str = "application/vnd.scanrx.project";
/// `project.toml`'s `format`.
const FORMAT: &str = "scanrx-project";
/// The project's version (invariant 4): a reader refuses a newer one.
pub const VERSION: u32 = 1;

/// Size caps, checked on what is read: a 6400 dpi 6x9 negative at 16 bits
/// is about 1 GB.
const MAX_TIFF: u64 = 4 << 30;
const MAX_TEXT: u64 = 1 << 20;
const MAX_PREVIEW: u64 = 8 << 20;
const MAX_ENTRIES: usize = 16;
/// The preview's long side, as glitchRx's.
pub const PREVIEW_SIDE: u32 = 1024;

/// `project.toml`.
#[derive(Serialize, Deserialize)]
struct Manifest {
    format: String,
    version: u32,
    /// The ScanRx that wrote it.
    writer: String,
    /// The frame's name: `MB1068-4-1`.
    name: String,
}

/// A project read back: what Open and Save need.
pub struct Project {
    pub name: String,
    pub sidecar: Sidecar,
    /// `negative.tif`'s bytes, as stored.
    pub negative: Vec<u8>,
}

/// The pictures that go in, already made.
pub struct Contents<'a> {
    pub name: &'a str,
    pub sidecar: &'a Sidecar,
    /// The negative: 16-bit linear, turned as the frame.
    pub negative: &'a DynamicImage,
    /// The positive: 16-bit sRGB.
    pub positive: &'a DynamicImage,
}

/// Write a new project at `path`, never replacing a file (invariant 1).
pub fn write_new(path: &Path, c: &Contents) -> Result<()> {
    write_to(path, c, false)
}

/// Write a project over the one at `path` (Save: a project is a working
/// file, as a `.glrx` is; the only file ScanRx writes over, after asking).
pub fn write_over(path: &Path, c: &Contents) -> Result<()> {
    write_to(path, c, true)
}

fn write_to(path: &Path, c: &Contents, over: bool) -> Result<()> {
    let dir = path.parent().context("no folder")?;
    let file = path.file_name().context("no name")?.to_string_lossy();
    let part: PathBuf = dir.join(format!(".{file}.part-{}", std::process::id()));
    let out = std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&part)
        .with_context(|| format!("writing {}", part.display()))?;
    let result = (|| {
        let out = pack(out, c)?;
        out.sync_all()?;
        if over {
            // A rename replaces the old project in one step: a crash leaves
            // the old one or the new one, never half of either.
            std::fs::rename(&part, path).with_context(|| format!("writing {}", path.display()))
        } else {
            std::fs::hard_link(&part, path).map_err(|e| {
                if e.kind() == std::io::ErrorKind::AlreadyExists {
                    anyhow!("{} already exists; it was left as it was", path.display())
                } else {
                    anyhow!("writing {}: {e}", path.display())
                }
            })
        }
    })();
    let _ = std::fs::remove_file(&part);
    result
}

/// The zip itself, in the entries' order. Fixed timestamps, so the same
/// contents give the same bytes.
fn pack<W: Write + Seek>(out: W, c: &Contents) -> Result<W> {
    let manifest = toml::to_string(&Manifest {
        format: FORMAT.into(),
        version: VERSION,
        writer: format!("scanrx {}", env!("CARGO_PKG_VERSION")),
        name: c.name.into(),
    })?;
    let base = SimpleFileOptions::default().last_modified_time(DateTime::default());
    let stored = base.compression_method(CompressionMethod::Stored);
    let deflated = base.compression_method(CompressionMethod::Deflated);
    // A TIFF over 4 GB needs zip64; flag only those, so ordinary projects
    // stay readable by the oldest unzip tools.
    let big = |n: u64| stored.large_file(n >= u32::MAX as u64);

    let preview = preview(c.positive)?;

    let mut z = ZipWriter::new(out);
    z.start_file("mimetype", stored)?;
    z.write_all(MIMETYPE.as_bytes())?;
    z.start_file("project.toml", deflated)?;
    z.write_all(manifest.as_bytes())?;
    z.start_file("conversion.toml", deflated)?;
    z.write_all(toml::to_string(c.sidecar)?.as_bytes())?;
    // Pictures are stored: they read back faster, and a 16-bit scan's
    // noise hardly compresses.
    for (name, img) in [("negative.tif", c.negative), ("positive.tif", c.positive)] {
        match img {
            // 16 bits, as a scan always is: streamed in, never whole in
            // memory as a file (tiffw.rs).
            DynamicImage::ImageRgb16(px) => {
                z.start_file(name, big(crate::tiffw::size(px.width(), px.height())))?;
                crate::tiffw::write(&mut z, px.width(), px.height(), px.as_raw())
                    .with_context(|| format!("writing {name}"))?;
            }
            // Anything else (an 8-bit file's negative): small, made whole.
            _ => {
                let bytes = tiff(img)?;
                z.start_file(name, big(bytes.len() as u64))?;
                z.write_all(&bytes)?;
            }
        }
    }
    z.start_file("preview.jpg", stored)?;
    z.write_all(&preview)?;
    Ok(z.finish()?)
}

/// A TIFF in memory (the encoder needs to seek, a zip entry can't), for a
/// picture that isn't 16-bit RGB.
fn tiff(img: &DynamicImage) -> Result<Vec<u8>> {
    let mut out = Cursor::new(Vec::new());
    img.write_with_encoder(image::codecs::tiff::TiffEncoder::new(&mut out))
        .context("encoding the TIFF")?;
    Ok(out.into_inner())
}

/// The preview: the positive, 1024 px on its long side, as an 8-bit JPEG.
fn preview(positive: &DynamicImage) -> Result<Vec<u8>> {
    let small = positive.thumbnail(PREVIEW_SIDE, PREVIEW_SIDE).to_rgb8();
    let mut out = Cursor::new(Vec::new());
    DynamicImage::ImageRgb8(small)
        .write_with_encoder(image::codecs::jpeg::JpegEncoder::new_with_quality(
            &mut out, 88,
        ))
        .context("encoding the preview")?;
    Ok(out.into_inner())
}

/// Whether the file at `path` is a project, from its first bytes.
pub fn is_project_file(path: &Path) -> bool {
    let mut head = [0u8; 128];
    File::open(path)
        .and_then(|mut f| f.read(&mut head))
        .is_ok_and(|n| is_project(&head[..n]))
}

/// Read a project: its manifest, conversion and negative (the positive
/// and preview are left in the file; Open converts the negative).
pub fn read(path: &Path) -> Result<Project> {
    if !is_project_file(path) {
        bail!("{} is not a ScanRx project", path.display());
    }
    let f = File::open(path).with_context(|| format!("opening {}", path.display()))?;
    let mut z = ZipArchive::new(BufReader::new(f)).context("the project is damaged")?;
    if z.len() > MAX_ENTRIES {
        bail!("the project is damaged: too many entries");
    }
    let text = |z: &mut ZipArchive<_>, name: &str| -> Result<String> {
        String::from_utf8(entry(z, name, MAX_TEXT)?).map_err(|_| anyhow!("{name} is not text"))
    };
    let m: Manifest = toml::from_str(&text(&mut z, "project.toml")?).context("project.toml")?;
    if m.format != FORMAT {
        bail!("not a ScanRx project");
    }
    if m.version > VERSION {
        bail!(
            "made by a newer ScanRx (project version {}; this one reads up to {VERSION})",
            m.version
        );
    }
    let sidecar: Sidecar =
        toml::from_str(&text(&mut z, "conversion.toml")?).context("conversion.toml")?;
    let negative = entry(&mut z, "negative.tif", MAX_TIFF)?;
    Ok(Project {
        name: m.name,
        sidecar,
        negative,
    })
}

/// A project's preview alone, for thumbnails: a few hundred KB of what may
/// be a 200 MB file.
pub fn preview_of(path: &Path) -> Result<Vec<u8>> {
    let f = File::open(path)?;
    let mut z = ZipArchive::new(BufReader::new(f)).context("the project is damaged")?;
    entry(&mut z, "preview.jpg", MAX_PREVIEW)
}

/// One entry, at most `cap` bytes, however large the zip says it is.
fn entry<R: Read + Seek>(z: &mut ZipArchive<R>, name: &str, cap: u64) -> Result<Vec<u8>> {
    let f = z.by_name(name).map_err(|_| anyhow!("{name} is missing"))?;
    if f.size() > cap {
        bail!("{name} is too large");
    }
    let mut out = Vec::with_capacity(f.size() as usize);
    f.take(cap + 1)
        .read_to_end(&mut out)
        .with_context(|| format!("reading {name}"))?;
    if out.len() as u64 > cap {
        bail!("{name} is too large");
    }
    Ok(out)
}

/// Whether `bytes` start like a project: a zip whose first entry is the
/// uncompressed `mimetype` (glitchRx's check: the lengths are read, in
/// case another zip tool rewrote the file).
pub fn is_project(bytes: &[u8]) -> bool {
    let u16_at = |i: usize| {
        bytes
            .get(i..i + 2)
            .map(|b| u16::from_le_bytes([b[0], b[1]]) as usize)
    };
    let (Some(method), Some(name), Some(extra)) = (u16_at(8), u16_at(26), u16_at(28)) else {
        return false;
    };
    let data = 30 + name + extra;
    bytes.starts_with(b"PK\x03\x04")
        && method == 0
        && bytes.get(30..30 + name) == Some(b"mimetype")
        && bytes.get(data..data + MIMETYPE.len()) == Some(MIMETYPE.as_bytes())
}

/// Two orientations one after the other, as one: `a` (quarter turns
/// clockwise, then a flip), then `b`. A turn after a flip goes the other
/// way round.
pub fn compose(a: (u8, bool), b: (u8, bool)) -> (u8, bool) {
    let turns = (if a.1 { a.0 + 4 - b.0 % 4 } else { a.0 + b.0 }) % 4;
    (turns, a.1 ^ b.1)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::docs::orient;
    use crate::export::ScanInfo;

    fn sidecar() -> Sidecar {
        Sidecar {
            version: crate::export::SIDECAR_VERSION,
            scanrx: "test".into(),
            negative: Some("negative.tif".into()),
            made_from: None,
            scan: Some(ScanInfo {
                dpi: 3200,
                frame_mm: [1.0, 2.0, 36.0, 24.0],
                raw: "film unit".into(),
            }),
            turns: 1,
            flip: false,
            conversion: rx_film::Conversion::default(),
        }
    }

    fn picture(w: u32, h: u32, v: u16) -> DynamicImage {
        DynamicImage::ImageRgb16(image::ImageBuffer::from_fn(w, h, |x, y| {
            image::Rgb([v, (x * 300) as u16, (y * 300) as u16])
        }))
    }

    #[test]
    fn writes_and_reads_back() {
        let tmp = tempfile::tempdir().unwrap();
        let path = tmp.path().join("A-1-1.snrx");
        let (neg, pos) = (picture(30, 20, 9000), picture(30, 20, 40000));
        let car = sidecar();
        let c = Contents {
            name: "A-1-1",
            sidecar: &car,
            negative: &neg,
            positive: &pos,
        };
        write_new(&path, &c).unwrap();
        let bytes = std::fs::read(&path).unwrap();
        assert!(is_project(&bytes));
        // The mimetype sits at a fixed place, for file managers.
        assert_eq!(&bytes[38..38 + MIMETYPE.len()], MIMETYPE.as_bytes());

        let p = read(&path).unwrap();
        assert_eq!(p.name, "A-1-1");
        assert_eq!(p.sidecar.scan.map(|s| s.dpi), Some(3200));
        let back = image::load_from_memory(&p.negative).unwrap();
        assert_eq!(back.to_rgb16().into_raw(), neg.to_rgb16().into_raw());
        assert!(image::load_from_memory(&preview_of(&path).unwrap()).is_ok());

        // Never over a file, except by Save; nothing left behind.
        assert!(write_new(&path, &c).is_err());
        write_over(&path, &c).unwrap();
        let names: Vec<_> = std::fs::read_dir(tmp.path())
            .unwrap()
            .map(|e| e.unwrap().file_name().into_string().unwrap())
            .collect();
        assert_eq!(names, ["A-1-1.snrx"]);
    }

    #[test]
    fn other_zips_and_newer_projects_are_refused() {
        let tmp = tempfile::tempdir().unwrap();
        let path = tmp.path().join("x.snrx");
        let mut z = ZipWriter::new(File::create(&path).unwrap());
        z.start_file("readme.txt", SimpleFileOptions::default())
            .unwrap();
        z.write_all(b"hi").unwrap();
        z.finish().unwrap();
        assert!(read(&path).is_err());

        // A project from a later version.
        let mut z = ZipWriter::new(File::create(&path).unwrap());
        let stored = SimpleFileOptions::default().compression_method(CompressionMethod::Stored);
        z.start_file("mimetype", stored).unwrap();
        z.write_all(MIMETYPE.as_bytes()).unwrap();
        z.start_file("project.toml", stored).unwrap();
        z.write_all(b"format = \"scanrx-project\"\nversion = 9\nwriter = \"x\"\nname = \"x\"\n")
            .unwrap();
        z.finish().unwrap();
        let e = read(&path).err().unwrap().to_string();
        assert!(e.contains("newer"), "{e}");
    }

    #[test]
    fn orientations_compose() {
        let img = picture(5, 3, 1000);
        for a in 0..8u8 {
            for b in 0..8u8 {
                let (a, b) = ((a % 4, a >= 4), (b % 4, b >= 4));
                let twice = orient(orient(img.clone(), a.0, a.1), b.0, b.1);
                let (t, f) = compose(a, b);
                let once = orient(img.clone(), t, f);
                assert_eq!(
                    twice.to_rgb16().into_raw(),
                    once.to_rgb16().into_raw(),
                    "{a:?} then {b:?}"
                );
            }
        }
    }
}
