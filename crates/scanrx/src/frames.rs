//! Finding the frames on a preview of the holder (SPEC 4), for the film
//! format the roll is set to: how long a frame is along the film, and the
//! gap between frames, are the format's.
//!
//! The preview is turned to landscape, so the strips run across. Then:
//!
//! 1. **Strips:** bands of rows where most of the width isn't the holder's
//!    black plastic, at least 15 mm tall.
//! 2. **Film:** across each strip, from the first column that isn't black
//!    to where the lamp shows through an empty slot (clipped white).
//! 3. **Gaps:** the unexposed film between frames is the clearest part of
//!    a negative: the brightest columns that aren't clipped. Runs of
//!    columns well above the strip's median are gaps.
//! 4. **Frames:** the stretches between gaps (and the film's ends), kept
//!    when about a frame wide (36 mm on 35 mm film). A strip with no gaps found is cut
//!    into frames of that width from its start.
//!
//! A stretch as wide as two or more frames, whose gap was too faint to
//! find, is split evenly. The gaps also give each strip's **film base**:
//! their median color.

use serde::{Deserialize, Serialize};

/// The film's format (SPEC 5, Format): the frame's size, which sets the
/// boxes' shape with Ratio and frame finding's frame length and gaps.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Format {
    #[default]
    #[serde(rename = "35mm")]
    Mm35,
    #[serde(rename = "645")]
    F645,
    #[serde(rename = "6x6")]
    F66,
    #[serde(rename = "6x7")]
    F67,
    #[serde(rename = "6x8")]
    F68,
    #[serde(rename = "6x9")]
    F69,
    #[serde(rename = "4x5")]
    F45,
}

impl Format {
    /// The picture's length along the film, in millimeters (120 film's
    /// pictures are 56 mm across; 4x5's sheet, about 96 by 120).
    pub fn along_mm(self) -> f64 {
        match self {
            Format::Mm35 => 36.0,
            Format::F645 => 41.5,
            Format::F66 => 56.0,
            Format::F67 => 70.0,
            Format::F68 => 76.0,
            Format::F69 => 84.0,
            Format::F45 => 120.0,
        }
    }

    /// The usual gap between frames, and the widest a gap is taken to be
    /// (a wider bright run is a light frame). 120 cameras space their
    /// frames less evenly than 35 mm ones.
    fn gaps_mm(self) -> (f64, f64) {
        match self {
            Format::Mm35 => (2.0, 4.0),
            _ => (4.0, 10.0),
        }
    }
}

/// A frame: left, top, width, height as shares of the preview (0 to 1).
#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
pub struct Frame {
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
    /// Which strip, from 1 at the top.
    pub strip: usize,
}

/// What detection found.
#[derive(Debug, Clone, Serialize)]
pub struct Found {
    pub frames: Vec<Frame>,
    /// Each strip's film base from its gaps, as linear light (None
    /// without gaps). One holder can carry different films.
    pub bases: Vec<Option<[f64; 3]>>,
}

/// The strips' least height, in millimeters.
const STRIP_MIN_MM: f64 = 15.0;
/// Below this (linear), a sample is the holder's black plastic.
const BLACK: f64 = 0.02;
/// Above this, the lamp with nothing in the way.
const CLIPPED: f64 = 0.97;

/// Turn a portrait scan (strips running down) a quarter turn to the left,
/// so the strips run across. Returns the new width and height.
pub fn to_landscape(rgb: &[u16], width: usize, height: usize) -> (Vec<u16>, usize, usize) {
    let (w2, h2) = (height, width);
    let mut out = vec![0u16; rgb.len()];
    for y2 in 0..h2 {
        // Landscape (x2, y2) comes from portrait (width - 1 - y2, x2).
        let x = width - 1 - y2;
        for x2 in 0..w2 {
            let src = (x2 * width + x) * 3;
            let dst = (y2 * w2 + x2) * 3;
            out[dst..dst + 3].copy_from_slice(&rgb[src..src + 3]);
        }
    }
    (out, w2, h2)
}

/// Find the frames on a landscape preview at `dpi`.
pub fn detect(rgb: &[u16], width: usize, height: usize, dpi: u32, format: Format) -> Found {
    let mm = dpi as f64 / 25.4;
    let frame_mm = format.along_mm();
    let (gap_mm, gap_most_mm) = format.gaps_mm();
    // Each pixel's brightest channel: film shows through the orange mask.
    let lum: Vec<f64> = rgb
        .chunks_exact(3)
        .map(|p| *p.iter().max().unwrap() as f64 / u16::MAX as f64)
        .collect();
    let at = |x: usize, y: usize| lum[y * width + x];

    // 1. Strips.
    let mut bands = Vec::new();
    let mut start = None;
    for y in 0..=height {
        let film = y < height && {
            let n = (0..width).filter(|&x| at(x, y) > BLACK).count();
            n * 2 > width
        };
        match (film, start) {
            (true, None) => start = Some(y),
            (false, Some(s)) => {
                if (y - s) as f64 >= STRIP_MIN_MM * mm {
                    bands.push((s, y));
                }
                start = None;
            }
            _ => {}
        }
    }

    let mut frames = Vec::new();
    let mut bases = Vec::new();
    for (strip, &(y0, y1)) in bands.iter().enumerate() {
        // The band's middle half, for column means: away from its edges.
        let (my0, my1) = (y0 + (y1 - y0) / 4, y1 - (y1 - y0) / 4);
        let rows = (my1 - my0) as f64;
        let col: Vec<f64> = (0..width)
            .map(|x| (my0..my1).map(|y| at(x, y)).sum::<f64>() / rows)
            .collect();
        let clipped: Vec<bool> = (0..width)
            .map(|x| (my0..my1).filter(|&y| at(x, y) > CLIPPED).count() as f64 > rows * 0.6)
            .collect();

        // 2. The film: from the first non-black column to the first clipped
        // one after it (an empty slot), or the end.
        let Some(fx0) = (0..width).find(|&x| col[x] > BLACK * 2.0 && !clipped[x]) else {
            bases.push(None);
            continue;
        };
        let fx1 = (fx0..width).find(|&x| clipped[x]).unwrap_or(width);
        if ((fx1 - fx0) as f64) < frame_mm * mm * 0.5 {
            bases.push(None);
            continue;
        }

        // 3. Gaps: smoothed over about 1 mm, well above the film's median.
        let r = (mm / 2.0).max(1.0) as usize;
        let smooth: Vec<f64> = (fx0..fx1)
            .map(|x| {
                let (a, b) = (x.saturating_sub(r).max(fx0), (x + r + 1).min(fx1));
                col[a..b].iter().sum::<f64>() / (b - a) as f64
            })
            .collect();
        let mut sorted = smooth.clone();
        sorted.sort_by(|a, b| a.total_cmp(b));
        let median = sorted[sorted.len() / 2];
        let top = sorted[sorted.len() * 99 / 100];
        let line = median + (top - median) * 0.5;
        let mut gaps: Vec<(usize, usize)> = Vec::new();
        let mut g = None;
        for (i, &v) in smooth.iter().enumerate() {
            let x = fx0 + i;
            // A gap only between frames: not hugging the film's ends.
            let margin = (mm * 3.0) as usize;
            let inside = x > fx0 + margin && x + margin < fx1;
            match (v > line && inside, g) {
                (true, None) => g = Some(x),
                (false, Some(s)) => {
                    gaps.push((s, x));
                    g = None;
                }
                _ => {}
            }
        }
        // A real gap is narrow (under 4 mm on 35 mm film): a wide bright
        // run is a light frame, not unexposed film.
        gaps.retain(|&(a, b)| ((b - a) as f64) < gap_most_mm * mm && b > a);

        // This strip's film base: the median color of its gaps.
        let mut px: Vec<[u16; 3]> = Vec::new();
        for &(a, b) in &gaps {
            for y in my0..my1 {
                for x in a..b {
                    let i = (y * width + x) * 3;
                    px.push([rgb[i], rgb[i + 1], rgb[i + 2]]);
                }
            }
        }
        bases.push(median_color(&px));

        // 4. Frames between the edges.
        let spans = cut_spans(fx0, fx1, &gaps, frame_mm * mm, gap_mm * mm);
        // A hair in from each edge, so no gap or holder shows.
        let inset = (mm * 0.3) as usize;
        for (a, b) in spans {
            let (a, b) = (a + inset, b.saturating_sub(inset));
            let (t, u) = (y0 + inset, y1.saturating_sub(inset));
            frames.push(Frame {
                x: a as f64 / width as f64,
                y: t as f64 / height as f64,
                w: (b - a) as f64 / width as f64,
                h: (u - t) as f64 / height as f64,
                strip: strip + 1,
            });
        }
    }

    Found { frames, bases }
}

/// Frames along a stretch of film from `fx0` to `fx1` with `gaps` found
/// between them: the stretches between gaps (and the film's ends), kept when
/// about `want` long; one as long as two or more frames, whose gap was too
/// faint to find, split evenly; with no gaps, frames of `want` from the
/// start. None longer than a frame.
fn cut_spans(
    fx0: usize,
    fx1: usize,
    gaps: &[(usize, usize)],
    want: f64,
    gap: f64,
) -> Vec<(usize, usize)> {
    let mut edges = vec![fx0];
    for &(a, b) in gaps {
        edges.push(a);
        edges.push(b);
    }
    edges.push(fx1);
    let pitch = want + gap;
    let mut spans: Vec<(usize, usize)> = Vec::new();
    for p in edges.chunks_exact(2) {
        let (a, b) = (p[0], p[1]);
        let w = (b - a) as f64;
        // Two or more frames whose gap was too faint to see: as many
        // frame pitches wide, give or take, so split evenly.
        let k = ((w + gap) / pitch).round();
        if k >= 2.0 && (w - (k * pitch - gap)).abs() < pitch * 0.15 {
            let each = (w + gap) / k;
            for i in 0..k as usize {
                let s = a as f64 + each * i as f64;
                spans.push((s as usize, (s + each - gap) as usize));
            }
        } else if w > want * 0.6 && w < want * 1.25 {
            spans.push((a, b));
        }
    }
    if gaps.is_empty() {
        // No gaps found: frames of the usual width from the start.
        spans.clear();
        let mut x = fx0 as f64;
        while x + want * 0.6 <= fx1 as f64 {
            spans.push((x as usize, ((x + want) as usize).min(fx1)));
            x += want + gap;
        }
    }
    // No wider than a frame: the film's ends carry clear leader past
    // the last frame. Keep the side next to a gap (the end of the
    // first span, the start of the others).
    let most = want as usize;
    for (i, s) in spans.iter_mut().enumerate() {
        if s.1 - s.0 > most {
            if i == 0 && s.0 == fx0 && !gaps.is_empty() {
                s.0 = s.1 - most;
            } else {
                s.1 = s.0 + most;
            }
        }
    }
    spans
}

/// Find the frames on a strip scan opened as a file (SPEC 5): one strip
/// filling the picture, its frames along the long side. Without a known
/// resolution, sizes come from the strip itself: its width across is about
/// the format's picture plus some rebate, which gives a first guess at a
/// frame's length; then the strip's own rhythm, the distance at which it
/// best repeats itself (the gaps recur every frame), sets the pitch. On a
/// `positive` the gaps between frames are dark, on a negative clear.
pub fn on_strip(
    rgb: &[u16],
    width: usize,
    height: usize,
    format: Format,
    positive: bool,
) -> Vec<Frame> {
    let across_h = width >= height;
    let (len, wide) = if across_h {
        (width, height)
    } else {
        (height, width)
    };
    if len < 16 || wide < 16 {
        return vec![];
    }
    // A sample's brightness by its place along the strip and across it.
    let at = |i: usize, j: usize| -> f64 {
        let (x, y) = if across_h { (i, j) } else { (j, i) };
        let k = (y * width + x) * 3;
        let v = *rgb[k..k + 3].iter().max().unwrap() as f64 / u16::MAX as f64;
        if positive { 1.0 - v } else { v }
    };
    // The picture's size across and along, in mm, and so a frame's length
    // in pixels: the strip is taken as its picture and about 12% more.
    let pic_across = match format {
        Format::Mm35 => 24.0,
        Format::F45 => 96.0,
        _ => 56.0,
    };
    let mut want = wide as f64 / (pic_across * 1.12) * format.along_mm();
    // One frame, or a sheet: the whole picture.
    if want >= len as f64 * 0.8 {
        return vec![Frame {
            x: 0.0,
            y: 0.0,
            w: 1.0,
            h: 1.0,
            strip: 1,
        }];
    }
    let (gap_mm, gap_most_mm) = format.gaps_mm();
    let mut gap = gap_mm * (want / format.along_mm());

    // Means across the strip's middle half, smoothed a little.
    let (j0, j1) = (wide / 4, wide - wide / 4);
    let col: Vec<f64> = (0..len)
        .map(|i| (j0..j1).map(|j| at(i, j)).sum::<f64>() / (j1 - j0) as f64)
        .collect();
    let r = (wide / 60).max(1);
    let smooth: Vec<f64> = (0..len)
        .map(|i| {
            let (a, b) = (i.saturating_sub(r), (i + r + 1).min(len));
            col[a..b].iter().sum::<f64>() / (b - a) as f64
        })
        .collect();
    let mut sorted = smooth.clone();
    sorted.sort_by(|a, b| a.total_cmp(b));
    let median = sorted[sorted.len() / 2];
    let top = sorted[sorted.len() * 99 / 100];
    let line = median + (top - median) * 0.5;

    // The pitch: where the strip best repeats itself, within 30% of the
    // guess either way. Slow changes (the pictures themselves) are taken
    // out first, so the narrow gaps carry the rhythm.
    let pitch0 = want + gap;
    let w = ((pitch0 / 4.0) as usize).max(1);
    let detail: Vec<f64> = (0..len)
        .map(|i| {
            let (a, b) = (i.saturating_sub(w), (i + w + 1).min(len));
            smooth[i] - smooth[a..b].iter().sum::<f64>() / (b - a) as f64
        })
        .collect();
    let (lo, hi) = (
        (pitch0 * 0.7) as usize,
        ((pitch0 * 1.3) as usize).min(len / 2),
    );
    let best = (lo.max(1)..=hi)
        .map(|lag| {
            let n = len - lag;
            let c = (0..n).map(|i| detail[i] * detail[i + lag]).sum::<f64>() / n as f64;
            (lag, c)
        })
        .max_by(|a, b| a.1.total_cmp(&b.1));
    if let Some((lag, c)) = best
        && c > 0.0
    {
        let scale = lag as f64 / pitch0;
        want *= scale;
        gap *= scale;
    }
    let px_mm = want / format.along_mm();

    let margin = wide / 10;
    let mut gaps: Vec<(usize, usize)> = Vec::new();
    let mut g = None;
    for (i, &v) in smooth.iter().enumerate() {
        let inside = i > margin && i + margin < len;
        match (v > line && inside, g) {
            (true, None) => g = Some(i),
            (false, Some(s)) => {
                gaps.push((s, i));
                g = None;
            }
            _ => {}
        }
    }
    gaps.retain(|&(a, b)| b > a && ((b - a) as f64) < gap_most_mm * px_mm * 1.5);

    // Several gaps: their spacing is the pitch, truer than the guess.
    if gaps.len() >= 2 {
        let centers: Vec<f64> = gaps.iter().map(|&(a, b)| (a + b) as f64 / 2.0).collect();
        let mut steps: Vec<f64> = centers.windows(2).map(|w| w[1] - w[0]).collect();
        steps.sort_by(|a, b| a.total_cmp(b));
        let step = steps[steps.len() / 2];
        let mut widths: Vec<f64> = gaps.iter().map(|&(a, b)| (b - a) as f64).collect();
        widths.sort_by(|a, b| a.total_cmp(b));
        let pitch = want + gap;
        if step > pitch * 0.7 && step < pitch * 1.4 {
            gap = widths[widths.len() / 2];
            want = step - gap;
        }
    }

    let spans = cut_spans(0, len, &gaps, want, gap);
    // Across: the picture's share of the strip, centered.
    let shape = pic_across / format.along_mm();
    let fw = (want * shape).min(wide as f64);
    let c0 = (wide as f64 - fw) / 2.0;
    spans
        .into_iter()
        .map(|(a, b)| {
            let (along0, along_n) = (a as f64 / len as f64, (b - a) as f64 / len as f64);
            let (across0, across_n) = (c0 / wide as f64, fw / wide as f64);
            if across_h {
                Frame {
                    x: along0,
                    y: across0,
                    w: along_n,
                    h: across_n,
                    strip: 1,
                }
            } else {
                Frame {
                    x: across0,
                    y: along0,
                    w: across_n,
                    h: along_n,
                    strip: 1,
                }
            }
        })
        .collect()
}

/// The median of each channel, as linear light; None for no pixels.
fn median_color(px: &[[u16; 3]]) -> Option<[f64; 3]> {
    (!px.is_empty()).then(|| {
        std::array::from_fn(|c| {
            let mut v: Vec<u16> = px.iter().map(|p| p[c]).collect();
            v.sort_unstable();
            v[v.len() / 2] as f64 / u16::MAX as f64
        })
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A landscape holder at `dpi`: black plastic, two strips of film, each
    /// with `n` frames 36 mm wide separated by 2 mm gaps of clear base,
    /// and the lamp through the empty rest of the slot.
    fn holder(dpi: u32, n: [usize; 2]) -> (Vec<u16>, usize, usize) {
        let mm = dpi as f64 / 25.4;
        let (w, h) = ((240.0 * mm) as usize, (68.0 * mm) as usize);
        let mut rgb = vec![0u16; w * h * 3];
        let base = [52000u16, 30000, 16000];
        let mut put =
            |x: usize, y: usize, c: [u16; 3]| rgb[(y * w + x) * 3..][..3].copy_from_slice(&c);
        for (s, &frames) in n.iter().enumerate() {
            let y0 = ((6.0 + s as f64 * 32.0) * mm) as usize;
            let y1 = y0 + (25.0 * mm) as usize;
            let x0 = (10.0 * mm) as usize;
            let film_end = x0 + (frames as f64 * 38.0 * mm) as usize;
            for y in y0..y1 {
                for x in x0..(220.0 * mm) as usize {
                    let c = if x >= film_end {
                        [65535; 3]
                    } else {
                        let into = ((x - x0) as f64 / mm) % 38.0;
                        if into >= 36.0 {
                            base
                        } else {
                            // A frame: denser than the base, with some texture.
                            let k = 0.35 + 0.15 * (((x / 7 + y / 5) % 3) as f64);
                            base.map(|b| (b as f64 * k) as u16)
                        }
                    };
                    put(x, y, c);
                }
            }
        }
        (rgb, w, h)
    }

    /// A landscape 120 holder at `dpi`: one strip, 61 mm tall, of `n`
    /// frames `along` mm long, 56 mm across, `gap` mm apart.
    fn holder_120(dpi: u32, n: usize, along: f64, gap: f64) -> (Vec<u16>, usize, usize) {
        let mm = dpi as f64 / 25.4;
        let (w, h) = ((260.0 * mm) as usize, (75.0 * mm) as usize);
        let mut rgb = vec![0u16; w * h * 3];
        let base = [52000u16, 30000, 16000];
        let (y0, y1) = ((7.0 * mm) as usize, (68.0 * mm) as usize);
        let x0 = (8.0 * mm) as usize;
        let film_end = x0 + (n as f64 * (along + gap) * mm) as usize;
        for y in y0..y1 {
            for x in x0..(250.0 * mm) as usize {
                let into = (x - x0) as f64 / mm % (along + gap);
                // The picture is 56 mm of the film's 61; the rebate is base.
                let rebate = y < y0 + (2.5 * mm) as usize || y > y1 - (2.5 * mm) as usize;
                let c = if x >= film_end {
                    [65535; 3]
                } else if into >= along || rebate {
                    base
                } else {
                    let k = 0.35 + 0.15 * (((x / 7 + y / 5) % 3) as f64);
                    base.map(|b| (b as f64 * k) as u16)
                };
                rgb[(y * w + x) * 3..][..3].copy_from_slice(&c);
            }
        }
        (rgb, w, h)
    }

    #[test]
    fn finds_6x7_frames_on_a_120_strip() {
        let (rgb, w, h) = holder_120(200, 3, 70.0, 5.0);
        let found = detect(&rgb, w, h, 200, Format::F67);
        assert_eq!(found.frames.len(), 3, "{:?}", found.frames);
        for f in &found.frames {
            let wmm = f.w * w as f64 / (200.0 / 25.4);
            assert!((66.0..71.0).contains(&wmm), "{wmm} mm long");
        }
    }

    #[test]
    fn finds_each_frame_and_the_base() {
        let (rgb, w, h) = holder(400, [4, 3]);
        let found = detect(&rgb, w, h, 400, Format::Mm35);
        let per = |s| found.frames.iter().filter(|f| f.strip == s).count();
        assert_eq!((per(1), per(2)), (4, 3), "{:?}", found.frames);
        // Each about 36 mm wide and 25 mm tall.
        for f in &found.frames {
            let wmm = f.w * w as f64 / (400.0 / 25.4);
            let hmm = f.h * h as f64 / (400.0 / 25.4);
            assert!((33.0..37.0).contains(&wmm), "{wmm} mm wide");
            assert!((23.0..26.0).contains(&hmm), "{hmm} mm tall");
        }
        assert_eq!(found.bases.len(), 2);
        let base = found.bases[0].expect("a base from the gaps");
        assert!((base[0] - 52000.0 / 65535.0).abs() < 0.01, "{base:?}");
        assert!((base[2] - 16000.0 / 65535.0).abs() < 0.01, "{base:?}");
    }

    #[test]
    fn a_faint_gap_still_splits_two_frames() {
        let dpi = 400;
        let mm = dpi as f64 / 25.4;
        let (mut rgb, w, h) = holder(dpi, [4, 4]);
        // Paint over the gap between frames 2 and 3 of strip 1 (84 to 86 mm
        // across, 6 to 31 mm down) with frame density.
        for y in (6.0 * mm) as usize..(31.0 * mm) as usize {
            for x in (84.0 * mm) as usize..(86.0 * mm) as usize {
                rgb[(y * w + x) * 3..][..3].copy_from_slice(&[26000, 15000, 8000]);
            }
        }
        let found = detect(&rgb, w, h, dpi, Format::Mm35);
        let strip1: Vec<_> = found.frames.iter().filter(|f| f.strip == 1).collect();
        assert_eq!(strip1.len(), 4, "{strip1:?}");
        // The split lands near the hidden gap.
        let edge = (strip1[1].x + strip1[1].w) * w as f64 / mm;
        assert!((82.0..86.0).contains(&edge), "frame 2 ends at {edge} mm");
    }

    #[test]
    fn an_empty_holder_has_no_frames() {
        let (w, h) = (900, 300);
        let found = detect(&vec![0u16; w * h * 3], w, h, 400, Format::Mm35);
        assert!(found.frames.is_empty());
        assert!(found.bases.is_empty());
    }

    #[test]
    fn landscape_turns_a_quarter_left() {
        // Portrait 2 wide, 3 tall, each pixel its index.
        let rgb: Vec<u16> = (0..6).flat_map(|i| [i, i, i]).collect();
        let (out, w, h) = to_landscape(&rgb, 2, 3);
        assert_eq!((w, h), (3, 2));
        // The top row of the landscape is the portrait's right column,
        // top to bottom.
        let px = |x: usize, y: usize| out[(y * w + x) * 3];
        assert_eq!([px(0, 0), px(1, 0), px(2, 0)], [1, 3, 5]);
        assert_eq!([px(0, 1), px(1, 1), px(2, 1)], [0, 2, 4]);
    }

    /// A 35 mm strip scan as a file: `across` mm wide at `px_mm` pixels a
    /// mm, `n` frames 36 mm long, 2 mm gaps, from 1 mm in. Each frame a
    /// ramp of its own; gaps clear (bright) on a negative, dark on a
    /// positive. Turned upright when `portrait`.
    fn strip_file(
        n: usize,
        px_mm: f64,
        positive: bool,
        portrait: bool,
        across: f64,
    ) -> (Vec<u16>, usize, usize) {
        let (len, wide) = (
            ((n as f64 * 38.0 + 2.0) * px_mm) as usize,
            (across * px_mm) as usize,
        );
        let gap = if positive { 1500u16 } else { 52000u16 };
        let (w, h) = if portrait { (wide, len) } else { (len, wide) };
        let mut rgb = vec![0u16; w * h * 3];
        for y in 0..h {
            for x in 0..w {
                let along = if portrait { y } else { x } as f64 / px_mm;
                let into = (along - 1.0).rem_euclid(38.0);
                let k = ((along - 1.0).max(0.0) / 38.0) as u32;
                let frame = (14000 + (k % 3) * 9000 + (into * 200.0) as u32) as u16;
                let v = if along < 1.0 || into >= 36.0 {
                    gap
                } else {
                    frame
                };
                rgb[(y * w + x) * 3..(y * w + x) * 3 + 3].copy_from_slice(&[v, v, v]);
            }
        }
        (rgb, w, h)
    }

    #[test]
    fn finds_frames_on_a_strip_file() {
        for (positive, portrait, across) in [
            (false, false, 27.0),
            (true, false, 27.0),
            (false, true, 27.0),
            // Cropped closer, or wider with the sprocket holes: the first
            // guess is off, and the strip's rhythm puts it right.
            (false, false, 23.0),
            (true, true, 33.0),
        ] {
            let (rgb, w, h) = strip_file(5, 12.0, positive, portrait, across);
            let found = on_strip(&rgb, w, h, Format::Mm35, positive);
            assert_eq!(
                found.len(),
                5,
                "positive {positive}, portrait {portrait}, {across} mm: {found:?}"
            );
            // The third frame starts about 77 mm in (1 + 2 * 38).
            let f = &found[2];
            let (start, len) = if portrait {
                (f.y * h as f64, h)
            } else {
                (f.x * w as f64, w)
            };
            let mm = start / 12.0;
            assert!((76.0..79.0).contains(&mm), "starts at {mm} mm of {len} px");
        }
    }

    #[test]
    fn a_sheet_is_one_frame() {
        // A 4x5 sheet scanned whole, 500 by 400 pixels.
        let (w, h) = (500, 400);
        let rgb = vec![20000u16; w * h * 3];
        let found = on_strip(&rgb, w, h, Format::F45, false);
        assert_eq!(found.len(), 1);
        assert_eq!((found[0].w, found[0].h), (1.0, 1.0));
    }
}
