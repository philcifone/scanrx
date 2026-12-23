# Changelog

All notable changes to ScanRx. The format follows
[Keep a Changelog](https://keepachangelog.com/en/1.1.0/), and versions follow
[Semantic Versioning](https://semver.org/): before 1.0, a new feature raises
the middle number and a fix the last. A settings file or project made by any
earlier version always opens in a later one.

## [Unreleased]

## [0.2.1] - 2026-12-22

### Changed

- **Depth:** the stage, decks, cards and sheets stand up from the page;
  toggle tracks, text fields and the PDF strip are sunk into it; the green
  buttons and the top bar's tabs are gently domed, in both themes. Pressing
  a button moves its cap while its shadow stands still. A sheet's X, and
  Open, Settings and the theme in the top bar, are flat icons. In dark mode
  the stage is a little lighter. More room around the row over the stage.
- **Open's pictures** are each a card of their own shape, a strip or a page
  whole, sharper, with light and shade at their edges.
- **What scrolls is sunk:** the side panel and the windows scroll over a
  darker floor, under the shade of the bars around them.
- **Adjust's header stays put,** with Roll and the strips, as the settings
  scroll under it.
- Folder lists, dropdowns and the sheets' titles and labels look as
  photoRx's; the theme comes before Settings in the top bar.
- A phone on its side has the desktop's layout, as in photoRx and glitchRx.

### Fixed

- The top bar was blurred in an iPhone home-screen app.
- A long folder path pushed Change off the Scan, Export, page and PDF
  sheets.
- A long page name pushed the PDF sheet's keys off a phone's screen.
- On the narrowest phones, + was cut off beside the frame keys, and the
  sheets' DPI, Output and File keys ran past their card.
- A sheet with a bar at its foot could scroll its title away in a short
  window.

## [0.2.0] - 2026-12-21

### Added

- **Linux binaries on each GitHub Release:** `scanrx` and
  `scanrx-desktop` with the user service and the icon, beside the source
  tarball, with checksums (`SHA256SUMS`).
- **A pacman package** (`packaging/aur/PKGBUILD`, `just aur`): `scanrx`,
  the server with its user service and the `.snrx` type, and
  `scanrx-desktop`, the window with its launcher entry and icons. Built
  from a release's source tarball with `makepkg -si`.
- **The desktop app** (`just install-desktop`): ScanRx in its own window,
  with a launcher entry, opening `.snrx` files from the file manager. In
  its Settings, **Other devices:** Keep running (the server as a user
  service, with the window closed and from login), Open to other devices,
  the address with a QR code to open it from a phone, and the token. It
  asks before closing would cut a scan short.

- **Open with thumbnails,** as glitchRx's: tap a file to open it. A 500 MB
  strip's thumbnail reads only the rows it needs, and thumbnails are kept,
  so a folder shown again fills at once.
- **Two pages:** the split page (Holder, or File) finds, fixes and converts
  the frames as a roll; Frame adjusts each one, whether ScanRx converted it
  or not. Adjust has **Roll | Strip 1 | Strip 2** tabs on the split page,
  in place of the Strip view; a strip's Turn is end over end and Flip.
- **Zoom on the split page:** a pinch, Ctrl and the wheel, or a double tap
  (two frames of the strip there; again, back to fit). It shows the film,
  not the empty holder around it, and a strip file standing up lies down.
  Zoomed in, the picture grows past the strip's shape to fill the stage.
- **The number badge is Include:** green while the frame is taken, gray and
  struck through while skipped.
- Film **As is** for a file: it opens so, never inverted on its own, and you
  choose its film to convert it.
- **Previous and next file** in its folder, from the caption box, starting
  as the last strip was left.
- **The caption box** at the stage's top left: what is shown and what is
  going on, in place of the top bar's status line, which a phone cut short.

- **Room before a scan or export:** disk and memory are checked before the
  lamp moves or the first file is written; short of either, it is refused
  with what it needs and what is free.
- **Big scans held on disk:** a scan's rows go to `~/.cache/scanrx/scans` as
  they come and each frame is read back alone, and a project's pictures are
  written straight into it; a 3200 dpi pass over two 120 frames peaks at
  half the memory it did.
- **A log** on stderr: files opened, previews, scans and exports with their
  times and files, and every error. `just install` sets ScanRx up as a
  systemd user service, whose journal keeps it.
- The V600's driver packages are kept in `packaging/v600`, with how to
  install them again.

### Changed

- **The user service runs `scanrx serve --desktop`,** the desktop app's
  server: the token is made in `~/.local/share/scanrx/token` at its first
  start, and it listens on this computer only until Open to other devices
  is on (the desktop app's Settings, or `open_to_other_devices = true` in
  `settings.toml`).

- **ScanRx's port is 7676** (was 4343): `serve`'s default, the user
  service, and the desktop app to come.
- **One file open at a time.** Opening another closes it, and so does going
  back to the scanner, asking first if it has changes not exported. The
  Files view and Open's ticks are gone.
- **Two places:** a file's page shows nothing of the scanner's. Scanner, in
  the top bar, closes the file and goes back to the holder as it was left.
- **One key, one place:** Turn only in Adjust, Ratio only while cropping
  (with Done), Find frames only on the split page. The show-the-negative,
  side-by-side and Strip view keys are gone.
- One frame, or a project, opens on Frame; a strip opens on its split page.
- **+ and trash keys on the split page:** + (green, apart on the right)
  adds a box the size of the others, beside the chosen one; trash (at the
  deck's right end, after Find frames) removes the chosen box. They take
  the place of the small trash button on the box. A finger never draws a
  box (a swipe pans, a double tap zooms); a mouse still can.
- A box can't be made smaller than a third of the others.
- **Frames cut from a strip file are sharp:** a strip keeps a copy 1200 px
  across for them, where its 1600 px preview left a 35 mm frame about 260
  px wide.
- **Frame finding on a strip file** looks first for gaps as bare film, even
  across the strip, so a scan cropped to its pictures, with skies as bright
  as its gaps, is cut where its frames are, not half a frame off.
- **120 frames on the holder are found by the film base:** a gap is a
  column of bare base, of any width, and each picture becomes a frame the
  Format's length, from its sharp edge where a shadow fades the other into
  the gap. Two 6x8 frames with an 11 mm gap, found as none before, are
  found where they are.
- **No frames found on the holder** with the Format: the other Formats are
  tried, and the one that finds them is set and named; Undo puts the old
  one back. Format changes are undone and redone with the rest.
- **Open starts in the scan folder,** then where it was left.
- **Settings** (the gear, was Naming) has **Auto**: find frames after a
  preview and as a file opens; off, the holder starts with no boxes and a
  strip opens on its split page with no boxes, lying down as on the
  holder, to cut by hand with +.
- **A file's split page turns with Turn,** a quarter at a time; its frames
  are renumbered only when it is turned end over end.
- The + key in light mode has an olive edge of its own, and frame numbers
  no longer wrap in a narrow box.
- A file cut into frames has Balance: each frame's own, or the whole strip's.
- A file is cut into frames as it opens; Find frames is there to try again.
- **Find frames on the holder,** to try again after a preview, for another
  Format.
- Format is a dropdown.
- Undo for a removed box sits in the caption box, off the picture.

### Fixed

- **A hung scanner no longer holds the app:** with no data for 180 s
  (opening, warming or mid-scan) the scan stops and says the scanner is
  not responding, and a window waiting to close then closes.
- **No 1200 dpi pages for now:** at 1200 the V600's firmware failed the
  scan and hung until turned off and on. A saved 1200 becomes 600.
- **Cancel lets the scanner go cleanly:** it asks the driver to stop
  rather than killing it, which in the lamp's warm-up could leave the V600
  hung until it was turned off and on.
- **A scanner that hangs and drops off USB** says to turn it off and on
  again, not "No V600 found".

- **A scanner that stops answering** (the V600 can, until it is reset or
  turned off and on) is reset on USB and tried once more, its address
  looked up again; before, ScanRx kept trying a remembered address that a
  power cycle may have moved. Still not answering, it says what to check.

- The server keeps one open file: a page reloaded or closed no longer
  leaves its file in memory until a restart.
- A crash in a render fails that request only, and one in a preview or
  scan ends it with an error: the scanner is never left busy, and no lock
  stays stuck. Heavy work runs two at a time, so renders can't pile up.
- A gamma-encoded file shown as its negative was washed out: it was
  gamma-encoded a second time. Only a linear file is now.
- A render's failure ("That frame is too small to show") now clears once a
  render works or the box is removed.
- "Frame" sat off center in the view bar beside the shorter "File".
- A box's handles were cut off at the film's edge, and a finger missing
  one drew a new box: a press near the chosen box's corner now takes it,
  and the handles are bigger on a touch screen.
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

[Unreleased]: https://github.com/philcifone/scanrx/compare/v0.2.1...HEAD
[0.2.1]: https://github.com/philcifone/scanrx/compare/v0.2.0...v0.2.1
[0.2.0]: https://github.com/philcifone/scanrx/compare/v0.1.0...v0.2.0
[0.1.0]: https://github.com/philcifone/scanrx/releases/tag/v0.1.0
