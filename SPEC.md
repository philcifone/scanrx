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
plugin ends that process, not the app, and cancel stops it. The TIFF comes on
stdout and the progress on stderr. One job runs at a time (`holder.rs`,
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

`settings.toml`, version 1: `version`, `film` (color, bw, slide; default
color), `dpi` (1600, 2400, 3200, 6400; default 3200). Missing keys take their
defaults; a file from a newer version is refused, not misread. Written whole
and renamed into place. ScanRx keeps no database
and no cache that matters: everything it makes goes where the user exports it.

## 4. Scanner

The V600 runs through SANE's `epkowa` backend (iscan and Epson's non-free
GT-X820 plugin). The `epsonscan2` backend offers neither the film unit nor 16
bits, so it isn't used.

- Persistent settings (hardware keys): film (Color, B&W, Slide) and
  resolution, in `settings.toml`. Still to come: output (As is, Positive,
  Both; slice 4), holder (35 mm, 120, Slide, Document) and source (slice 5).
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

**Preview** scans the whole film area at 800 dpi (about 50 s for the 35 mm
holder; a frame shows about 1100 px wide), turns it a quarter left so the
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

## 6. Export *(planned: slice 4)*

glitchRx's Export sheet and folder picker: the user picks the folder (New
folder included) and edits a suggested name. Name presets are saved. Output is
As is (the negative), Positive, or Both. A positive gets a sidecar,
`NAME.scanrx.toml`, with its source and conversion settings, so it can be
redone from the negative.

## 7. Access and deployment

As photoRx and glitchRx: `--host` and `--port` (default 127.0.0.1:4343), and an
access token (`--token`, `--token-file`, or `SCANRX_TOKEN`). A browser without
it gets a sign-in page. `?token=` sets the cookie once and redirects to the
clean URL. Every response carries a strict Content-Security-Policy.

## 8. GUI

The family look: the top bar (`~/.claude/patterns/top-bar.md`), Gruvbox dark
and light with a green accent, neutral gray behind images, Young Serif
headings, Outfit text, Courier Prime mono, all self-hosted. Lucide icons at
stroke 1.75.

The main screen is the **Bench** (`docs/options/main-screen/`, option A):
- top strip: the holder preview with a numbered box on each frame
  (`docs/options/frames/`, option A), or the open files. Holder and Files
  switch when there are both. Click a box to choose it; drag the chosen box to
  move it, its corners to resize; drag on empty film to draw one. A skipped
  frame's box is dashed and dimmed; a dot marks a frame with settings of its
  own. With the pipette on, a click on the strip samples the film base.
- below it: the frame view, on neutral gray, with soft keys: keep (K) and
  skip (X), show the negative (N), negative and positive side by side, turn a
  quarter (R), pick the film base (B), Crop (C), remove the box (Delete).
  **Crop** shows the frame's box zoomed in on the holder, a quarter of its
  size around it, to drag its edges precisely; Escape or C closes it. Arrow
  keys move between frames (by strip, then along it) or files; O opens.
- right panel: the Scanner card (hardware keys for film and resolution,
  Preview with its progress and Cancel, the scanner's errors) and Adjust.

**Sliders** (photoRx's and glitchRx's): a tick marks the default and a drag
snaps onto it; a double tap (or double click) resets; holding the name shows
the picture at the default until let go. On touch screens, holding an icon
key shows its name.

**Phones, narrow and short windows** (under 820 px wide, or under 560 px tall):
one column that scrolls as a whole, the panel under the frame view. Upright,
the frame view is as tall as its picture; on its side, nearly the screen.
Swiping up or down over the strip scrolls; across, it draws a box; the chosen
box drags.

**Roll and frame settings.** Adjust edits the **roll** or **one frame** (or,
for open files, all files or this file). Every frame keeps its whole settings;
what it has of its own is whatever differs from the roll. A change to the roll
reaches each frame that still had the roll's value there, so a frame's own
settings stay its own (`web/src/lib/roll.ts`). The pipette and the turn key
act on whichever Adjust is editing. "Back to the roll" drops a frame's own
settings. The Film hardware key sets the roll's film too. A new frame starts
with the roll's settings.

The green tab at the top right is the main action: Scan, with the count of kept
frames.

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
| `GET /api/scanner` | `{job, progress, error, holder}`: the running job, 0 to 1, the last failure, the holder preview's serial |
| `POST /api/preview` | start a holder preview: 202, or 409 while the scanner is busy |
| `POST /api/cancel` | stop the running job |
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
