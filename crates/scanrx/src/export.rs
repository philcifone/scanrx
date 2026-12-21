//! Writing scans (SPEC 6): which files a frame makes, writing them without
//! ever replacing a file (invariant 1), and the sidecar a project carries
//! (`conversion.toml`, project.rs).

use std::io::{BufWriter, Write};
use std::path::{Path, PathBuf};

use anyhow::{Context, Result, bail};
use image::DynamicImage;
use serde::{Deserialize, Serialize};

use rx_film::Conversion;

/// The sidecar's format version (invariant 4). Version 2: the conversion
/// as it ran (base and each channel's ends filled in), and no develop
/// table (the lab controls are in the conversion).
pub const SIDECAR_VERSION: u32 = 2;

/// What a scan writes for each frame.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Output {
    /// The project, `NAME.snrx` (project.rs): the negative, its conversion,
    /// the positive and a preview, in one file.
    Project,
    /// The positive alone, as a plain picture (TIFF, JPEG or both).
    Picture,
    Both,
}

impl Output {
    /// Settings' names; the older "as-is" and "positive" read as Project
    /// and Picture.
    pub fn parse(s: &str) -> Result<Output> {
        Ok(match s {
            "project" | "as-is" => Output::Project,
            "picture" | "positive" => Output::Picture,
            "both" => Output::Both,
            _ => bail!("output must be project, picture or both"),
        })
    }

    /// The files a frame named `name` makes, its pictures in `format`:
    /// `NAME.snrx`, and `NAME.tif` and/or `NAME.jpg`.
    pub fn files(self, name: &str, format: Format) -> Files {
        let project = Some(format!("{name}.{}", crate::project::EXTENSION));
        let pictures = format
            .extensions()
            .iter()
            .map(|ext| format!("{name}.{ext}"))
            .collect();
        match self {
            Output::Project => Files {
                project,
                pictures: vec![],
            },
            Output::Picture => Files {
                project: None,
                pictures,
            },
            Output::Both => Files { project, pictures },
        }
    }
}

/// The kind of file each picture is written as.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Format {
    /// 16 bits a channel: the archive copy.
    Tiff,
    /// 8 bits, quality 92: to look at and share.
    Jpeg,
    Both,
}

impl Format {
    pub fn parse(s: &str) -> Result<Format> {
        Ok(match s {
            "tiff" => Format::Tiff,
            "jpeg" => Format::Jpeg,
            "both" => Format::Both,
            _ => bail!("format must be tiff, jpeg or both"),
        })
    }

    fn extensions(self) -> &'static [&'static str] {
        match self {
            Format::Tiff => &["tif"],
            Format::Jpeg => &["jpg"],
            Format::Both => &["tif", "jpg"],
        }
    }
}

/// The file names one frame makes.
#[derive(Debug, Clone, PartialEq)]
pub struct Files {
    pub project: Option<String>,
    /// The positive as plain pictures.
    pub pictures: Vec<String>,
}

impl Files {
    pub fn all(&self) -> impl Iterator<Item = &String> {
        self.project.iter().chain(&self.pictures)
    }
}

/// A name a file may take: not empty (unless `may_be_empty`, for a
/// prefix), no folders, not hidden, nothing unprintable.
pub fn check_name(name: &str, may_be_empty: bool) -> Result<()> {
    if name.is_empty() {
        if may_be_empty {
            return Ok(());
        }
        bail!("a name is empty");
    }
    if name.len() > 200 {
        bail!("{name:?} is too long");
    }
    if name.starts_with('.') {
        bail!("{name:?} would be hidden (it starts with a dot)");
    }
    if name
        .chars()
        .any(|c| c == '/' || c == '\\' || c.is_control())
    {
        bail!("{name:?} has a character a file name can't");
    }
    Ok(())
}

/// The files of `names` (with `output` and `format`) that are already in
/// `folder`, or that two frames would both make.
pub fn conflicts(folder: &Path, names: &[String], output: Output, format: Format) -> Vec<String> {
    let mut seen = std::collections::HashSet::new();
    let mut taken = Vec::new();
    for name in names {
        for f in output.files(name, format).all() {
            if !seen.insert(f.clone()) || folder.join(f).exists() {
                taken.push(f.clone());
            }
        }
    }
    taken
}

/// Write a new file at `path` from `write`, never replacing one: written
/// whole under a hidden name first, then linked into place, which fails if
/// the name has been taken meanwhile.
pub(crate) fn write_new(
    path: &Path,
    write: impl FnOnce(&mut BufWriter<std::fs::File>) -> Result<()>,
) -> Result<()> {
    let dir = path.parent().context("no folder")?;
    let name = path.file_name().context("no name")?.to_string_lossy();
    let part: PathBuf = dir.join(format!(".{name}.part-{}", std::process::id()));
    let file = std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&part)
        .with_context(|| format!("writing {}", part.display()))?;
    let result = (|| {
        let mut w = BufWriter::new(file);
        write(&mut w)?;
        w.flush()?;
        w.get_ref().sync_all()?;
        std::fs::hard_link(&part, path).map_err(|e| {
            if e.kind() == std::io::ErrorKind::AlreadyExists {
                anyhow::anyhow!("{} already exists; it was left as it was", path.display())
            } else {
                anyhow::anyhow!("writing {}: {e}", path.display())
            }
        })
    })();
    let _ = std::fs::remove_file(&part);
    result
}

/// Write a 16-bit TIFF.
pub fn write_tiff(path: &Path, img: &DynamicImage) -> Result<()> {
    write_new(path, |w| {
        img.write_with_encoder(image::codecs::tiff::TiffEncoder::new(w))
            .context("encoding the TIFF")
    })
}

/// Write a picture as the file its name says: a 16-bit TIFF, or an 8-bit
/// JPEG at quality 92. A gray picture stays gray (one channel). With
/// `dpi`, the file says its resolution (the TIFF's XResolution, the JPEG's
/// JFIF density), so a page opened again sizes right in a PDF.
pub fn write_picture(path: &Path, img: &DynamicImage, dpi: Option<u32>) -> Result<()> {
    if path.extension().is_some_and(|e| e == "jpg") {
        write_new(path, |w| {
            let eight = if img.color().has_color() {
                DynamicImage::ImageRgb8(img.to_rgb8())
            } else {
                DynamicImage::ImageLuma8(img.to_luma8())
            };
            let mut enc = image::codecs::jpeg::JpegEncoder::new_with_quality(w, 92);
            if let Some(d) = dpi.and_then(|d| u16::try_from(d).ok()) {
                enc.set_pixel_density(image::codecs::jpeg::PixelDensity::dpi(d));
            }
            eight.write_with_encoder(enc).context("encoding the JPEG")
        })
    } else {
        match dpi {
            Some(d) => write_tiff_at(path, img, d),
            None => write_tiff(path, img),
        }
    }
}

/// A 16-bit TIFF of `img` (gray stays gray) saying its resolution: the
/// `tiff` crate's encoder, as `image` uses it (baseline, uncompressed),
/// with ResolutionUnit inch and XResolution and YResolution `dpi`.
fn write_tiff_at(path: &Path, img: &DynamicImage, dpi: u32) -> Result<()> {
    use tiff::encoder::{Rational, TiffEncoder, colortype};
    use tiff::tags::ResolutionUnit;
    let (w, h) = (img.width(), img.height());
    let at = Rational { n: dpi, d: 1 };
    write_new(path, |out| {
        let mut enc = TiffEncoder::new(out).context("encoding the TIFF")?;
        if img.color().has_color() {
            let px = img.to_rgb16();
            let mut page = enc.new_image::<colortype::RGB16>(w, h)?;
            page.resolution(ResolutionUnit::Inch, at);
            page.write_data(px.as_raw())?;
        } else {
            let px = img.to_luma16();
            let mut page = enc.new_image::<colortype::Gray16>(w, h)?;
            page.resolution(ResolutionUnit::Inch, at);
            page.write_data(px.as_raw())?;
        }
        Ok(())
    })
}

/// What one frame makes, to write as `files` says.
pub struct Made<'a> {
    pub name: &'a str,
    pub sidecar: &'a Sidecar,
    pub positive: &'a DynamicImage,
    /// The negative, the same way up as the positive: made only for a
    /// project, from the frame's pixels handed over (never copied: a big
    /// frame is GBs).
    pub negative: Box<dyn FnOnce() -> DynamicImage + 'a>,
}

/// Write a frame's files into `folder`: its pictures, then its project,
/// each new (never replacing one); `done` hears each file's name once it
/// is written.
pub fn write_frame(
    folder: &Path,
    files: &Files,
    made: Made,
    done: &mut dyn FnMut(&str),
) -> Result<()> {
    for f in &files.pictures {
        // A scan's pictures say the resolution they were scanned at.
        let dpi = made.sidecar.scan.as_ref().map(|s| s.dpi);
        write_picture(&folder.join(f), made.positive, dpi)?;
        done(f);
    }
    if let Some(f) = &files.project {
        let negative = (made.negative)();
        crate::project::write_new(
            &folder.join(f),
            &crate::project::Contents {
                name: made.name,
                sidecar: made.sidecar,
                negative: &negative,
                positive: made.positive,
            },
        )?;
        done(f);
    }
    Ok(())
}

/// A project's `conversion.toml`: how its positive was made, so it can be
/// made again from the negative.
#[derive(Serialize, Deserialize)]
pub struct Sidecar {
    pub version: u32,
    /// The ScanRx that wrote it.
    pub scanrx: String,
    /// The negative it was made from: `negative.tif`, in the project.
    pub negative: Option<String>,
    /// For a project made from an opened file: that file's name (SPEC 6.1).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub made_from: Option<String>,
    /// For a scan: how it was scanned. None for an opened file.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub scan: Option<ScanInfo>,
    /// How the negative inside was turned from the scan: quarter turns
    /// clockwise, then a left-right flip. The positive is the same way up.
    pub turns: u8,
    pub flip: bool,
    /// Resolved: the film base and each channel's ends it used.
    pub conversion: Conversion,
}

#[derive(Clone, Serialize, Deserialize)]
pub struct ScanInfo {
    pub dpi: u32,
    /// The frame on the scanner's glass, in millimeters: left, top, width,
    /// height (the glass's own orientation: strips run down).
    pub frame_mm: [f64; 4],
    /// The film unit's film type setting: always Positive Film (nothing
    /// inverted by the scanner), at gamma 1.0 with an identity matrix.
    pub raw: String,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_output_names_its_files() {
        let f = Output::Project.files("MB1068-4-1", Format::Tiff);
        assert_eq!(f.all().collect::<Vec<_>>(), ["MB1068-4-1.snrx"]);
        let f = Output::Picture.files("C12-1-1", Format::Jpeg);
        assert_eq!(f.all().collect::<Vec<_>>(), ["C12-1-1.jpg"]);
        let f = Output::Both.files("B7-2-3", Format::Both);
        assert_eq!(
            f.all().collect::<Vec<_>>(),
            ["B7-2-3.snrx", "B7-2-3.tif", "B7-2-3.jpg"]
        );
        // Older settings' names.
        assert_eq!(Output::parse("as-is").unwrap(), Output::Project);
        assert_eq!(Output::parse("positive").unwrap(), Output::Picture);
    }

    #[test]
    fn names_are_checked() {
        assert!(check_name("MB1068-4-1", false).is_ok());
        assert!(check_name("", false).is_err());
        assert!(check_name("", true).is_ok());
        assert!(check_name("a/b", false).is_err());
        assert!(check_name(".hidden", false).is_err());
    }

    #[test]
    fn never_replaces_a_file() {
        let tmp = tempfile::tempdir().unwrap();
        let path = tmp.path().join("x.tif");
        let one =
            DynamicImage::ImageRgb16(image::ImageBuffer::from_pixel(2, 2, image::Rgb([1u16; 3])));
        let two =
            DynamicImage::ImageRgb16(image::ImageBuffer::from_pixel(2, 2, image::Rgb([2u16; 3])));
        write_tiff(&path, &one).unwrap();
        let err = write_tiff(&path, &two).unwrap_err();
        assert!(err.to_string().contains("already exists"), "{err}");
        assert_eq!(
            image::open(&path).unwrap().to_rgb16().into_raw(),
            [1u16; 12]
        );
        // No hidden part file is left behind.
        assert_eq!(std::fs::read_dir(tmp.path()).unwrap().count(), 1);
    }

    #[test]
    fn conflicts_are_found_on_disk_and_between_frames() {
        let tmp = tempfile::tempdir().unwrap();
        std::fs::write(tmp.path().join("A-1-1.snrx"), b"").unwrap();
        let names = [
            "A-1-1".to_string(),
            "A-1-2".to_string(),
            "A-1-2".to_string(),
        ];
        let taken = conflicts(tmp.path(), &names, Output::Both, Format::Tiff);
        assert!(taken.contains(&"A-1-1.snrx".to_string()));
        assert!(taken.contains(&"A-1-2.tif".to_string()));
        assert!(!taken.contains(&"A-1-1.tif".to_string()));
    }

    #[test]
    fn writes_a_16_bit_tiff() {
        let tmp = tempfile::tempdir().unwrap();
        let path = tmp.path().join("f.tif");
        let img = DynamicImage::ImageRgb16(image::ImageBuffer::from_pixel(
            4,
            3,
            image::Rgb([1000u16, 2000, 3000]),
        ));
        write_tiff(&path, &img).unwrap();
        let back = image::open(&path).unwrap();
        assert_eq!(back.color(), image::ColorType::Rgb16);
        assert_eq!(back.to_rgb16().get_pixel(1, 1).0, [1000, 2000, 3000]);
    }

    #[test]
    fn writes_a_jpeg_by_its_name() {
        let tmp = tempfile::tempdir().unwrap();
        let path = tmp.path().join("f.jpg");
        let img = DynamicImage::ImageRgb16(image::ImageBuffer::from_pixel(
            8,
            8,
            image::Rgb([65535u16, 32768, 0]),
        ));
        write_picture(&path, &img, None).unwrap();
        let back = image::open(&path).unwrap();
        assert_eq!(back.color(), image::ColorType::Rgb8);
        let [r, g, b] = back.to_rgb8().get_pixel(4, 4).0;
        assert!(r > 245 && (120..136).contains(&g) && b < 10, "{r} {g} {b}");
    }
}
