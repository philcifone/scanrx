//! Writing scans (SPEC 6): which files a frame makes, writing them without
//! ever replacing a file (invariant 1), and the sidecar a positive carries.

use std::io::{BufWriter, Write};
use std::path::{Path, PathBuf};

use anyhow::{Context, Result, bail};
use image::DynamicImage;
use serde::Serialize;

use rx_film::Conversion;

/// The sidecar's format version (invariant 4). Version 2: the conversion
/// as it ran (base and each channel's ends filled in), and no develop
/// table (the lab controls are in the conversion).
pub const SIDECAR_VERSION: u32 = 2;

/// What a scan writes for each frame.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Output {
    /// The negative as scanned: linear, 16 bits.
    AsIs,
    /// The converted positive, sRGB 16 bits, with its sidecar.
    Positive,
    Both,
}

impl Output {
    pub fn parse(s: &str) -> Result<Output> {
        Ok(match s {
            "as-is" => Output::AsIs,
            "positive" => Output::Positive,
            "both" => Output::Both,
            _ => bail!("output must be as-is, positive or both"),
        })
    }

    /// The files a frame named `name` makes in `format`: the negative,
    /// the positive, the sidecar, as each applies. With As is alone, the
    /// negative takes the plain name; with Both, the positive does and the
    /// negative gets "-negative". Each picture is a .tif, a .jpg, or both.
    pub fn files(self, name: &str, format: Format) -> Files {
        let pics = |stem: &str| -> Vec<String> {
            format
                .extensions()
                .iter()
                .map(|ext| format!("{stem}.{ext}"))
                .collect()
        };
        let side = Some(format!("{name}.scanrx.toml"));
        match self {
            Output::AsIs => Files {
                negative: pics(name),
                positive: vec![],
                sidecar: None,
            },
            Output::Positive => Files {
                negative: vec![],
                positive: pics(name),
                sidecar: side,
            },
            Output::Both => Files {
                negative: pics(&format!("{name}-negative")),
                positive: pics(name),
                sidecar: side,
            },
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
    pub negative: Vec<String>,
    pub positive: Vec<String>,
    pub sidecar: Option<String>,
}

impl Files {
    pub fn all(&self) -> impl Iterator<Item = &String> {
        self.negative
            .iter()
            .chain(&self.positive)
            .chain(&self.sidecar)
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
fn write_new(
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
/// JPEG at quality 92.
pub fn write_picture(path: &Path, img: &DynamicImage) -> Result<()> {
    if path.extension().is_some_and(|e| e == "jpg") {
        write_new(path, |w| {
            let rgb = DynamicImage::ImageRgb8(img.to_rgb8());
            rgb.write_with_encoder(image::codecs::jpeg::JpegEncoder::new_with_quality(w, 92))
                .context("encoding the JPEG")
        })
    } else {
        write_tiff(path, img)
    }
}

/// Write a text file.
pub fn write_text(path: &Path, text: &str) -> Result<()> {
    write_new(path, |w| Ok(w.write_all(text.as_bytes())?))
}

/// `NAME.scanrx.toml`: how a positive was made, so it can be made again
/// from the negative.
#[derive(Serialize)]
pub struct Sidecar {
    pub version: u32,
    /// The ScanRx that wrote it.
    pub scanrx: String,
    /// The negative it was made from, when one was written beside it.
    pub negative: Option<String>,
    pub scan: ScanInfo,
    /// Quarter turns clockwise, then a left-right flip.
    pub turns: u8,
    pub flip: bool,
    /// Resolved: the film base and each channel's ends it used.
    pub conversion: Conversion,
}

#[derive(Serialize)]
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
        let f = Output::Both.files("MB1068-4-1", Format::Tiff);
        assert_eq!(f.positive, ["MB1068-4-1.tif"]);
        assert_eq!(f.negative, ["MB1068-4-1-negative.tif"]);
        assert_eq!(f.sidecar.as_deref(), Some("MB1068-4-1.scanrx.toml"));
        let f = Output::AsIs.files("C12-1-1", Format::Tiff);
        assert_eq!(f.all().collect::<Vec<_>>(), ["C12-1-1.tif"]);
        let f = Output::AsIs.files("C12-1-1", Format::Jpeg);
        assert_eq!(f.all().collect::<Vec<_>>(), ["C12-1-1.jpg"]);
        let f = Output::Both.files("B7-2-3", Format::Both);
        assert_eq!(
            f.all().collect::<Vec<_>>(),
            [
                "B7-2-3-negative.tif",
                "B7-2-3-negative.jpg",
                "B7-2-3.tif",
                "B7-2-3.jpg",
                "B7-2-3.scanrx.toml"
            ]
        );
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
        let path = tmp.path().join("x.txt");
        write_text(&path, "first").unwrap();
        let err = write_text(&path, "second").unwrap_err();
        assert!(err.to_string().contains("already exists"), "{err}");
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "first");
        // No hidden part file is left behind.
        assert_eq!(std::fs::read_dir(tmp.path()).unwrap().count(), 1);
    }

    #[test]
    fn conflicts_are_found_on_disk_and_between_frames() {
        let tmp = tempfile::tempdir().unwrap();
        std::fs::write(tmp.path().join("A-1-1-negative.tif"), b"").unwrap();
        let names = [
            "A-1-1".to_string(),
            "A-1-2".to_string(),
            "A-1-2".to_string(),
        ];
        let taken = conflicts(tmp.path(), &names, Output::Both, Format::Tiff);
        assert!(taken.contains(&"A-1-1-negative.tif".to_string()));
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
        write_picture(&path, &img).unwrap();
        let back = image::open(&path).unwrap();
        assert_eq!(back.color(), image::ColorType::Rgb8);
        let [r, g, b] = back.to_rgb8().get_pixel(4, 4).0;
        assert!(r > 245 && (120..136).contains(&g) && b < 10, "{r} {g} {b}");
    }
}
