//! A scan's rows on disk as they come (SPEC 6, Room), so a big scan isn't
//! held in memory: one pass over a 120 strip at 6400 dpi is about 5 GB.
//! The file is in the cache folder (`~/.cache/scanrx/scans`, on disk, where
//! `/tmp` is often memory), raw 16-bit samples, little-endian, row after
//! row; it goes when the scan is written, or at the next start after a
//! crash. Each frame is read back from it straight into landscape, as the
//! holder shows it, one frame in memory at a time.

use std::fs::File;
use std::io::{self, BufWriter, Write};
use std::os::unix::fs::{FileExt, OpenOptionsExt};
use std::path::{Path, PathBuf};

/// `$XDG_CACHE_HOME/scanrx/scans`, or `~/.cache/scanrx/scans`, beside Open's
/// thumbnails.
pub fn default_dir() -> Option<PathBuf> {
    crate::thumbs::default_dir().and_then(|t| t.parent().map(|p| p.join("scans")))
}

/// Make `dir`, and remove what a server that is no longer running left in
/// it (a crash mid-scan). Another server's spool, still running, stays.
pub fn prepare(dir: &Path) -> io::Result<()> {
    std::fs::create_dir_all(dir)?;
    for e in std::fs::read_dir(dir)?.flatten() {
        let name = e.file_name().to_string_lossy().into_owned();
        let Some(pid) = name
            .strip_prefix("scan-")
            .and_then(|r| r.split('-').next())
            .and_then(|p| p.parse::<u32>().ok())
        else {
            continue;
        };
        if pid != std::process::id() && !Path::new(&format!("/proc/{pid}")).exists() {
            let _ = std::fs::remove_file(e.path());
        }
    }
    Ok(())
}

/// One scan's rows.
pub struct Spool {
    path: PathBuf,
    out: Option<BufWriter<File>>,
    file: Option<File>,
    /// The scan's width, in pixels (portrait, as it comes).
    width: usize,
}

impl Spool {
    /// A new, empty spool in `dir` for a scan `width` pixels wide.
    pub fn create(dir: &Path, width: usize) -> io::Result<Spool> {
        let stamp = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |d| d.as_nanos());
        let path = dir.join(format!("scan-{}-{stamp}.raw", std::process::id()));
        let f = std::fs::OpenOptions::new()
            .read(true)
            .write(true)
            .create_new(true)
            .mode(0o600)
            .open(&path)?;
        Ok(Spool {
            path,
            out: Some(BufWriter::with_capacity(4 << 20, f)),
            file: None,
            width,
        })
    }

    /// Rows as they come: RGB samples, whole rows.
    pub fn rows(&mut self, rgb: &[u16]) -> io::Result<()> {
        let out = self
            .out
            .as_mut()
            .ok_or_else(|| io::Error::other("the spool is closed"))?;
        let mut buf = Vec::with_capacity(rgb.len() * 2);
        for v in rgb {
            buf.extend_from_slice(&v.to_le_bytes());
        }
        out.write_all(&buf)
    }

    /// The scan is in: ready to read.
    pub fn finish(&mut self) -> io::Result<()> {
        if let Some(out) = self.out.take() {
            self.file = Some(out.into_inner().map_err(|e| e.into_error())?);
        }
        Ok(())
    }

    /// Pixels `x0..x0+w` of rows `y0..y0+h`, as they lie (a page).
    pub fn piece(&self, x0: usize, y0: usize, w: usize, h: usize) -> io::Result<Vec<u16>> {
        let file = self
            .file
            .as_ref()
            .ok_or_else(|| io::Error::other("the scan isn't in"))?;
        let mut bytes = vec![0u8; w * 6];
        let mut out = Vec::with_capacity(w * h * 3);
        for y in y0..y0 + h {
            file.read_exact_at(&mut bytes, ((y * self.width + x0) * 6) as u64)?;
            out.extend(
                bytes
                    .chunks_exact(2)
                    .map(|b| u16::from_le_bytes([b[0], b[1]])),
            );
        }
        Ok(out)
    }

    /// Pixels `x0..x0+w` of rows `y0..y0+h`, turned to landscape.
    pub fn landscape(&self, x0: usize, y0: usize, w: usize, h: usize) -> io::Result<Vec<u16>> {
        let file = self
            .file
            .as_ref()
            .ok_or_else(|| io::Error::other("the scan isn't in"))?;
        let mut bytes = vec![0u8; w * 6];
        landscape_from(w, h, |y, row| {
            let at = ((y0 + y) * self.width + x0) as u64 * 6;
            file.read_exact_at(&mut bytes, at)?;
            for (v, b) in row.iter_mut().zip(bytes.chunks_exact(2)) {
                *v = u16::from_le_bytes([b[0], b[1]]);
            }
            Ok(())
        })
    }
}

impl Drop for Spool {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.path);
    }
}

/// A `w` by `h` portrait piece, read a row at a time by `row(y, into)`,
/// turned a quarter left to landscape (as `frames::to_landscape`): the
/// portrait's pixel (x, y) lands at (y, w - 1 - x), in a picture `h` wide.
pub fn landscape_from(
    w: usize,
    h: usize,
    mut row: impl FnMut(usize, &mut [u16]) -> io::Result<()>,
) -> io::Result<Vec<u16>> {
    let mut out = vec![0u16; w * h * 3];
    let mut line = vec![0u16; w * 3];
    for y in 0..h {
        row(y, &mut line)?;
        for x in 0..w {
            let d = ((w - 1 - x) * h + y) * 3;
            out[d..d + 3].copy_from_slice(&line[x * 3..x * 3 + 3]);
        }
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A spooled scan reads back as the same frame, turned the same way, as
    /// one held in memory.
    #[test]
    fn a_frame_from_the_spool_is_the_frame_from_memory() {
        let dir = tempfile::tempdir().unwrap();
        let (sw, sh) = (23, 17);
        let scan: Vec<u16> = (0..sw * sh * 3).map(|i| (i * 31 % 65536) as u16).collect();
        let mut s = Spool::create(dir.path(), sw).unwrap();
        // In two pieces, as rows come.
        let half = sw * 3 * 8;
        s.rows(&scan[..half]).unwrap();
        s.rows(&scan[half..]).unwrap();
        s.finish().unwrap();
        let (x0, y0, w, h) = (4, 3, 11, 9);
        let mut cut = Vec::new();
        for y in y0..y0 + h {
            cut.extend_from_slice(&scan[(y * sw + x0) * 3..(y * sw + x0 + w) * 3]);
        }
        let (want, _, _) = crate::frames::to_landscape(&cut, w, h);
        assert_eq!(s.landscape(x0, y0, w, h).unwrap(), want);
        // Gone once done with.
        let path = s.path.clone();
        drop(s);
        assert!(!path.exists());
    }

    #[test]
    fn a_dead_servers_spool_is_swept() {
        let dir = tempfile::tempdir().unwrap();
        let stale = dir.path().join("scan-999999999-1.raw");
        let ours = dir
            .path()
            .join(format!("scan-{}-1.raw", std::process::id()));
        std::fs::write(&stale, b"x").unwrap();
        std::fs::write(&ours, b"x").unwrap();
        prepare(dir.path()).unwrap();
        assert!(!stale.exists());
        assert!(ours.exists());
    }
}
