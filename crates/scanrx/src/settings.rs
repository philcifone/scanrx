//! `settings.toml` in the data folder (SPEC 3.3): the scanner's persistent
//! settings, the ones the hardware keys set. Versioned (invariant 4): a
//! file from an older version reads with defaults for what it lacks, and
//! a newer version's file is refused rather than misread.

use std::path::{Path, PathBuf};
use std::sync::Mutex;

use anyhow::{Context, Result, bail};
use serde::{Deserialize, Serialize};

/// This build's version of the file.
pub const VERSION: u32 = 1;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub version: u32,
    /// The film loaded: "color", "bw" or "slide".
    pub film: String,
    /// The resolution of a full scan.
    pub dpi: u32,
}

impl Default for Settings {
    fn default() -> Self {
        Settings {
            version: VERSION,
            film: "color".into(),
            dpi: 3200,
        }
    }
}

impl Settings {
    /// Only values the app offers.
    pub fn check(&self) -> Result<()> {
        if !["color", "bw", "slide"].contains(&self.film.as_str()) {
            bail!("film must be color, bw or slide");
        }
        if ![1600, 2400, 3200, 6400].contains(&self.dpi) {
            bail!("dpi must be 1600, 2400, 3200 or 6400");
        }
        Ok(())
    }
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
                s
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
        let text = toml::to_string(&s)?;
        let part = self.path.with_extension("toml.part");
        std::fs::write(&part, text)?;
        std::fs::rename(&part, &self.path)?;
        *self.current.lock().unwrap() = s.clone();
        Ok(s)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn missing_file_gives_defaults_and_saves_round_trip() {
        let tmp = tempfile::tempdir().unwrap();
        let store = Store::open(tmp.path()).unwrap();
        assert_eq!(*store.current.lock().unwrap(), Settings::default());
        store
            .save(Settings {
                film: "bw".into(),
                dpi: 2400,
                ..Default::default()
            })
            .unwrap();
        let again = Store::open(tmp.path()).unwrap();
        let s = again.current.lock().unwrap().clone();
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
        let s = Store::open(tmp.path())
            .unwrap()
            .current
            .lock()
            .unwrap()
            .clone();
        assert_eq!((s.film.as_str(), s.dpi), ("slide", 3200));
        std::fs::write(tmp.path().join("settings.toml"), "version = 99\n").unwrap();
        assert!(Store::open(tmp.path()).is_err());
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
    }
}
