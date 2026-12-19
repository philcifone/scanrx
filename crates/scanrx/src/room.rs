//! Room for a scan or an export (SPEC 6, Room): checked before the lamp
//! moves or the first file is written, so a job that can't finish is
//! refused with a plain reason instead of failing halfway (a full disk) or
//! taking the computer down with it (out of memory). A 6x8 frame at 3200
//! dpi is 400 MB a picture; a whole 120 strip at 6400 dpi, about 10 GB.
//!
//! The estimates are on the generous side of what the code holds at once
//! (holder.rs `scan_inner`, docs.rs `export`): for the frame being
//! written, its pixels, the positive, and either one turned (each 6 bytes
//! a pixel; a project's TIFFs stream into it, tiffw.rs); and the whole
//! scan, on disk in its spool (spool.rs) or in memory without one, or for
//! an export the file read at full size.

use std::path::{Path, PathBuf};

use crate::export::{Format, Output};

/// 16 bits, three channels.
pub const PIXEL: u64 = 6;
/// A JPEG at quality 92, generously: under a byte a pixel.
const JPEG_PIXEL: u64 = 1;
/// The frame being written, held up to three times over: its pixels and
/// the positive, and one of them turned while it turns.
const FRAME_COPIES: u64 = 3;
/// Kept free beyond the estimate, for everything else on the computer.
const SPARE: u64 = 512 << 20;

/// What a job needs, in bytes.
#[derive(Debug, Clone, PartialEq)]
pub struct Needs {
    pub memory: u64,
    /// In the folder written to.
    pub disk: u64,
    /// A scan's spool, while it is cut: where, and how big.
    pub spool: Option<(PathBuf, u64)>,
}

impl Needs {
    /// Writing frames of `frames` pixels each; the caller adds what the
    /// whole needs (a scan's spool, or a file read at full size).
    pub fn of(frames: &[u64], output: Output, format: Format) -> Needs {
        let biggest = frames.iter().copied().max().unwrap_or(0);
        // Each frame's files: a project holds the negative and the
        // positive (16 bits, uncompressed); pictures are the positive as
        // TIFF, JPEG or both.
        let (tiffs, jpegs) = match format {
            Format::Tiff => (1, 0),
            Format::Jpeg => (0, 1),
            Format::Both => (1, 1),
        };
        let per_px = match output {
            Output::Project => 2 * PIXEL,
            Output::Picture => tiffs * PIXEL + jpegs * JPEG_PIXEL,
            Output::Both => 2 * PIXEL + tiffs * PIXEL + jpegs * JPEG_PIXEL,
        };
        Needs {
            memory: biggest * PIXEL * FRAME_COPIES,
            disk: frames.iter().map(|px| px * per_px).sum(),
            spool: None,
        }
    }

    /// Whether there is room on this computer for it, writing into
    /// `folder`: Err with the reason, as the page shows it. What can't be
    /// measured (not Linux, an odd filesystem) is taken to be enough.
    pub fn check(&self, folder: &Path) -> Result<(), String> {
        // The spool and the files on one disk: both at once.
        let (mut disk, mut spool) = (self.disk, self.spool.clone());
        if let Some((dir, n)) = &spool
            && same_disk(dir, folder)
        {
            disk += n;
            spool = None;
        }
        if let Some(free) = disk_free(folder)
            && disk + SPARE > free
        {
            return Err(format!(
                "Not enough room in {}: this needs about {}, and {} is free.",
                folder.display(),
                gb(disk),
                gb(free)
            ));
        }
        if let Some((dir, n)) = spool
            && let Some(free) = disk_free(&dir)
            && n + SPARE > free
        {
            return Err(format!(
                "Not enough room in {} for the scan while it is cut: it needs about {}, and {} is free.",
                dir.display(),
                gb(n),
                gb(free)
            ));
        }
        if let Some(free) = memory_free()
            && self.memory + SPARE > free
        {
            return Err(format!(
                "Not enough memory: this needs about {}, and {} is free. \
                 Take fewer frames at a time, or a lower resolution.",
                gb(self.memory),
                gb(free)
            ));
        }
        Ok(())
    }
}

/// "1.6 GB", "420 MB".
fn gb(b: u64) -> String {
    let g = b as f64 / (1u64 << 30) as f64;
    if g >= 1.0 {
        format!("{g:.1} GB")
    } else {
        format!("{:.0} MB", b as f64 / (1u64 << 20) as f64)
    }
}

/// Whether two folders are on one filesystem.
fn same_disk(a: &Path, b: &Path) -> bool {
    use std::os::unix::fs::MetadataExt;
    match (std::fs::metadata(a), std::fs::metadata(b)) {
        (Ok(a), Ok(b)) => a.dev() == b.dev(),
        _ => false,
    }
}

/// The bytes free for us on the filesystem holding `folder`.
fn disk_free(folder: &Path) -> Option<u64> {
    let v = rustix::fs::statvfs(folder).ok()?;
    Some(v.f_bavail.saturating_mul(v.f_frsize))
}

/// The memory the kernel says can be had without swapping
/// (`MemAvailable`: free memory plus caches it can drop).
fn memory_free() -> Option<u64> {
    let info = std::fs::read_to_string("/proc/meminfo").ok()?;
    parse_meminfo(&info)
}

fn parse_meminfo(info: &str) -> Option<u64> {
    let line = info.lines().find(|l| l.starts_with("MemAvailable:"))?;
    let kb: u64 = line.split_whitespace().nth(1)?.parse().ok()?;
    Some(kb * 1024)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_6x8_project_at_3200_dpi() {
        // 76 x 56 mm at 3200 dpi: about 9575 x 7055 pixels.
        let frame = 9575 * 7055;
        let n = Needs::of(&[frame, frame], Output::Project, Format::Tiff);
        let gib = |b: u64| b as f64 / (1u64 << 30) as f64;
        // Two projects of two 16-bit pictures: about 1.5 GB of files.
        assert!((1.4..1.6).contains(&gib(n.disk)), "{}", gib(n.disk));
        // Three copies of a frame (the scan itself waits on disk).
        assert!((1.1..1.2).contains(&gib(n.memory)), "{}", gib(n.memory));
    }

    #[test]
    fn jpeg_pictures_take_little_room() {
        let n = Needs::of(&[100], Output::Picture, Format::Jpeg);
        assert_eq!(n.disk, 100);
    }

    #[test]
    fn reads_the_kernels_available_memory() {
        let info = "MemTotal:       64000000 kB\nMemFree:         1000000 kB\nMemAvailable:   20000000 kB\n";
        assert_eq!(parse_meminfo(info), Some(20_000_000 * 1024));
        assert_eq!(parse_meminfo("MemTotal: 1 kB\n"), None);
    }

    #[test]
    fn a_job_too_big_for_the_disk_is_refused() {
        let tmp = tempfile::tempdir().unwrap();
        let room = |disk: u64, spool: u64| Needs {
            memory: 0,
            disk,
            spool: Some((tmp.path().to_path_buf(), spool)),
        };
        let e = room(u64::MAX / 4, 0).check(tmp.path()).unwrap_err();
        assert!(e.starts_with("Not enough room in"), "{e}");
        // The spool on the same disk counts with the files.
        assert!(room(1, u64::MAX / 4).check(tmp.path()).is_err());
        assert!(room(1, 1).check(tmp.path()).is_ok());
    }
}
