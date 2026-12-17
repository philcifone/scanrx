//! Browsing the server's folders for Open (and, in slice 3, the export
//! folder picker). Copied from glitchRx's `crates/glitchrx-serve/src/browse.rs`
//! (its `Places`, itself from photoRx): read that before changing this.
//!
//! The browser may go anywhere under a **place**: the server user's home,
//! for now. Paths from the browser are relative to home (`Pictures/scans`),
//! or in full for another place. Each is resolved with `canonicalize`,
//! which follows symlinks and removes `..`, and the result must still lie
//! inside a place. That one check covers `../../etc/passwd`, absolute paths
//! and symlinks pointing outside.

use std::fs;
use std::path::{Path, PathBuf};

use serde::Serialize;

/// File extensions Open offers (case-insensitive): what `image` decodes at
/// up to 16 bits a sample, and ScanRx projects.
const OPENABLE: &[&str] = &["tif", "tiff", "png", "jpg", "jpeg", "snrx"];

/// Whether Open offers this file, by its extension.
pub fn is_openable(path: &Path) -> bool {
    path.extension()
        .map(|e| e.to_string_lossy().to_ascii_lowercase())
        .is_some_and(|e| OPENABLE.contains(&e.as_str()))
}

#[derive(Debug, Serialize)]
pub struct Entry {
    pub name: String,
    /// The browser's form of its path (see [`Places::wire`]).
    pub path: String,
    pub size: u64,
    /// When it last changed, in seconds since 1970: with the size, what a
    /// thumbnail's address carries, so a changed file gets a new one.
    pub modified: u64,
}

/// One folder: its folders and, for Open, the files it can open.
#[derive(Debug, Serialize)]
pub struct Listing {
    /// This folder: relative to home (`""` for home itself), or in full in
    /// another place.
    pub path: String,
    /// How it reads to a person: `~/Pictures`.
    pub shown: String,
    /// The folder above, or `None` at the top of a place.
    pub parent: Option<String>,
    pub dirs: Vec<Entry>,
    pub files: Vec<Entry>,
}

/// Why a path was refused.
#[derive(Debug)]
pub enum BrowseError {
    /// Missing, unreadable, or outside every place (the browser is not told
    /// which, so it cannot probe for files outside).
    NotFound,
    Io(String),
}

/// Where the browser may go.
#[derive(Debug, Clone, Default)]
pub struct Places {
    /// Canonical home.
    pub home: Option<PathBuf>,
}

impl Places {
    /// The server user's home, from `$HOME`.
    pub fn from_env() -> Places {
        Places {
            home: std::env::var_os("HOME").and_then(|h| PathBuf::from(h).canonicalize().ok()),
        }
    }

    /// A browser path to a canonical path inside a place; `NotFound` when
    /// it is missing or outside.
    pub fn resolve(&self, path: &str) -> Result<PathBuf, BrowseError> {
        let home = self.home.as_deref().ok_or(BrowseError::NotFound)?;
        let joined = if path.starts_with('/') {
            PathBuf::from(path)
        } else if path.is_empty() {
            home.to_path_buf()
        } else {
            home.join(path)
        };
        let real = joined.canonicalize().map_err(|_| BrowseError::NotFound)?;
        if real.starts_with(home) {
            Ok(real)
        } else {
            Err(BrowseError::NotFound)
        }
    }

    /// The browser's form of a canonical path inside a place: relative to
    /// home, with `/`.
    pub fn wire(&self, real: &Path) -> Option<String> {
        let home = self.home.as_deref()?;
        let rel = real.strip_prefix(home).ok()?;
        Some(
            rel.components()
                .map(|c| c.as_os_str().to_string_lossy())
                .collect::<Vec<_>>()
                .join("/"),
        )
    }

    /// How a folder reads to a person: `~/Pictures` under home.
    pub fn shown(&self, real: &Path) -> String {
        match self.wire(real) {
            Some(rel) if rel.is_empty() => "~".to_string(),
            Some(rel) => format!("~/{rel}"),
            None => real.display().to_string(),
        }
    }

    /// List a folder: its folders, and the files Open offers when `files`.
    /// Hidden entries (dot names) are skipped, and so are links leading
    /// outside the place.
    pub fn list(&self, path: &str, files: bool) -> Result<Listing, BrowseError> {
        let dir = self.resolve(path)?;
        if !dir.is_dir() {
            return Err(BrowseError::NotFound);
        }
        let home = self.home.as_deref().ok_or(BrowseError::NotFound)?;
        let mut dirs = Vec::new();
        let mut found = Vec::new();
        for entry in fs::read_dir(&dir).map_err(|e| BrowseError::Io(e.to_string()))? {
            let Ok(entry) = entry else { continue };
            let name = entry.file_name().to_string_lossy().into_owned();
            if name.starts_with('.') {
                continue;
            }
            let Ok(real) = entry.path().canonicalize() else {
                continue;
            };
            if !real.starts_with(home) {
                continue;
            }
            let Ok(meta) = fs::metadata(&real) else {
                continue;
            };
            let Some(wire) = self.wire(&dir.join(&name)) else {
                continue;
            };
            let item = Entry {
                name,
                path: wire,
                size: meta.len(),
                modified: meta
                    .modified()
                    .ok()
                    .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
                    .map_or(0, |d| d.as_secs()),
            };
            if meta.is_dir() {
                dirs.push(item);
            } else if files && meta.is_file() && is_openable(&real) {
                found.push(item);
            }
        }
        let by_name = |a: &Entry, b: &Entry| {
            a.name
                .to_lowercase()
                .cmp(&b.name.to_lowercase())
                .then(a.name.cmp(&b.name))
        };
        dirs.sort_by(by_name);
        found.sort_by(by_name);
        let parent = (dir != home)
            .then(|| dir.parent().and_then(|p| self.wire(p)))
            .flatten();
        Ok(Listing {
            path: self.wire(&dir).ok_or(BrowseError::NotFound)?,
            shown: self.shown(&dir),
            parent,
            dirs,
            files: found,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn places(home: &Path) -> Places {
        Places {
            home: Some(home.canonicalize().unwrap()),
        }
    }

    #[test]
    fn confined_to_home() {
        let tmp = tempfile::tempdir().unwrap();
        let home = tmp.path().join("home");
        fs::create_dir_all(home.join("scans")).unwrap();
        fs::write(tmp.path().join("secret.tif"), b"x").unwrap();
        let p = places(&home);
        assert!(p.resolve("scans").is_ok());
        assert!(matches!(
            p.resolve("../secret.tif"),
            Err(BrowseError::NotFound)
        ));
        assert!(matches!(
            p.resolve(&tmp.path().join("secret.tif").to_string_lossy()),
            Err(BrowseError::NotFound)
        ));
        // A link out of home is neither followed nor listed.
        std::os::unix::fs::symlink(tmp.path(), home.join("out")).unwrap();
        assert!(matches!(
            p.resolve("out/secret.tif"),
            Err(BrowseError::NotFound)
        ));
        assert!(
            p.list("", true)
                .unwrap()
                .dirs
                .iter()
                .all(|d| d.name != "out")
        );
    }

    #[test]
    fn lists_folders_and_openable_files() {
        let tmp = tempfile::tempdir().unwrap();
        let home = tmp.path();
        fs::create_dir(home.join("B")).unwrap();
        fs::create_dir(home.join("a")).unwrap();
        fs::create_dir(home.join(".hidden")).unwrap();
        for f in ["neg.TIF", "pos.png", "notes.txt", ".dot.tif"] {
            fs::write(home.join(f), b"x").unwrap();
        }
        let p = places(home);
        let l = p.list("", true).unwrap();
        let names = |v: &[Entry]| v.iter().map(|e| e.name.clone()).collect::<Vec<_>>();
        assert_eq!(names(&l.dirs), ["a", "B"]);
        assert_eq!(names(&l.files), ["neg.TIF", "pos.png"]);
        assert_eq!(l.parent, None);
        assert_eq!(l.shown, "~");
        let sub = p.list("a", false).unwrap();
        assert_eq!(sub.parent.as_deref(), Some(""));
        assert_eq!(sub.shown, "~/a");
        assert!(sub.files.is_empty());
    }
}
