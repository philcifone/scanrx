# Changelog

All notable changes to ScanRx. The format follows
[Keep a Changelog](https://keepachangelog.com/en/1.1.0/), and versions follow
[Semantic Versioning](https://semver.org/): before 1.0, a new feature raises
the middle number and a fix the last. A settings file or project made by any
earlier version always opens in a later one.

## [Unreleased]

### Added

- **Open with thumbnails,** as glitchRx's: tap a file to open it. A 500 MB
  strip's thumbnail reads only the rows it needs, and thumbnails are kept,
  so a folder shown again fills at once.
- **Original | Converted | Both** over the picture. A file opens as it is,
  never inverted on its own, and you convert it; Both shows them side by
  side.
- **Previous and next file** in its folder, from the caption box, starting
  as the last strip was left.
- **The caption box** at the stage's top left: what is shown and what is
  going on, in place of the top bar's status line, which a phone cut short.

### Changed

- **One file open at a time.** Opening another closes it, asking first if
  it has changes not exported. The Files view and Open's ticks are gone.
- **Two places:** a file's page shows nothing of the scanner's. Scanner, in
  the top bar, goes back to the holder, and Open offers Back to the file.
- The show-the-negative and side-by-side keys are gone: Original and Both
  do their work. Film's As is became Original.
- A file cut into frames has Balance: each frame's own, or the whole strip's.
- A file is cut into frames as it opens; Find frames is there to try again.
- **Find frames on the holder,** to try again after a preview, for another
  Format.
- Format is a dropdown. Turn's keys sit under the picture when one picture
  is shown.
- Undo for a removed box sits in the caption box, off the picture.

### Fixed

- A gamma-encoded file's negative (now its Original) showed washed out: it
  was gamma-encoded a second time. Only a linear file is now.
- A render's failure ("That frame is too small to show") now clears once a
  render works or the box is removed.
- The chosen box's trash button was cut off on a strip its frames fill: it
  goes inside the box when there is no room outside.
- "Frame" sat off center in the view bar beside the shorter "File".
- Find frames on a file still as it is tries the other kind of gaps when
  the first finds none, so a scan converted elsewhere is cut too.

- The Scan and Export sheets' DPI, Output and File are segmented
  controls, as in glitchRx's Export dialog, in place of hardware keys. The
  size line says when 6400 dpi adds size but not detail.

## [0.1.0] - 2026-12-16

The first release: convert negatives from files, and scan them on an Epson
Perfection V600.

### Added

- **The server and web app,** in the family's shell: the top bar, Gruvbox
  dark and light, an access token for use over the LAN, and installable as
  an app on a phone or tablet.
- **The scanner,** through SANE's `epkowa` backend: a preview of the holder
  at 800 dpi, then one pass over the frames you keep at 1600, 2400, 3200 or
  6400 dpi, shown live as the lamp moves. Every scan keeps all of the
  scanner's data: 16 bits a channel, linear, with no color mixing. One job
  at a time, with progress, cancel, and errors in plain words.
- **Frames found** from the strips and the gaps between them, each strip
  with its own film base. Boxes are drawn, moved, resized, removed, kept or
  skipped, and fine-tuned in the Crop view. Formats from 35mm to 4x5 set
  the frame size and lock the ratio.
- **The lab bench:** Holder, Strip and Frame views that set what Adjust
  edits, the holder shown as positives in place. Color, B&W and Slide film;
  the film base, auto or picked with a pipette; Density, Contrast, Cyan,
  Magenta, Yellow and Balance per frame or over the whole roll; a histogram
  that shows clipping; undo and redo.
- **Files as equal inputs:** open 16-bit TIFF, PNG and JPEG negatives, cut
  them into frames as a scan is, convert them, or keep them As is.
- **Scan and Export** to a folder you choose, named by prefix, strip and
  frame: the negative as a project, the positive as a 16-bit TIFF or JPEG,
  or both. Nothing is ever overwritten.
- **The project, `.snrx`:** one file per frame holding the negative, its
  conversion, the positive and a preview, to open in ScanRx and convert
  again.
- **The scanner profile:** everything specific to the V600 in one place,
  for other SANE film scanners later.

[Unreleased]: https://github.com/philcifone/scanrx/compare/v0.1.0...HEAD
[0.1.0]: https://github.com/philcifone/scanrx/releases/tag/v0.1.0
