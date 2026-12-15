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
4. ◐ **Scan and export.** ● One pass over the kept frames at the DPI key's
   resolution, shown live, cut into frames, each with its own settings. ● The
   Scan sheet with glitchRx's folder picker and New folder; names as prefix,
   sheet strip and frame, from naming settings (ranges, next strip, advancing
   across holder loads); never overwriting. ● As is, Positive, or Both, as 16-bit
   TIFF, JPEG, or both, with the sidecar. ○ Export for opened files. ○ A full scan checked
   on the V600.

## v0.2

5. ○ The 120 holder, and flatbed documents.
6. ○ A contact sheet from the preview.
7. ○ The Tauri desktop window (as `photorx-desktop`), and a pacman package.

## Later

- ○ **Camera tethering for copy-stand scanning**, through libgphoto2: live view,
  capture into the same conversion flow. Check first which of Phil's cameras
  libgphoto2 can drive.
- ○ A focus test: scan one strip at each focus height and compare.
- ○ Multi-sampling, to cut noise in dense negatives.
- ○ Software dust and scratch removal (no infrared channel on this backend).
- ○ Film metadata (camera, stock, date) written to EXIF.

## To bring to photoRx

- ○ Show a negative as a positive in the grid and loupe, using `rx-film`.
- ○ Its planned import feature: reuse glitchRx's folder picker as ScanRx does.
- ○ **Linear output from `rx-raw`** (demosaiced, camera color, no tone curve
  or look), so ScanRx can open copy-stand raws of negatives.

## Notes

- License: GPL-3.0-or-later, as photoRx, because `rx-develop` comes from it.
- Before slice 1: `SPEC.md` (behavior, formats, the sidecar schema) and
  `CLAUDE.md`, following photoRx's layout.
