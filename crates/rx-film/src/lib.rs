//! rx-film: turn a scanned negative into a positive (ScanRx SPEC 5).
//!
//! Input is an RGB picture at 16 bits a sample, as the scanner (or a file)
//! gave it. Output is an RGB picture at 16 bits in sRGB, ready for export.
//!
//! The controls are a film lab's: the film base, each channel's ends (where
//! the negative's clearest and densest parts land), contrast, and the
//! print's density and color as density offsets, as a lab printer's density
//! and C, M, Y keys.
//!
//! Every step is a curve applied to each channel on its own, once the
//! picture's statistics are known (where its shadows and highlights fall).
//! So [`prepare`] builds one 65,536-entry table per channel, and
//! [`Prepared::apply`] is a table lookup per sample: fast enough for a live
//! preview of a large scan.
//!
//! Two methods, to be compared on real negatives before one is chosen:
//!
//! - **Density** ([`Method::Density`]): the physical model. A negative's
//!   density (the log of how much light it stops) grows with the light the
//!   scene gave it. Density is measured above the film base (the orange
//!   mask, or clear base for B&W), each channel's range is stretched to the
//!   same span (which removes the mask's color and the dye layers'
//!   differing contrast), and the scene's light is rebuilt as a power of
//!   ten of that density.
//! - **Invert** ([`Method::Invert`]): the darkroom-by-hand method. Each
//!   channel, gamma-encoded, is turned upside down and auto-leveled between
//!   its own darkest and lightest values.
//!
//! A positive (slide film) is passed through, only decoded to linear light
//! (and given the print's density and color).

use serde::{Deserialize, Serialize};

/// The version of [`Conversion`]'s format, written in sidecars. Bumped
/// when a field changes meaning; a new field with a default doesn't.
pub const VERSION: u32 = 1;

/// One more than the largest 16-bit sample: the size of every table.
const LEVELS: usize = 65536;

/// The share of the picture's samples treated as outliers at each end
/// when finding its darkest and lightest values (dust, scratches, holes).
const CLIP: f64 = 0.005;

/// The share of the picture's edge left out of the statistics: the holder,
/// rebate and light leaks around a frame shouldn't set its levels.
const BORDER: f64 = 0.05;

/// The range of the rebuilt scene, as a power of ten (2.0 is 100:1, about
/// 6.6 stops), at contrast 1. A print from a negative shows about this.
const SCENE_RANGE: f64 = 2.0;

/// Whose statistics set each channel's ends.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum Balance {
    /// Each frame's own: every frame fills the range, whatever its scene.
    #[default]
    Frame,
    /// The roll's, measured over all its frames by the caller: frames keep
    /// their differences (a dark scene stays dark, a sunset warm).
    Roll,
}

/// Each channel's ends, as linear light from 0 to 1: `clear`, the
/// negative's clearest part (the scene's shadows), and `dense`, its densest
/// (the highlights). Between them is the range the conversion stretches.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Ends {
    pub clear: [f64; 3],
    pub dense: [f64; 3],
}

/// What kind of film was scanned.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum Film {
    #[default]
    Negative,
    /// Slide film: already a positive.
    Positive,
    /// A finished positive taken as it is: no conversion at all, the
    /// samples copied exactly (a positive strip scan cut into frames).
    #[serde(rename = "as-is")]
    AsIs,
}

/// How a negative becomes a positive (see the crate's notes).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum Method {
    #[default]
    Density,
    Invert,
}

/// The settings of one conversion. Kept in a picture's sidecar, so a
/// positive can be made again from its negative.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Conversion {
    pub film: Film,
    pub method: Method,
    /// How the samples encode light: 1.0 for linear (ScanRx's own scans),
    /// 1.8 or 2.2 for most other scanning software's output.
    pub source_gamma: f64,
    /// The film base's color, as linear light from 0 to 1 per channel:
    /// what the scanner sees through unexposed film. None: estimated from
    /// the picture.
    pub base: Option<[f64; 3]>,
    /// 1.0 is the method's own contrast; more is punchier.
    pub contrast: f64,
    /// A black-and-white result, mixed from the three channels.
    pub bw: bool,
    /// The B&W mix: each channel's weight (they needn't add up to 1).
    pub mix: [f64; 3],
    /// Whose statistics set the ends when `ends` is None (the caller
    /// passes the roll's for [`Balance::Roll`]).
    pub balance: Balance,
    /// Each channel's ends, set by hand or resolved; None: found from the
    /// picture's statistics.
    pub ends: Option<Ends>,
    /// The print's density, in density units (log10): plus is a denser,
    /// darker print, as on a lab printer; 0.3 is about a stop.
    pub density: f64,
    /// The print's color: cyan, magenta and yellow, each in density units.
    /// Plus is more of that color in the picture (less red, green or blue
    /// light).
    pub cmy: [f64; 3],
}

impl Default for Conversion {
    fn default() -> Self {
        Conversion {
            film: Film::Negative,
            method: Method::Density,
            source_gamma: 1.0,
            base: None,
            contrast: 1.0,
            bw: false,
            // Luminance weights (Rec. 709): an ordinary panchromatic look.
            mix: [0.2126, 0.7152, 0.0722],
            balance: Balance::Frame,
            ends: None,
            density: 0.0,
            cmy: [0.0; 3],
        }
    }
}

/// Where a picture's samples fall: one histogram per channel, of the
/// picture without its border. Computed once per picture.
#[derive(Debug, Clone)]
pub struct Stats {
    hist: [Vec<u32>; 3],
    count: u64,
}

impl Stats {
    /// The histograms of an RGB picture `width` x `height`, leaving out
    /// [`BORDER`] of each edge.
    pub fn of(rgb: &[u16], width: usize, height: usize) -> Stats {
        assert_eq!(
            rgb.len(),
            width * height * 3,
            "an RGB picture of {width}x{height}"
        );
        let mut hist: [Vec<u32>; 3] = std::array::from_fn(|_| vec![0u32; LEVELS]);
        let (x0, x1) = inner(width);
        let (y0, y1) = inner(height);
        let mut count = 0u64;
        for y in y0..y1 {
            let row = &rgb[(y * width + x0) * 3..(y * width + x1) * 3];
            for px in row.chunks_exact(3) {
                hist[0][px[0] as usize] += 1;
                hist[1][px[1] as usize] += 1;
                hist[2][px[2] as usize] += 1;
            }
            count += (x1 - x0) as u64;
        }
        Stats { hist, count }
    }

    /// Add another picture's samples: the statistics of both together, as
    /// for a roll's frames.
    pub fn merge(&mut self, other: &Stats) {
        for c in 0..3 {
            for (a, b) in self.hist[c].iter_mut().zip(&other.hist[c]) {
                *a += b;
            }
        }
        self.count += other.count;
    }

    /// Each channel's ends found here: its clearest and densest values,
    /// leaving out [`CLIP`] of the samples at each end.
    pub fn ends(&self, source_gamma: f64) -> Ends {
        Ends {
            clear: std::array::from_fn(|c| linear(self.percentile(c, 1.0 - CLIP), source_gamma)),
            dense: std::array::from_fn(|c| linear(self.percentile(c, CLIP), source_gamma)),
        }
    }

    /// The sample below which `share` of channel `c`'s samples lie.
    fn percentile(&self, c: usize, share: f64) -> u16 {
        let target = (share * self.count as f64).round() as u64;
        let mut seen = 0u64;
        for (v, n) in self.hist[c].iter().enumerate() {
            seen += *n as u64;
            if seen > target {
                return v as u16;
            }
        }
        u16::MAX
    }

    /// The film base estimated from the picture: the clearest part of the
    /// negative, the near-top of each channel (as linear light).
    pub fn auto_base(&self, source_gamma: f64) -> [f64; 3] {
        std::array::from_fn(|c| linear(self.percentile(c, 1.0 - CLIP / 2.5), source_gamma))
    }
}

/// The start and end of a side's inner part, without [`BORDER`] at each
/// end (the whole side when it's too small to trim).
fn inner(n: usize) -> (usize, usize) {
    let cut = (n as f64 * BORDER) as usize;
    if n > 2 * cut + 1 {
        (cut, n - cut)
    } else {
        (0, n)
    }
}

/// A sample as linear light, 0 to 1.
fn linear(v: u16, gamma: f64) -> f64 {
    (v as f64 / u16::MAX as f64).powf(gamma)
}

/// The film base's color around a point (`x`, `y` from 0 to 1 across the
/// picture): the mean of a small square, as linear light.
pub fn sample_base(
    rgb: &[u16],
    width: usize,
    height: usize,
    x: f64,
    y: f64,
    source_gamma: f64,
) -> [f64; 3] {
    let r = (width.max(height) / 200).max(1) as i64;
    let cx = (x.clamp(0.0, 1.0) * (width - 1) as f64).round() as i64;
    let cy = (y.clamp(0.0, 1.0) * (height - 1) as f64).round() as i64;
    let mut sum = [0f64; 3];
    let mut n = 0f64;
    for yy in (cy - r).max(0)..=(cy + r).min(height as i64 - 1) {
        for xx in (cx - r).max(0)..=(cx + r).min(width as i64 - 1) {
            let i = (yy as usize * width + xx as usize) * 3;
            for c in 0..3 {
                sum[c] += linear(rgb[i + c], source_gamma);
            }
            n += 1.0;
        }
    }
    sum.map(|s| s / n)
}

/// A conversion ready to run: a table per channel from a sample to linear
/// light, and the B&W mix.
pub struct Prepared {
    /// Film As is: the samples copied, nothing else done.
    copy: bool,
    /// Sample to linear light (0 to 1), per channel.
    to_light: [Vec<f32>; 3],
    /// The B&W weights, adding up to 1; None for color.
    mix: Option<[f32; 3]>,
}

/// `conv` with what it leaves to the picture filled in from `stats`: the
/// film base and each channel's ends. What [`prepare`] runs, and what a
/// sidecar records, so the same positive can be made again.
pub fn resolve(conv: &Conversion, stats: &Stats) -> Conversion {
    let gamma = conv.source_gamma.clamp(0.5, 3.0);
    Conversion {
        base: Some(conv.base.unwrap_or_else(|| stats.auto_base(gamma))),
        ends: Some(conv.ends.unwrap_or_else(|| stats.ends(gamma))),
        ..conv.clone()
    }
}

/// [`resolve`] for a frame of a roll: with [`Balance::Roll`], what the
/// conversion leaves to the picture (each channel's ends, and the film base
/// when none is set) comes from the roll's statistics, so its frames match.
pub fn resolve_in_roll(conv: &Conversion, stats: &Stats, roll: Option<&Stats>) -> Conversion {
    match roll {
        Some(roll) if conv.balance == Balance::Roll => {
            let whole = resolve(conv, roll);
            resolve(
                &Conversion {
                    ends: whole.ends,
                    base: whole.base,
                    ..conv.clone()
                },
                stats,
            )
        }
        _ => resolve(conv, stats),
    }
}

/// Build the tables for `conv` on a picture with these statistics.
pub fn prepare(conv: &Conversion, stats: &Stats) -> Prepared {
    if conv.film == Film::AsIs {
        return Prepared {
            copy: true,
            to_light: Default::default(),
            mix: None,
        };
    }
    // Invert treats a picked base as the clear end; resolving fills one in.
    let picked = conv.base.is_some();
    let conv = resolve(conv, stats);
    let gamma = conv.source_gamma.clamp(0.5, 3.0);
    let contrast = conv.contrast.clamp(0.25, 4.0);
    let base = conv.base.expect("resolved");
    let ends = conv.ends.expect("resolved");
    // The print: density and color as a gain on each channel's light.
    let gain: [f64; 3] =
        std::array::from_fn(|c| 10f64.powf(-(conv.density + conv.cmy[c]).clamp(-3.0, 3.0)));
    let to_light = std::array::from_fn(|c| {
        let light = match (conv.film, conv.method) {
            (Film::Positive | Film::AsIs, _) => table(|v| linear(v, gamma)),
            (Film::Negative, Method::Density) => {
                density_table(base[c], ends.dense[c], ends.clear[c], gamma, contrast)
            }
            (Film::Negative, Method::Invert) => invert_table(
                base[c],
                ends.dense[c],
                ends.clear[c],
                picked,
                gamma,
                contrast,
            ),
        };
        if gain[c] == 1.0 {
            light
        } else {
            light.into_iter().map(|l| l * gain[c] as f32).collect()
        }
    });
    let mix = conv.bw.then(|| {
        let total: f64 = conv.mix.iter().map(|w| w.max(0.0)).sum();
        if total > 0.0 {
            conv.mix.map(|w| (w.max(0.0) / total) as f32)
        } else {
            [1.0 / 3.0; 3]
        }
    });
    Prepared {
        copy: false,
        to_light,
        mix,
    }
}

/// A table of `f` over every 16-bit sample.
fn table(f: impl Fn(u16) -> f64) -> Vec<f32> {
    (0..LEVELS).map(|v| f(v as u16) as f32).collect()
}

/// Density: measure each sample's density above the base, stretch the
/// channel's range between `dense` and `clear` (both as linear light) to
/// 0..1, and rebuild light as a power of ten of it.
fn density_table(base: f64, dense: f64, clear: f64, gamma: f64, contrast: f64) -> Vec<f32> {
    let base = base.max(1e-6);
    // Density above the base: 0 for the base itself, more for denser film.
    let density = |t: f64| -(t / base).clamp(1e-6, 1.0).log10();
    let lo = density(clear);
    let hi = density(dense).max(lo + 1e-3);
    let range = SCENE_RANGE * contrast;
    let floor = 10f64.powf(-range);
    table(|v| {
        let d = ((density(linear(v, gamma)) - lo) / (hi - lo)).clamp(0.0, 1.0);
        // Light from density: the densest part is white, the clearest black.
        (10f64.powf((d - 1.0) * range) - floor) / (1.0 - floor)
    })
}

/// Invert: gamma-encode, turn upside down between the channel's own ends
/// (the base, when one was picked, is the clear end), and auto-level.
fn invert_table(
    base: f64,
    dense: f64,
    clear: f64,
    picked: bool,
    gamma: f64,
    contrast: f64,
) -> Vec<f32> {
    // Gamma 2.2 is how a person would see the scan on screen, which is
    // where this method is usually done by hand.
    let encode = |t: f64| t.max(0.0).powf(1.0 / 2.2);
    let top = if picked { encode(base) } else { encode(clear) };
    let bottom = encode(dense).min(top - 1e-3);
    table(|v| {
        let p = ((top - encode(linear(v, gamma))) / (top - bottom)).clamp(0.0, 1.0);
        srgb_to_linear(p.powf(1.0 / contrast))
    })
}

impl Prepared {
    /// Convert `src` (16-bit RGB) into `dst` (16-bit sRGB), same size.
    pub fn apply(&self, src: &[u16], dst: &mut [u16]) {
        assert_eq!(src.len(), dst.len(), "same-sized pictures");
        if self.copy {
            dst.copy_from_slice(src);
            return;
        }
        let encode = encode_table();
        let put = |l: f32| encode[(l.clamp(0.0, 1.0) * u16::MAX as f32).round() as usize];
        let [r, g, b] = &self.to_light;
        for (s, d) in src.chunks_exact(3).zip(dst.chunks_exact_mut(3)) {
            let light = [r[s[0] as usize], g[s[1] as usize], b[s[2] as usize]];
            match self.mix {
                Some(w) => {
                    let y = put(light[0] * w[0] + light[1] * w[1] + light[2] * w[2]);
                    d.copy_from_slice(&[y, y, y]);
                }
                None => d.copy_from_slice(&light.map(put)),
            }
        }
    }
}

/// Linear light (as a 16-bit index) to an sRGB-encoded 16-bit sample.
fn encode_table() -> Vec<u16> {
    (0..LEVELS)
        .map(|i| {
            let l = i as f64 / u16::MAX as f64;
            (linear_to_srgb(l) * u16::MAX as f64).round() as u16
        })
        .collect()
}

/// The sRGB curve (IEC 61966-2-1).
fn linear_to_srgb(l: f64) -> f64 {
    if l <= 0.003_130_8 {
        12.92 * l
    } else {
        1.055 * l.powf(1.0 / 2.4) - 0.055
    }
}

fn srgb_to_linear(s: f64) -> f64 {
    if s <= 0.040_45 {
        s / 12.92
    } else {
        ((s + 0.055) / 1.055).powf(2.4)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A synthetic color negative of a gray ramp, as a linear scan sees it:
    /// an orange base (more red light through than blue), and density
    /// growing with the scene's light, at a different rate per layer.
    fn ramp_negative(n: usize) -> (Vec<u16>, [f64; 3]) {
        let base = [0.80, 0.45, 0.25];
        let film_gamma = [0.55, 0.60, 0.65];
        let mut rgb = Vec::with_capacity(n * n * 3);
        for _y in 0..n {
            for x in 0..n {
                // Scene light from 1/100 to 1, left to right.
                let scene = 10f64.powf(-2.0 + 2.0 * x as f64 / (n - 1) as f64);
                for c in 0..3 {
                    let density = film_gamma[c] * (scene.log10() + 2.0) + 0.05;
                    let t = base[c] * 10f64.powf(-density);
                    rgb.push((t * u16::MAX as f64).round() as u16);
                }
            }
        }
        (rgb, base)
    }

    fn convert(conv: &Conversion, rgb: &[u16], n: usize) -> Vec<u16> {
        let stats = Stats::of(rgb, n, n);
        let mut out = vec![0u16; rgb.len()];
        prepare(conv, &stats).apply(rgb, &mut out);
        out
    }

    /// The pixel at column `x` of the middle row.
    fn at(rgb: &[u16], n: usize, x: usize) -> [u16; 3] {
        let i = ((n / 2) * n + x) * 3;
        [rgb[i], rgb[i + 1], rgb[i + 2]]
    }

    #[test]
    fn both_methods_turn_a_ramp_the_right_way_round_and_neutral() {
        let n = 64;
        let (neg, base) = ramp_negative(n);
        for method in [Method::Density, Method::Invert] {
            for picked in [None, Some(base)] {
                let conv = Conversion {
                    method,
                    base: picked,
                    ..Default::default()
                };
                let pos = convert(&conv, &neg, n);
                // Brighter scene, brighter positive, along the whole ramp.
                let mut last = 0u32;
                for x in 0..n {
                    let p = at(&pos, n, x);
                    let sum = p.iter().map(|&v| v as u32).sum::<u32>();
                    assert!(sum >= last, "{method:?} {x}: {sum} < {last}");
                    last = sum;
                }
                // A gray ramp stays gray: the orange mask is gone. Checked
                // in the middle, where neither end clips.
                let mid = at(&pos, n, n / 2);
                let spread = mid.iter().max().unwrap() - mid.iter().min().unwrap();
                assert!(spread < 2500, "{method:?} {picked:?}: {mid:?} isn't gray");
            }
        }
    }

    #[test]
    fn levels_reach_black_and_white() {
        let n = 64;
        let (neg, _) = ramp_negative(n);
        let pos = convert(&Conversion::default(), &neg, n);
        assert!(
            at(&pos, n, 0).iter().all(|&v| v < 2000),
            "{:?}",
            at(&pos, n, 0)
        );
        assert!(
            at(&pos, n, n - 1).iter().all(|&v| v > 63000),
            "{:?}",
            at(&pos, n, n - 1)
        );
    }

    #[test]
    fn as_is_copies_the_samples() {
        let n = 16;
        let (neg, _) = ramp_negative(n);
        let pos = convert(
            &Conversion {
                film: Film::AsIs,
                density: 0.5,
                bw: true,
                ..Default::default()
            },
            &neg,
            n,
        );
        assert_eq!(pos, neg);
    }

    #[test]
    fn bw_mix_gives_gray() {
        let n = 16;
        let (neg, _) = ramp_negative(n);
        let pos = convert(
            &Conversion {
                bw: true,
                ..Default::default()
            },
            &neg,
            n,
        );
        for px in pos.chunks_exact(3) {
            assert!(px[0] == px[1] && px[1] == px[2]);
        }
    }

    #[test]
    fn positive_film_is_only_decoded() {
        let rgb = vec![0, 32768, 65535];
        let stats = Stats::of(&rgb, 1, 1);
        let conv = Conversion {
            film: Film::Positive,
            source_gamma: 2.2,
            ..Default::default()
        };
        let mut out = vec![0; 3];
        prepare(&conv, &stats).apply(&rgb, &mut out);
        // Gamma 2.2 to linear to sRGB: close to where it started.
        assert_eq!(out[0], 0);
        assert_eq!(out[2], 65535);
        assert!((out[1] as i32 - 32768).abs() < 1200, "{}", out[1]);
    }

    #[test]
    fn resolve_fills_in_base_and_ends_and_keeps_what_was_set() {
        let n = 32;
        let (neg, base) = ramp_negative(n);
        let stats = Stats::of(&neg, n, n);
        let r = resolve(&Conversion::default(), &stats);
        let ends = r.ends.unwrap();
        for c in 0..3 {
            assert!(
                ends.clear[c] > ends.dense[c],
                "clear film lets more light through"
            );
        }
        // Resolved, it converts exactly as before.
        let mut a = vec![0u16; neg.len()];
        let mut b = vec![0u16; neg.len()];
        prepare(&Conversion::default(), &stats).apply(&neg, &mut a);
        prepare(&r, &stats).apply(&neg, &mut b);
        assert_eq!(a, b);
        // What was set stays.
        let set = Conversion {
            base: Some(base),
            ..Default::default()
        };
        assert_eq!(resolve(&set, &stats).base, Some(base));
    }

    #[test]
    fn merged_stats_count_both_pictures() {
        let a = Stats::of(&[0u16, 0, 0], 1, 1);
        let mut m = Stats::of(&[65535u16, 65535, 65535], 1, 1);
        m.merge(&a);
        let e = m.ends(1.0);
        assert_eq!(e.dense, [0.0; 3]);
        assert_eq!(e.clear, [1.0; 3]);
    }

    #[test]
    fn density_darkens_and_cyan_takes_red_away() {
        let n = 32;
        let (neg, _) = ramp_negative(n);
        let plain = convert(&Conversion::default(), &neg, n);
        let denser = convert(
            &Conversion {
                density: 0.3,
                ..Default::default()
            },
            &neg,
            n,
        );
        let cyan = convert(
            &Conversion {
                cmy: [0.2, 0.0, 0.0],
                ..Default::default()
            },
            &neg,
            n,
        );
        let mid = n / 2;
        let (p, d, c) = (at(&plain, n, mid), at(&denser, n, mid), at(&cyan, n, mid));
        assert!((0..3).all(|i| d[i] < p[i]), "{d:?} isn't darker than {p:?}");
        assert!(c[0] < p[0], "less red");
        assert_eq!((c[1], c[2]), (p[1], p[2]), "green and blue as they were");
    }

    #[test]
    fn sampled_base_is_the_area_mean() {
        let rgb: Vec<u16> = [65535u16, 32768, 0].repeat(100 * 100);
        let b = sample_base(&rgb, 100, 100, 0.5, 0.5, 1.0);
        assert!((b[0] - 1.0).abs() < 1e-9);
        assert!((b[1] - 0.5).abs() < 1e-4);
        assert_eq!(b[2], 0.0);
    }
}
