//! A 16-bit RGB TIFF written as it goes (SPEC 6.1). Uncompressed, so its
//! whole layout (the directory, each strip's place) is known before the
//! first pixel: it streams straight into a project's zip entry, which
//! can't seek, without the file built in memory first. A 6x9 frame at
//! 6400 dpi is 1.8 GB a picture.
//!
//! Baseline TIFF, little-endian: the tags `image`'s encoder writes, in
//! strips of about 1 MB (readers allocate a strip at a time, and some cap
//! a strip's size). Classic TIFF: at most 4 GB a file.

use std::io::{self, Write};

/// About this much a strip.
const STRIP_BYTES: usize = 1 << 20;
/// Tags in the directory.
const TAGS: usize = 10;

/// Where everything goes in a file of `w` by `h`.
struct Layout {
    h: u32,
    row: u64,
    rows_per_strip: u32,
    strips: u32,
}

impl Layout {
    fn new(w: u32, h: u32, strip_bytes: usize) -> Layout {
        let row = w as u64 * 6;
        let rows_per_strip = ((strip_bytes as u64 / row.max(1)).max(1) as u32).min(h.max(1));
        Layout {
            h,
            row,
            rows_per_strip,
            strips: h.div_ceil(rows_per_strip).max(1),
        }
    }
    /// The directory's place, then BitsPerSample's three values, then the
    /// strips' offsets and byte counts (inline when there is one strip).
    fn data_at(&self) -> u64 {
        let dir_end = 8 + 2 + TAGS as u64 * 12 + 4;
        let arrays = if self.strips > 1 {
            8 * self.strips as u64
        } else {
            0
        };
        dir_end + 6 + arrays
    }
    fn size(&self) -> u64 {
        self.data_at() + self.row * self.h as u64
    }
    fn strip_len(&self, i: u32) -> u64 {
        let rows = self.rows_per_strip.min(self.h - i * self.rows_per_strip);
        rows as u64 * self.row
    }
}

/// The file's size in bytes, for the zip's entry before it is written.
pub fn size(w: u32, h: u32) -> u64 {
    Layout::new(w, h, STRIP_BYTES).size()
}

/// Write `rgb` (`w` by `h`, three samples a pixel) as a TIFF to `out`.
pub fn write(out: &mut impl Write, w: u32, h: u32, rgb: &[u16]) -> io::Result<()> {
    write_in(out, w, h, rgb, STRIP_BYTES)
}

fn write_in(
    out: &mut impl Write,
    w: u32,
    h: u32,
    rgb: &[u16],
    strip_bytes: usize,
) -> io::Result<()> {
    let l = Layout::new(w, h, strip_bytes);
    if rgb.len() as u64 != w as u64 * h as u64 * 3 {
        return Err(io::Error::other(
            "the picture's size doesn't match its pixels",
        ));
    }
    if l.size() > u32::MAX as u64 {
        return Err(io::Error::other("a picture over 4 GB doesn't fit a TIFF"));
    }
    let data = l.data_at() as u32;
    let dir_end = 8 + 2 + TAGS as u32 * 12 + 4;
    let bits_at = dir_end;
    let offsets_at = bits_at + 6;
    let counts_at = offsets_at + 4 * l.strips;

    let mut head: Vec<u8> = Vec::with_capacity(data as usize);
    head.extend_from_slice(b"II*\0");
    head.extend_from_slice(&8u32.to_le_bytes());
    head.extend_from_slice(&(TAGS as u16).to_le_bytes());
    // Tag, type (3 SHORT, 4 LONG), count, and the value or where it is.
    let mut tag = |t: u16, ty: u16, n: u32, v: u32| {
        head.extend_from_slice(&t.to_le_bytes());
        head.extend_from_slice(&ty.to_le_bytes());
        head.extend_from_slice(&n.to_le_bytes());
        head.extend_from_slice(&v.to_le_bytes());
    };
    let one = l.strips == 1;
    tag(256, 4, 1, w); // ImageWidth
    tag(257, 4, 1, h); // ImageLength
    tag(258, 3, 3, bits_at); // BitsPerSample: 16, 16, 16
    tag(259, 3, 1, 1); // Compression: none
    tag(262, 3, 1, 2); // PhotometricInterpretation: RGB
    tag(273, 4, l.strips, if one { data } else { offsets_at }); // StripOffsets
    tag(277, 3, 1, 3); // SamplesPerPixel
    tag(278, 4, 1, l.rows_per_strip); // RowsPerStrip
    let first_len = l.strip_len(0) as u32;
    tag(279, 4, l.strips, if one { first_len } else { counts_at }); // StripByteCounts
    tag(284, 3, 1, 1); // PlanarConfiguration: chunky
    head.extend_from_slice(&0u32.to_le_bytes()); // no next directory
    for _ in 0..3 {
        head.extend_from_slice(&16u16.to_le_bytes());
    }
    if !one {
        let mut at = data as u64;
        for i in 0..l.strips {
            head.extend_from_slice(&(at as u32).to_le_bytes());
            at += l.strip_len(i);
        }
        for i in 0..l.strips {
            head.extend_from_slice(&(l.strip_len(i) as u32).to_le_bytes());
        }
    }
    debug_assert_eq!(head.len() as u32, data);
    out.write_all(&head)?;

    // The pixels, a piece at a time.
    let mut buf = Vec::with_capacity(1 << 20);
    for piece in rgb.chunks(1 << 19) {
        buf.clear();
        for v in piece {
            buf.extend_from_slice(&v.to_le_bytes());
        }
        out.write_all(&buf)?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn picture(w: u32, h: u32) -> Vec<u16> {
        (0..w * h * 3).map(|i| (i * 7919 % 65536) as u16).collect()
    }

    /// What it writes reads back as the same pixels, in one strip or many.
    #[test]
    fn reads_back_the_same() {
        for (w, h, strip) in [(5, 3, STRIP_BYTES), (37, 21, 500), (8, 9, 48)] {
            let rgb = picture(w, h);
            let mut out = Vec::new();
            write_in(&mut out, w, h, &rgb, strip).unwrap();
            assert_eq!(out.len() as u64, Layout::new(w, h, strip).size());
            let img = image::load_from_memory(&out).unwrap().to_rgb16();
            assert_eq!((img.width(), img.height()), (w, h));
            assert_eq!(img.as_raw(), &rgb, "{w}x{h}, {strip}-byte strips");
        }
    }

    #[test]
    fn size_is_the_bytes_written() {
        let (w, h) = (300, 200);
        let mut out = Vec::new();
        write(&mut out, w, h, &picture(w, h)).unwrap();
        assert_eq!(out.len() as u64, size(w, h));
    }

    #[test]
    fn refuses_pixels_of_another_size() {
        assert!(write(&mut Vec::new(), 4, 4, &[0; 5]).is_err());
    }
}
