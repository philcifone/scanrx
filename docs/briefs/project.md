# The ScanRx project, `.snrx`: brief

Size: **big feature** (a file format, and a change to what Scan writes). The
container is the family's: glitchRx SPEC 8.1 (`.glrx`), photoRx SPEC 15.5
(`.phrx`). Read those before changing anything here.

**Settled:** Output's keys are **Project**, **Picture**, **Both**, the File
keys naming the picture's type; the project carries the converted positive;
photoRx opens the positive and never converts; re-converting is ScanRx's,
saving over the project after a confirmation. Built first, before files
first-class. The format itself is in SPEC 6.1.

## Brief

- **Problem:** a positive scan writes three files per frame (the positive,
  `-negative`, the `.scanrx.toml` sidecar). A folder of a roll is a hundred
  files that only make sense together, and nothing keeps them together.
- **Moment of use:** after a scan, at the desk, filing a roll; later, in
  photoRx, picking frames to edit; months later, re-converting a frame whose
  color was off.
- **Done looks like:** one file per frame, `MB1068-4-1.snrx`, that holds the
  scan, its conversion and the result. A file manager shows its preview.
  photoRx opens it and edits the positive. ScanRx opens it, I change the
  density, and it saves again. Anyone can unzip it and get the TIFFs.
- **Must keep:** the never-overwrite rule for everything but the project
  itself; the sidecar's contents (now inside); a plain picture for people and
  programs outside the family.
- **Out of scope:** photoRx converting negatives (the lab is ScanRx's, SPEC 1);
  opening loose negatives from older scans (slice 7, files first-class).
- **Feel:** a `.glrx` for a scan, like a camera raw with its develop
  settings carried along.
- **Reversible?** No: a file format, which people will keep for decades. It
  gets a version from the first file, follows the family container's rules,
  and is written up in SPEC before the first one is made.

## The container

A ZIP, entries in this order, as glitchRx 8.1:

| Entry | Stored | What it is |
|---|---|---|
| `mimetype` | first, uncompressed | `application/vnd.scanrx.project` |
| `project.toml` | deflated | `format = "scanrx-project"`, `version = 1`, the scanrx version, the frame's name |
| `conversion.toml` | deflated | the sidecar as now (version 2): scan, turns, flip, the resolved conversion |
| `negative.tif` | stored | the negative as scanned, 16-bit linear, turned and flipped as the frame |
| `positive.tif` | stored | the converted positive, 16-bit sRGB, exactly as Scan writes it now |
| `preview.jpg` | stored | the positive, 1024 px on its long side, for file managers and the Open dialog |

Readers take only these entries by exact name, refuse `..`, absolute paths
and links, cap sizes before unpacking (the TIFFs at 4 GB, needing zip64; the
TOML at 1 MB; the preview at 8 MB), and refuse a version they don't know.
Written whole to a hidden `.part` file and linked into place, as Scan's
files are now.

Size: a 35 mm frame at 3200 dpi is about 80 MB per TIFF, so about 160 MB a
project. The positive could be dropped later (it can be rebuilt from the
negative and the conversion), but then nothing outside ScanRx could use the
file, and photoRx would need rx-film.

## In ScanRx

- **Output** (the Scan sheet): Project, Picture (the positive, as TIFF, JPEG
  or both by the File keys), Both. Default: Project. "As is" goes: the
  negative is in every project.
- **Open** takes a `.snrx`: the negative with its conversion, in the File
  view. **Save** writes the project again (SPEC 6.1). It asks first, as
  glitchRx does for a `.glrx`.

## For photoRx (a note to carry there)

Switch to photoRx and add `.snrx` as a third kind in the family container:

1. **Read it** (`mimetype` `application/vnd.scanrx.project`,
   `format = "scanrx-project"`, version 1), with the same reader rules as
   `.glrx` and `.phrx`, and only the entries above.
2. **The grid and loupe** show `preview.jpg`, as for a `.glrx`, with a tag
   saying it is a scan.
3. **Editing** opens `positive.tif` as the original: 16-bit sRGB, edited at
   16 bits like any 16-bit TIFF. Saving makes a `.phrx` beside it, as for any
   photo; the `.snrx` is never written by photoRx.
4. **The scan's facts** show in the info panel from `conversion.toml`: dpi
   (`[scan]`, present only for a scan; a project of an opened file has
   `made_from`, the file's name, instead), film, the conversion's settings.
   Read-only.
5. **Re-converting** is not photoRx's. If it offers anything, it is "Open in
   ScanRx".
6. No new dependency: photoRx doesn't need `rx-film` for this.
