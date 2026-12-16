//! How an opened file encodes light (SPEC 5, Source): linear (1.0), or a
//! gamma of 1.8 or 2.2. Read from what the file says, so the page asks
//! only when it says nothing:
//!
//! - a negative ScanRx wrote (`NAME-negative.tif` beside `NAME.scanrx.toml`)
//!   is linear;
//! - a color profile's tone curve gives its gamma;
//! - an 8-bit file without one is gamma-encoded (8 bits are too few for
//!   linear light), taken as 2.2;
//! - a 16-bit file without one could be either: unknown.

use std::path::Path;

/// The Source a file's facts point to; None when they don't say.
pub fn guess(path: &Path, icc: Option<&[u8]>, sixteen: bool) -> Option<f64> {
    if written_by_scanrx(path) {
        return Some(1.0);
    }
    if let Some(g) = icc.and_then(icc_gamma) {
        return Some(nearest(g));
    }
    (!sixteen).then_some(2.2)
}

/// One of the Source keys' values for an effective gamma.
fn nearest(g: f64) -> f64 {
    if g < 1.35 {
        1.0
    } else if g < 2.0 {
        1.8
    } else {
        2.2
    }
}

/// A negative from ScanRx's earlier Output: `NAME-negative.tif`, with its
/// sidecar `NAME.scanrx.toml` beside it.
fn written_by_scanrx(path: &Path) -> bool {
    let Some(stem) = path.file_stem().and_then(|s| s.to_str()) else {
        return false;
    };
    let Some(name) = stem.strip_suffix("-negative") else {
        return false;
    };
    path.with_file_name(format!("{name}.scanrx.toml")).is_file()
}

/// The effective gamma of an ICC profile's tone curve (its red or gray
/// curve): what the curve gives at half input, as a power. None for a
/// profile that can't be read or has no such curve.
pub fn icc_gamma(icc: &[u8]) -> Option<f64> {
    let u32_at =
        |i: usize| -> Option<u32> { Some(u32::from_be_bytes(icc.get(i..i + 4)?.try_into().ok()?)) };
    let u16_at =
        |i: usize| -> Option<u16> { Some(u16::from_be_bytes(icc.get(i..i + 2)?.try_into().ok()?)) };
    // s15Fixed16: a signed 32-bit number over 65536.
    let fixed = |i: usize| -> Option<f64> { Some(u32_at(i)? as i32 as f64 / 65536.0) };

    // The tag table follows the 128-byte header: a count, then 12 bytes a
    // tag (signature, offset, size).
    let count = u32_at(128)? as usize;
    let curve = (0..count.min(100)).find_map(|t| {
        let at = 132 + t * 12;
        let sig = icc.get(at..at + 4)?;
        (sig == b"rTRC" || sig == b"kTRC").then(|| u32_at(at + 4).map(|o| o as usize))?
    })?;

    // The curve at half input.
    let half = match icc.get(curve..curve + 4)? {
        b"curv" => {
            let n = u32_at(curve + 8)? as usize;
            match n {
                0 => return Some(1.0),
                // A gamma as u8Fixed8.
                1 => return Some(u16_at(curve + 12)? as f64 / 256.0),
                _ => {
                    // A table: the entry at half the input range.
                    let mid = (n - 1) as f64 / 2.0;
                    let (a, b) = (mid.floor() as usize, mid.ceil() as usize);
                    let va = u16_at(curve + 12 + a * 2)? as f64;
                    let vb = u16_at(curve + 12 + b * 2)? as f64;
                    (va + (vb - va) * (mid - a as f64)) / 65535.0
                }
            }
        }
        b"para" => {
            let kind = u16_at(curve + 8)?;
            let p = |k: usize| fixed(curve + 12 + k * 4);
            let x: f64 = 0.5;
            let g = p(0)?;
            match kind {
                0 => return Some(g),
                // Y = (aX + b)^g for X >= -b/a, else 0 (and variants).
                1 => (p(1)? * x + p(2)?).max(0.0).powf(g),
                2 => (p(1)? * x + p(2)?).max(0.0).powf(g) + p(3)?,
                // sRGB's shape: a power above d, a line below.
                3 => {
                    if x >= p(4)? {
                        (p(1)? * x + p(2)?).max(0.0).powf(g)
                    } else {
                        p(3)? * x
                    }
                }
                4 => {
                    if x >= p(4)? {
                        (p(1)? * x + p(2)?).max(0.0).powf(g) + p(5)?
                    } else {
                        p(3)? * x + p(6)?
                    }
                }
                _ => return None,
            }
        }
        _ => return None,
    };
    (half > 0.0 && half < 1.0).then(|| half.ln() / 0.5f64.ln())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A profile holding one tone curve tag, `rTRC`, with `curve` as its data.
    fn profile(curve: &[u8]) -> Vec<u8> {
        let mut p = vec![0u8; 128];
        p.extend_from_slice(&1u32.to_be_bytes());
        p.extend_from_slice(b"rTRC");
        p.extend_from_slice(&144u32.to_be_bytes());
        p.extend_from_slice(&(curve.len() as u32).to_be_bytes());
        p.extend_from_slice(curve);
        p
    }

    fn curv(entries: &[u16]) -> Vec<u8> {
        let mut c = b"curv\0\0\0\0".to_vec();
        c.extend_from_slice(&(entries.len() as u32).to_be_bytes());
        for e in entries {
            c.extend_from_slice(&e.to_be_bytes());
        }
        c
    }

    #[test]
    fn reads_a_profiles_gamma() {
        // No entries: linear.
        assert_eq!(icc_gamma(&profile(&curv(&[]))), Some(1.0));
        // One entry: a gamma of 1.8 in u8Fixed8.
        let g = icc_gamma(&profile(&curv(&[(1.8 * 256.0) as u16]))).unwrap();
        assert!((g - 1.8).abs() < 0.01);
        // A table of a 2.2 power.
        let table: Vec<u16> = (0..1024)
            .map(|i| ((i as f64 / 1023.0).powf(2.2) * 65535.0).round() as u16)
            .collect();
        let g = icc_gamma(&profile(&curv(&table))).unwrap();
        assert!((g - 2.2).abs() < 0.02, "{g}");
        // sRGB as a parametric curve (type 3): close to 2.2.
        let mut para = b"para\0\0\0\0\0\x03\0\0".to_vec();
        for v in [2.4, 1.0 / 1.055, 0.055 / 1.055, 1.0 / 12.92, 0.04045] {
            para.extend_from_slice(&((v * 65536.0f64).round() as i32).to_be_bytes());
        }
        assert_eq!(nearest(icc_gamma(&profile(&para)).unwrap()), 2.2);
        assert_eq!(icc_gamma(b"not a profile"), None);
    }

    #[test]
    fn guesses_from_what_the_file_says() {
        let tmp = tempfile::tempdir().unwrap();
        let neg = tmp.path().join("A-1-negative.tif");
        assert_eq!(guess(&neg, None, true), None, "16 bits, nothing said");
        assert_eq!(guess(&neg, None, false), Some(2.2), "8 bits");
        std::fs::write(tmp.path().join("A-1.scanrx.toml"), "version = 1").unwrap();
        assert_eq!(guess(&neg, None, true), Some(1.0), "ScanRx's own negative");
        let linear = profile(&curv(&[]));
        assert_eq!(
            guess(&tmp.path().join("x.tif"), Some(&linear), true),
            Some(1.0)
        );
    }
}
