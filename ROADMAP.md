# ScanRx roadmap

○ to do · ◐ in progress · ● done. Each slice works on its own, is shown to Phil,
and is one commit (or a few) once it does.

## v0.1: convert and scan

Conversion comes first: it's useful on its own (negatives already on disk), and
it can be built and tested without the scanner. `scanimage` has already proven
the scan path.

1. ◐ **Shell.** (Built and gated; waiting on Phil's look.) The server and web skeleton copied from photoRx: top bar,
   tokens, token auth, embedded assets, LAN. The Bench layout, empty.
2. ○ **Files and conversion.** Open negatives (16-bit TIFF, camera raws through
   `rx-raw`) into the top strip. `rx-film`: sample the film base, then build
   both methods (density and plain inversion) and compare them on a real
   negative; Phil picks one. Adjust sliders with live render (through
   `rx-develop`), apply to all, B&W from a color scan.
3. ○ **Export.** glitchRx's Export sheet and folder picker: folder, New folder,
   editable names, name presets, never overwriting a file. As scanned,
   Positive, or Both, with the sidecar.
4. ○ **Scanner worker.** `scanrx-device` (libsane wrapper, `Scanner` trait,
   epkowa options) and `scanrx-scand` (its own process). Scanner status and the
   hardware-key deck, with settings that persist (`settings.toml`, versioned).
5. ○ **Preview and scan.** A preview of the 35 mm holder. Frames are found from
   the holder's geometry, then refined from the gaps between them. Keep or
   skip, then full-resolution scans of the kept frames, with progress and
   cancel, in one queue, through the same conversion and export.

## v0.2

6. ○ The 120 holder, and flatbed documents.
7. ○ A contact sheet from the preview.
8. ○ The Tauri desktop window (as `photorx-desktop`), and a pacman package.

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

## Notes

- License: GPL-3.0-or-later, as photoRx, because `rx-develop` comes from it.
- Before slice 1: `SPEC.md` (behavior, formats, the sidecar schema) and
  `CLAUDE.md`, following photoRx's layout.
