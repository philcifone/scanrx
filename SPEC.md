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
plugin ends that process, not the app, and cancel kills it. The scan comes on
stdout as PNM (16-bit P6), read a few rows at a time into a `Sink` as the lamp
passes; errors come on stderr. Progress is the share of rows read. One job runs at a time (`holder.rs`,
`Station`); a second gets 409. Tests use a fake `Scanner`, and
`--fake-scan FILE` (hidden, with `--fake-scan-dpi`, default 800) serves a scan
from a file, for working on the app without the lamp moving.

The desktop app is a Tauri window around the same server, as
`photorx-desktop`. *(planned: v0.2)*

### 3.2 Repository layout

```
crates/scanrx          server: routes, token guard, scanner, frames, settings; embeds web/
crates/rx-film         negative to positive conversion
web/                   the Svelte app
docs/briefs/           feature briefs
docs/options/          options rounds and mockups
```

### 3.3 Data folder

`~/.local/share/scanrx` (`$XDG_DATA_HOME/scanrx`, or `--data`). It holds
`settings.toml` and, for the desktop app, the token.

`settings.toml`, version 1: `version`, `film` (the roll's film in Adjust: color, bw, slide; default
color), `film_format` (the roll's Format in Adjust: 35mm, 645, 6x6, 6x7,
6x8, 6x9, 4x5; default 35mm), `dpi` (1600, 2400, 3200, 6400; default 3200), `output` (project, picture, both; default project; the older as-is and
positive read as project and picture), `format` (tiff, jpeg, both; default tiff),
`folder` (Scan's folder, as browse gives paths;
none at first), and naming (section 6): `prefix`, `strips` and `frames` (ranges
such as "1-7", "1-5"), `next_strip` (default 1). Missing keys take their
defaults; a file from a newer version is refused, not misread. Written whole
and renamed into place. ScanRx keeps no database
and no cache that matters: everything it makes goes where the user exports it.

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
  come: the 120 holder checked on a real preview, slides and documents.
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
- The device is the first `epkowa:` line of `scanimage -L`, found once.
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
3. gaps: the clear film between frames, the brightest columns that aren't
   clipped, under 4 mm wide (10 mm on 120) and away from the film's ends;
4. frames: the stretches between gaps, about a frame of the roll's Format
   long (36 mm on 35 mm film; 41.5, 56, 70, 76 and 84 mm for 645 to 6x9;
   120 mm for 4x5); a stretch as long as two or more frames (a gap too faint
   to find) is split evenly; at most one frame long, the side next to a gap
   kept; a strip with no gaps is cut into frames from its start, the
   format's usual gap apart (2 mm, 4 mm on 120). Each is inset 0.3 mm.

Each strip's **film base** is the median color of its gaps: one holder can
carry different films. A frame without a base of its own converts with its
strip's.

A frame renders as a crop of the preview, converted like an open file. Frames
live in the page: drawn, moved, resized, included or skipped there, and sent with
each render. A new preview replaces them.
## 5. Opening files and conversion

**Open** browses the server's folders from the server user's home (paths
outside it, and links leading out, are refused) and opens TIFF, PNG and JPEG
files at up to 16 bits a sample, and ScanRx projects (`.snrx`, 6.1). It is
glitchRx's: a grid of thumbnails, and a tap opens one. **One file is open at
a time**: opening another closes it, asking first when it has changes not
exported or saved. On the scanner's page, Open offers **Back to** the file
still open behind it. **Thumbnails** (`thumbs.rs`, glitchRx's) show each
file as it is, so a negative looks like a negative: a project its preview, a
linear file gamma-encoded for the eye, anything else its own pixels. An
uncompressed TIFF is never read whole, only the rows a thumbnail needs (a
few MB of a 500 MB strip); others are decoded whole. Two are made at a time
and kept in `~/.cache/scanrx/thumbs` (`$XDG_CACHE_HOME`), named for the
file's path, size and time, and swept after 90 days unseen: cache, not data.

A file opens **as it is** (Original, section 8), never converted on its own;
a project opens converted, as it was saved. **Previous and next** in the
caption box open the file before or after in its folder, starting as the
last was left (its settings and whether it was converted): the next strip
of a roll. Camera raws wait on a linear output from photoRx's `rx-raw` (ROADMAP,
"To bring to photoRx"). Each file is read once into a **preview**, 1600 px on
its long side, 16-bit RGB; the full picture isn't kept, and export reads the
file again. A file may take up to 4 GB to decode.

**Frames on an opened strip.** A strip scan (an old V800 strip, negative or
positive) is cut into frames as it opens (a project stays one picture; none
found, the file stays whole), and again by **Find frames** in the File view,
which looks along its long side (`frames::on_strip`). In Original the film isn't set, so the
film Converted would give it says which gaps to look for, and if none are
found, the other kind is tried. With no resolution known, a first guess
at a frame's length comes from the strip's width across (the Format's
picture and some rebate), and the strip's own rhythm, the distance at which
it best repeats itself, sets the pitch; the gaps between frames (clear on a
negative, dark on a positive) set the edges. A sheet (4x5) or a single frame
stays one box. None found, one box is left to fit by hand. The boxes then
work as on the holder: draw, move, resize, Ratio, Include, remove; removing
the last makes the file one picture again. Each frame is the file's preview
in its box; its film base, unless picked, is the whole file's (whose
clearest part takes in the gaps).

**Conversion** (`rx-film`) turns a negative into a positive, with a film
lab's controls and nothing after them: the picture's own edits are photoRx's
(section 1). Settings, per file or frame:
- **Film:** Color, B&W or Slide. A file's **Original** (film `as-is`, set
  over the picture, section 8) is taken as it is: no conversion, the samples
  copied exactly (only the turn applies; Film and the print sliders hide). Color and B&W negatives convert with the
  **Density** method: density above the film base, each channel's range
  stretched to the same span (which removes the mask and the layers'
  differing contrast), light rebuilt as a power of ten over a 100:1 range at
  contrast 1. B&W then mixes the channels to gray. Slide film is only decoded
  to linear light. (rx-film also has an **Invert** method, the by-hand
  inversion with auto levels; it's in the format but not on screen. On real
  negatives the two differed only in taste.)
- **Turn:** two keys, a quarter turn left and right (Shift+R and R), under
  the picture where one is shown (the Frame view, a file not cut into
  frames), else in Adjust; a setting like every other, so it is the roll's, a strip's or a
  frame's (a strip loaded upside down in the holder takes a half turn of its
  own). Stored as quarter turns clockwise.
- **Source** (files only, behind an info button that explains it; in
  Original too, which it shows by): how the file encodes light: Linear (ScanRx's own scans), 1.8 or 2.2. Read from
  the file when it says (`source.rs`): a negative ScanRx wrote
  (`NAME-negative.tif` beside `NAME.scanrx.toml`) is Linear; a color
  profile's tone curve gives its gamma (the nearest key); an 8-bit file
  without one is 2.2. A 16-bit file without one says nothing: the row then
  asks in words, and says what the file said when the key differs.
- **Format** (the holder's roll's, or a file's), a dropdown: 35, 645, 6x6, 6x7,
  6x8, 6x9 or 4x5, the frame's size: frame finding looks for frames of it
  (section 4.1, and Find frames on a strip), and Ratio keeps its shape.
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

**Names** are a prefix and two numbers, the sheet's strip and the frame along
it: `MB1068-4-1`, or `4-1` without a prefix. Naming settings (the gear in the
top bar, or the sheet's link) give the sheet's ranges, strips "1-7" and frames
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

**Opened** (Open), a project shows in the File view as its negative, with
the conversion it was saved with (no turn: its negative is already turned),
its positive's preview as its thumbnail. **Save** (a soft key in the File
view, or Ctrl+S) asks first, then makes it again: the negative turned as the
page turned it, a positive at full size with the page's settings (resolved
on the preview, as the screen showed it, Balance over all files included),
the preview and `conversion.toml` (its turn composed with the new one).
Written whole under a hidden name and renamed over the project, so a crash
leaves the old one or the new one. Undo doesn't reach back past a save.

## 7. Access and deployment

As photoRx and glitchRx: `--host` and `--port` (default 127.0.0.1:4343), and an
access token (`--token`, `--token-file`, or `SCANRX_TOKEN`). A browser without
it gets a sign-in page. `?token=` sets the cookie once and redirects to the
clean URL. Every response carries a strict Content-Security-Policy.

It installs as an app (a PWA, as photoRx): `manifest.webmanifest`, icons from
`web/public/icon.svg` (`scripts/icons.sh` makes the PNGs) and iOS's meta tags;
the manifest and icons need no token. No service worker: browsers allow one
only over HTTPS or on localhost.

## 8. GUI

The family look: the top bar (`~/.claude/patterns/top-bar.md`), Gruvbox dark
and light with a green accent, neutral gray behind images, Young Serif
headings, Outfit text, Courier Prime mono, all self-hosted. Lucide icons at
stroke 1.75.

The main screen is the **Bench** (`docs/options/lab/`, option A): a view
bar, one stage on neutral gray, and Adjust at the right.

**Two places** (`docs/options/files/`, 1A): the scanner's page and an open
file's. The top bar has nothing of the scanner's on a file's page: there,
**Scanner** (a place, not an action: no pill, its word where the bar has
room) goes back to the holder, keeping the file open behind it; Open; the
theme; and Export. The scanner's page has Preview, Open, naming settings,
the theme and Scan. Each page keeps the view it was left in.

**The caption box**, frosted, at the stage's top left: what is shown (Holder,
Strip 2, Frame 2-3, the file's name), then what is going on (the scanner's
phase and progress, a notice for a few seconds, a failure in red until the
next (a render's, until one works), or a summary: frames and how many to
scan or export, a file's size). A box removed says so here, with Undo.
A file's page adds previous and next file in its folder (section 5). The
picture starts below it; on a phone, below the control too.

**Original | Converted | Both**, at the stage's top right (a phone: across
its top; `docs/options/files/`, 3A), so the person converts: a file opens
on Original, its own pixels, and Converted gives it the film it converts as
(the roll's film in `settings.toml` at first, then what Adjust's Film last
said); it is a setting, which Export follows, for the file and every frame
cut from it. The holder's frames are always converted: their Original is a
view of the scan, gamma-encoded for the eye, as is a linear file's. **Both**
shows them side by side, where there is one picture (the Frame view, a file
not cut into frames). N switches Original and Converted. No histogram in
Original.

- **The view bar:** **Holder**, **Strip** and **Frame** (1, 2, 3) on the
  scanner's page; **File** and **Frame** on a file's. The view is what
  Adjust edits: the roll, the chosen frame's strip, the frame; the file, one
  frame cut from it. File shows the picture, zoomable, with Include, Find
  frames (and Save for a project), or, cut into frames, its boxes on it
  (unturned, as the holder) with Include, All and None (K, X, Shift+K,
  Shift+X). In the Strip view, the strip's number with the one above and
  below. At the right, **Undo** and **Redo** (Ctrl+Z, Ctrl+Shift+Z or
  Ctrl+Y): every change to the boxes and the settings, a slider's drag as one
  step, up to 100; a new preview, or another file, starts afresh.
- **Holder:** the whole holder, each frame shown as its positive in place
  (`POST /api/holder/contact`; Original shows the scan), with a numbered box on
  each frame (`docs/options/frames/`, option A). Click a box to choose it;
  drag the chosen box to move it, its corners to resize; drag on empty film
  to draw one; double-click a box to open it in the Frame view. Each box has
  an **Include** checkbox in its corner: Scan takes the included frames (K
  includes, X skips); a skipped box is dashed and dimmed. The chosen box
  carries a trash button, just outside it in the gap between the strips, or
  inside its top-right corner when no gap is wide enough (a strip its frames
  fill).
  Labels are the strip and the frame's number along it, counted from the
  right on a strip lying reversed (section 6), which also sets the order of
  Previous and Next. A dot marks a frame with settings of its own. Keys:
  **Include** (a hardware key, its light on while the chosen frame is
  included), **All** and **None** (include or skip every frame; Shift+K,
  Shift+X), **Find frames** (again, on the preview, for Adjust's Format: new
  boxes in place of these, each frame starting as its strip; Undo brings
  the old back), **Ratio**, and remove the box (red, Delete).
- **Strip:** one strip, as large as fits, its boxes working as on the holder.
  Keys: Turn (end over end, for a strip loaded upside down), Flip (for one
  loaded emulsion up).
- **Frame:** one frame, as large as fits. Keys
  (`docs/options/bench-controls/`, option A): Include; Crop (C); **Ratio**, a hardware key
  whose light is on while resizing a box (on the holder or in Crop) keeps
  the roll's Format's shape (lying or standing, as the box is), the corner
  across from the one dragged staying put, and a new box takes it; L
  toggles it, on by default, remembered in the browser; and remove the
  box. The picture zooms with photoRx's gestures (its ZoomStage): a double
  tap or Z to 100% and back, a pinch or Ctrl and the wheel, a drag to pan
  when zoomed; **press and hold** shows the default look until let go (the
  same film, base, turn and Balance, with Density, Contrast, C/M/Y, the
  ends and the B&W mix at their defaults), to see what the edits did, in
  Converted (Original and Both have nothing to compare). It is
  the preview's render (a 35 mm frame about 1100 px wide), so zoom shows
  the crop, not grain (ROADMAP, Focus scan). **Crop** shows the frame's box zoomed in on the holder, a quarter
  of its size around it, to drag its edges precisely; Escape or C closes it.
  Previous and next: round buttons on the frame's left and right edges (not
  while cropping), the arrow keys, or a sideways swipe at fit on a touch
  screen;
  they move between frames (by strip, then along it); in a file's File view
  the arrow keys and a swipe go to the file before or after. While a
  render is on its way, a dot pulses in the caption box; the picture
  itself is never dimmed, as that would change the tones being judged.
- Removing a box says so in the caption box ("Box 2-3 removed"), with Undo.
  O opens a file.
- **Adjust**, at the right, names the level it edits. The scanner's settings
  live where they act: film in Adjust (the scanner reads every film the same
  way, so film only changes the conversion; the roll's film is remembered in
  `settings.toml`), resolution, output and format in the Scan sheet. The
  scanner's errors show in the caption box.

**Preview** is in the scanner page's top bar (P): while the scanner works it
reads Cancel and fills with the job's progress; on a file's page, Scanner
fills the same way. The scanner's status has a phase: warming (no
rows yet), scanning, finding (frames, after a preview), writing (files, after a
scan). A scan shows in the Holder view the same way; the Frame view names the file
being written, and the caption box says how many were written.

**Watching a preview** (`docs/options/preview-loading/`, option A): the stage
shows the scan as it comes. Warming up, a lamp line glows at the left edge,
breathing, and a light bulb beside the words (in the chip and the frame
view) glows soft yellow, breathing, brighter as the warm-up goes on, and
flares when pointed at or tapped; scanning, it sweeps across and the holder appears behind it (the
server paints arriving rows into a live picture, landscape, about 2000 px
across, `GET /api/live`); a chip says the phase, about how long is left (from
the pace so far) and Cancel. Then "Finding frames", and the boxes land one
after another in reading order. The frame view says what is happening.

**Sliders** (photoRx's and glitchRx's): a tick marks the reset value and a
drag snaps onto it; a double tap (or double click) resets; holding the name
shows the picture at the reset value until let go. The reset value is the
level above's (a frame's strip, a strip's roll), so a reset also makes the
setting follow it again; on the roll, the default. On touch screens, holding an icon
key shows its name.

**Phones and narrow windows** (under 820 px wide): Adjust is glitchRx's
bottom sheet under the stage, with a grabber. Dragging it moves the
boundary, the stage growing or shrinking; let go, it settles on the
nearest of three places: resting (about half), pulled up (most of the screen),
or down to its grabber. A tap on the grabber pulls it up, or back to resting.

**Short windows** (under 560 px tall, a phone on its side): one column that
scrolls as a whole, the stage nearly the screen's height, the panel under
it.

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
included frames and, on wider screens, the resolution (section 6). The gear beside the theme key opens naming settings.

## 9. HTTP API

| Route | What |
|---|---|
| `GET /api/status` | version, whether the web app is built |
| `GET /api/browse?path=&files=` | a folder's folders, and with `files` the files Open offers; each `{name, path, size, modified}` (seconds since 1970) |
| `GET /api/thumb?path=&v=` | a file's thumbnail as Open shows it (section 5), a JPEG within 320 px; `v` (its size and time) lets the browser keep it |
| `POST /api/open {path}` | read one file; returns `{id, name, width, height, project, source}` (`project`: a `.snrx`'s `{conversion, dpi}`, dpi null for one of a file, else null; `source`: what the file says of its Source, or null) |
| `DELETE /api/docs/{id}` | close a file |
| `GET /api/docs/{id}/thumb` | the negative as it is, 320 px, JPEG |
| `POST /api/docs/{id}/render {conversion, turns, flip, negative, area, roll}` | the preview, JPEG, or the frame of it in `area` (shares); `roll`: the files (ids) and frames (`{id, area}`) whose statistics Balance Roll uses |
| `POST /api/docs/{id}/frames {format, positive}` | the frames along an open strip scan: boxes as shares |
| `POST /api/export/check {folder, output, format, names}` | 204, or what is wrong with the folder or a name (409 naming files already there) |
| `POST /api/docs/{id}/export {folder, output, format, items}` | export a file: `items`, each `{name, area, conversion, turns, flip, roll}`; returns `{files}` written |
| `POST /api/docs/{id}/base {x, y, source_gamma}` | the film base's color at a point |
| `POST /api/docs/{id}/save {conversion, turns, flip, roll}` | save an open project over itself (6.1); its new info. 422 for a file that isn't a project |
| `GET /api/profile` | the scanner profile: `{model, dpis, default_dpi, preview_dpi, film_area_mm}` |
| `GET /api/scanner` | `{job, phase, progress, live, error, holder, files}`: the running job (preview, scan), warming/scanning/finding/writing, 0 to 1, the live picture's size, the last failure, the holder preview's serial, the files the last scan wrote |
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
| `GET`, `PUT /api/settings` | `settings.toml` |

Renders take `turns` (quarter turns clockwise) and `flip` (left to right,
after the turns). Without `conversion.base`, a holder frame uses its strip's
base. A negative render (`negative: true`) is gamma-encoded for the eye. A
render's `x-conversion` header is the base and ends it used, as JSON.

## 10. Testing and quality

`just check` (`scripts/check.sh`): fmt, clippy with `-D warnings`, tests,
`cargo audit`, and the web checks when `web/node_modules` exists.
