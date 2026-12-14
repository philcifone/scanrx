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
5. **One owner for the scanner.** Only the scan worker (`scanrx-scand`) talks to
   libsane, and it runs one job at a time.

## 3. Architecture

### 3.1 Process

`scanrx serve` is an axum server with the Svelte app embedded in the binary
(`build.rs` embeds `web/dist`, or a placeholder page when the app isn't built).
It starts `scanrx-scand` as a child process when a scanner is needed and talks
to it over stdin and stdout, one JSON message per line. If the worker crashes
(the closed-source Epson plugin), the server reports the error and can start it
again; the app stays up. *(planned: slice 4)*

The desktop app is a Tauri window around the same server, as
`photorx-desktop`. *(planned: v0.2)*

### 3.2 Repository layout

```
crates/scanrx          server: routes, token guard, settings, export; embeds web/
crates/rx-film         negative to positive conversion
crates/scanrx-device   libsane wrapper, Scanner trait (planned: slice 4)
crates/scanrx-scand    the scan worker (planned: slice 4)
web/                   the Svelte app
docs/briefs/           feature briefs
docs/options/          options rounds and mockups
```

### 3.3 Data folder

`~/.local/share/scanrx` (`$XDG_DATA_HOME/scanrx`, or `--data`). It holds
`settings.toml` and, for the desktop app, the token. ScanRx keeps no database
and no cache that matters: everything it makes goes where the user exports it.

## 4. Scanner *(planned: slices 4 and 5)*

The V600 runs through SANE's `epkowa` backend (iscan and Epson's non-free
GT-X820 plugin). The `epsonscan2` backend offers neither the film unit nor 16
bits, so it isn't used.

- Persistent settings (hardware keys): source (Flatbed, Film), film (Negative,
  Positive), mode (Color, Gray), bits (16, 8), focus (Glass, +2.5 mm), holder
  (35 mm, 120, Slide, Document), resolution, output (As is, Positive, Both).
- Defaults: Color, 16 bits, 3200 dpi. 6400 is offered but not the default: the
  V600 resolves about 2300 to 2600 dpi, so 6400 adds size, not detail.
- **Every scan keeps all the scanner's data:** 16 bits a channel, gamma 1.0
  (linear), an identity color matrix (`cct-1` to `cct-9`: 1 0 0 / 0 1 0 /
  0 0 1), brightness and contrast 0, and film type Positive so iscan doesn't
  invert. Why the matrix: iscan's default mixes the channels, raising red and
  pulling blue, the weakest channel through an orange mask, toward zero; on a
  test frame the darkest blue fell from 0.0079 to 0.0011, where a denser
  frame clips. "As is" output is that data untouched.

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

## 6. Export *(planned: slice 3)*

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
- top strip: the open files (and, from slice 5, the holder preview);
- below it: the frame view, on neutral gray, with soft keys: show the
  negative (N), negative and positive side by side, pick the film base (B),
  apply to all. Arrow keys move between files; O opens.
- right panel: the scanner's hardware keys, naming, and Adjust.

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
| `POST /api/docs/{id}/render {conversion, develop, negative}` | the preview, JPEG |
| `POST /api/docs/{id}/base {x, y, source_gamma}` | the film base's color at a point |

## 10. Testing and quality

`just check` (`scripts/check.sh`): fmt, clippy with `-D warnings`, tests,
`cargo audit`, and the web checks when `web/node_modules` exists.
