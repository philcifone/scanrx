//! `settings.toml` in the data folder (SPEC 3.3): the scanner's persistent
//! settings (the hardware keys), and Scan's: the folder, the output, and
//! naming (the prefix, the sheet's strips and frames, the next strip). Versioned (invariant 4): a
//! file from an older version reads with defaults for what it lacks, and
//! a newer version's file is refused rather than misread.

use crate::sync::Grab;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

use anyhow::{Context, Result, bail};
use serde::{Deserialize, Serialize};

use crate::frames::Format;

/// This build's version of the file.
pub const VERSION: u32 = 1;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub version: u32,
    /// The film loaded: "color", "bw" or "slide".
    pub film: String,
    /// The film's format, for frame finding and Ratio: "35mm", "645",
    /// "6x6", "6x7", "6x8", "6x9" or "4x5".
    pub film_format: Format,
    /// The resolution of a full scan.
    pub dpi: u32,
    /// What a scan writes: "project" (`NAME.snrx`), "picture" (the positive
    /// alone) or "both".
    pub output: String,
    /// What each picture is written as: "tiff" (16 bits), "jpeg" or "both".
    pub format: String,
    /// Where Scan writes, as the browse listing gives paths; None until
    /// one is chosen.
    pub folder: Option<String>,
    /// The name before the strip and frame numbers: MB1068.
    pub prefix: String,
    /// The sheet's strips and frames, as ranges: "1-7", "1-5".
    pub strips: String,
    pub frames: String,
    /// The sheet strip the next holder's first strip takes.
    pub next_strip: u32,
    /// Find frames by themselves, after a preview and as a file opens;
    /// off, the holder starts with no boxes and a file opens whole.
    pub auto_find: bool,
    /// Document mode (SPEC 4.2): the scanner's page shows the flatbed's
    /// glass, not the film holder.
    pub document: bool,
    /// A page's tone: "color" or "gray".
    pub page_tone: String,
    /// Paper white: each page balanced to its own paper.
    pub page_paper: bool,
    /// A page's resolution, one of the profile's page resolutions.
    pub page_dpi: u32,
    /// What a page is written as: "tiff", "jpeg" or "both".
    pub page_format: String,
    /// A page's name before its number: letter, as letter-3.
    pub page_prefix: String,
    /// The number the next page takes.
    pub page_next: u32,
    /// The desktop app's server listens on the network, not only on this
    /// computer (`serve --desktop`). Changed only from the app's own window
    /// (`set_open`); a page's save keeps what is there.
    pub open_to_other_devices: bool,
}

impl Default for Settings {
    fn default() -> Self {
        Settings {
            version: VERSION,
            film: "color".into(),
            film_format: Format::default(),
            dpi: crate::profile::ACTIVE.default_dpi,
            output: "project".into(),
            format: "tiff".into(),
            folder: None,
            prefix: String::new(),
            // A 35 mm sleeve page: 7 strips of 5 frames.
            strips: "1-7".into(),
            frames: "1-5".into(),
            next_strip: 1,
            auto_find: true,
            document: false,
            page_tone: "color".into(),
            page_paper: false,
            page_dpi: crate::profile::ACTIVE.page_default_dpi,
            // JPEG: a page is to read and share, and goes into a PDF as
            // it is.
            page_format: "jpeg".into(),
            page_prefix: "page".into(),
            page_next: 1,
            open_to_other_devices: false,
        }
    }
}

impl Settings {
    /// Older names in a file of this version: Output's "as-is" (the
    /// negative) is in every project now, and "positive" is the picture.
    /// A resolution the profile no longer offers (1200 dpi pages, taken
    /// out for bug A) becomes the default: kept, it would refuse every
    /// later save.
    fn upgrade(mut self) -> Settings {
        self.output = match self.output.as_str() {
            "as-is" => "project".into(),
            "positive" => "picture".into(),
            _ => self.output,
        };
        let profile = crate::profile::ACTIVE;
        if !profile.dpis.contains(&self.dpi) {
            self.dpi = profile.default_dpi;
        }
        if !profile.page_dpis.contains(&self.page_dpi) {
            self.page_dpi = profile.page_default_dpi;
        }
        self
    }

    /// Only values the app offers.
    pub fn check(&self) -> Result<()> {
        if !["color", "bw", "slide"].contains(&self.film.as_str()) {
            bail!("film must be color, bw or slide");
        }
        let dpis = crate::profile::ACTIVE.dpis;
        if !dpis.contains(&self.dpi) {
            bail!("dpi must be one of {dpis:?}");
        }
        if !["project", "picture", "both"].contains(&self.output.as_str()) {
            bail!("output must be project, picture or both");
        }
        if !["tiff", "jpeg", "both"].contains(&self.format.as_str()) {
            bail!("format must be tiff, jpeg or both");
        }
        range(&self.strips).map_err(|e| anyhow::anyhow!("strips: {e}"))?;
        range(&self.frames).map_err(|e| anyhow::anyhow!("frames: {e}"))?;
        crate::export::check_name(&self.prefix, true)?;
        if !["color", "gray"].contains(&self.page_tone.as_str()) {
            bail!("page_tone must be color or gray");
        }
        let page_dpis = crate::profile::ACTIVE.page_dpis;
        if !page_dpis.contains(&self.page_dpi) {
            bail!("page_dpi must be one of {page_dpis:?}");
        }
        if !["tiff", "jpeg", "both"].contains(&self.page_format.as_str()) {
            bail!("page_format must be tiff, jpeg or both");
        }
        crate::export::check_name(&self.page_prefix, true)?;
        if self.page_next == 0 {
            bail!("page numbers start at 1");
        }
        Ok(())
    }
}

/// "1-7" as (1, 7); "3" as (3, 3). Numbers from 1, the first no more than
/// the last.
pub fn range(text: &str) -> Result<(u32, u32)> {
    let num = |t: &str| -> Result<u32> {
        let n: u32 = t
            .trim()
            .parse()
            .map_err(|_| anyhow::anyhow!("{text:?} is not a range like 1-7"))?;
        if n == 0 {
            bail!("ranges start at 1");
        }
        Ok(n)
    };
    let (a, b) = match text.split_once('-') {
        Some((a, b)) => (num(a)?, num(b)?),
        None => (num(text)?, num(text)?),
    };
    if a > b {
        bail!("{text:?} runs backwards");
    }
    Ok((a, b))
}

/// The settings and where they're kept.
pub struct Store {
    path: PathBuf,
    pub current: Mutex<Settings>,
}

impl Store {
    /// Read `settings.toml` from the data folder; defaults when missing.
    pub fn open(data: &Path) -> Result<Store> {
        let path = data.join("settings.toml");
        let current = match std::fs::read_to_string(&path) {
            Ok(text) => {
                let s: Settings =
                    toml::from_str(&text).with_context(|| format!("reading {}", path.display()))?;
                if s.version > VERSION {
                    bail!(
                        "{} is from a newer ScanRx (version {}); this one reads up to {VERSION}",
                        path.display(),
                        s.version
                    );
                }
                s.upgrade()
            }
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Settings::default(),
            Err(e) => return Err(e).with_context(|| format!("reading {}", path.display())),
        };
        Ok(Store {
            path,
            current: Mutex::new(current),
        })
    }

    /// Check, keep and write new settings (whole, then renamed into place).
    pub fn save(&self, mut s: Settings) -> Result<Settings> {
        s.check()?;
        s.version = VERSION;
        // Not the page's to change: only the desktop window may open the
        // server to the network (`set_open`).
        s.open_to_other_devices = self.current.grab().open_to_other_devices;
        self.write(s)
    }

    /// Open to other devices, from the desktop app's window.
    pub fn set_open(&self, open: bool) -> Result<Settings> {
        let mut s = self.current.grab().clone();
        s.open_to_other_devices = open;
        self.write(s)
    }

    /// Write `s` whole, renamed into place, and keep it.
    fn write(&self, s: Settings) -> Result<Settings> {
        let text = toml::to_string(&s)?;
        let part = self.path.with_extension("toml.part");
        std::fs::write(&part, text)?;
        std::fs::rename(&part, &self.path)?;
        *self.current.grab() = s.clone();
        Ok(s)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_page_never_changes_open_to_other_devices() {
        let tmp = tempfile::tempdir().unwrap();
        let store = Store::open(tmp.path()).unwrap();
        store.set_open(true).unwrap();
        // The page saves what it was given, which may be stale or forged.
        let saved = store
            .save(Settings {
                open_to_other_devices: false,
                ..Settings::default()
            })
            .unwrap();
        assert!(saved.open_to_other_devices);
        assert!(
            Store::open(tmp.path())
                .unwrap()
                .current
                .grab()
                .open_to_other_devices
        );
    }

    #[test]
    fn missing_file_gives_defaults_and_saves_round_trip() {
        let tmp = tempfile::tempdir().unwrap();
        let store = Store::open(tmp.path()).unwrap();
        assert_eq!(*store.current.grab(), Settings::default());
        store
            .save(Settings {
                film: "bw".into(),
                dpi: 2400,
                ..Default::default()
            })
            .unwrap();
        let again = Store::open(tmp.path()).unwrap();
        let s = again.current.grab().clone();
        assert_eq!((s.film.as_str(), s.dpi), ("bw", 2400));
    }

    #[test]
    fn older_files_read_and_newer_are_refused() {
        let tmp = tempfile::tempdir().unwrap();
        std::fs::write(
            tmp.path().join("settings.toml"),
            "version = 1\nfilm = \"slide\"\n",
        )
        .unwrap();
        let s = Store::open(tmp.path()).unwrap().current.grab().clone();
        assert_eq!((s.film.as_str(), s.dpi), ("slide", 3200));
        // A file from before Auto finds frames, as before.
        assert!(s.auto_find);
        std::fs::write(tmp.path().join("settings.toml"), "version = 99\n").unwrap();
        assert!(Store::open(tmp.path()).is_err());
    }

    #[test]
    fn a_resolution_no_longer_offered_becomes_the_default() {
        let tmp = tempfile::tempdir().unwrap();
        // Saved when 1200 dpi pages were offered.
        std::fs::write(
            tmp.path().join("settings.toml"),
            format!("version = {VERSION}\npage_dpi = 1200\n"),
        )
        .unwrap();
        let store = Store::open(tmp.path()).unwrap();
        let s = store.current.grab().clone();
        assert_eq!(s.page_dpi, crate::profile::ACTIVE.page_default_dpi);
        // And the next save goes through.
        store.save(s).unwrap();
    }

    #[test]
    fn ranges_read() {
        assert_eq!(range("1-7").unwrap(), (1, 7));
        assert_eq!(range(" 2 - 5 ").unwrap(), (2, 5));
        assert_eq!(range("3").unwrap(), (3, 3));
        assert!(range("7-1").is_err());
        assert!(range("0-4").is_err());
        assert!(range("a").is_err());
    }

    #[test]
    fn only_offered_values_save() {
        let tmp = tempfile::tempdir().unwrap();
        let store = Store::open(tmp.path()).unwrap();
        assert!(
            store
                .save(Settings {
                    dpi: 1234,
                    ..Default::default()
                })
                .is_err()
        );
        assert!(
            store
                .save(Settings {
                    film: "x".into(),
                    ..Default::default()
                })
                .is_err()
        );
        // Document mode's: the page's resolutions, tones and files only,
        // and page numbers from 1.
        let bad = [
            Settings {
                page_dpi: 300,
                ..Default::default()
            },
            Settings {
                page_tone: "sepia".into(),
                ..Default::default()
            },
            Settings {
                page_format: "png".into(),
                ..Default::default()
            },
            Settings {
                page_next: 0,
                ..Default::default()
            },
            Settings {
                page_prefix: "a/b".into(),
                ..Default::default()
            },
        ];
        for s in bad {
            assert!(store.save(s).is_err());
        }
        let ok = store
            .save(Settings {
                document: true,
                page_tone: "gray".into(),
                page_dpi: 200,
                page_next: 7,
                ..Default::default()
            })
            .unwrap();
        assert!(ok.document);
        // Read back from the file.
        assert_eq!(Store::open(tmp.path()).unwrap().current.grab().page_next, 7);
    }
}
