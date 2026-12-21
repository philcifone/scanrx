//! Open negatives (SPEC 5): each file is read once into a preview, a
//! downscaled 16-bit RGB copy that every live render works from. The full
//! picture isn't kept: Save and Export read the file again, so a 500 MB
//! strip scan doesn't sit in memory. A project (`.snrx`, project.rs) opens
//! as its negative, with the conversion it was saved with.
//!
//! A file may be cut into frames (a strip scan): each is an [`Area`] of it,
//! rendered and exported on its own (SPEC 6, Export). A strip's frame cut
//! from the preview would be a few hundred pixels across, so a file much
//! larger than its preview also keeps a sharper copy ([`Detail`]): a
//! frame's pixels on screen come from that, its conversion still from the
//! preview, so the screen and Export agree.

use crate::sync::Grab;
use std::collections::HashMap;
use std::io::Cursor;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::sync::atomic::{AtomicU64, Ordering};

use anyhow::{Context, Result, bail};
use image::{DynamicImage, ImageFormat};
use rx_film::{Conversion, Ends, Stats};
use serde::{Deserialize, Serialize};

pub use crate::holder::{Area, Cut};

/// The long side of a preview, in pixels: sharp on a large screen, small
/// enough to render while a slider moves.
const PREVIEW_LONG: u32 = 1600;
/// The most memory one file's decoding may take: a 6400 dpi 120 strip at
/// 16 bits in color is about 3 GB.
const MAX_DECODE: u64 = 4 << 30;
/// A sharper copy's short side, in pixels: about a strip's frame height,
/// so a frame cut from it is as sharp as a preview.
const DETAIL_SHORT: u32 = 1200;
/// A sharper copy's long side at most: a long 35 mm strip is about
/// 7800 pixels at DETAIL_SHORT, some 56 MB.
const DETAIL_LONG: u32 = 12000;
/// A frame's long side on screen at most, cut from the sharper copy.
const FRAME_LONG: u32 = 1600;
/// The long side of a thumbnail in the top strip.
const THUMB_LONG: u32 = 320;

/// One open file.
pub struct Doc {
    pub name: String,
    /// Where it came from: Save reads it again at full size.
    pub path: PathBuf,
    /// The file's own size.
    pub width: u32,
    pub height: u32,
    /// The preview: RGB, 16 bits a sample.
    pub rgb: Vec<u16>,
    pub pw: usize,
    pub ph: usize,
    pub stats: Stats,
    /// The thumbnail as a JPEG: the negative as it is, or a project's
    /// positive.
    pub thumb: Vec<u8>,
    /// What a project was saved with; None for a plain file.
    pub project: Option<Saved>,
    /// How the file encodes light, when it says (source.rs).
    pub source: Option<f64>,
    /// A sharper copy for its frames, when the file is much larger than
    /// the preview.
    pub detail: Option<Detail>,
    /// The resolution the file says it was made at, if it says.
    pub dpi: Option<u32>,
}

/// A copy of a file sharper than its preview, for the frames cut from it:
/// RGB, 16 bits a sample.
pub struct Detail {
    pub rgb: Vec<u16>,
    pub width: usize,
    pub height: usize,
}

/// A project's facts, for the page: it starts the file with them.
#[derive(Serialize, Clone)]
pub struct Saved {
    pub conversion: Conversion,
    /// The scan's resolution; None for a project made from a file.
    pub dpi: Option<u32>,
}

/// What the browser learns about an open file.
#[derive(Serialize, Clone)]
pub struct DocInfo {
    pub id: u64,
    pub name: String,
    pub width: u32,
    pub height: u32,
    pub project: Option<Saved>,
    /// Source (1.0, 1.8 or 2.2), when the file says.
    pub source: Option<f64>,
    /// Its resolution, when the file says (a page's size in a PDF).
    pub dpi: Option<u32>,
}

/// Every open file, by id.
#[derive(Default)]
pub struct Docs {
    next: AtomicU64,
    open: Mutex<HashMap<u64, std::sync::Arc<Doc>>>,
}

impl Docs {
    /// Open a file. It takes the place of any other (SPEC 5: one file
    /// open at a time), so a page reloaded or closed without closing its
    /// file leaves nothing held for long: the next file opened frees it.
    pub fn add(&self, doc: Doc) -> DocInfo {
        let id = self.next.fetch_add(1, Ordering::Relaxed) + 1;
        self.open.grab().clear();
        self.put(id, doc)
    }

    /// Put a doc under `id`, replacing what was there (a project read
    /// again after Save).
    pub fn put(&self, id: u64, doc: Doc) -> DocInfo {
        let info = DocInfo {
            id,
            name: doc.name.clone(),
            width: doc.width,
            height: doc.height,
            project: doc.project.clone(),
            source: doc.source,
            dpi: doc.dpi,
        };
        self.open.grab().insert(id, std::sync::Arc::new(doc));
        info
    }

    pub fn get(&self, id: u64) -> Option<std::sync::Arc<Doc>> {
        self.open.grab().get(&id).cloned()
    }

    pub fn close(&self, id: u64) -> bool {
        self.open.grab().remove(&id).is_some()
    }
}

/// Read a file into a [`Doc`]. Slow for a big scan (seconds): run it on a
/// blocking thread.
pub fn read(path: &Path) -> Result<Doc> {
    if crate::project::is_project_file(path) {
        return read_project(path);
    }
    let reader = image::ImageReader::open(path)
        .with_context(|| format!("opening {}", path.display()))?
        .with_guessed_format()?;
    let (img, icc) = decode(reader).with_context(|| format!("reading {}", path.display()))?;
    let sixteen = matches!(
        img.color(),
        image::ColorType::L16
            | image::ColorType::La16
            | image::ColorType::Rgb16
            | image::ColorType::Rgba16
            | image::ColorType::Rgb32F
            | image::ColorType::Rgba32F
    );
    let source = crate::source::guess(path, icc.as_deref(), sixteen);
    let mut doc = from_image(img, path, None, None)?;
    doc.source = source;
    doc.dpi = dpi_of(path);
    Ok(doc)
}

/// The resolution a picture says it was made at: a TIFF's XResolution, or
/// a JPEG's JFIF density, in dots an inch (from a centimeter's too). None
/// when it doesn't say, or says something no scan is (a JFIF's 1:1 is
/// only an aspect ratio).
pub fn dpi_of(path: &Path) -> Option<u32> {
    use std::io::Read;
    let mut head = Vec::new();
    std::fs::File::open(path)
        .ok()?
        .take(64 * 1024)
        .read_to_end(&mut head)
        .ok()?;
    let (per, unit) = if head.starts_with(&[0xff, 0xd8]) {
        jfif_density(&head)?
    } else if head.starts_with(b"II") || head.starts_with(b"MM") {
        tiff_resolution(path)?
    } else {
        return None;
    };
    let dpi = match unit {
        Unit::Inch => per,
        Unit::Cm => per * 2.54,
    };
    let dpi = dpi.round() as u32;
    (50..=20000).contains(&dpi).then_some(dpi)
}

enum Unit {
    Inch,
    Cm,
}

/// A JPEG's JFIF density (APP0), its X value and unit.
fn jfif_density(b: &[u8]) -> Option<(f64, Unit)> {
    let mut i = 2;
    while i + 4 <= b.len() && b[i] == 0xff {
        let marker = b[i + 1];
        let len = u16::from_be_bytes([b[i + 2], b[i + 3]]) as usize;
        let seg = b.get(i + 4..i + 2 + len)?;
        if marker == 0xe0 && seg.starts_with(b"JFIF\0") && seg.len() >= 12 {
            let x = u16::from_be_bytes([seg[8], seg[9]]) as f64;
            return match seg[7] {
                1 => Some((x, Unit::Inch)),
                2 => Some((x, Unit::Cm)),
                _ => None,
            };
        }
        // The pictures' data starts: no JFIF before it.
        if marker == 0xda {
            return None;
        }
        i += 2 + len;
    }
    None
}

/// A TIFF's XResolution and ResolutionUnit (inch when it doesn't say;
/// none says nothing).
fn tiff_resolution(path: &Path) -> Option<(f64, Unit)> {
    use tiff::decoder::{Decoder, ifd::Value};
    use tiff::tags::Tag;
    let file = std::io::BufReader::new(std::fs::File::open(path).ok()?);
    let mut d = Decoder::new(file).ok()?;
    let x = match d.find_tag(Tag::XResolution).ok()?? {
        Value::Rational(n, den) if den > 0 => n as f64 / den as f64,
        _ => return None,
    };
    match d
        .find_tag_unsigned::<u16>(Tag::ResolutionUnit)
        .ok()?
        .unwrap_or(2)
    {
        2 => Some((x, Unit::Inch)),
        3 => Some((x, Unit::Cm)),
        _ => None,
    }
}

/// A project: its negative, its positive's preview as the thumbnail, and
/// the conversion it was saved with.
fn read_project(path: &Path) -> Result<Doc> {
    let p = crate::project::read(path)?;
    let reader = image::ImageReader::new(Cursor::new(&p.negative)).with_guessed_format()?;
    let (img, _) = decode(reader).context("reading the project's negative")?;
    let thumb = crate::project::preview_of(path)
        .ok()
        .and_then(|b| image::load_from_memory(&b).ok())
        .map(|i| jpeg(&i.thumbnail(THUMB_LONG, THUMB_LONG)))
        .transpose()?;
    let source = Some(p.sidecar.conversion.source_gamma);
    let saved = Saved {
        conversion: p.sidecar.conversion,
        dpi: p.sidecar.scan.map(|s| s.dpi),
    };
    let dpi = saved.dpi;
    let mut doc = from_image(img, path, thumb, Some(saved))?;
    doc.dpi = dpi;
    doc.source = source;
    Ok(doc)
}

/// Decode, allowing up to [`MAX_DECODE`]: a whole 120 strip at 3200 dpi and
/// 16 bits is over 500 MB, past the decoder's default limit of 512 MB.
/// Also the file's color profile, if it has one.
fn decode<R: std::io::BufRead + std::io::Seek>(
    mut reader: image::ImageReader<R>,
) -> Result<(DynamicImage, Option<Vec<u8>>)> {
    use image::ImageDecoder;
    let mut limits = image::Limits::default();
    limits.max_alloc = Some(MAX_DECODE);
    reader.limits(limits);
    let mut decoder = reader.into_decoder()?;
    let icc = decoder.icc_profile().ok().flatten();
    Ok((DynamicImage::from_decoder(decoder)?, icc))
}

/// The file's full picture as 16-bit RGB: a project's negative, or the
/// file itself. Slow for a big scan.
pub(crate) fn full_picture(doc: &Doc) -> Result<image::ImageBuffer<image::Rgb<u16>, Vec<u16>>> {
    let img = if doc.project.is_some() {
        let p = crate::project::read(&doc.path)?;
        let reader = image::ImageReader::new(Cursor::new(&p.negative)).with_guessed_format()?;
        decode(reader).context("reading the project's negative")?.0
    } else {
        let reader = image::ImageReader::open(&doc.path)
            .with_context(|| format!("opening {}", doc.path.display()))?
            .with_guessed_format()?;
        decode(reader)
            .with_context(|| format!("reading {}", doc.path.display()))?
            .0
    };
    Ok(img.into_rgb16())
}

/// The pixels of a picture (RGB, 16 bits) inside `a`, with their size;
/// None for a box under 8 pixels.
pub fn crop(
    rgb: &[u16],
    width: usize,
    height: usize,
    a: &Area,
) -> Option<(Vec<u16>, usize, usize)> {
    let x0 = (a.x.clamp(0.0, 1.0) * width as f64) as usize;
    let y0 = (a.y.clamp(0.0, 1.0) * height as f64) as usize;
    let x1 = ((a.x + a.w).clamp(0.0, 1.0) * width as f64) as usize;
    let y1 = ((a.y + a.h).clamp(0.0, 1.0) * height as f64) as usize;
    if x1 <= x0 + 8 || y1 <= y0 + 8 {
        return None;
    }
    let (w, h) = (x1 - x0, y1 - y0);
    let mut out = Vec::with_capacity(w * h * 3);
    for y in y0..y1 {
        out.extend_from_slice(&rgb[(y * width + x0) * 3..(y * width + x1) * 3]);
    }
    Some((out, w, h))
}

impl Doc {
    /// The statistics of the preview in `a` (all of it for None).
    pub fn stats_of(&self, a: Option<&Area>) -> Option<Stats> {
        match a {
            None => Some(self.stats.clone()),
            Some(a) => {
                let (rgb, w, h) = crop(&self.rgb, self.pw, self.ph, a)?;
                Some(Stats::of(&rgb, w, h))
            }
        }
    }

    /// The pixels of the frame in `a` as the screen shows them: from the
    /// sharper copy, no larger than [`FRAME_LONG`]; None without one (the
    /// preview's own crop serves).
    pub fn sharp(&self, a: &Area) -> Option<(Vec<u16>, usize, usize)> {
        let d = self.detail.as_ref()?;
        let (rgb, w, h) = crop(&d.rgb, d.width, d.height, a)?;
        if w.max(h) as u32 <= FRAME_LONG {
            return Some((rgb, w, h));
        }
        let buf = image::ImageBuffer::<image::Rgb<u16>, _>::from_raw(w as u32, h as u32, rgb)?;
        let small = DynamicImage::ImageRgb16(buf)
            .thumbnail(FRAME_LONG, FRAME_LONG)
            .into_rgb16();
        let (w, h) = (small.width() as usize, small.height() as usize);
        Some((small.into_raw(), w, h))
    }

    /// A frame cut from the file (the preview in `a`), with its conversion
    /// as it runs: the film base the whole file's when none is set (its
    /// clearest part takes in the gaps between frames), and the ends the
    /// frame's own, or the roll's under Balance Roll.
    pub fn resolve(&self, a: &Area, conv: &Conversion, roll: Option<&Stats>) -> Result<Cut> {
        let Some((rgb, width, height)) = crop(&self.rgb, self.pw, self.ph, a) else {
            bail!("That frame is too small to show.");
        };
        let mut conv = conv.clone();
        if conv.base.is_none() {
            conv.base = Some(self.stats.auto_base(conv.source_gamma.clamp(0.5, 3.0)));
        }
        let stats = Stats::of(&rgb, width, height);
        let conversion = rx_film::resolve_in_roll(&conv, &stats, roll);
        Ok(Cut {
            rgb,
            width,
            height,
            stats,
            conversion,
        })
    }
}

/// One file (or frame) of an export: its name, its part of the file
/// (None: all of it), its settings, and its roll's statistics.
pub struct ExportItem {
    pub name: String,
    pub area: Option<Area>,
    pub render: Render,
    pub roll: Option<Stats>,
}

/// Export a file's frames (SPEC 6, Export): the file read once at full
/// size, then each item converted as the screen showed it (resolved on the
/// preview) and written as `output` and `format` say, never replacing a
/// file. `done` hears each file's name as it is written.
pub fn export(
    doc: &Doc,
    folder: &Path,
    output: crate::export::Output,
    format: crate::export::Format,
    items: &[ExportItem],
    done: &mut dyn FnMut(&str),
) -> Result<()> {
    use crate::export::{self, Made, Sidecar};
    // What the conversion leaves to the picture, from the preview, before
    // the slow read.
    let convs = items
        .iter()
        .map(|it| match &it.area {
            Some(a) => Ok(doc
                .resolve(a, &it.render.conversion, it.roll.as_ref())?
                .conversion),
            None => Ok(rx_film::resolve_in_roll(
                &it.render.conversion,
                &doc.stats,
                it.roll.as_ref(),
            )),
        })
        .collect::<Result<Vec<Conversion>>>()?;
    // A project's own facts carry over: how it was scanned, and the turn
    // its negative already has.
    let before = match doc.project {
        Some(_) => {
            let p = crate::project::read(&doc.path)?.sidecar;
            Some((p.scan, p.made_from, p.turns, p.flip))
        }
        None => None,
    };
    let full = full_picture(doc)?;
    let (fw, fh) = (full.width() as usize, full.height() as usize);
    for (it, conversion) in items.iter().zip(convs) {
        let (rgb, w, h) = match &it.area {
            Some(a) => crop(full.as_raw(), fw, fh, a).context("a frame outside the file")?,
            None => (full.as_raw().clone(), fw, fh),
        };
        let stats = Stats::of(&rgb, w, h);
        let render = Render {
            conversion,
            negative: false,
            turns: it.render.turns,
            flip: it.render.flip,
        };
        let pos = convert_view(
            &View {
                rgb: &rgb,
                width: w,
                height: h,
                stats: &stats,
            },
            &render,
        )?;
        let (scan, made_from, turns, flip) = match &before {
            Some((scan, made_from, t, f)) => {
                let (turns, flip) = crate::project::compose((*t, *f), (render.turns, render.flip));
                (scan.clone(), made_from.clone(), turns, flip)
            }
            None => (None, Some(doc.name.clone()), render.turns, render.flip),
        };
        let car = Sidecar {
            version: export::SIDECAR_VERSION,
            scanrx: env!("CARGO_PKG_VERSION").into(),
            negative: Some("negative.tif".into()),
            made_from,
            scan,
            turns,
            flip,
            conversion: render.conversion.clone(),
        };
        let (turns, flip) = (render.turns, render.flip);
        let negative = Box::new(move || {
            let neg = image::ImageBuffer::<image::Rgb<u16>, _>::from_raw(w as u32, h as u32, rgb)
                .expect("sized");
            orient(DynamicImage::ImageRgb16(neg), turns, flip)
        });
        export::write_frame(
            folder,
            &output.files(&it.name, format),
            Made {
                name: &it.name,
                sidecar: &car,
                positive: &pos,
                negative,
            },
            done,
        )?;
    }
    Ok(())
}

/// The preview, statistics and thumbnail of a decoded picture.
fn from_image(
    img: DynamicImage,
    path: &Path,
    thumb: Option<Vec<u8>>,
    project: Option<Saved>,
) -> Result<Doc> {
    let (width, height) = (img.width(), img.height());
    // A sharper copy for a strip (twice as long as wide or more), when its
    // short side is well over the preview's: the preview leaves its frames
    // small. One picture needs none. `thumbnail` averages areas: fast on a
    // huge scan, and fine for a downscale (it isn't meant for enlarging).
    let (long, short) = (width.max(height), width.min(height));
    let preview_short = (short as u64 * PREVIEW_LONG as u64 / long.max(1) as u64) as u32;
    let strip = long >= short * 2;
    let detail = if strip && long > PREVIEW_LONG && short > preview_short * 3 / 2 {
        let k = (DETAIL_SHORT as f64 / short as f64)
            .min(DETAIL_LONG as f64 / long as f64)
            .min(1.0);
        let (dw, dh) = (
            ((width as f64 * k).round() as u32).max(1),
            ((height as f64 * k).round() as u32).max(1),
        );
        let d = if k < 1.0 {
            img.thumbnail(dw, dh)
        } else {
            img.clone()
        };
        Some(d.into_rgb16())
    } else {
        None
    };
    // The preview from the sharper copy when there is one: the same
    // picture, and far fewer pixels to average.
    let small = match &detail {
        Some(d) if d.width().max(d.height()) > PREVIEW_LONG => {
            DynamicImage::ImageRgb16(d.clone()).thumbnail(PREVIEW_LONG, PREVIEW_LONG)
        }
        _ if long > PREVIEW_LONG => img.thumbnail(PREVIEW_LONG, PREVIEW_LONG),
        _ => img,
    };
    let detail = detail.map(|d| Detail {
        width: d.width() as usize,
        height: d.height() as usize,
        rgb: d.into_raw(),
    });
    let rgb16 = small.to_rgb16();
    let (pw, ph) = (rgb16.width() as usize, rgb16.height() as usize);
    let rgb = rgb16.into_raw();
    let stats = Stats::of(&rgb, pw, ph);
    let thumb = match thumb {
        Some(t) => t,
        None => jpeg(
            &DynamicImage::ImageRgb16(
                image::ImageBuffer::from_raw(pw as u32, ph as u32, rgb.clone()).expect("sized"),
            )
            .thumbnail(THUMB_LONG, THUMB_LONG),
        )?,
    };
    Ok(Doc {
        name: path
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default(),
        path: path.to_path_buf(),
        width,
        height,
        rgb,
        pw,
        ph,
        stats,
        thumb,
        project,
        source: None,
        detail,
        dpi: None,
    })
}

/// Save a project again (SPEC 6.1): its negative turned as the page turned
/// it, a positive made at full size with the page's settings, resolved on
/// the preview as the screen was, and its preview and conversion; written
/// over the project. Returns the project read again.
pub fn save_project(doc: &Doc, r: &Render, roll: Option<&Stats>) -> Result<Doc> {
    let p = crate::project::read(&doc.path)?;
    let reader = image::ImageReader::new(Cursor::new(&p.negative)).with_guessed_format()?;
    let neg = orient(
        decode(reader).context("reading the project's negative")?.0,
        r.turns,
        r.flip,
    );
    let neg = DynamicImage::ImageRgb16(neg.to_rgb16());
    let rgb = neg.as_rgb16().expect("16 bits");
    let (w, h) = (rgb.width() as usize, rgb.height() as usize);
    let stats = Stats::of(rgb.as_raw(), w, h);
    let conversion = rx_film::resolve_in_roll(&r.conversion, &doc.stats, roll);
    let pos = convert_view(
        &View {
            rgb: rgb.as_raw(),
            width: w,
            height: h,
            stats: &stats,
        },
        &Render {
            conversion: conversion.clone(),
            ..Render::default()
        },
    )?;
    let (turns, flip) =
        crate::project::compose((p.sidecar.turns, p.sidecar.flip), (r.turns, r.flip));
    let sidecar = crate::export::Sidecar {
        scanrx: env!("CARGO_PKG_VERSION").into(),
        turns,
        flip,
        conversion,
        ..p.sidecar
    };
    crate::project::write_over(
        &doc.path,
        &crate::project::Contents {
            name: &p.name,
            sidecar: &sidecar,
            negative: &neg,
            positive: &pos,
        },
    )?;
    read(&doc.path)
}

/// A picture as an 8-bit JPEG, for the browser.
pub fn jpeg(img: &DynamicImage) -> Result<Vec<u8>> {
    let mut out = Cursor::new(Vec::new());
    DynamicImage::ImageRgb8(img.to_rgb8()).write_to(&mut out, ImageFormat::Jpeg)?;
    Ok(out.into_inner())
}

/// What a render shows.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default)]
pub struct Render {
    pub conversion: Conversion,
    /// Show the negative as it is, without converting.
    pub negative: bool,
    /// Quarter turns clockwise, 0 to 3, then a left-right flip.
    pub turns: u8,
    pub flip: bool,
}

/// A picture to render: RGB at 16 bits and its statistics.
pub struct View<'a> {
    pub rgb: &'a [u16],
    pub width: usize,
    pub height: usize,
    pub stats: &'a Stats,
}

/// What a render used, for the page to show (Adjust's channel ends): the
/// film base and each channel's ends, as linear light.
#[derive(Debug, Clone, Serialize)]
pub struct Used {
    pub base: Option<[f64; 3]>,
    pub ends: Option<Ends>,
}

impl Used {
    pub fn of(c: &Conversion) -> Used {
        Used {
            base: c.base,
            ends: c.ends,
        }
    }
}

/// Render a doc's preview as a JPEG, or the frame of it in `area`; `roll`
/// is the roll's statistics, for Balance Roll. Also says what the
/// conversion used.
pub fn render(
    doc: &Doc,
    r: &Render,
    area: Option<&Area>,
    roll: Option<&Stats>,
) -> Result<(Vec<u8>, Used)> {
    if let Some(a) = area {
        // The conversion as the preview resolves it (as Export does); the
        // pixels from the sharper copy when there is one.
        let cut = doc.resolve(a, &r.conversion, roll)?;
        let r = Render {
            conversion: cut.conversion,
            ..r.clone()
        };
        let (rgb, width, height) = doc.sharp(a).unwrap_or((cut.rgb, cut.width, cut.height));
        let jpg = render_view(
            &View {
                rgb: &rgb,
                width,
                height,
                stats: &cut.stats,
            },
            &r,
        )?;
        return Ok((jpg, Used::of(&r.conversion)));
    }
    let mut r = r.clone();
    r.conversion = rx_film::resolve_in_roll(&r.conversion, &doc.stats, roll);
    let jpg = render_view(
        &View {
            rgb: &doc.rgb,
            width: doc.pw,
            height: doc.ph,
            stats: &doc.stats,
        },
        &r,
    )?;
    Ok((jpg, Used::of(&r.conversion)))
}

/// Convert, turn and encode a picture for the screen.
pub fn render_view(v: &View, r: &Render) -> Result<Vec<u8>> {
    jpeg(&convert_view(v, r)?)
}

/// Convert and turn a picture, at 16 bits: what the screen shows and what
/// Scan writes are made the same way. The negative (`negative`) is
/// gamma-encoded for the eye.
pub fn convert_view(v: &View, r: &Render) -> Result<DynamicImage> {
    let out = if r.negative {
        for_the_eye(v.rgb)
    } else {
        let mut out = vec![0u16; v.rgb.len()];
        rx_film::prepare(&r.conversion, v.stats).apply(v.rgb, &mut out);
        out
    };
    let buf =
        image::ImageBuffer::<image::Rgb<u16>, _>::from_raw(v.width as u32, v.height as u32, out)
            .expect("sized");
    Ok(orient(DynamicImage::ImageRgb16(buf), r.turns, r.flip))
}

/// A negative as the eye would see it: linear light gamma-encoded, or a
/// linear scan shows nearly black.
pub fn for_the_eye(linear: &[u16]) -> Vec<u16> {
    let table: Vec<u16> = (0..65536u32)
        .map(|i| ((i as f64 / 65535.0).powf(1.0 / 2.2) * 65535.0).round() as u16)
        .collect();
    linear.iter().map(|i| table[*i as usize]).collect()
}

/// Quarter turns clockwise, then a left-right flip.
pub fn orient(img: DynamicImage, turns: u8, flip: bool) -> DynamicImage {
    let img = match turns % 4 {
        1 => img.rotate90(),
        2 => img.rotate180(),
        3 => img.rotate270(),
        _ => img,
    };
    if flip { img.fliph() } else { img }
}

#[cfg(test)]
mod tests {
    #[test]
    fn a_picture_says_its_resolution() {
        let dir = tempfile::tempdir().unwrap();
        let color = DynamicImage::ImageRgb16(image::ImageBuffer::from_pixel(
            8,
            8,
            image::Rgb([30000u16, 20000, 10000]),
        ));
        let gray = DynamicImage::ImageLuma16(image::ImageBuffer::from_pixel(
            8,
            8,
            image::Luma([30000u16]),
        ));
        for (name, img, dpi) in [
            ("a.jpg", &color, Some(600)),
            ("b.tif", &color, Some(1200)),
            ("c.tif", &gray, Some(400)),
            ("d.jpg", &gray, None),
            ("e.tif", &color, None),
        ] {
            let path = dir.path().join(name);
            crate::export::write_picture(&path, img, dpi).unwrap();
            assert_eq!(dpi_of(&path), dpi, "{name}");
            // And it reads back as it was written.
            let back = image::open(&path).unwrap();
            assert_eq!(back.color().has_color(), img.color().has_color(), "{name}");
        }
        // A 16-bit TIFF written with its resolution keeps every bit.
        let back = image::open(dir.path().join("b.tif")).unwrap().to_rgb16();
        assert_eq!(back.get_pixel(3, 3).0, [30000, 20000, 10000]);
        // Read when the file opens.
        let doc = read(&dir.path().join("a.jpg")).unwrap();
        assert_eq!(doc.dpi, Some(600));
    }

    use super::*;

    #[test]
    fn opening_a_file_frees_the_one_before() {
        let img = || {
            DynamicImage::ImageRgb16(image::ImageBuffer::from_pixel(
                40,
                30,
                image::Rgb([30000u16; 3]),
            ))
        };
        let docs = Docs::default();
        let a = docs.add(from_image(img(), Path::new("a.tif"), None, None).unwrap());
        let b = docs.add(from_image(img(), Path::new("b.tif"), None, None).unwrap());
        assert!(docs.get(a.id).is_none(), "the first is gone");
        assert!(docs.get(b.id).is_some());
    }

    #[test]
    fn reads_a_16_bit_gray_tiff_and_renders_it() {
        let tmp = tempfile::tempdir().unwrap();
        let path = tmp.path().join("neg.tif");
        // A 16-bit gray ramp, wider than a preview, as a B&W scan.
        let img = image::ImageBuffer::from_fn(2000, 300, |x, _| image::Luma([(x * 32) as u16]));
        DynamicImage::ImageLuma16(img).save(&path).unwrap();
        let doc = read(&path).unwrap();
        assert_eq!((doc.width, doc.height), (2000, 300));
        assert_eq!(doc.pw, PREVIEW_LONG as usize);
        assert_eq!(doc.name, "neg.tif");
        let r = Render {
            conversion: Conversion {
                density: 0.1,
                ..Default::default()
            },
            ..Default::default()
        };
        let (jpg, used) = render(&doc, &r, None, None).unwrap();
        assert_eq!(&jpg[..2], &[0xff, 0xd8], "a JPEG");
        assert!(
            used.base.is_some() && used.ends.is_some(),
            "says what it used"
        );
    }

    #[test]
    fn a_strips_frames_render_sharper_than_its_preview() {
        let tmp = tempfile::tempdir().unwrap();
        let path = tmp.path().join("strip.tif");
        // A long strip, 4000 by 500: its preview is 1600 by 200, so a
        // quarter of it there would be 400 pixels across.
        let img = image::ImageBuffer::from_fn(4000, 500, |x, y| {
            image::Rgb([(x * 16) as u16, (y * 100) as u16, 30000u16])
        });
        DynamicImage::ImageRgb16(img).save(&path).unwrap();
        let doc = read(&path).unwrap();
        assert_eq!((doc.pw, doc.ph), (1600, 200));
        let d = doc.detail.as_ref().expect("a sharper copy");
        assert_eq!(
            (d.width, d.height),
            (4000, 500),
            "small enough to keep whole"
        );
        let frame = Area {
            x: 0.25,
            y: 0.0,
            w: 0.25,
            h: 1.0,
        };
        let (_, w, h) = doc.sharp(&frame).unwrap();
        assert_eq!((w, h), (1000, 500), "the frame from the sharper copy");
        let (jpg, _) = render(&doc, &Render::default(), Some(&frame), None).unwrap();
        let shown = image::load_from_memory(&jpg).unwrap();
        assert_eq!((shown.width(), shown.height()), (1000, 500));

        // A picture about as tall as wide keeps none: its preview serves.
        let path = tmp.path().join("frame.tif");
        let img =
            image::ImageBuffer::from_fn(2400, 1600, |x, _| image::Rgb([(x * 20) as u16, 0, 0]));
        DynamicImage::ImageRgb16(img).save(&path).unwrap();
        assert!(read(&path).unwrap().detail.is_none());
    }

    #[test]
    fn exports_frames_cut_from_a_file() {
        use crate::export::{Format, Output};
        let tmp = tempfile::tempdir().unwrap();
        let path = tmp.path().join("strip.tif");
        // 3000 by 400: wider than a preview, so the export reads it again.
        let img = image::ImageBuffer::from_fn(3000, 400, |x, y| {
            image::Rgb([(x * 20) as u16, (y * 100) as u16, 30000u16])
        });
        DynamicImage::ImageRgb16(img.clone()).save(&path).unwrap();
        let doc = read(&path).unwrap();
        assert_eq!(doc.source, None, "16 bits, no profile: Source unknown");
        let left = Area {
            x: 0.0,
            y: 0.0,
            w: 0.5,
            h: 1.0,
        };
        let as_is = Render {
            conversion: Conversion {
                film: rx_film::Film::AsIs,
                ..Default::default()
            },
            turns: 1,
            ..Default::default()
        };
        let items = [
            ExportItem {
                name: "strip-1".into(),
                area: Some(left),
                render: as_is.clone(),
                roll: None,
            },
            ExportItem {
                name: "strip-2".into(),
                area: Some(Area { x: 0.5, ..left }),
                render: Render::default(),
                roll: None,
            },
        ];
        let mut files = Vec::new();
        export(
            &doc,
            tmp.path(),
            Output::Both,
            Format::Tiff,
            &items,
            &mut |f| files.push(f.to_string()),
        )
        .unwrap();
        assert_eq!(
            files,
            ["strip-1.tif", "strip-1.snrx", "strip-2.tif", "strip-2.snrx"]
        );

        // As is copies the pixels exactly, turned a quarter.
        let pos = image::open(tmp.path().join("strip-1.tif"))
            .unwrap()
            .into_rgb16();
        assert_eq!((pos.width(), pos.height()), (400, 1500));
        let want =
            image::imageops::rotate90(&image::imageops::crop_imm(&img, 0, 0, 1500, 400).to_image());
        assert_eq!(pos.as_raw(), want.as_raw());

        // The project says what it was cut from, and nothing about a scan.
        let p = crate::project::read(&tmp.path().join("strip-2.snrx")).unwrap();
        assert_eq!(p.sidecar.made_from.as_deref(), Some("strip.tif"));
        assert!(p.sidecar.scan.is_none());
        assert!(p.sidecar.conversion.ends.is_some(), "resolved");

        // Never over a file.
        let again = export(
            &doc,
            tmp.path(),
            Output::Picture,
            Format::Tiff,
            &items[..1],
            &mut |_| {},
        );
        assert!(again.is_err());
    }
}
