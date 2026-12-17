# Working on files: brief (draft)

Size: **big feature** (a changed workflow: how a file is opened, viewed and
exported). It reworks slice 7 (files first-class), whose engine stays:
frames found on a strip, conversion, export, `.snrx`.

## Brief

- **Problem:** with a file open, ScanRx still looks like a scanner app with
  files bolted on. Preview the holder is offered when no holder is in play.
  Open ticks many files into a session that reads like a library but isn't
  one. The top bar's status is cut to "F..." on a phone. The deck's keys
  (Show the negative as two arrows, Side by side as a split square) don't
  say what they do. It feels crufty, most of all on a phone.
- **Moment of use:** away from the scanner, often on a phone over the VPN,
  working on negatives scanned earlier (by ScanRx or other software): a
  strip to cut into frames, or a single frame to convert.
- **Done looks like:** I open one file, as glitchRx opens one picture. If
  it's a strip, I find its frames and work on them as the holder's frames
  are worked on (roll, then frame). If it's one frame, I get a single
  picture page. Nothing about the scanner shows while I do it. It feels the
  same on a phone as on the desk.
- **Must keep:** the deck's keys as they are on the main page (style B and
  C); the conversion, frame finding and export engine; `.snrx` opening;
  never overwriting; the holder flow when scanning.
- **Out of scope:** a library or catalogue (that's photoRx); batch
  conversion of a folder; changes to the scanner flow beyond hiding it.
- **Feel:** glitchRx's Open and its single-picture page. Fewer controls,
  each one obvious. Avoid: a session list of files, keys whose icon needs a
  tooltip.
- **Reversible?** Screens only; no format or settings change. Dropping
  multi-open removes a capability slice 7 added (a roll of single-frame
  files converted and exported together).

## Settled

- One file open at a time, from an Open with thumbnails, as glitchRx's.
  Mostly 4 to 6 frame strips, rarely a roll of single frames.
- The status and the file's name leave the top bar for a translucent caption
  box at the stage's top left.
- A file opens **as it is**, never inverted on its own; the person converts
  it. Holding the picture shows it **before the adjustments** (the plain
  conversion), in every view. The negative is shown by its own control.

## Options round

`docs/options/files/` (`just mockups files`, port 5180): getting between
the scanner and a file (1A Scanner and Open as places, 1B a switch), Open
with thumbnails, and converting (3A Original | Converted over the picture,
3B a Convert key, 3C Film starting at None). Open: frames from the scanner
opening converted or as is; previous and next file in the folder.
