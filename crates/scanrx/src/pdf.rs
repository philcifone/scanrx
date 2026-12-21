//! A PDF of pages already scanned (SPEC 4.2): one picture a page, each
//! page the picture's own size at its resolution.
//!
//! Written by hand, not with a PDF library: a PDF of pictures is a few
//! objects and a table of where they start. Each picture goes in as a JPEG
//! (DCTDecode), which PDF readers decode themselves: a JPEG file is copied
//! in unchanged, and anything else (a 16-bit TIFF) is encoded once at the
//! JPEG quality ScanRx writes.

use std::io::{self, Write};
use std::path::Path;

use anyhow::{Context, Result, bail};
use image::DynamicImage;

/// One page, ready to write: a JPEG and what the PDF must say about it.
struct Picture {
    jpeg: Vec<u8>,
    width: u32,
    height: u32,
    /// 1 for gray, 3 for RGB.
    components: u8,
}

/// A JPEG's size and channels, from its frame header (SOF); None if it
/// isn't a JPEG this can say.
fn jpeg_info(b: &[u8]) -> Option<(u32, u32, u8)> {
    if b.get(..2)? != [0xff, 0xd8] {
        return None;
    }
    let mut i = 2;
    while i + 4 <= b.len() {
        if b[i] != 0xff {
            return None;
        }
        let marker = b[i + 1];
        let len = u16::from_be_bytes([b[i + 2], b[i + 3]]) as usize;
        // SOF0 to SOF15, leaving out DHT (C4), JPG (C8) and DAC (CC).
        if (0xc0..=0xcf).contains(&marker) && ![0xc4, 0xc8, 0xcc].contains(&marker) {
            let h = u16::from_be_bytes([*b.get(i + 5)?, *b.get(i + 6)?]) as u32;
            let w = u16::from_be_bytes([*b.get(i + 7)?, *b.get(i + 8)?]) as u32;
            return Some((w, h, *b.get(i + 9)?));
        }
        i += 2 + len;
    }
    None
}

/// The picture at `path` as a page: a gray or RGB JPEG as it is, anything
/// else read and encoded as a JPEG.
fn picture(path: &Path) -> Result<Picture> {
    let bytes = std::fs::read(path).with_context(|| format!("reading {}", path.display()))?;
    if let Some((width, height, components @ (1 | 3))) = jpeg_info(&bytes) {
        return Ok(Picture {
            jpeg: bytes,
            width,
            height,
            components,
        });
    }
    let img =
        image::load_from_memory(&bytes).with_context(|| format!("reading {}", path.display()))?;
    let (width, height) = (img.width(), img.height());
    let (eight, components) = if img.color().has_color() {
        (DynamicImage::ImageRgb8(img.to_rgb8()), 3)
    } else {
        (DynamicImage::ImageLuma8(img.to_luma8()), 1)
    };
    drop(img);
    let mut jpeg = Vec::new();
    eight
        .write_with_encoder(image::codecs::jpeg::JpegEncoder::new_with_quality(
            &mut jpeg, 92,
        ))
        .context("encoding a page")?;
    Ok(Picture {
        jpeg,
        width,
        height,
        components,
    })
}

/// A writer that counts what it has written: where each object starts.
struct Counted<W> {
    out: W,
    at: u64,
}

impl<W: Write> Write for Counted<W> {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        let n = self.out.write(buf)?;
        self.at += n as u64;
        Ok(n)
    }
    fn flush(&mut self) -> io::Result<()> {
        self.out.flush()
    }
}

/// Write a PDF of `pages` (picture files, in order, each with the
/// resolution it was scanned at) to `out`, each page the picture's size at
/// its resolution. One page's picture is in memory at a time.
pub fn write(out: impl Write, pages: &[(&Path, u32)]) -> Result<()> {
    if pages.is_empty() {
        bail!("No pages for the PDF.");
    }
    let mut w = Counted { out, at: 0 };
    // Objects: 1 the catalog, 2 the page tree, then three a page: the
    // page, its picture and its drawing.
    let n = pages.len();
    let page_obj = |i: usize| 3 + 3 * i;
    let mut starts: Vec<u64> = Vec::with_capacity(2 + 3 * n);
    // The binary comment line says to tools that the file isn't text.
    w.write_all(b"%PDF-1.4\n%\xe2\xe3\xcf\xd3\n")?;
    starts.push(w.at);
    w.write_all(b"1 0 obj\n<< /Type /Catalog /Pages 2 0 R >>\nendobj\n")?;
    starts.push(w.at);
    let kids: Vec<String> = (0..n).map(|i| format!("{} 0 R", page_obj(i))).collect();
    write!(
        w,
        "2 0 obj\n<< /Type /Pages /Kids [{}] /Count {n} >>\nendobj\n",
        kids.join(" ")
    )?;
    for (i, &(path, dpi)) in pages.iter().enumerate() {
        let pic = picture(path)?;
        // Points, 72 to the inch.
        let pt = |px: u32| px as f64 * 72.0 / dpi.max(1) as f64;
        let (pw, ph) = (pt(pic.width), pt(pic.height));
        let (p, img, draw) = (page_obj(i), page_obj(i) + 1, page_obj(i) + 2);
        starts.push(w.at);
        write!(
            w,
            "{p} 0 obj\n<< /Type /Page /Parent 2 0 R /MediaBox [0 0 {pw:.2} {ph:.2}] \
             /Resources << /XObject << /Im0 {img} 0 R >> >> /Contents {draw} 0 R >>\nendobj\n"
        )?;
        starts.push(w.at);
        let space = if pic.components == 1 {
            "DeviceGray"
        } else {
            "DeviceRGB"
        };
        write!(
            w,
            "{img} 0 obj\n<< /Type /XObject /Subtype /Image /Width {} /Height {} \
             /ColorSpace /{space} /BitsPerComponent 8 /Filter /DCTDecode /Length {} >>\nstream\n",
            pic.width,
            pic.height,
            pic.jpeg.len()
        )?;
        w.write_all(&pic.jpeg)?;
        w.write_all(b"\nendstream\nendobj\n")?;
        // The picture stretched over the whole page.
        let ops = format!("q {pw:.2} 0 0 {ph:.2} 0 0 cm /Im0 Do Q");
        starts.push(w.at);
        write!(
            w,
            "{draw} 0 obj\n<< /Length {} >>\nstream\n{ops}\nendstream\nendobj\n",
            ops.len()
        )?;
    }
    // The table of where each object starts: fixed 20-byte lines.
    let xref = w.at;
    write!(w, "xref\n0 {}\n0000000000 65535 f \n", starts.len() + 1)?;
    for s in &starts {
        writeln!(w, "{s:010} 00000 n ")?;
    }
    write!(
        w,
        "trailer\n<< /Size {} /Root 1 0 R >>\nstartxref\n{xref}\n%%EOF\n",
        starts.len() + 1
    )?;
    w.flush()?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_a_jpegs_size_and_channels() {
        let mut jpeg = Vec::new();
        DynamicImage::ImageLuma8(image::GrayImage::new(30, 20))
            .write_to(&mut io::Cursor::new(&mut jpeg), image::ImageFormat::Jpeg)
            .unwrap();
        assert_eq!(jpeg_info(&jpeg), Some((30, 20, 1)));
        assert_eq!(jpeg_info(b"not a jpeg"), None);
    }

    #[test]
    fn pages_at_different_resolutions_keep_their_pixels_and_their_size() {
        // The same 4x6 inch print, scanned fine and scanned coarse: a
        // resolution never resamples a page, it only says how big its
        // pixels are. Both pages come out 4x6 inches, each with every
        // pixel it had.
        let dir = tempfile::tempdir().unwrap();
        let fine = dir.path().join("fine.jpg");
        let coarse = dir.path().join("coarse.jpg");
        image::RgbImage::from_pixel(1200, 1800, image::Rgb([90, 120, 200]))
            .save(&fine)
            .unwrap();
        image::RgbImage::from_pixel(400, 600, image::Rgb([90, 120, 200]))
            .save(&coarse)
            .unwrap();
        let mut out = Vec::new();
        write(&mut out, &[(&fine, 300), (&coarse, 100)]).unwrap();
        let text = String::from_utf8_lossy(&out);
        assert_eq!(text.matches("/MediaBox [0 0 288.00 432.00]").count(), 2);
        assert!(text.contains("/Width 1200 /Height 1800"));
        assert!(text.contains("/Width 400 /Height 600"));
        // A wrong resolution makes the wrong size, never a garbled page:
        // the fine scan said to be 1200 dpi is a 1x1.5 inch page of the
        // same 1200x1800 pixels.
        let mut out = Vec::new();
        write(&mut out, &[(&fine, 1200)]).unwrap();
        let text = String::from_utf8_lossy(&out);
        assert!(text.contains("/MediaBox [0 0 72.00 108.00]"));
        assert!(text.contains("/Width 1200 /Height 1800"));
    }

    #[test]
    fn a_pdf_of_a_jpeg_and_a_tiff() {
        let dir = tempfile::tempdir().unwrap();
        let jpg = dir.path().join("a.jpg");
        let tif = dir.path().join("b.tif");
        image::RgbImage::from_pixel(600, 300, image::Rgb([200, 30, 30]))
            .save(&jpg)
            .unwrap();
        DynamicImage::ImageRgb16(image::ImageBuffer::from_pixel(
            300,
            600,
            image::Rgb([40000u16; 3]),
        ))
        .save(&tif)
        .unwrap();
        let mut out = Vec::new();
        write(&mut out, &[(&jpg, 300), (&tif, 300)]).unwrap();
        let text = String::from_utf8_lossy(&out);
        assert!(text.starts_with("%PDF-1.4"));
        assert!(text.contains("/Count 2"));
        // 600 px at 300 dpi is two inches: 144 points.
        assert!(text.contains("/MediaBox [0 0 144.00 72.00]"));
        assert!(text.contains("/MediaBox [0 0 72.00 144.00]"));
        // The JPEG went in as it was.
        let jpeg = std::fs::read(&jpg).unwrap();
        assert!(out.windows(jpeg.len()).any(|w| w == jpeg));
        // Each object starts where the table says (bytes: the JPEGs make
        // the file no text).
        let tail = String::from_utf8_lossy(&out[out.len() - 64..]).into_owned();
        let xref: usize = tail
            .rsplit("startxref\n")
            .next()
            .unwrap()
            .lines()
            .next()
            .unwrap()
            .parse()
            .unwrap();
        assert!(out[xref..].starts_with(b"xref"));
        let table = String::from_utf8_lossy(&out[xref..]).into_owned();
        for (i, line) in table.lines().skip(3).take(8).enumerate() {
            let at: usize = line[..10].parse().unwrap();
            let want = format!("{} 0 obj", i + 1);
            assert!(
                out[at..].starts_with(want.as_bytes()),
                "object {} at {at}",
                i + 1
            );
        }
        assert!(write(&mut Vec::new(), &[]).is_err());
    }
}
