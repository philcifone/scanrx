# ScanRx: Specification

How ScanRx behaves. It changes when behavior changes; it has no log, dates or
names. The problem and its limits are in `docs/briefs/app.md`; the plan is in
`ROADMAP.md`. Sections marked *(planned)* describe a slice not built yet.

## 1. Goals and non-goals

ScanRx scans film from an Epson Perfection V600 and converts negatives to
positives, from the scanner or from files on disk, in any browser on the LAN
or in its own desktop window. It's a sister to photoRx and glitchRx, and shares
their look, server shell and export.

Not goals (for now): other scanners, an ADF, OCR, infrared dust removal (the
backend has no infrared channel), Windows and macOS, and anything over the
internet.

## 2. Invariants

Tests enforce these.

1. **Never overwrite.** ScanRx only writes new files where the user chose. A
   name that's taken gets the next free `-1`, `-2` suffix, as in glitchRx.
2. **Sources are read-only.** A negative opened from disk is never changed.
3. **No network calls at runtime,** and no external fonts, scripts or analytics.
4. **Formats are versioned.** `settings.toml` and the sidecar each carry a
   version, and newer builds read older ones.
5. **One owner for the scanner.** Only the `Station` (`holder.rs`) runs
   `scanimage`, one job at a time, each in its own process.

## 3. Architecture

### 3.1 Process

`scanrx serve` is an axum server with the Svelte app embedded in the binary
(`build.rs` embeds `web/dist`, or a placeholder page when the app isn't built).
It scans by running SANE's `scanimage` as a child process, one per scan,
behind a `Scanner` trait (`scanner.rs`): a crash in the closed-source Epson
plugin ends that process, not the app, and cancel kills it. The scan comes on
stdout as PNM (16-bit P6), read a few rows at a time into a `Sink` as the lamp
passes; errors come on stderr. Progress is the share of rows read. One job runs at a time (`holder.rs`,
`Station`); a second gets 409. Tests use a fake `Scanner`, and
`--fake-scan FILE` (hidden, with `--fake-scan-dpi`, default 800) serves a scan
from a file, for working on the app without the lamp moving.

The desktop app is a Tauri window around the same server, as
`photorx-desktop`. *(planned: v0.2)*

### 3.2 Repository layout

```
crates/scanrx          server: routes, token guard, scanner, frames, settings; embeds web/
crates/rx-film         negative to positive conversion
web/                   the Svelte app
docs/briefs/           feature briefs
docs/options/          options rounds and mockups
```

### 3.3 Data folder

`~/.local/share/scanrx` (`$XDG_DATA_HOME/scanrx`, or `--data`). It holds
`settings.toml` and, for the desktop app, the token.

`settings.toml`, version 1: `version`, `film` (the roll's film in Adjust: color, bw, slide; default
color), `dpi` (1600, 2400, 3200, 6400; default 3200), `output` (as-is,
positive, both; default both), `format` (tiff, jpeg, both; default tiff),
`folder` (Scan's folder, as browse gives paths;
none at first), and naming (section 6): `prefix`, `strips` and `frames` (ranges
such as "1-7", "1-5"), `next_strip` (default 1). Missing keys take their
defaults; a file from a newer version is refused, not misread. Written whole
and renamed into place. ScanRx keeps no database
and no cache that matters: everything it makes goes where the user exports it.

## 4. Scanner

The V600 runs through SANE's `epkowa` backend (iscan and Epson's non-free
GT-X820 plugin). The `epsonscan2` backend offers neither the film unit nor 16
bits, so it isn't used.

- Persistent settings (hardware keys): film (Color, B&W, Slide), resolution,
  output and format, in `settings.toml`. Still to come: holder (35 mm, 120,
  Slide, Document) and source (slice 5).
  Mode and bits are not offered: a scan is always 48-bit color (below).
- Defaults: Color, 3200 dpi. 6400 is offered but not the default: the
  V600 resolves about 2300 to 2600 dpi, so 6400 adds size, not detail.
- **Every scan keeps all the scanner's data:** 16 bits a channel, gamma 1.0
  (linear), an identity color matrix (`cct-1` to `cct-9`: 1 0 0 / 0 1 0 /
  0 0 1), brightness and contrast 0, and film type Positive so iscan doesn't
  invert. Why the matrix: iscan's default mixes the channels, raising red and
  pulling blue, the weakest channel through an orange mask, toward zero; on a
  test frame the darkest blue fell from 0.0079 to 0.0011, where a denser
  frame clips. "As is" output is that data untouched.
- The device is the first `epkowa:` line of `scanimage -L`, found once.
- Errors in words a person can act on: iscan answers only "Invalid argument"
  when the film unit can't start, most often because the white document mat
  is still in the lid. Its focus option reads inactive with the film unit, so
  ScanRx doesn't set it.

### 4.1 Preview and frames

**Preview** scans the whole film area at 800 dpi (on the V600, about 26 s
warming up with no rows, then about 27 s of rows; a frame shows about 1100 px
wide), turns it a quarter left so the
strips run across, and keeps it as the holder (`holder.rs`). The strip shows
it gamma-encoded, 2000 px wide at most.

**Frames are found** from the preview (`frames.rs`):
1. strips: bands at least 15 mm tall where most of the width isn't the
   holder's black;
2. the film along each: from the first column that isn't black to the lamp
   showing through an empty slot (clipped);
3. gaps: the clear film between frames, the brightest columns that aren't
   clipped, under 4 mm wide and away from the film's ends;
4. frames: the stretches between gaps, about 36 mm wide; a stretch as wide as
   two or more frames (a gap too faint to find) is split evenly; at most one
   frame wide, the side next to a gap kept; a strip with no gaps is cut into
   36 mm frames from its start. Each is inset 0.3 mm.

Each strip's **film base** is the median color of its gaps: one holder can
carry different films. A frame without a base of its own converts with its
strip's.

A frame renders as a crop of the preview, converted like an open file. Frames
live in the page: drawn, moved, resized, kept or skipped there, and sent with
each render. A new preview replaces them.
## 5. Opening files and conversion

**Open** browses the server's folders from the server user's home (paths
outside it, and links leading out, are refused) and opens TIFF, PNG and JPEG
files at up to 16 bits a sample, several at a time, each shown as soon as it
is read. Camera raws wait on a linear output from photoRx's `rx-raw` (ROADMAP,
"To bring to photoRx"). Each file is read once into a **preview**, 1600 px on
its long side, 16-bit RGB; the full picture isn't kept, and export reads the
file again. A file may take up to 4 GB to decode.

**Conversion** (`rx-film`) turns a negative into a positive. Settings, per
file:
- **Film:** Color, B&W or Slide. Color and B&W negatives convert with the
  **Density** method: density above the film base, each channel's range
  stretched to the same span (which removes the mask and the layers'
  differing contrast), light rebuilt as a power of ten over a 100:1 range at
  contrast 1. B&W then mixes the channels to gray. Slide film is only decoded
  to linear light. (rx-film also has an **Invert** method, the by-hand
  inversion with auto levels; it's in the format but not on screen. On real
  negatives the two differed only in taste.)
- **Turn:** 0, 90, 180 or 270 degrees clockwise, in Adjust like every
  other setting, so it is the roll's, a strip's or a frame's (a strip loaded
  upside down in the holder takes 180 of its own). R turns a quarter more.
- **Source:** how the file encodes light: Linear (ScanRx's own scans), 1.8 or
  2.2.
- **Film base:** estimated from the clearest part of the picture, or picked by
  clicking clear film on the frame.
- **Contrast:** 0.5 to 2.
- **B&W mix:** the weight of each channel, Rec. 709 by default.

The ends of each channel are found from the picture without 5% of each edge
(the holder and rebate), ignoring 0.5% of samples at each end (dust,
scratches). Every step is a per-channel curve, so a conversion is three
65,536-entry tables: a 1600 px preview renders in about 80 ms.

After conversion, photoRx's `rx-develop` tools run on the 16-bit sRGB result:
Exposure, Lighting (highlights, shadows, whites, blacks) and White balance
(warmth, tint).

The page keeps each open file's settings; every render carries them, so the
server holds only previews. Opening a file while another shows starts it with
that file's settings (a roll shares its film and base), and **Apply to all**
copies the showing file's settings to every open file.

## 6. Scan and export

**Scan** (the green tab) opens the Scan sheet, in the shape of glitchRx's
Export sheet: the folder, the names, then Scan. The folder comes from
glitchRx's folder picker, New folder included (the app never makes a folder by
itself). The folder and prefix are remembered. At the top of the sheet,
hardware keys set the resolution (DPI: 1600, 2400, 3200, 6400, a warning light
on 6400) and the output, saved at once, with the size a frame will take.

**Names** are a prefix and two numbers, the sheet's strip and the frame along
it: `MB1068-4-1`, or `4-1` without a prefix. Naming settings (the gear in the
top bar, or the sheet's link) give the sheet's ranges, strips "1-7" and frames
"1-5" by default (a 35 mm sleeve page), and the next strip. Each holder strip
takes the next sheet strip in turn, from the next strip; frames count from the
range's start by their place along the strip, skipped frames included, from
the right when the strip lies reversed in the holder (turned 180 degrees, or
flipped, but not both), as the holder's labels number them. Every
number is editable in the sheet. When a scan finishes whole, the next strip
moves past the last strip it used; past the range's end it starts again at the
range's start and the prefix's trailing number goes one up, keeping its width
(MB1068 to MB1069, C009 to C010).

**The scan** is one pass of the lamp over the area the kept frames cover, a
millimeter to spare, at the DPI key's resolution, shown live as a preview is.
Each box maps from the landscape preview back to millimeters on the glass;
each frame is cut from the scan by its share of the area (so a scan a pixel
larger or smaller than asked still lines up), turned to landscape, and written
in order (phase "writing"). Cancel stops the scan; during writing, the frames
written stay.

**Output** (the sheet's Output keys: As is, Pos, Both):
- As is: `NAME`, the negative as scanned, turned and flipped as the frame is.
- Positive: `NAME`, converted and developed exactly as the frame view shows
  it (develop scaled to the resolution, the strip's base when none is set),
  sRGB; and `NAME.scanrx.toml`.
- Both: the positive `NAME`, the negative `NAME-negative`, and the sidecar.

**Format** (the sheet's Format keys: TIFF, JPEG, Both) is what each picture
is written as: `.tif`, 16-bit RGB; `.jpg`, 8-bit at quality 92; or both side
by side. A negative's TIFF keeps the scan's linear numbers; its JPEG is
gamma-encoded (1/2.2), as the frame view shows a negative, since 8 bits are
too few for linear light. JPEG alone keeps no 16-bit file.

The sidecar, version 1: `version`, `scanrx` (the version that wrote it),
`negative` (its file, when written; the TIFF when there is one), `[scan]` (`dpi`, `frame_mm`: left, top,
width, height on the glass, `raw`: the scanner settings), `turns`, `flip`,
`[conversion]` and `[develop]`: enough to make the positive again from the
negative.

**Never overwriting.** Before the lamp moves, the server refuses a bad name
or any file already in the folder or made twice by the scan, naming them
all. Each file is written whole under a hidden `.NAME.part-PID` and hard-linked
into place, which fails rather than replace a file that appeared meanwhile.

Export for opened files is planned (ROADMAP, slice 4).

## 7. Access and deployment

As photoRx and glitchRx: `--host` and `--port` (default 127.0.0.1:4343), and an
access token (`--token`, `--token-file`, or `SCANRX_TOKEN`). A browser without
it gets a sign-in page. `?token=` sets the cookie once and redirects to the
clean URL. Every response carries a strict Content-Security-Policy.

It installs as an app (a PWA, as photoRx): `manifest.webmanifest`, icons from
`web/public/icon.svg` (`scripts/icons.sh` makes the PNGs) and iOS's meta tags;
the manifest and icons need no token. No service worker: browsers allow one
only over HTTPS or on localhost.

## 8. GUI

The family look: the top bar (`~/.claude/patterns/top-bar.md`), Gruvbox dark
and light with a green accent, neutral gray behind images, Young Serif
headings, Outfit text, Courier Prime mono, all self-hosted. Lucide icons at
stroke 1.75.

The main screen is the **Bench** (`docs/options/main-screen/`, option A):
- top strip: the holder preview with a numbered box on each frame
  (`docs/options/frames/`, option A), or the open files. Holder and Files
  switch when there are both. Click a box to choose it; drag the chosen box to
  move it, its corners to resize; drag on empty film to draw one. The chosen
  box carries a trash button, just outside it in the gap between the strips,
  to remove it. Labels are the
  strip and the frame's number along it, counted from the right on a strip
  lying reversed (section 6), which also sets the order of Previous and Next. A skipped
  frame's box is dashed and dimmed; a dot marks a frame with settings of its
  own. With the pipette on, a click on the strip samples the film base.
- a tab on its bottom edge folds the holder (or the files) away to a bar
  that names what is there ("Holder: 8 frames"); a tap on the bar opens it.
  The frame view takes the room, and on phones keeps more of it with the
  sheet pulled up (40 to 60 instead of 22 to 78). Remembered in the browser.
- below it: the frame view, on neutral gray, with one row of keys
  (`docs/options/bench-controls/`, option A): **Keep**, a hardware key whose
  light is on while the frame is kept (K keeps, X skips); show the negative
  (N) and negative and positive side by side; pick the film base (B), Crop
  (C); **Ratio**, a hardware key whose light is on while resizing a box
  (on the holder or in Crop) keeps its shape, the corner across from the one
  dragged staying put, and a new box takes its strip's usual shape (3:2
  without one); L toggles it, on by default, remembered in the browser.
  Turning is in Adjust (section 5). **Crop** shows the frame's box zoomed in on the
  holder, a quarter of its size around it, to drag its edges precisely;
  Escape or C closes it. While cropping, the two view keys give way to remove
  the box (also Delete, any time). Previous and next: round buttons on the
  frame's left and right edges (not while cropping), the arrow keys, or a
  sideways swipe on a touch screen; they move between frames (by strip, then
  along it) or files. O opens. While a render is on its way, a dot pulses in
  the frame's label; the picture itself is never dimmed, as that would
  change the tones being judged.
- right panel: Adjust. The scanner's settings live where they act: film in
  Adjust (the scanner reads every film the same way, so film only changes the
  conversion; the roll's film is remembered in `settings.toml`), resolution
  output and format in the Scan sheet. The scanner's errors show in the status line.

**Preview** is in the top bar (P): while the scanner works it reads Cancel and
fills with the job's progress. The scanner's status has a phase: warming (no
rows yet), scanning, finding (frames, after a preview), writing (files, after a
scan). A scan shows in the strip the same way; the frame view names the file
being written, and the status line says how many were written.

**Watching a preview** (`docs/options/preview-loading/`, option A): the strip
shows the scan as it comes. Warming up, a lamp line glows at the left edge,
breathing, and a light bulb beside the words (in the chip and the frame
view) glows soft yellow, breathing, brighter as the warm-up goes on, and
flares when pointed at or tapped; scanning, it sweeps across and the holder appears behind it (the
server paints arriving rows into a live picture, landscape, about 2000 px
across, `GET /api/live`); a chip says the phase, about how long is left (from
the pace so far) and Cancel. Then "Finding frames", and the boxes land one
after another in reading order. The frame view says what is happening.

**Sliders** (photoRx's and glitchRx's): a tick marks the default and a drag
snaps onto it; a double tap (or double click) resets; holding the name shows
the picture at the default until let go. On touch screens, holding an icon
key shows its name.

**Phones and narrow windows** (under 820 px wide): Adjust is glitchRx's
bottom sheet under the frame view, with a grabber. Dragging it moves the
boundary, the frame view growing or shrinking; let go, it settles on the
nearest of three places: resting (about half), pulled up (most of the screen),
or down to its grabber. A tap on the grabber pulls it up, or back to resting.

**Short windows** (under 560 px tall, a phone on its side): one column that
scrolls as a whole, the frame view nearly the screen's height, the panel under
it.

On touch, swiping up or down over the strip scrolls; across, it draws a box;
the chosen box drags.

**Roll, strip and frame settings.** Adjust edits the **roll**, the showing
frame's **strip**, or **one frame** (for open files: all files or this file;
they have no strips). Each level keeps its whole settings and follows the one
above it: what it has of its own is whatever differs from its parent, and a
change to the parent reaches each setting that still had the parent's value
(`web/src/lib/roll.ts`). So a mixed holder sets B&W once on its strip. The
pipette and the turn key act on whichever level Adjust is editing. "Back to the
roll" (a strip) or "Back to the strip" (a frame) drops its own settings. A new
preview starts every strip
and frame as the roll; a drawn box starts as its strip.

The green tab at the top right is the main action: Scan, with the count of kept
frames and, on wider screens, the resolution (section 6). The gear beside the theme key opens naming settings.

## 9. HTTP API

| Route | What |
|---|---|
| `GET /api/status` | version, whether the web app is built |
| `GET /api/browse?path=&files=` | a folder's folders, and with `files` the files Open offers |
| `POST /api/open {path}` | read one file; returns `{id, name, width, height}` |
| `DELETE /api/docs/{id}` | close a file |
| `GET /api/docs/{id}/thumb` | the negative as it is, 320 px, JPEG |
| `POST /api/docs/{id}/render {conversion, develop, turns, flip, negative}` | the preview, JPEG |
| `POST /api/docs/{id}/base {x, y, source_gamma}` | the film base's color at a point |
| `GET /api/scanner` | `{job, phase, progress, live, error, holder, files}`: the running job (preview, scan), warming/scanning/finding/writing, 0 to 1, the live picture's size, the last failure, the holder preview's serial, the files the last scan wrote |
| `GET /api/live` | the running scan so far, JPEG; 404 when none |
| `POST /api/preview` | start a holder preview: 202, or 409 while the scanner is busy |
| `POST /api/scan {folder, output, format, frames: [{area, strip, name, conversion, develop, turns, flip}]}` | scan and write the frames: 202; 409 with every taken file, or while busy; 422 for a bad name |
| `POST /api/cancel` | stop the running job |
| `POST /api/mkdir {path, name}` | New folder: make it in `path`; returns its listing |
| `GET /api/holder` | the last preview: `{serial, width, height, dpi, frames, bases}`; 404 before one |
| `GET /api/holder/image` | the preview as the eye sees it, JPEG |
| `POST /api/holder/render {area, strip, conversion, develop, turns, flip, negative}` | one frame of the preview, JPEG |
| `POST /api/holder/base {x, y, source_gamma}` | the film base's color at a point of the holder |
| `GET`, `PUT /api/settings` | `settings.toml` |

Renders take `turns` (quarter turns clockwise) and `flip` (left to right,
after the turns). Without `conversion.base`, a holder frame uses its strip's
base. A negative render (`negative: true`) is gamma-encoded for the eye.

## 10. Testing and quality

`just check` (`scripts/check.sh`): fmt, clippy with `-D warnings`, tests,
`cargo audit`, and the web checks when `web/node_modules` exists.
