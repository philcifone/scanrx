# Pages on the flatbed: brief (draft)

Size: **big feature** (a new mode of the scanner, its own screens). Slice 12.
The engine is built (SPEC 4.2, `flatbed.rs`): preview the glass, scan a
box of it as a picture, color made from the raw scan. This brief is for the
screens.

## Brief

- **Problem:** ScanRx drives the V600's film unit only. Prints, documents
  and magazines go through another program, or not at all.
- **Moment of use:** at the scanner, the white mat back in the lid, a page
  face down on the glass; often driving it from a phone. Now and then,
  several prints at once.
- **Done looks like:** I put a page on the glass, preview it, fit a box to
  it, and scan it into a folder as a picture, as easily as a strip of film.
- **Must keep:** the film flow as it is; the top bar, the Scan sheet's shape
  and its folder picker; never overwriting; one owner for the scanner.
- **Out of scope:** OCR; an ADF; a library; picture edits beyond the lab's
  (photoRx's job).
- **Feel:** the holder's flow (Preview, boxes, Scan), not an office scanner
  app's wizard.
- **Reversible?** Screens and settings only. The API is internal. A PDF
  output (question 3) would be a new file kind.

## Settled

- **No `.snrx` for a page.** A project exists to make the positive again
  from the negative; a page has nothing to convert again, so its picture is
  the whole result. Output is TIFF, JPEG or both.
- **Color is fixed, not guessed** (SPEC 4.2): one white level for the
  scanner, so aged paper stays its color and printed black stays the ink's.
  The lid's mat was tried as the white first and clipped every real paper
  white (a coated page's margin reads 0.83 raw, the mat 0.47).

## Settled by Phil's answers

- **Document mode** is its name on screen.
- **Several boxes**, each its own picture, all in one pass. A new box is a
  4x6-shaped box in the middle of the glass; + adds another, trash removes
  one, handles move and resize it. No presets, no finding, no snapping.
- **PDF too**, kept simple, as a stack: with the PDF key on, each page
  scanned joins it; its key opens a sheet to order the pages and export.
- **600 dpi** by default.
- **A page opened from a file**, in Document mode, is a page, not a
  negative: boxes over it, cut from the file as a scan cuts them, by
  Export; no Adjust, no Include, no `.snrx`. A project always opens in
  Film. Pictures record their dpi, and one that doesn't is asked for.

## Options round

`docs/options/documents/`. Picked: 1A, a file-text toggle beside Preview (built as a Film | Document pair, so the way back shows);
the page as drawn (the caption box says Glass; Preview the glass on the
empty stage); on phones the dpi under Scan's count, centered, and the
theme in Settings; the stack as drawn, its numbers upright; stacked pages
are written as pictures too. Built (SPEC 8, Document mode).

## Color

Built (SPEC 4.2). The fixed white by default: a cream page stays cream. A
**Paper white** key balances to the page's own paper, so it comes out
neutral white and the colors move with it. On the back cover (a 1973 ad,
yellowed paper) the margin is 247, 235, 217 fixed, 254, 254, 253 with Paper
white.

## Ideas, later

- **Descreen** for magazines: the halftone dots show at 600 dpi and beat
  against a screen's pixels (moire). A slight blur at the screen's
  frequency, as office scanners offer.
- Paper white from a picked point, as the film base is picked (it is
  measured from the box's brightest part now).
