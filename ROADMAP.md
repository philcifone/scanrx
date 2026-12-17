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

## v0.2

9. ◐ **Working on files** (`docs/briefs/files.md`, options round
   `docs/options/files/`). ● One file at a time, from Open with thumbnails.
   ● Two places: Scanner and Open in the top bar, nothing of the scanner's
   on a file's page. ● The caption box in place of the status line.
   ● Original | Converted | Both; a file opens as it is. ● Previous and next
   file in the folder. ○ Hold to see before the adjustments in the views
   with boxes (Holder, Strip, a file's frames), not only on one picture.
   ○ Shown to Phil on his phone.
10. ○ **Focus scan:** the chosen frame alone at the Scan sheet's resolution,
   so the Frame view's zoom turns sharp (as photoRx's sharp patch) for
   checking focus and grain before scanning the holder.
11. ○ A contact sheet from the preview (the Holder view of positives, printed).
12. ○ The Tauri desktop window (as `photorx-desktop`), and a pacman package;
   `.snrx` opens from the file manager.
13. ○ Flatbed documents.

## Later

- ○ **Keep the V600 alive:** archive the iscan and `iscan-plugin-gt-x820`
  PKGBUILDs, source tarballs and built packages. If the closed plugin ever
  breaks, run `scanimage` in a container with an older distribution and USB
  passed through; last resort, an open driver from recorded USB traffic.
- ○ **The 120 holder:** frame finding checked on a real 120 preview, and
  projects written to disk as they are made rather than built in memory
  first (a 6x9 frame at 6400 dpi is several GB).
- ○ Scanner profiles loaded from files, for other SANE film scanners.
- ○ The Flextight X1/X5 through Flexdrum's `flextight` crate (MIT, Rust),
  once Flexdrum reports a working X5.

- ○ **Camera tethering for copy-stand scanning**, through libgphoto2: live view,
  capture into the same conversion flow. Check first which of Phil's cameras
  libgphoto2 can drive.
- ○ A focus test: scan one strip at each focus height and compare.
- ○ 4x5 on the V600 in two passes, stitched. Most 4x5 will come in as files
  instead: old V800 scans and copy-stand (DSLR) raws, through slice 7 and
  `rx-raw`'s linear output.
- ○ Multi-sampling, to cut noise in dense negatives.
- ○ Software dust and scratch removal (no infrared channel on this backend).
- ○ Film metadata (camera, stock, date) written to EXIF.

## To bring to photoRx

- ○ Show a negative as a positive in the grid and loupe, using `rx-film`.
- ○ Its planned import feature: reuse glitchRx's folder picker as ScanRx does.
- ○ **Open `.snrx`** as a third kind in the family container: the grid shows
  its preview, editing opens its positive, saving makes a `.phrx`
  (`docs/briefs/project.md`, "For photoRx"). After ScanRx slice 6.
- ○ **Linear output from `rx-raw`** (demosaiced, camera color, no tone curve
  or look), so ScanRx can open copy-stand raws of negatives.

## Notes

- License: GPL-3.0-or-later, as the rest of the family.
- Before slice 1: `SPEC.md` (behavior, formats, the sidecar schema) and
  `CLAUDE.md`, following photoRx's layout.
