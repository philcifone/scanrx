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
crates/rx-film         negative to positive conversion (planned: slice 2)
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
- Scans are taken linear (scanner gamma 1.0, identity color matrix), so "As is"
  keeps the scanner's own data and conversion works on linear light.

## 5. Conversion *(planned: slice 2)*

`rx-film` turns a negative into a positive, using the film base (sampled from
an unexposed area). Two methods are built and compared on a real negative
before one is chosen: a density model (as darktable's negadoctor) and
per-channel inversion with auto levels. Adjustments after conversion come from
photoRx's `rx-develop`. B&W film may be scanned in color and converted with a
channel mix.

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
- top strip: the holder preview (Scanner) or the opened files (Files);
- below it: the frame view, on neutral gray, with soft keys (keep, skip, rotate,
  flip, show the negative, apply to all);
- right panel: the scanner's hardware keys, naming, and Adjust.

The green tab at the top right is the main action: Scan, with the count of kept
frames.

## 9. HTTP API

| Route | What |
|---|---|
| `GET /api/status` | version, whether the web app is built |

## 10. Testing and quality

`just check` (`scripts/check.sh`): fmt, clippy with `-D warnings`, tests,
`cargo audit`, and the web checks when `web/node_modules` exists.
