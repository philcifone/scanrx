# The lab bench: brief

Size: **big feature** (a changed workflow). Follows "What ScanRx is" in
`docs/briefs/app.md`. Options round: `docs/options/lab/`.

**Settled:** option A, Views. The key and checkbox are **Include**; color is
**C, M, Y**; the top level in Adjust stays **Roll** (the view is Holder).

## Brief

- **Problem:** every part works, but the Bench has no flow. Choosing frames,
  orienting strips and setting the look all sit on one screen at once, and
  nothing says which step you're on. Adjust has photoRx's photo sliders
  (Highlights, Shadows, Whites, Blacks) but few of a lab's controls, and the
  conversion's own choices (each channel's ends, found per frame) are hidden,
  so a roll's frames drift apart and the conversion feels done behind your
  back. "Roll" reads as lofty for two strips, "Keep" is unclear, Source asks
  a question nobody can answer, and a stray touch can't be undone.
- **Moment of use:** a roll in three holder loads at the desk, or on a phone
  across the room; or a folder of files (negatives to convert, old positive
  strips to cut).
- **Done looks like:** I preview, see the whole holder as positives, untick
  what I don't want, fix a box, set the roll's look on all its frames at
  once, turn a strip that went in upside down, fix one frame's color, undo a
  mistake, and scan. The next load starts with the roll's look. Opened files
  go through the same steps.
- **Must keep:** the boxes on the holder (draw, move, resize, Ratio), the
  Crop view, the roll, strip and frame levels and how they follow each other
  (`lib/roll.ts`), Previous and Next, the Scan sheet, naming, the live
  preview, the sliders' habits, phones and short windows.
- **Out of scope:** new conversion math beyond what the controls need
  (per-channel ends shown and set, roll-wide analysis, density and color
  offsets), dust removal, other scanners, the 120 holder.
- **Feel:** a minilab operator's station (Frontier, Noritsu: density and
  C, M, Y keys per frame), Negative Lab Pro's roll analysis; the family's
  keys and sheet. Nothing that looks like a photo editor's tool rail.
- **Reversible?** Screen changes are easy. The settings format is not: new
  conversion settings (roll analysis, channel ends, color offsets) and dropped
  develop sliders change what a sidecar records. The new settings have
  defaults, so rx-film's format stays version 1 and reads older settings; the
  sidecar is version 2 (no `[develop]`, the conversion resolved).

## What goes, what comes

| Today | After |
|---|---|
| Source (Linear, 1.8, 2.2) for everything | Hidden for scans (always linear). For files: read from the sidecar or the color profile; asked in words only when a file says nothing |
| Exposure | **Density**, in print-density steps |
| Warmth, Tint | **Color**: C, M, Y as density offsets per channel, or Warmth and Tint (options round) |
| Highlights, Shadows, Whites, Blacks | Gone; photoRx has them |
| Each channel's ends, found per frame, hidden | Shown on a histogram, set by hand under Advanced; found per frame or **from the whole roll** |
| Film: Color, B&W, Slide | Plus **As is** for finished positives: no conversion, a crop copies the pixels exactly |
| Keep and its light | A checkbox on each box, and a key named in the round |
| Roll, Strip, Frame in Adjust | **Holder, Strip, Frame views**; the view sets what Adjust edits |
| Trash on the chosen box only | Also a red key in the deck |
| No undo | Undo and Redo for boxes and settings, and a notice after a removal |

## States to draw

- empty (no preview, no files), previewing, finding frames, scanning;
- one strip or two, a frame with settings of its own, a skipped frame;
- a mixed holder (a B&W strip and a color strip), a strip upside down;
- opened files: negatives, a positive strip, a mix;
- phone, desktop, short window; touch and keyboard; light and dark.
