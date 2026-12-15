# Scanaraxia (ScanRx): brief

A film scanning and negative conversion app, a sister to photoRx and glitchRx.
**Scanaraxia** is the project (its folder stays `~/coding/scanrx`); **ScanRx**
(`scanrx`) is the app and its binary. It scans from the Epson V600, with a much
better front end than Epson Scan 2, and it converts negatives to positives,
whether they come from the scanner, from files already on disk, or later from a
tethered camera on a copy stand.

Size: **big feature** (a new app). This is the brief: the problem and its limits.
Next comes `SPEC.md` (how the app behaves), following photoRx's doc layout. The
slice plan is in `ROADMAP.md`.

## What ScanRx is

- **The lab, not the darkroom.** ScanRx does what a film lab does: it scans
  the film and makes a correct, consistent positive, with a lab's controls
  (the film, its base, and per frame density, contrast and color). Creative
  editing (looks, curves, HSL, local work) is photoRx's. A control belongs in
  ScanRx when it is about the film; in photoRx when it is about the picture.
- **Two ways in, one bench.** The scanner and files on disk are equal inputs.
  Files cover re-converting ScanRx's own negatives, camera scans of negatives
  (the copy-stand community), other software's scans, and cutting old strip
  scans (negatives or finished positives) into frames. After the input, the
  steps are the same: choose and frame, set the roll's look, fix exceptions,
  save.
- **The V600 first, other scanners later.** Everything specific to the V600
  (its SANE backend, option names, film unit, color matrix) sits in one place
  shaped like a scanner profile, so other SANE scanners can be added as
  profiles, and scanners without SANE as drivers behind the `Scanner` trait.
  No profile loading until someone needs it.
- **Free software:** GPL-3.0-or-later, as the family. photoRx is public, so
  its crates can be fetched by anyone who builds ScanRx.

The bench's rework for this is `docs/briefs/lab.md`.

## Feasibility (checked on this machine, 2026-12-13)

| Path | Status | Notes |
|---|---|---|
| `epsonscan2` SANE backend | ✗ not usable | Flatbed only, 8-bit only. No transparency unit (TPU), so no film. |
| `epkowa` SANE backend (iscan + non-free GT-X820 plugin) | ✓ works | Flatbed and TPU, positive or negative film, **16 bits a channel**, focus position (on the glass or 2.5 mm above), raw gamma tables, a 3x3 color matrix, preview mode, up to 6400 dpi. A 16-bit test scan worked. `MB1068-4-iscan.tiff` shows you've used it before. |
| Our own USB driver in Rust | ✗ not worth it | The V600 needs Epson's closed-source "interpreter" plugin. |
| Digital ICE (infrared dust removal) | ✗ not available | Neither backend sends the infrared channel. |

**Risk:** iscan is old, unmaintained, and comes from the AUR. To contain that,
libsane runs in its own worker process (a crash in the closed plugin can't take
the app down), behind a `Scanner` trait, so another backend can replace it.

## Brief

- **Problem:** Epson Scan 2 on Linux can't scan film from the V600. iscan can,
  but its UI is dated and slow to work with. Every frame needs a manual crop.
  Turning negatives into positives takes another app, whether the negative came
  from the scanner or from a camera on a copy stand.
- **Moment of use:** at the desk with a film holder on the glass (mostly 35 mm
  and 120, sometimes a document), or with a folder of negative scans or
  copy-stand raws to convert. Often a whole roll in one sitting, possibly
  driven from another machine on the LAN, as photoRx is.
- **Done looks like:** I load a holder, press Preview, and see every frame found,
  with live adjustments. I pick frames, choose to save them as scanned, as
  positives, or both, and press Scan. I get the most bits and resolution the
  V600 can give, in a folder I pick. Or I open negatives already on disk and
  convert them the same way, or open old strip scans and cut them into
  frames with the same boxes and names.
- **Must keep:** everything the scanner can do through iscan: resolution,
  16-bit, film type, focus position, and flatbed documents.
- **Out of scope (v1):** other scanners (the seam is designed, not built),
  camera tethering (later), ADF and OCR, infrared (ICE), Windows and macOS.
- **Feel:** photoRx and glitchRx: the cull bar's soft keys for actions, and the
  family top bar, Gruvbox, and neutral gray behind images. Export, folders and
  file names work as in glitchRx. Nothing like Epson's modal dialogs.
- **Reversibility:** hard to undo: the sidecar and settings formats, and the
  app's name. Easy to undo: everything on screen.

## Your questions, answered

**Color scan, then convert B&W film?** Good practice. Keep doing it. A 48-bit
color scan keeps three channels, so a B&W conversion can choose how to mix
them, or keep the cleanest one. A 16-bit gray scan is about a third of the
size, and those choices are made for you. The cost is file size, not quality.

**As many bits and as much resolution as possible?** Bits: yes. 16 bits a
channel is the most the driver gives, and it should be the default. Resolution:
there's a catch. The V600 is sold as 6400 dpi, but tests put its real
resolving power around 2300 to 2600 dpi. Past 3200 dpi you get a bigger
picture of the same blur, at four times the size and time:

| Frame | 3200 dpi, 48-bit | 6400 dpi, 48-bit |
|---|---|---|
| 35 mm (24x36) | about 4300 x 2900 px, about 75 MB | about 300 MB |
| 120, 6x7 | about 7000 x 8800 px, about 370 MB | about 1.5 GB |

Recommendation: 3200 as the "maximum" preset, with 6400 available but not the
default. Focus height matters more for sharpness than dpi does (the holders
sit above the glass). A focus test strip is a cheap feature to add later.

**Shared folders with photoRx?** No fixed layout. ScanRx saves wherever you
choose, through glitchRx's Export sheet and folder picker (with New folder).
photoRx indexes whatever lands in its library, negatives and positives alike.

**Live preview and fast renders?** Yes, by reusing photoRx's engine. ScanRx
takes `rx-develop` (16-bit, linear-light tools) as a git dependency pinned to
a photoRx tag, as glitchRx does. The preview scan is the raster, and
adjustments render from it as photoRx's editor does.

## Architecture (option B, as photoRx is built)

photoRx is already option B with C inside it: an axum server with the Svelte
app embedded, token auth, LAN access, and `photorx-desktop` wrapping it all in
a Tauri window. ScanRx copies that shell, and its export and folder picker come from glitchRx:

```
scanrx/
  crates/scanrx          # server (axum), sessions, presets, export; embeds web/
  crates/rx-film         # negative to positive conversion; no UI, no I/O
  crates/scanrx-scand    # worker process that owns libsane and the scanner
  crates/scanrx-device   # libsane wrapper, Scanner trait, epkowa specifics
  crates/scanrx-desktop  # Tauri window around the server, as photorx-desktop
  web/                   # Svelte; tokens, top bar and keys from photoRx, export from glitchRx
```

Inputs are pluggable: **Scanner** (the V600) and **Files** (TIFFs from any
scanner, and camera raws through photoRx's `rx-raw`). A **Camera** source
(tethering through libgphoto2, for copy-stand work) fits the same slot later.
`rx-film` is a crate of its own, built like `rx-develop`, so photoRx could one
day show a negative as a positive with the same math.

One scanner, many browsers: the server owns a single scan queue. A second
client sees "scanning" and the progress, not an error.

## Settled

- **Main screen:** option A, Bench (`docs/options/main-screen/`, `#A`). Its top
  strip shows the holder preview for the scanner, or the opened files for Files.
- **Output at scan time:** a persistent setting: **As scanned**, **Positive**,
  or **Both**. A positive's sidecar keeps its conversion settings, so it can be
  redone from the negative without scanning again.
- **Conversion** is a core feature of v1, for scans and for files.
- **Folders and names:** you choose them, as in glitchRx's Export (folder picker,
  New folder, a suggested name you can edit). No naming scheme is built in.
  Phil's `MB1068-4-1` style can be a saved name preset.
- **Controls:** hardware keys for persistent settings, soft keys for actions.
- **Git:** larger commits, one per working slice.

## Open question

**Conversion method.** Both get built and compared side by side on one of your
real negatives (`MB1068-4-1-iscan.tiff` is a candidate), then you pick:
- (a) a density model (film base, per-channel density and paper gamma, as
  darktable's negadoctor does). Physically right, and the usual choice.
- (b) plain per-channel inversion with auto levels. Simpler, and it often looks
  fine.
