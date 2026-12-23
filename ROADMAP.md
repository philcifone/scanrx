# ScanRx roadmap

○ to do · ◐ in progress · ● done. Each slice works on its own, is shown to Phil,
and is one commit (or a few) once it does.

## v0.1: convert and scan

The engine first (conversion, on files), then the scanner flow the app is for:
preview, frames, scan, export.

1. ● **Shell.** The server and web skeleton copied from photoRx: top bar,
   tokens, token auth, embedded assets, LAN. The Bench layout, empty.
2. ● **Files and conversion.** Open negatives (16-bit TIFF, PNG, JPEG) into
   the top strip. `rx-film`, compared on real negatives: Density is the
   method. Film (Color, B&W, Slide), film base (auto or picked), contrast,
   B&W mix, and `rx-develop`'s tools, rendered live; apply to all.
3. ● **Preview and frames.** The scanner through `scanimage`, one job at a
   time, with progress, cancel and errors in plain words. Preview of the
   holder at 800 dpi; frames found from the strips and the gaps between them
   (a faint gap split by the frame pitch), each strip with its own film base;
   boxes drawn, moved, resized, removed, kept or skipped on the strip, and
   fine-tuned in the Crop view. Roll and frame settings. Hardware keys for
   film and resolution in `settings.toml`.
4. ● **Scan and export.** ● One pass over the kept frames at the DPI key's
   resolution, shown live, cut into frames, each with its own settings. ● The
   Scan sheet with glitchRx's folder picker and New folder; names as prefix,
   sheet strip and frame, from naming settings (ranges, next strip, advancing
   across holder loads); never overwriting. ● As is, Positive, or Both, as 16-bit
   TIFF, JPEG, or both, with the sidecar. ● Scanned on the V600.
5. ● **The lab bench** (`docs/briefs/lab.md`, options round
   `docs/options/lab/`). ● Holder, Strip and Frame views that set what Adjust
   edits, the holder shown as positives in place. ● Lab controls in place of
   the develop sliders (`rx-develop` dropped): Density, Contrast, Cyan,
   Magenta, Yellow, Balance over each frame or the whole roll, the channel
   ends by hand under Advanced; a histogram whose corners show clipping.
   ● Source only for files, with its explanation. ● The Include checkbox and
   key; trash in the deck; undo and redo. ● Sidecar version 2, resolved from
   the preview so the file matches the screen. ● The film base's row with its
   swatch and pipette; a slider's reset goes to the level above's value.
   ● Zoom and hold for the negative in the Frame view (photoRx's ZoomStage).
   ● **Format** at roll level (35, 645, 6x6, 6x7, 6x8, 6x9, 4x5): Ratio locks
   to its shape, frame finding uses its frame size, remembered in
   `settings.toml`. ● Shown to Phil, a frame scanned on the V600.
6. ● **The project, `.snrx`** (`docs/briefs/project.md`). ● One file per
   frame in the family's container: the negative, its conversion, the
   positive and a preview. ● Output: Project, Picture, Both. ● Opened in
   ScanRx to convert again, and saved over after asking. ● Scanned on the
   V600 and opened again. photoRx opens its positive (below).
7. ● **Files, first-class.** Export for opened files (Include, the Export
   tab and sheet); Source from the sidecar or color profile; Film **As is**
   (a crop copies the pixels); frames found on opened strips, negative or
   positive, cut with the same boxes, named NAME-1, NAME-2, each strip
   decoded once.
8. ● **The scanner seam.** The V600's specifics (backend, option names, film
   unit, matrix, resolutions, messages) gathered in one profile
   (`profile.rs`). Designed, not loaded from files.

## v0.2.0: two pages, 120, holding up, documents, the desktop

Done when 13 to 16 are: then the version, the CHANGELOG's section and the tag.

**App**

9. ● **Working on files** (`docs/briefs/files.md`, options round
   `docs/options/files/`). ● One file at a time, from Open with thumbnails.
   ● Two places: Scanner and Open in the top bar, nothing of the scanner's
   on a file's page. ● The caption box in place of the status line.
   ● A file opens as it is. ● Previous and next file in the folder.
   ● Shown to Phil on his phone.
10. ● **Two pages** (`docs/briefs/two-pages.md`, options round
   `docs/options/two-pages/`): split and convert, then adjust each frame.
   ● The Strip view goes: Roll | Strip tabs in Adjust (a strip's film, end
   over end, Flip). ● Film As is in place of Original | Converted | Both.
   ● One key, one place: Turn only in Adjust, Ratio only in Crop. ● The
   number badge is Include. ● One frame opens on Frame. ● Handles: a
   finger's reach, a press near a corner takes it, never clipped.
   ● The split page crops to the film and zooms past the strip into the
   stage; a file's turns with Turn (renumbered end over end only). ● + and
   trash keys for boxes; a finger never draws. ● Sharp frames from files
   (E1). ● Frame finding tries the other Formats (E3); B1529's half-frame
   miss. ● Open starts in the scan folder (E4). ● Shown to Phil on his
   phone.
11. ● **120 and Settings.** ● 120 frames found by the film base, checked on
   a real 6x8 preview (a test fixture now). ● Scanned on the V600: two 6x8
   frames at 3200 dpi. ● Settings (the gear, on both pages): Auto, frames
   found by themselves or not, everywhere.
12. ● **Flatbed documents** (`docs/briefs/documents.md`). ● The engine
   (SPEC 4.2): preview the glass, scan a page's box as a picture (TIFF,
   JPEG; no `.snrx`), color from the raw scan, Paper white, Gray; checked
   on the V600 with a magazine's covers. ● Several boxes in one pass. ● A
   PDF of the pages scanned. ● Document mode's screens (SPEC 8), and the
   stack for a PDF. ● A page opened from a file, cut up and exported;
   pictures record their dpi. ● The start's three tiles (Open File one
   of them); Settings in photoRx's layout; the tab without a resolution,
   an opened page's beside its name. ● The PDF strip
   (`docs/options/pdf-strip/`): always there in Document mode, + adds
   pictures from disk, a chosen page moves or comes out, pages slide in;
   the sheets' "and add to the PDF" in place of a PDF key. ● One key look
   for every button, the hardware key's; Film | Document centered in the
   top bar; keys seen a little from the left (`docs/options/key-angle/`);
   reading order for page numbers. Frozen for 0.2.0.

**Engineering**

13. ● **Holding up** (SPEC 3.1, 4, 6 Room, 7). ● A scanner that stops
   answering is reset on USB and tried once more, its address looked up
   again. ● Cancel lets the scanner go
   (asked to stop, killed only after 60 s), and one gone from USB says to
   turn it off and on (with slice 14). ● One open file on the server
   (a reload freed nothing before). ● Heavy work two at a time. ● A panic
   fails one request, never leaves the scanner busy or a lock stuck.
   ● Room checked before a scan or export: disk and memory, refused with
   both numbers. ● Big scans on disk as they come, one frame in memory at a
   time; a project's pictures streamed into it (a 3200 dpi 120 pass: 1.8 GB
   of memory before, 0.95 GB now). ● A log on stderr (journald as a service). ● `just
   install` and a systemd user service. ● The V600's drivers kept
   (`packaging/v600`). ● The README: a home network, a VPN from outside.

**Desktop and packaging** (last)

14. ● **The desktop app:** a Tauri window around the same server, as
   `photorx-desktop`. ● `serve --desktop` and its window-only routes.
   ● The app: its own server or the service's, one owner for the scanner,
   one app at a time, a close that waits for the scanner. ● Keep running,
   Open to other devices, the address and its QR code, the token
   (photoRx's card, the window only). ● `.snrx` from the file manager,
   from anywhere. ● The opening: the lamp warms, then sweeps up the page
   (`docs/options/opening/`, B). ● `just desktop`, `just
   install-desktop`. ● Tried by Phil.
15. ● **A pacman package** (as photoRx's `packaging/aur`): one PKGBUILD,
   two packages, `scanrx` (the server, the user service with
   `/usr/bin/scanrx`, the `.snrx` type; `sane` needed, the V600's `iscan`
   and `iscan-plugin-gt-x820` optional, `packaging/v600`) and
   `scanrx-desktop` (the window, its launcher entry, the icons); `just
   aur`. Built and installed locally in `~/aur/scanrx`, AUR-ready, never
   pushed to the AUR (CLAUDE.md). ● Tried by Phil from a `git archive`
   tarball: the app, Keep running, a `.snrx` double click.

**Found while trying 15** (bugs, before 16)

- ● **A. A 1200 dpi page scan fails to start** (`scanimage: sane_start:
  Invalid argument`, 42 s in) and leaves the V600 flashing until it is
  turned off and on. Not ScanRx's options: the backend accepts 1200 at
  any area (`scan-area-is-valid`), and its only "Invalid argument" after
  the warm-up is the scanner's own fatal error. Worked around: 1200 is
  out of the page resolutions (an older setting becomes 600). Bringing
  it back is in Later.
- ● **B. A scanner hung in its open can't be stopped:** `scanimage`
  ignores SIGTERM until the device is open, so Cancel waited for the kill
  60 s later, and a closing window for ever. Now no data for 180 s stops
  it as hung, with "Scanner is not responding..."; the job ends and a
  waiting window closes.
- ● **C. An unexplained "Canceled"** during the USB reset and retry of a
  preview: a Cancel click (the only thing that sets it) in the 3 s after
  the reset, the window closing after the job as designed. Taken as B's;
  reopened if it comes back.
16. ● **Release 0.2.0,** for Linux, as photoRx's: ● the version, ● the
   CHANGELOG's section, ● the tag (Phil's push), ● the GitHub workflows
   (`check.yml`, `release.yml`: the GitHub Release and its source
   tarball), and ● STATUS's release runbooks (the release; the desktop
   package from `~/aur/scanrx`).

## v0.2.1: depth

Released 2026-12-22.

18. ● **Depth** (the look, frozen for 0.2.0 only): the PDF strip's
   highlight and shade on other edges, subtly, in both Gruvbox themes. The
   stage, and maybe sheets and panes, stand on the page; the ScanRx and
   Scan tabs come forward; the keys and toggle bars maybe. The stage a
   lighter gray in dark only, its tiles lighter still. Decided:
   the tuner's Tactile at 1.5, with the top bar's shadow. Keys that are on
   stay in line (the LED or the tint says so); pressed, only the cap
   moves, its side and shadow still; one shadow for every key, green too;
   8 px more above and below the row over the stage. ScanRx's tab never
   moves; Scan and Export slide 1.5 px in from the side. ● The tuners
   (`docs/options/depth/`, `just mockups depth`, 5180; `press.html` for
   the green keys, the press and the tabs); ● Phil's values; ● built in
   one stylesheet that reads only tokens, since moved to `rx-ui`; ● softer
   shadows, wells for text fields, flat icons for the X's and the top bar, Open's pictures as cards, after living
   with it; ● seen on his phone. Still to see: STATUS, "Waiting on Phil".
19. ● **The top bar sharp in a home-screen app:** fixed, as photoRx's
   (`~/.claude/patterns/pwa.md`). Seen on Phil's iPhone.
20. ● **Change stays on the sheet** beside a long folder path (Export,
   Scan, Page and PDF sheets).
21. ● **The look from `rx-ui` 0.2.3,** level with photoRx 0.17.1 and
   glitchRx 0.11.2: scrolling areas as wells, Adjust's header staying put,
   window heads, folder lists and dropdowns as photoRx's, the desktop's
   layout on a phone on its side, the shared grabber.

## v0.2.2: the Mac app

17. ○ **The Mac app,** built as photoRx and glitchRx
   build theirs (photoRx's `docs/macos.md`), on Phil's M4, where both
   already build: a `docs/macos.md` of ScanRx's own, `just mac-app`
   (Tauri, the server as a sidecar, ad-hoc signed, a zip; no `.dmg`), the
   `.icns`, Keep running hidden there until a launchd agent. On a Mac
   ScanRx opens and converts files only: the V600's driver (`iscan` and
   Epson's plugin) is Linux-only, and macOS's SANE doesn't drive it.

## v0.3.0: the copy stand

The goal after 0.2.0, to be fleshed out (a brief and an options round
first): negatives shot with a camera on a copy stand, as raws, tethered to
ScanRx (libgphoto2: live view, capture), into the same holder, frames and
conversion. Needs photoRx's `rx-raw` with linear output ("To bring to
photoRx"), and a check of which of Phil's cameras libgphoto2 drives. 4x5
comes in this way too.

## Later

- ○ **1200 dpi pages back** (bug A): one hand-run with
  `SANE_DEBUG_EPKOWA=DATA` (a 50 mm box at 1200, then the full width) to
  see which step the V600's firmware fails, then a fix or a smaller limit.

- ○ **PDFs in Open, maybe** (Phil's idea, out of scope for now): list
  them, grayed, so a PDF just made can be seen where it was saved; later
  perhaps peruse one and reorder its pages with the tools there are (the
  stack, the PDF sheet). Not a PDF editor.

- ○ **Shared UI in `rx-ui`** (`~/coding/rx-ui`): a piece at a time, as two
  apps need it. What is left to move: `just shared`.
- ○ **If the V600's plugin breaks** (its packages are kept in
  `packaging/v600`): run `scanimage` in a container with an older
  distribution and USB passed through; last resort, an open driver from
  recorded USB traffic.
- ○ Scanner profiles loaded from files, for other SANE film scanners.
- ○ The Flextight X1/X5 through Flexdrum's `flextight` crate (MIT, Rust),
  once Flexdrum reports a working X5.
- ○ 4x5 on the V600 in two passes, stitched. Most 4x5 will come in as files
  instead: old V800 scans, and copy-stand raws (v0.3.0).
- ○ Multi-sampling, to cut noise in dense negatives.
- ○ Software dust and scratch removal (no infrared channel on this backend).
- ○ Film metadata (camera, stock, date) written to EXIF.

## To bring to photoRx

- ○ Show a negative as a positive in the grid and loupe, using `rx-film`.
- ○ Its planned import feature: reuse glitchRx's folder picker as ScanRx does.
- ◐ **Open `.snrx`** as a third kind in the family container: the grid shows
  its preview, editing opens its positive, saving makes a `.phrx`
  (`docs/briefs/project.md`, "For photoRx"). After ScanRx slice 6.
- ○ **Buttons and settings, one look for the family**, in each app's next
  feature release; noted in photoRx's ROADMAP ("From scanRx") and
  glitchRx's `docs/roadmap.md` ("From scanRx"), for Phil to go over.
  Every button a key, the CSS in `~/.claude/patterns/keys.md` ("Every
  other button a key"); settings laid out as ScanRx's `NamingDialog`
  (photoRx: its check becomes Save, with an X at the top left).
- ○ **Linear output from `rx-raw`** (demosaiced, camera color, no tone curve
  or look), so ScanRx can open copy-stand raws of negatives (v0.3.0).

## Notes

- License: GPL-3.0-or-later, as the rest of the family.
