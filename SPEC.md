# ScanRx: Specification

How ScanRx behaves. It changes when behavior changes; it has no log, dates or
names. The problem and its limits are in `docs/briefs/app.md`; the plan is in
`ROADMAP.md`. Sections marked *(planned)* describe a slice not built yet.

## 1. Goals and non-goals

ScanRx scans film from an Epson Perfection V600 and converts negatives to
positives, from the scanner or from files on disk, in any browser on the LAN
or in its own desktop window. It's a sister to photoRx and glitchRx, and shares
their look, server shell and export.

ScanRx is **the lab**: it scans and makes a correct, consistent positive with
a lab's controls, those about the film. Creative editing, about the picture,
is photoRx's. The scanner and files on disk are equal inputs to the same
steps.

Not goals (for now): other scanners (the V600's specifics sit in one place
shaped like a scanner profile, so others can follow), an ADF, OCR, infrared
dust removal (the backend has no infrared channel), Windows and macOS, and
anything over the internet.

## 2. Invariants

Tests enforce these.

1. **Never overwrite.** ScanRx only writes new files where the user chose,
   and refuses a name that's taken. The one exception is a project
   (`.snrx`, 6.1), a working file as glitchRx's `.glrx` is: Save writes
   over it, after asking.
2. **Sources are read-only.** A negative opened from disk is never changed
   (a project's negative changes only by the turn Save gives it).
3. **No network calls at runtime,** and no external fonts, scripts or analytics.
4. **Formats are versioned.** `settings.toml`, the project and its
   `conversion.toml` each carry a version, and newer builds read older ones.
5. **One owner for the scanner.** Only the `Station` (`holder.rs`) runs
   `scanimage`, one job at a time, each in its own process.

## 3. Architecture

### 3.1 Process

`scanrx serve` is an axum server with the Svelte app embedded in the binary
(`build.rs` embeds `web/dist`, or a placeholder page when the app isn't built).
It scans by running SANE's `scanimage` as a child process, one per scan,
behind a `Scanner` trait (`scanner.rs`): a crash in the closed-source Epson
plugin ends that process, not the app, and cancel stops it (4). The scan comes on
stdout as PNM (16-bit P6), read a few rows at a time into a `Sink` as the lamp
passes; errors come on stderr. Progress is the share of rows read. One job runs at a time (`holder.rs`,
`Station`); a second gets 409. Tests use a fake `Scanner`, and
`--fake-scan FILE` (hidden, with `--fake-scan-dpi`, default 800) serves a scan
from a file, for working on the app without the lamp moving.

**Holding up** (a server left running for days):
- **One open file** on the server: opening one frees the one before, so a
  page reloaded or closed without closing its file leaves nothing held. An
  open file keeps its 1600 px preview and, for a strip, the sharper copy,
  not the whole picture.
- **Heavy work two at a time:** reading a file, rendering, finding frames
  and exporting each hold up to hundreds of MB, so at most two run at once
  and the rest wait (`api.rs`, `heavy`). Thumbnails have their own two.
- **A crash is one request's:** a panic in a render fails that request (500);
  in a preview or scan, the job ends with an error and the scanner is free
  again. Locks taken after a panic still open (`sync.rs`, `Grab`).
- **Log:** one line a thing on stderr, `scanrx: ...` and `scanrx: error:
  ...`: the start, each file opened (size, time), each preview and scan
  (frames, dpi, folder; time taken, files written, or why it failed), each
  export, and every server error. As a service, journald keeps it with the
  time.

**The desktop app** (`crates/scanrx-desktop`, copied from photoRx's
`photorx-desktop`) is a Tauri window around the same server: it runs
`scanrx serve --desktop` on 7676 as its child (the kernel stops the child
if the app dies) or, with Keep running on, joins the systemd user service,
which runs the same command. The window opens at once on a bundled page:
the icon and the title, a little dim, and under them the lamp (the live
scan's) coming on as a cold lamp does, a flicker and then a breathing glow,
with "Warming up the lamp". Once the server answers and the lamp has warmed
at least 1.1 s, the words turn to "Scanning your negatives" and the same
lamp rises over the title and the icon, bottom to top, lighting them as it
passes (1.1 s); then the window goes to the server. A show for the app
connecting, not the scanner. With reduced motion the lamp is on and still.
If the server cannot start, the page says why. `scanrx` is found beside the app, else on the
`PATH` (`SCANRX_BIN` overrides); `--data DIR` uses another data folder.

- **One owner for the scanner:** one ScanRx server on 7676 at a time. The
  app joins a server there that answers to its secrets (the service, or
  another window's) instead of starting its own; with Keep running on it
  starts none; switching Keep running stops one server before the other
  starts, refused while the scanner works. If something else holds 7676,
  the app's server takes a free port and Keep running is not offered; a
  second ScanRx that way finds the scanner busy (SANE's USB claim) and
  never resets it.
- **One app at a time** on the default data folder
  (tauri-plugin-single-instance): started again, by a double-clicked
  `.snrx` or the launcher, the running app opens the file and comes
  forward, and the new copy quits. Two windows would share one server, and
  one could stop it under the other. With `--data`, a second copy runs
  beside it (development).
- **Closing the window during a preview or scan** of the app's own server
  never cancels it: a machine cut short can hang (4). The window stays,
  with a message (in the app's own formal words: a precise mechanical
  operation, waiting before risking the device, closing once it is
  complete; where Keep running is offered, how to turn it on), and
  closes by itself once the scanner is idle; closed again meanwhile, it
  goes on waiting. A server that stops answering for
  2 minutes straight is taken as hung, and the window closes then. "Its
  own" is whether the app holds a server now (Keep running turned off
  starts one). The service carries on, so its window just closes.
- **A restart in place** (`restart.rs`, photoRx's): Open to other devices
  and New token start the server again with `exec`, the same process id
  and port, so the app's child stays its child and systemd sees no restart.
  It drops the open file and the holder preview; both are refused while the
  scanner works.
- **`.snrx` from the file manager:** `scanrx-desktop FILE` (Linux's `%f`;
  macOS's open event) hands the path to the page once, which asks
  `/api/desktop/file` how to name it and opens it as Open does. From
  anywhere: inside home as Open names it (previous and next work), else in
  full, which `/api/open` takes from the window alone (no previous and
  next there: Open's listing stays inside home).

### 3.2 Repository layout

```
crates/scanrx          server: routes, token guard, scanner, frames, settings; embeds web/
crates/scanrx-desktop  the desktop app (Tauri): its opening page, icons, the .snrx type
packaging/aur          the pacman package: scanrx and scanrx-desktop (just aur)
packaging/systemd      the user service (Keep running; just install)
packaging/scanrx-desktop.desktop  the launcher entry
packaging/v600         the V600's driver packages, kept (its README)
crates/rx-film         negative to positive conversion
web/                   the Svelte app
docs/briefs/           feature briefs
docs/options/          options rounds and mockups
```

### 3.3 Data folder

`~/.local/share/scanrx` (`$XDG_DATA_HOME/scanrx`, or `--data`). It holds
`settings.toml` and, for `serve --desktop`, `token` and `desktop-key`
(the first line of each, 32 hex digits, mode 600, made at the first start
by the server or the app, whichever comes first).

`settings.toml`, version 1: `version`, `film` (the roll's film in Adjust: color, bw, slide; default
color), `film_format` (the roll's Format in Adjust: 35mm, 645, 6x6, 6x7,
6x8, 6x9, 4x5; default 35mm), `dpi` (1600, 2400, 3200, 6400; default 3200), `output` (project, picture, both; default project; the older as-is and
positive read as project and picture), `format` (tiff, jpeg, both; default tiff),
`folder` (Scan's folder, as browse gives paths;
none at first), and naming (section 6): `prefix`, `strips` and `frames` (ranges
such as "1-7", "1-5"), `next_strip` (default 1), and `auto_find` (find
frames after a preview; default true). Document mode's (4.2, 8):
`document` (default false), `page_tone` (color, gray; default color),
`page_paper` (Paper white; default false; an older file's `page_pdf` is
ignored: the sheets ask each time),
`page_dpi` (200, 400, 600; default 600), `page_format` (tiff, jpeg,
both; default jpeg), `page_prefix` (default "page") and `page_next` (the
next page's number; default 1); and `open_to_other_devices` (`serve
--desktop` listens on every address, not 127.0.0.1; default false; changed
only from the desktop window, a save from the page keeps it). Missing keys take their
defaults, and a resolution no longer offered (an older file's 1200 dpi
pages) the default; a file from a newer version is refused, not misread. Written whole
and renamed into place. ScanRx keeps no database
and no cache that matters: everything it makes goes where the user exports it.
A scan waits in `~/.cache/scanrx/scans` (`$XDG_CACHE_HOME`) while its frames
are cut (Room, section 6), and is removed then, or at the next start after a
crash.

## 4. Scanner

The V600 runs through SANE's `epkowa` backend (iscan and Epson's non-free
GT-X820 plugin). The `epsonscan2` backend offers neither the film unit nor 16
bits, so it isn't used.

Everything specific to the model is its **profile** (`profile.rs`): the
backend, the options for the film unit, the flatbed and the raw data, the
color matrix, the resolutions and their default, the preview's resolution,
the film area, and its messages. `ACTIVE` names the profile in use, the one
switch for another SANE film scanner; profiles are written in code, not
loaded from files (ROADMAP, Later). The page reads the public part
(`GET /api/profile`).

- Persistent settings: film and film format (in Adjust), resolution, output
  and file format (the Scan sheet's controls), in `settings.toml`. Still to
  come: the 120 holder checked on a real preview, and slides.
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
- The device is the first `epkowa:` line of `scanimage -L`, found once
  and kept until it won't open.
- **A scanner that won't open** gets one more try. Its name is forgotten
  and looked up again (a power cycle can bring it back at a new USB
  address), and it is reset on USB as `usbreset` does (Linux: the kernel's
  USBDEVFS_RESET on the device file its name points to, which takes no
  more access than scanning does). The V600's firmware can stop answering
  until it is reset; nothing is scanning then, and ScanRx is its one user.
  Still not opening: "Scanner is not responding. Check hardware
  connections, power on/off the device, and try again." A busy scanner
  (another program's) is never reset.
- **Cancel asks `scanimage` to stop** (SIGTERM): it cancels with the
  driver, so the scanner is let go as Ctrl-C would. Only if it is still
  running after 60 s (past the lamp's warm-up, which the driver may finish
  first) is it killed: a kill in the warm-up once left the V600's firmware
  hung, gone from USB until it was turned off and on. `scanimage` ignores
  SIGTERM while opening, so a Cancel then waits for the kill.
- **A hung scanner is given up on:** no data from `scanimage` for 180 s
  (no picture yet while it opens and warms, or no rows mid-scan) and it
  is stopped (SIGTERM, killed 5 s later), with no reset and no second
  try: "Scanner is not responding..." as above. The job ends, so a
  window waiting to close closes.
- **A scanner gone from USB after the reset** (it was there a moment ago)
  has hung: "Scanner is not responding..." as above, never "No V600
  found", which is for a scanner that was never there.
- Errors in words a person can act on: iscan answers only "Invalid argument"
  when the film unit can't start, most often because the white document mat
  is still in the lid. Its focus option reads inactive with the film unit, so
  ScanRx doesn't set it.

### 4.1 Preview and frames

**Preview** scans the whole film area at 800 dpi (on the V600, about 26 s
warming up with no rows, then about 27 s of rows; a frame shows about 1100 px
wide), turns it a quarter left so the
strips run across, and keeps it as the holder (`holder.rs`). The strip shows
it gamma-encoded, 2000 px wide at most.

**Frames are found** from the preview (`frames.rs`):
1. strips: bands at least 15 mm tall where most of the width isn't the
   holder's black;
2. the film along each: from the first column that isn't black to the lamp
   showing through an empty slot (clipped);
3. gaps: on 35 mm and 4x5, the clear film between frames, the brightest
   columns that aren't clipped, under 4 mm wide (10 mm on 4x5) and away
   from the film's ends;
4. frames: the stretches between gaps, about a frame of the roll's Format
   long (36 mm on 35 mm film; 120 mm for 4x5); a stretch as long as two or
   more frames (a gap too faint to find) is split evenly; at most one frame
   long, the side next to a gap kept; a strip with no gaps is cut into
   frames from its start, the format's usual gap apart (2 mm). Each is
   inset 0.3 mm.

**120 film** (645 to 6x9: 41.5, 56, 70, 76 and 84 mm long) has gaps of any
width, 1 mm to 15, so steps 3 and 4 go by the **film base** instead: a gap
is a column where nine samples in ten are the base's brightness (the
brightest level of the film short of the lamp, within 4%, over the middle
80% across). Each run of other columns, at least 0.3 of a frame long, is a
frame the Format's length: as it is when it is 0.85 to 1.15 of a frame with
a sharp edge at both ends (an edge is sharp when at least half the samples
in its last half millimeter are not base); else starting at its sharper
end, since a shadow on a negative is as clear as the base and fades a
picture's other end into the gap; a run two or more frames long is split
evenly. Frames don't overlap and stay on the film.

Each strip's **film base** is the median color of its gaps: one holder can
carry different films. A frame without a base of its own converts with its
strip's.

A frame renders as a crop of the preview, converted like an open file. Frames
live in the page: drawn, moved, resized, included or skipped there, and sent with
each render. A new preview replaces them.

### 4.2 Pages on the flatbed

A page (a document, a print, a magazine) lies on the flatbed's glass, the
white mat in the lid, and is scanned as a picture (`flatbed.rs`). Its page
is Document mode (section 8).

- **Preview** scans the whole glass at the profile's page preview
  resolution (200 dpi: about 1700 x 2340 px, some 18 s on the V600) and
  keeps it as the glass, upright as it lies (its top is the hinge end,
  where the lamp starts). The live view is upright too.
- **The scan** takes any number of boxes on the glass (prints, pages),
  each its own picture: one pass of the lamp over them all, a millimeter
  to spare, spooled to disk as film is, each box cut from it by its share
  of the pass (so a page may come out a pixel smaller than its box's
  exact size). It runs at one of the profile's page resolutions (200, 400, 600; 600 by default; 1200 is left out until
  the V600's firmware error at 1200 is understood). On the
  V600 these go through `--x-resolution` and `--y-resolution`: iscan's
  `--resolution` list on the flatbed rounds 600 down to 400. A Letter page
  at 600 dpi takes about 27 s.
- **Color.** A page is scanned raw, as film is (section 4), then made into
  color: the profile's matrix (iscan's own flatbed matrix, applied here so
  the scan stays raw; each row adds up to 1, so gray stays gray), a white
  level scaled to white (0.92 raw on this V600, just above the brightest
  paper measured; the lid's white mat reads only 0.47, so it is no
  reference), and the sRGB curve. Nothing is measured from the page, so a
  page scans the same each time: aged paper stays its color, and printed
  black stays the ink's black. **Paper white** balances to the page's own paper
  instead: each channel's white is the near top of each page's box on the
  glass preview (after the matrix, leaving out the brightest 0.5%: glare
  and dust), so the paper comes out neutral white and the colors move with
  it; measured on the preview, so the scan matches the screen. A page
  with no paper showing balances to its brightest part. **Tone** Gray keeps the luminance (Rec. 709, on
  linear light), written as one channel.
- **Output** is a picture only, by the File keys' format (TIFF 16-bit, JPEG
  8-bit, or both), turned by quarter turns if asked. No project: with no
  negative to convert again, the picture is the whole result. Every
  picture records its resolution (a TIFF's XResolution and
  ResolutionUnit, a JPEG's JFIF density); film's pictures from a scan do
  too. Names are checked and files written as Scan's (section 6): never
  over a file, Room checked first.
- **A page opened from a file.** In Document mode, Open opens a picture
  (TIFF, PNG or JPEG) as a page, over the glass: one box around all of it
  to start, the glass's boxes kept for after. It is handled as the glass
  is: its preview made linear (by its Source, sRGB when it doesn't say),
  with color that mixes nothing and a white of 1.0, so As it is changes
  nothing; Gray and Paper white work on it as on the glass, Paper white
  measured on its preview. **Export** cuts each box from the file read
  again at full size and writes it as a scan writes a page (names, File,
  turns, the stack). Its resolution is the one the file records; one that
  records none is asked for in the sheet (what it was scanned at, for its
  size in a PDF) and written into the pages. A project always opens in
  Film (section 8).
- **The stack and its PDF.** A scan or an export asked to add its pages
  to the PDF (its sheet's second key) puts each page it writes in the
  stack (its JPEG when there is one, else its TIFF, with the
  resolution it was scanned at). The server keeps the stack, so every
  device sees the same one and a page reload keeps it; a server restart
  empties it (the pictures stay). It can be reordered and pages taken out
  (their pictures stay). Pictures already on disk join its end whole, not
  cut (TIFF, PNG, JPEG; not a project), each at the resolution its file
  records, else the page DPI setting; a page is in it once. Made into `NAME.pdf`, one picture a page, each page
  the picture's size at its own resolution (`pdf.rs`, written by hand: a
  few objects and their table). A JPEG goes in unchanged; anything else (a
  16-bit TIFF) is encoded once as a JPEG at quality 92, gray as one
  channel. Never over a file; the pictures are only read. The pages it held
  leave the stack.
## 5. Opening files and conversion

**Open** browses the server's folders under the server user's home (paths
outside it, and links leading out, are refused), starting in the scan
folder on a page load and then where it was left, and opens TIFF, PNG and
JPEG files at up to 16 bits a sample, and ScanRx projects (`.snrx`, 6.1).
It is
glitchRx's: a grid of thumbnails, and a tap opens one. **One file is open at
a time**: opening another closes it, asking first when it has changes not
exported or saved, and so does going to the scanner's page. **Thumbnails** (`thumbs.rs`, glitchRx's) show each
file as it is, so a negative looks like a negative: a project its preview, a
linear file gamma-encoded for the eye, anything else its own pixels. Each
is its own card, whole and in its own shape, a strip or a page. An
uncompressed TIFF is never read whole, only the rows a thumbnail needs (a
few MB of a 500 MB strip); others are decoded whole. Two are made at a time
and kept in `~/.cache/scanrx/thumbs` (`$XDG_CACHE_HOME`), named for the
file's path, size and time, and swept after 90 days unseen: cache, not data.

A file opens **as it is** (Film As is), never converted on its own; a
project opens converted, as it was saved. A strip opens on its split page,
cut into frames; a file that is one frame (frame finding finds one filling
it, or none) and a project open on Frame (section 8). With Auto off
(Settings), no file is cut on opening: a strip (one side at least 1.8
times the other) opens on its split page with no boxes, anything else on
Frame, whole. A standing strip opens lying down (Turn a quarter
counter-clockwise), its frames turned so. **Previous and next** in the
caption box open the file before or after in its folder, starting as the
last was left (its settings and whether it was converted): the next strip
of a roll. Camera raws wait on a linear output from photoRx's `rx-raw` (ROADMAP,
"To bring to photoRx"). Each file is read once into a **preview**, 1600 px on
its long side, 16-bit RGB; the full picture isn't kept, and export reads the
file again. A strip (twice as long as wide or more) larger than its preview
also keeps a sharper copy, 1200 px across (at most 12000 long), for its
frames: each shows from it at up to 1600 px, with the conversion still
worked out on the preview, as Export does. A file may take up to 4 GB to
decode.

**Frames on an opened strip.** A strip scan (an old V800 strip, negative or
positive) is cut into frames as it opens (a project stays one picture; none
found, or one filling the file, it stays whole), and again by **Find
frames** on its split page, which looks along its long side
(`frames::on_strip`). As is, the film isn't set, so the roll's film in
`settings.toml` says which gaps to look for, and if none are found, the
other kind is tried. With no resolution known, a first guess
at a frame's length comes from the strip's width across (the Format's
picture and some rebate). Then the gaps first as bare film, the same from
edge to edge across the strip where a picture varies: the pitch (within
30% of the guess) and phase whose places are the most even, each gap found
near its place; this holds on either polarity, and on a scan cropped to
the pictures whose skies are as bright as its gaps. Gaps not clearly more
even than the pictures: the strip's own rhythm, the distance at which it
best repeats itself, sets the pitch, and the gaps between frames (clear on
a negative, dark on a positive) set the edges. A sheet (4x5) or a single frame
stays one box. None found, one box is left to fit by hand. The boxes then
work as on the holder: draw, move, resize, Include, remove; removing the
last makes the file one picture again. Each frame is the file's preview
in its box; its film base, unless picked, is the whole file's (whose
clearest part takes in the gaps).

**Conversion** (`rx-film`) turns a negative into a positive, with a film
lab's controls and nothing after them: the picture's own edits are photoRx's
(section 1). Settings, per file or frame:
- **Film:** Color, B&W or Slide, and for a file **As is** first (film
  `as-is`), where it starts: taken as it is, no conversion, the samples
  copied exactly (only the turn applies; the print sliders hide). The
  holder's frames are always converted. Color and B&W negatives convert with the
  **Density** method: density above the film base, each channel's range
  stretched to the same span (which removes the mask and the layers'
  differing contrast), light rebuilt as a power of ten over a 100:1 range at
  contrast 1. B&W then mixes the channels to gray. Slide film is only decoded
  to linear light. (rx-film also has an **Invert** method, the by-hand
  inversion with auto levels; it's in the format but not on screen. On real
  negatives the two differed only in taste.)
- **Turn**, in Adjust only: two keys, a quarter turn left and right
  (Shift+R and R); a setting like every other, so it is the roll's, a
  frame's or a file's. A strip of the holder has its own two instead: end
  over end (loaded upside down, R) and **Flip** (loaded emulsion up); either
  numbers its frames from the right. Stored as quarter turns clockwise.
- **Source** (files only, behind an info button that explains it; As is
  too, which it shows by): how the file encodes light: Linear (ScanRx's own scans), 1.8 or 2.2. Read from
  the file when it says (`source.rs`): a negative ScanRx wrote
  (`NAME-negative.tif` beside `NAME.scanrx.toml`) is Linear; a color
  profile's tone curve gives its gamma (the nearest key); an 8-bit file
  without one is 2.2. A 16-bit file without one says nothing: the row then
  asks in words, and says what the file said when the key differs.
- **Format** (the holder's roll's, or a file's), a dropdown: 35, 645, 6x6, 6x7,
  6x8, 6x9 or 4x5, the frame's size: frame finding looks for frames of it
  (section 4.1, and Find frames on a strip), and boxes keep its shape.
  None found on the holder with it (after a preview, or by Find frames),
  each other Format is tried, and the first to find frames is set, the
  caption box saying so ("Found 8 frames as 35 mm"); Undo puts it back.
  Remembered in `settings.toml`.
- **Film base:** the color of clear film, the zero every density is
  measured from. Its row shows a swatch and Auto (from the clear film
  between the strip's frames on the holder; the clearest part of a file)
  or Picked, with Use auto; and the pipette (B), which picks it from the
  next tap on clear film, on the holder or the frame.
- **Balance** (the roll, or a file cut into frames): whose statistics set
  each channel's ends: each frame's own, or the **whole roll's** (the
  included frames of the same film, all of them when none is; for a file,
  the **whole strip's**, its frames), so a roll's frames match. Not carried across holder loads.
- **Density:** -1 to +1 D, shown in lab points of 0.025 D; plus is darker, as
  on a lab printer.
- **Contrast:** 0.5 to 2.
- **Cyan, Magenta, Yellow** (not B&W): -0.5 to +0.5 D each, in points; adding
  cyan takes red away, as a printer's color keys do. Density and C/M/Y are
  gains on linear light (`10^-(density + cmy)`), before the output curve.
- **Advanced**, folded away (remembered in the browser): each channel's
  **ends** set by hand, two handles on a track of density above the base (the
  clear end the scene's shadows, the dense end its highlights), Auto when
  none is set; and the **B&W mix**, each channel's weight, Rec. 709 by
  default.

Auto ends come from the picture without 5% of each edge (the holder and
rebate), ignoring 0.5% of samples at each end (dust, scratches); a render
reports the base and ends it used (`x-conversion`), which Advanced shows.
Every step is a per-channel curve, so a conversion is three 65,536-entry
tables: a 1600 px preview renders in about 80 ms.

Above the sliders, a **histogram** of the shown frame (worked out in the
browser from its render), with a corner at each end that lights when shadows
or highlights clip; a tap on one marks where on the frame, highlights red and
shadows blue.

The page keeps the open file's settings; every render carries them, so the
server holds only previews. A file is a roll of its own: the file, then, for
a file cut into frames, each frame (the file standing where a strip stands
on the holder). Its Balance, shown once it has frames, is each frame's own
or the whole strip's.

## 6. Scan and export

**Scan** (the green tab) opens the Scan sheet, in the shape of glitchRx's
Export sheet: the folder, the names, then Scan. The folder comes from
glitchRx's folder picker, New folder included (the app never makes a folder by
itself). The folder and prefix are remembered. At the top of the sheet,
segmented controls, as in glitchRx's Export dialog, set the resolution (DPI:
1600, 2400, 3200, 6400) and the output, saved at once, with the size a frame
will take (and, at 6400, that it adds size, not detail).

**Room** (`room.rs`): before the lamp moves, and before an export writes its
first file, the job's needs are checked: disk for every file it writes (a
project holds two 16-bit pictures, 6 bytes a pixel each; a TIFF one; a JPEG
about a byte a pixel), and memory for three copies of its biggest frame, each
with 512 MB to spare. A scan's rows go to disk as they come (`spool.rs`, in
the cache folder: counted with the files when on the same disk), and each
frame is read back from there alone; a project's pictures stream into its zip
(`tiffw.rs`), never built whole in memory first. An export also needs the file
read whole in memory. Short of either (`MemAvailable`, the free space), it is
refused (507) with what it needs and what is free; what can't be measured
passes. A 6x8 frame at 3200 dpi needs about 0.8 GB of disk as a project, and
about 1.2 GB of memory while it is written.

**Names** are a prefix and two numbers, the sheet's strip and the frame along
it: `MB1068-4-1`, or `4-1` without a prefix. Naming (in Settings: the gear
in the top bar, or the sheet's link) gives the sheet's ranges, strips "1-7" and frames
"1-5" by default (a 35 mm sleeve page), and the next strip. Each holder strip
takes the next sheet strip in turn, from the next strip; frames count from the
range's start by their place along the strip, skipped frames included, from
the right when the strip lies reversed in the holder (turned 180 degrees, or
flipped, but not both), as the holder's labels number them. Every
number is editable in the sheet. When a scan finishes whole, the next strip
moves past the last strip it used; past the range's end it starts again at the
range's start and the prefix's trailing number goes one up, keeping its width
(MB1068 to MB1069, C009 to C010).

**The scan** is one pass of the lamp over the area the included frames cover, a
millimeter to spare, at the DPI key's resolution, shown live as a preview is.
Each box maps from the landscape preview back to millimeters on the glass;
each frame is cut from the scan by its share of the area (so a scan a pixel
larger or smaller than asked still lines up), turned to landscape, and written
in order (phase "writing"). Cancel stops the scan; during writing, the frames
written stay.

**Output** (the sheet's Output keys: Project, Picture, Both). Every frame
is converted exactly as the frame view shows it: its base and ends are
resolved from the preview before the lamp moves (the strip's base when none
is set, the roll's statistics under Balance Roll), so the file matches the
screen.
- Project: `NAME.snrx` (6.1): the negative, its conversion, the positive
  and a preview, in one file. The default.
- Picture: the positive alone, `NAME.tif` and/or `NAME.jpg` by the File keys,
  sRGB.
- Both: the project and the picture.

**File** (the sheet's File keys: TIFF, JPEG, Both) is what the picture is
written as: `.tif`, 16-bit RGB; `.jpg`, 8-bit at quality 92; or both side by
side. A project always holds 16-bit TIFFs, so with Project alone the keys
rest (dimmed). The size line counts a project as two 16-bit TIFFs.

**Never overwriting.** Before the lamp moves, the server refuses a bad name
or any file already in the folder or made twice by the scan, naming them
all. Each file is written whole under a hidden `.NAME.part-PID` and hard-linked
into place, which fails rather than replace a file that appeared meanwhile.

**Export** (the green tab on a file's page, with the count it takes) writes
the open file as Scan writes frames: the file whole, if included, or the
included frames of a file cut into frames. Its
sheet is the Scan sheet's twin: Output and File (the same settings, in
`settings.toml`, shown as segmented controls as in glitchRx's Export dialog),
the folder (Scan's), and each picture's name, editable: a
whole file keeps its own name (its extension dropped), a frame is the
file's name and its number along the strip (`strip-1`, `strip-2`; skipped
ones keep their numbers). Every name is checked before anything is written
(`POST /api/export/check`), then each file is read once at full size and its
pictures written (`POST /api/docs/{id}/export`), converted as the screen
showed them (resolved on the preview). A project of an opened file holds the
file's own pixels as its `negative.tif` (linear or not: its conversion's
Source says), and its `conversion.toml` names the file it came from. A
project exported again keeps its scan's facts and composes its turn.

### 6.1 The project, `.snrx`

One file per frame: the scan, its conversion and the result, so the frame
can be converted again without the film, and photoRx can open its positive.
The container is the family's (glitchRx SPEC 8.1, photoRx 15.5): a ZIP
anyone can unpack, entries in this order (`project.rs`):

| Entry | Stored | What it is |
|---|---|---|
| `mimetype` | first, uncompressed | `application/vnd.scanrx.project` |
| `project.toml` | deflated | `format = "scanrx-project"`, `version = 1`, `writer` (the ScanRx), `name` (the frame's) |
| `conversion.toml` | deflated | the sidecar, below |
| `negative.tif` | stored | the negative as scanned, 16-bit linear, turned and flipped as the frame (for an opened file, its pixels as they came) |
| `positive.tif` | stored | the converted positive, 16-bit sRGB, the same way up |
| `preview.jpg` | stored | the positive, 1024 px on its long side, 8-bit |

The TIFFs are baseline and uncompressed, in strips of about 1 MB, under 4 GB
each: their layout is known before the first pixel, so they stream into the
zip.

`conversion.toml`, version 2: `version`, `scanrx` (the version that wrote
it), `negative` (`"negative.tif"`), `made_from` (for a project of an opened
file: that file's name), `[scan]` (scans only: `dpi`, `frame_mm`: left,
top, width, height on the glass, `raw`: the scanner settings), `turns` and
`flip` (how the negative inside was turned from the scan), and
`[conversion]`, resolved (its base and ends filled in): enough to make the
positive again from the negative.

Readers take only these entries by exact name, into memory; refuse a file
whose first entry isn't the `mimetype`, a `format` that isn't ScanRx's and a
newer `version`; and cap each entry by what is read (the TIFFs at 4 GB, the
TOML at 1 MB, the preview at 8 MB, 16 entries). A TIFF over 4 GB is written
with zip64. A 35 mm frame at 3200 dpi makes a project of about 160 MB.

**Opened** (Open), a project shows on Frame as its negative, with the
conversion it was saved with (no turn: its negative is already turned),
its positive's preview as its thumbnail. **Save** (a soft key on Frame, or
Ctrl+S) asks first, then makes it again: the negative turned as the
page turned it, a positive at full size with the page's settings (resolved
on the preview, as the screen showed it, Balance over all files included),
the preview and `conversion.toml` (its turn composed with the new one).
Written whole under a hidden name and renamed over the project, so a crash
leaves the old one or the new one. Undo doesn't reach back past a save.

## 7. Access and deployment

As photoRx and glitchRx: `--host` and `--port` (default 127.0.0.1:7676), and an
access token (`--token`, `--token-file`, or `SCANRX_TOKEN`). A browser without
it gets a sign-in page. `?token=` sets the cookie once and redirects to the
clean URL. Every response carries a strict Content-Security-Policy.

For a home network, and from outside it through a VPN: never forward its port
to the internet (plain HTTP, one token).

**`serve --desktop`**, as the desktop app and its service run it (photoRx's
mode): the token and the desktop key from the data folder (3.3), and, unless
`--host` says, 127.0.0.1, or every address with `open_to_other_devices`.
The window sends the key as `X-ScanRx-Desktop` with every request (the
app's script gives it only to pages from the server's own address); the
desktop routes (section 9) answer only with it (403 otherwise), so a device
holding the token alone cannot open the server to the network, read the
token or name files on the server's disk. The window's pages may call the
app's three commands (Keep running's two, `launch_file`) and nothing else.

**The service** (`packaging/systemd/scanrx.service`): `scanrx serve
--desktop`, restarted if it fails. Keep running enables it (the app writes
it into `~/.config/systemd/user` with its own `scanrx`'s path, unless the
package's is in `/usr/lib/systemd/user`); `just install` installs the binary
and the unit alone, not started, for a computer that only serves (Open to
other devices then by `open_to_other_devices = true` in `settings.toml`).

**The desktop app installed** (`just install-desktop`, into `~/.local`):
`scanrx` and `scanrx-desktop`, the launcher entry, the icons
(`app.scanrx`), and the `.snrx` type (`application/vnd.scanrx.project`,
by name and by the `mimetype` entry at byte 30).

**The pacman package** (`packaging/aur/PKGBUILD`, one build of the
release's source tarball): `scanrx` holds `/usr/bin/scanrx`, the unit in
`/usr/lib/systemd/user` and the `.snrx` type, and needs `sane`; the V600's
`iscan` and `iscan-plugin-gt-x820` are optional (`packaging/v600`).
`scanrx-desktop` holds `/usr/bin/scanrx-desktop`, the launcher entry and
the icons, and needs `scanrx` of its version. The app finds the server
beside it, in `/usr/bin`. `just aur X.Y.Z` sets the version and checksum
from a release and copies the PKGBUILD to `~/aur/scanrx`, where `makepkg
-si` builds and installs it; nothing goes to the AUR.

It installs as an app (a PWA, as photoRx): `manifest.webmanifest`, icons from
`web/public/icon.svg` (`scripts/icons.sh` makes the PNGs) and iOS's meta tags;
the manifest and icons need no token. No service worker: browsers allow one
only over HTTPS or on localhost.

## 8. GUI

The family look: the top bar (`~/.claude/patterns/top-bar.md`), Gruvbox dark
and light with a green accent, neutral gray behind images, Young Serif
headings, Outfit text, Courier Prime mono, all self-hosted. Lucide icons at
stroke 1.75. Every button is a key, one look for all
(`~/.claude/patterns/keys.md`), drawn in the family's shared stylesheet,
which reads only tokens (`rx-ui/depth.css`, from the `rx-ui` package pinned
in `web/package.json`; ScanRx's own additions in
`web/src/depth-scanrx.css`): a face a shade over what it stands on, a
6 px radius, a side and a soft shadow seen a little from the left and
above (3 px right, 3.5 px down: `--key-dx` and `--key-dy`). Pressed, only
the cap moves, 0.3 of the way (30 ms down, 120 ms back up), and shade
falls into it; its side and shadow stand still. A key that is on stays in
line with the rest: its tint or its LED says so. The accent's keys (Scan,
Save, +) are domed and green, on the same side and shadow as the others.
Segmented controls are keys in a track, a shallow well, the chosen one
tinted green; the scanner's settings are hardware keys, the same key with an
LED. A key focused from the keyboard lightens rather than wearing a
ring.

A few are flat, a bare icon that dims when pressed: a sheet's X, and Open,
the theme and Settings in the top bar.

The stage, the decks, Adjust's cards and the sheets are raised: a lit rim,
a shaded foot, a shadow; Settings' cards by half as much. The PDF strip is
a well, and every text field a shallow one. The Open page's thumbnails
have light along the top and left and shade in the opposite corner, over
the picture. The top bar casts a shadow, and
its two tabs are domed and roll into shade at their edge; ScanRx's never
moves, and Scan's (or Export's) slides 1.5 px out from the screen's edge
when pressed. Light comes from above and a little left, everywhere.

What scrolls is a well: the side panel (on a phone, the sheet under its
grabber) and the windows' bodies scroll over a darker floor, their groups
raised cards on it, and the bars above and below cast a shade over what
scrolls, in place of a hairline. A window's head and foot always stay in
sight; only its body scrolls. So does Adjust's header, with the level it
edits (Roll and the strips, or the level's chip).

A folder list is a raised plate, its rows cut into it by grooves. Dropdowns
are sunk as text fields are.

The main screen is the **Bench** (`docs/options/lab/`, option A): a view
bar, one stage on neutral gray, and Adjust at the right.

**Two places** (`docs/options/files/`, 1A): the scanner's page and an open
file's. The top bar has nothing of the scanner's on a file's page: there,
**Scanner** (a key, its word where the bar has room) closes the file (section 5) and goes back to the holder; Open;
Settings (its Auto reaches files too); the theme; and Export. The scanner's
page has Open, then **Film | Document** (the app's pivot), then
Settings and the theme, the four as one group at the window's middle as
far as the tabs allow (the name tab is wider than Scan's; on a phone the
group stops a few pixels short of the name tab), then Scan (Preview is in its view bar); opening a file leaves the holder as it is. Each page
keeps the view it was left in, and a preview that lands while a file is
open waits on the scanner's page.

**The caption box**, frosted, at the stage's top left: what is shown (Holder,
Strip 2, Frame 2-3, the file's name), then what is going on (the scanner's
phase and progress, a notice for a few seconds, a failure in red until the
next (a render's, until one works), or a summary: frames and how many to
scan or export, a file's size). A box removed says so here, with Undo.
A file's page adds previous and next file in its folder (section 5), except
among the frames cut from it. The picture starts below it.

**Two pages** (`docs/options/two-pages/`), whatever comes in: the scanner's
holder, a strip opened, or one frame opened.
- **The view bar:** **Holder** (a file's page: **File**) and **Frame** (1,
  2). At the right, **Undo** and **Redo** (Ctrl+Z, Ctrl+Shift+Z or Ctrl+Y):
  every change to the boxes and the settings, a slider's drag as one step,
  up to 100; a new preview, or another file, starts afresh.
- **The split page** (Holder, or File): where frames are found, fixed and
  converted as a roll. The holder's film (from the first frame found to the
  last, with a frame's width to spare either end; all of it before any are
  found), each frame shown as its positive in place (`POST
  /api/holder/contact`), or the file with its frames on it (unturned, as
  the holder, at its own Turn: a standing strip opens lying down, and
  Turn in Adjust turns it here a quarter at a time; its frames number along
  it as it opened, from the other end once it is turned end over end from
  there), with a box on each frame
  (`docs/options/frames/`, option A). Click a box to choose it; drag the
  chosen box to move it, its corners to resize, keeping the Format's shape
  (lying or standing, as the box is; the corner across from the one dragged
  stays put), never smaller than a third of the other boxes; with a mouse,
  drag on empty film to draw one, of that shape (a finger never draws);
  double-click a box to open it on Frame. It zooms: a pinch, Ctrl and the
  wheel, or a double tap (or double click) on empty film, to about two
  frames of the strip there and back to fit; zoomed, a swipe or the wheel
  pans. The picture has the whole stage: at fit it sits in the middle, and
  zoomed in it grows past its own shape to the stage's edges. A new
  preview, or another file, starts at fit. A press near the chosen box's corner takes the
  corner (a finger's width), so a near miss never draws a new box; the
  handles hang past the film's edge. Each box's **number badge**, in its
  corner, is its Include: green while Scan (or Export) takes the frame,
  gray and struck through while skipped (a tap; K includes, X skips); a
  skipped box is dashed and dimmed. Numbers are the strip and the frame's
  place along it ("2-3"; a file's 1, 2, 3), counted from the right on a
  strip lying reversed (section 6), which also sets the order of Previous
  and Next; they follow where a box is, not when it was drawn. A dot on the
  badge marks a frame with settings of its own. Keys, on the deck from the
  left: **All** and **None** (Shift+K, Shift+X); **Find frames** (again,
  for Adjust's Format: new boxes in place of these, each frame starting as
  its strip; Undo brings the old back); **trash** (red, Delete) removes the
  chosen box. Apart from the deck on the right, **+** (green, a plus in
  four rounded corner marks, A) adds a
  box, as large as the chosen one and beside it along the strip, in the
  first free place on screen (no boxes: the Format's size, in the middle),
  and chooses it. Adjust edits the roll, or one strip: tabs at
  its top, **Roll | Strip 1 | Strip 2**, when the holder has more than one
  strip (a file: the file); choosing a box on another strip moves to it.
  A file with no boxes shows here the same, for + and Find frames; a
  project, one picture, shows whole.
- **Frame:** one frame, as large as fits; Adjust edits it. Keys
  (`docs/options/bench-controls/`, option A): **Include** (a hardware key,
  its light on while the frame is included); **Crop** (C, the holder's
  frames) and remove the box (red, Delete); Save for a project. **Crop**
  shows the frame's box zoomed in on the holder, a quarter of its size
  around it, to drag its edges precisely; while it is open **Ratio** (a
  hardware key, L) and **Done** take Crop's place: Ratio's light is on
  while resizing keeps the Format's shape, on by default, remembered in the
  browser. Escape or C closes it. The picture zooms with photoRx's gestures
  (its ZoomStage): a double tap or Z to 100% and back, a pinch or Ctrl and
  the wheel, a drag to pan when zoomed; **press and hold** shows the
  default look until let go (the same film, base, turn and Balance, with
  Density, Contrast, C/M/Y, the ends and the B&W mix at their defaults), to
  see what the edits did (not As is: nothing to compare, and no histogram).
  It is the preview's render (a 35 mm frame about 1100 px wide), so zoom
  shows the crop, not grain (focus is checked on a light box, with a loupe).
  Previous and next: round
  buttons on the frame's left and right edges (not while cropping), the
  arrow keys, or a sideways swipe at fit on a touch screen; they move
  between frames (by strip, then along it); a file that is one picture goes
  to the file before or after. While a render is on its way, a dot pulses
  in the caption box; the picture itself is never dimmed, as that would
  change the tones being judged.
- Removing a box says so in the caption box ("Box 2-3 removed"), with Undo.
  O opens a file.
- **Adjust**, at the right, names the level it edits. The scanner's settings
  live where they act: film in Adjust (the scanner reads every film the same
  way, so film only changes the conversion; the roll's film is remembered in
  `settings.toml`), resolution, output and format in the Scan sheet. The
  scanner's errors show in the caption box.

**Preview** is in the middle of the scanner page's view bar, film or glass
(P): a pill with its word (its icon alone where the bar is tight). While
the scanner works it reads Cancel (Stop while files are written), stretches
across the room there is and fills with the job's progress: the one
Cancel. On a file's page, Scanner in the top bar fills the same way. The scanner's status has a phase: warming (no
rows yet), scanning, finding (frames, after a preview), writing (files, after a
scan). A scan shows in the Holder view the same way; the Frame view names the file
being written, and the caption box says how many were written.

**Watching a preview** (`docs/options/preview-loading/`, option A): the stage
shows the scan as it comes. Warming up, a lamp line glows at the left edge,
breathing, and a light bulb beside the words (in the chip and the frame
view) fills with solid yellow, pulsing, fuller as the warm-up goes on, and
pulses fast when pointed at or tapped. The chip says the lamp is warming
up; under the stage, only how long that takes. Scanning, it sweeps across and the holder appears behind it (the
server paints arriving rows into a live picture, landscape, about 2000 px
across, `GET /api/live`); a chip says the phase, about how long is left (from
the pace so far). Then "Finding frames", and the boxes land one
after another in reading order. The frame view says what is happening.

**Sliders** (photoRx's and glitchRx's): a tick marks the reset value and a
drag snaps onto it; a double tap (or double click) resets; holding the name
shows the picture at the reset value until let go. The reset value is the
level above's (a frame's strip, a strip's roll), so a reset also makes the
setting follow it again; on the roll, the default. On touch screens, holding an icon
key shows its name.

**Phones and narrow windows** (760 px wide or less, as in
photoRx and glitchRx): Adjust is glitchRx's
bottom sheet under the stage, with the family's grabber (`rx-ui`'s `Handle`). Dragging it moves the
boundary, the stage growing or shrinking; let go, it settles on the
nearest of three places: resting (about half), pulled up (most of the screen),
or down to its grabber. A tap on the grabber pulls it up, or back to resting.

**The start:** the scanner's page with nothing previewed, film or glass,
asks what is on the scanner (it can't tell a holder from the mat), or
for a file: three tiles alike, **Film holder**, **Document** and **Open
File**, the first two setting Document mode as picked. Adjust is not
beside them (nothing to adjust yet), nor while the settings load. Picked,
the page offers its preview (Preview the holder, or the glass), with Open
File under it: a wrong tile moves no lamp.
The start shows again on each page load until there is a preview. Until
a pick, the view bar's Preview rests (P too): the scanner has no sensor
for the mat or the holder, and finding out would take a preview of its
own, a lamp warm-up, and a second one when it guessed the other way.
Film | Document stays in the top bar, neither lit until the pick, to
switch at any time, and counts as the pick. The view bar shows only
Preview (resting) until then: Color | Gray, Paper white, Holder | Frame
and Undo mean nothing yet.

**Under 600 px wide**, the top bar makes room: the theme toggle leaves
the bar (Settings has it). Under 430 px its icons narrow (their touch height
stays), so the scanner's page fits Open, Film | Document and Settings
from 320 px; the glass's view bar narrows its controls under 380 px.

**Document mode** (4.2; `docs/options/documents/`): **Film | Document**,
a switch in the scanner page's top bar, as Holder | Frame is, with icons
(film strip, file text), the mode in use down and tinted, kept in `settings.toml`. Each takes you to its
mode; neither works while the scanner does. Document makes the scanner's
page the flatbed's glass (the holder's preview waits, as the glass's does
in film); the file's page is as it was. Preview previews the glass; Scan's tab counts the pages.
- The view bar: Color | Gray as icons (a rainbow band, red to violet;
  a circle half filled), and Preview at its right end. **Paper white**
  (4.2), a hardware key with a pipette (Lucide's), stands at the stage's
  top right, with room under it before the page, while a
  page is on it (the glass previewed, or a page open). The glass shows
  as its pages will come out, in the tone, and with Paper white measured
  in each box.
- The stage: the glass goes unnamed (Document in the top bar says where
  this is). The caption box shows only while it has something to say: a
  failure, that the chosen page is turned, or for 6 seconds what was just
  saved ("Saved 2 pages in test"), as film's caption does; an opened page
  keeps its name there, with its resolution after it when the file
  records one (never a guess). Before a preview, the
  start (below). A box per page, its badge its number, in reading
  order (the order of its name's number): rows from the top, each left to
  right, a box joining a row when its top is within half a box's height
  of the row's first (half the shorter of the two), so prints laid side
  by side by hand keep their order; a dot when the page is turned. The
  first preview starts with one box; later ones keep the boxes. Boxes move,
  resize and draw as on the holder. No Adjust: the glass takes its room.
- Under the stage a row of two halves: the deck centered in the left,
  remove (Delete) at its left end, then turn left and right (R,
  Shift+R); the green + (A), centered in the right, adds a 4x6-inch box
  in the middle.
- While the scanner works, the live view is upright and the lamp moves
  down it.
- **The strip** (`docs/options/pdf-strip/`), the PDF being built, lines
  the stage's foot once the page is in use (Document picked, the glass
  previewed or a page open), empty or not, opening as a drawer (0.32 s,
  eased out). A dark well, **PDF** small at its start until the first page
  (then the pages have the room): the pages' thumbnails, numbered,
  scrolling sideways when they outgrow it; after
  them the next page's place, a dashed page with a +, pinned at the
  well's end while the pages scroll under it; at the well's end a
  green key (Lucide's file-down) that opens the **PDF sheet**: the pages
  in order (up, down, out), the folder, the name, Export. Empty, it says
  "Pages from Scan or Export land here; + adds pictures you have"
  ("Pages land here" on a phone).
  - **+** opens Open to pick several, titled Add to the PDF: pictures
    only, a tap ticks one instead of opening it, its tick its place in the
    PDF (continuing the strip's count), a tap again unticks it; pages
    already in the strip are dimmed, "In the PDF". Add puts them at the
    strip's end in that order.
  - **A page tapped** is chosen, outlined green, with three keys over it:
    move left, take out (the trash; its picture stays), move right; they
    fade and grow in (0.14 s) over whichever page is chosen. The arrow keys and Delete do the
    same, Escape or a tap elsewhere lets it go. Taking a page out chooses
    none.
  - **Arriving**, each new page eases in along the strip from its far end
    (0.42 s, eased out, 0.26 s after the one before); only the + after it
    steps along. A moved page glides to its place; one taken out closes
    up. None with reduced motion.
- The **Scan sheet** for pages is the film one without Output: DPI, File,
  the folder, and the names, a prefix and a number that goes on counting
  after each scan (page-4, page-5). At its foot a wide key, **Scan, and
  add to the PDF**: the same scan, its pages joining the strip as it
  ends. An opened page's Export sheet has **Export, and add to the
  PDF**: the sheet closes and the pages slide into the strip.
- **Open** opens a picture as a page (4.2), where the glass shows: the
  caption box says its name, with an x (Escape) back to the glass; its
  boxes are its own (one around all of it to start), and the glass's wait.
  The tab says Export and counts its boxes; its sheet is the Scan sheet
  with Export, and the DPI row only when the file doesn't record its
  resolution. Preview closes it, to preview the glass. No Adjust, no
  Include, no project. A project (`.snrx`) always opens in Film, switching
  to it; in Film, any file opens as a negative. The page stays open while
  Film shows, until a file opens there (one file open at a time).

**A phone on its side** has the desktop's layout, as in photoRx and glitchRx:
only the width decides. In Document mode the PDF strip and the keys then
share a row, to leave the page its height.

On touch, swiping up or down over the holder scrolls; across, it draws a box;
the chosen box drags.

**Roll, strip and frame settings.** Adjust edits the **roll** (the Holder
view), the chosen frame's **strip** (Strip) or **one frame** (Frame); for
a file, the file or one frame cut from it. Each level keeps its whole settings and follows the one
above it: what it has of its own is whatever differs from its parent, and a
change to the parent reaches each setting that still had the parent's value
(`web/src/lib/roll.ts`). So a mixed holder sets B&W once on its strip. The
pipette and R act on whichever level Adjust is editing. A new
preview starts every strip
and frame as the roll; a drawn box starts as its strip.

The green tab at the top right is the main action: Scan, with the count of
included frames; no resolution (the sheet shows it, section 6). The gear
beside the theme key opens **Settings**, laid out as photoRx's: a light
head (X, Settings, Save), the page's color behind, cards with small
labels over them. First **Appearance**, Light | Dark | System, for this
browser only and applied at once; then each mode headed in the heading
face with its top-bar icon.
**Film:** Frames, with **Auto** (a hardware key, lit by default) to find
frames everywhere: after a preview and as a file opens; off, a preview
starts with no boxes and a file opens whole, for + and Find frames; and
Naming (section 6). **Documents:** Naming, a page's prefix and the next
page's number (the Scan sheet's, 4.2). **Other devices,** last and in the
desktop app's window only (photoRx's card, in ScanRx's keys), each acting
at once without Save: **Keep running** (an On key; when the app offers it:
Linux with systemd, the default data folder, port 7676), "Serves with the
window closed, and from login"; **Open to other devices** (an On key),
"Phones and browsers on this network"; then, while open, each address as
`http://ADDRESS:7676`, the chosen one (the LAN's first) with its QR code
(the address with `?token=`, which signs a phone in), "Scan, or type it,
then the token"; and the token, hidden, with Copy and New (New asks first:
"Every other device signs in again with the new token."; the window signs
itself back in). A line under the card says what the server is doing while
a change takes effect, or why it was refused.

## 9. HTTP API

| Route | What |
|---|---|
| `GET /api/status` | version, whether the web app is built |
| `GET /api/browse?path=&files=` | a folder's folders, and with `files` the files Open offers; each `{name, path, size, modified}` (seconds since 1970) |
| `GET /api/thumb?path=&v=` | a file's thumbnail as Open shows it (section 5), a JPEG within 640 px; `v` (its size and time) lets the browser keep it |
| `POST /api/open {path}` | read one file (inside home; anywhere, in full, from the desktop window); returns `{id, name, width, height, project, source, dpi}` (`project`: a `.snrx`'s `{conversion, dpi}`, dpi null for one of a file, else null; `source`: what the file says of its Source, or null; `dpi`: the resolution it records, or null) |
| `DELETE /api/docs/{id}` | close a file |
| `GET /api/docs/{id}/thumb` | the negative as it is, 320 px, JPEG |
| `POST /api/docs/{id}/render {conversion, turns, flip, negative, area, roll}` | the preview, JPEG, or the frame of it in `area` (shares); `roll`: the files (ids) and frames (`{id, area}`) whose statistics Balance Roll uses |
| `POST /api/docs/{id}/frames {format, positive}` | the frames along an open strip scan: boxes as shares |
| `POST /api/export/check {folder, output, format, names}` | 204, or what is wrong with the folder or a name (409 naming files already there) |
| `POST /api/docs/{id}/export {folder, output, format, items}` | export a file: `items`, each `{name, area, conversion, turns, flip, roll}`; returns `{files}` written |
| `POST /api/docs/{id}/page-render {tone, paper, boxes}` | a file opened as a page, as its pages will come out, JPEG (as `/api/flatbed/render`) |
| `POST /api/docs/{id}/pages {folder, format, dpi?, tone, paper, stack, pages}` | cut a file's pages and write them as a scan's (4.2): `{files}`; `dpi` only when the file records none; 409 for a taken name, 422 for a project, a bad name or box, or no resolution, 507 short of room |
| `POST /api/docs/{id}/base {x, y, source_gamma}` | the film base's color at a point |
| `POST /api/docs/{id}/save {conversion, turns, flip, roll}` | save an open project over itself (6.1); its new info. 422 for a file that isn't a project |
| `GET /api/profile` | the scanner profile: `{model, dpis, default_dpi, preview_dpi, film_area_mm, flatbed_mm, page_dpis, page_default_dpi, page_preview_dpi}` |
| `GET /api/scanner` | `{job, phase, progress, live, error, holder, flatbed, files}`: the running job (preview, scan, flatbed-preview, flatbed-scan), warming/scanning/finding/writing, 0 to 1, the live picture's size, the last failure, the holder and glass previews' serials, the files the last scan wrote |
| `GET /api/live` | the running scan so far, JPEG; 404 when none |
| `POST /api/preview` | start a holder preview: 202, or 409 while the scanner is busy |
| `POST /api/scan {folder, output, format, frames: [{area, strip, name, conversion, turns, flip, roll}]}` | scan and write the frames: 202; 409 with every taken file, or while busy; 422 for a bad name |
| `POST /api/cancel` | stop the running job |
| `POST /api/mkdir {path, name}` | New folder: make it in `path`; returns its listing |
| `GET /api/holder` | the last preview: `{serial, width, height, dpi, frames, bases}`; 404 before one |
| `GET /api/holder/image` | the preview as the eye sees it, JPEG |
| `POST /api/holder/render {area, strip, conversion, turns, flip, negative, roll}` | one frame of the preview, JPEG; `roll`: the areas whose statistics Balance Roll uses |
| `POST /api/holder/contact {frames: [{area, strip, conversion, turns, flip, roll}]}` | the holder with each frame converted in place, JPEG, the size of `/api/holder/image` |
| `POST /api/holder/base {x, y, source_gamma}` | the film base's color at a point of the holder |
| `POST /api/holder/frames {format}` | the frames found on the last preview again, as a preview finds them: `{frames, bases}` |
| `POST /api/flatbed/preview` | start a preview of the flatbed's glass (4.2): 202, or 409 while busy |
| `GET /api/flatbed` | the last glass preview: `{serial, width, height, dpi, mm}`; 404 before one |
| `POST /api/flatbed/render {tone, paper, boxes}` | the glass preview as its pages will come out, JPEG (`tone`: color or gray; with `paper`, each of `boxes` balanced to its own paper, as the scan does) |
| `POST /api/flatbed/scan {folder, format, dpi, tone, paper, stack, pages: [{name, area, turns}]}` | scan the pages, each in its `area` (shares of the glass preview), in one pass and write each as a picture (with `stack`, each joins the stack): 202; 409 before a preview, for a taken file or while busy; 422 for a bad name or resolution; 507 short of room |
| `GET /api/stack` | the pages waiting for a PDF, in order: `[{path, name, dpi, bytes}]` |
| `PUT /api/stack {paths}` | the stack in a new order; a page left out leaves it (its picture stays). 422 for a path not in it |
| `POST /api/stack {paths}` | pictures on disk to the stack's end, whole, in order, each at its file's resolution or the page DPI setting: the stack after. All or none: 422 for one missing, not a picture, or in the stack already |
| `POST /api/stack/pdf {folder, name}` | the stack as `NAME.pdf`: `{file}`, and those pages leave the stack; 409 when the file is there, 404 for a page gone, 422 for an empty stack or a bad name |
| `GET`, `PUT /api/settings` | `settings.toml` (a PUT keeps `open_to_other_devices`) |
| `GET /api/desktop/serving` | the desktop window's: `{open, port, addresses, token}`; addresses (IPv4, the default route's first, no container bridges) only while open |
| `POST /api/desktop/open {open}` | the window's: Open to other devices, saved; `{restarting}`, and the server starts again when it changed; 409 while the scanner works |
| `POST /api/desktop/token` | the window's: a new token, `{token}`, and the server starts again; 409 while the scanner works |
| `GET /api/desktop/qr?address=` | the window's: the QR code of `http://ADDRESS:PORT/?token=`, SVG; 400 for an address not this computer's |
| `POST /api/desktop/file {path}` | the window's: a `.snrx` the app was started with, in full: `{path}` to open it by, as Open names it inside home, else in full; 400 for another kind, 404 when it is not there |

Renders take `turns` (quarter turns clockwise) and `flip` (left to right,
after the turns). Without `conversion.base`, a holder frame uses its strip's
base. A negative render (`negative: true`) is gamma-encoded for the eye. A
render's `x-conversion` header is the base and ends it used, as JSON.

## 10. Testing and quality

`just check` (`scripts/check.sh`): fmt, clippy with `-D warnings`, tests,
`cargo audit`, and the web checks when `web/node_modules` exists.
