# CLAUDE.md

Rules for agents on Scanaraxia, whose app and binary are **ScanRx** (`scanrx`).
Where things stand: `STATUS.md`. Read its "Phil's notes" at the start of
every session.

## The docs: one home per fact

| File | Holds | Changes |
|---|---|---|
| `STATUS.md` | released, waiting on Phil, in progress, next up; Phil's notes | end of every block of work, kept short |
| `SPEC.md` | how ScanRx behaves now: invariants, formats, API, GUI | when behavior changes; no log, dates or names |
| `ROADMAP.md` | slices with their status, ideas, items for photoRx | when plans change or a slice moves |
| `docs/briefs/`, `docs/options/` | feature briefs, options rounds and mockups | while a feature is designed |
| `docs/vault-sync.md` | how the docs sync with the Obsidian vault | when the sync changes |
| `VOCAB.md` | terms, for Phil | **only when Phil asks** |

Search big docs (`grep -n`) and read only the section you need. One fact, one
place; nothing in memory that a doc holds.

Precedence: this file, then `~/.claude/design.md`, then `~/.claude/CLAUDE.md`.

## The vault sync

The docs are synced two-way with Phil's Obsidian vault by Unison (a
systemd user timer, every minute): STATUS, README, CLAUDE, SPEC, ROADMAP,
CHANGELOG, VOCAB and `docs/` (not `docs/options/`). His edits land here as
uncommitted changes. The script, unit and timer are glitchRx's: don't change them from
here. More: `docs/vault-sync.md`.

## The family

Sister apps: **photoRx** (`~/coding/photoraxia`) and **glitchRx**
(`~/coding/glitcharaxia`).
- ScanRx is the lab, photoRx the darkroom (SPEC 1): a control about the film
  belongs here, one about the picture in photoRx. Check new controls against it.
- **The look comes from `rx-ui`** (`~/coding/rx-ui`, its README): surfaces,
  wells, keys and tabs are its `depth.css`, pinned as a tag's tarball in
  `web/package.json` and never changed from here: when it needs a change,
  stop and tell Phil. What ScanRx alone needs goes in
  `web/src/depth-scanrx.css`, loaded after it.
- **What could move to `rx-ui`** is marked where it lives, and listed nowhere
  else: a comment starting `RX-UI:` on any piece copied from or into a sister
  app. The list is `just shared`. Delete the comment with the copy.
- **Layout and behavior follow the sister apps** unless Phil says otherwise:
  look at what they do before proposing or keeping something different.
- ScanRx copies photoRx's server shell (token guard, embedded assets, build.rs),
  color tokens (`web/src/app.css`) and top bar, and glitchRx's Export sheet and folder picker.
  Read the original before changing a copy.
- Crates from photoRx (`rx-raw`, for copy-stand raws, when it comes) are git
  dependencies pinned to a tag, never changed for ScanRx's sake. ScanRx uses
  no `rx-develop`: picture edits are photoRx's. When photoRx needs a change, tell Phil
  "switch to photoRx now, and do X there". Pending items: ROADMAP, "To bring to
  photoRx".
- Ports already in use: photoRx 7979 (dev) and 4242, glitchRx 7878. Don't touch
  them.

## Gate

`just check` (`scripts/check.sh`) before calling work done: fmt, clippy with
`-D warnings`, tests, `cargo audit`, and the web checks when installed. Report
the real result.

## Git

- GPL-3.0-or-later, public on GitHub (`origin`, github.com/philcifone/scanrx;
  `v0.1.0` is tagged there). **Phil pushes; the agent never does,** and
  doesn't commit unless Phil asks.
- **Big commits:** one per working slice (or a few for a large one), never a
  half-built state. Conventional Commits. No AI attribution lines.
- Short topic branches from `main` for code; docs-only commits may go
  straight to `main` (`~/.claude/CLAUDE.md`).

## Releases and the package (as photoRx and glitchRx)

- GitHub, then a local pacman package. A pushed tag (Phil's) makes the
  GitHub Release and its source tarball (`.github/workflows/release.yml`,
  from slice 16); `just aur X.Y.Z` sets the PKGBUILD's version and
  checksum from it and copies it to `~/aur/scanrx`, a plain local folder;
  there `makepkg -si`. That pacman package is Phil's prod.
- **Nothing is ever pushed to the AUR.** New-account registration is
  closed and Phil has no account; the PKGBUILD is kept AUR-ready so the
  whole process is practised for when it reopens. Never suggest pushing
  to the AUR, creating an account, or anything about the AUR's
  registration.

## Invariants (SPEC section 2)

Never overwrite; sources are read-only; no network calls at runtime; versioned
formats; one owner for the scanner.

## Hardware

- Epson Perfection V600 on USB. SANE devices: `epkowa:interpreter:...` (used)
  and `epsonscan2:...` (not used; no film unit, no 16 bits). Find the current
  name with `scanimage -L`.
- A real scan moves the lamp and takes seconds to minutes. Tests never need the
  scanner: they use a fake `Scanner`. Scan by hand only to check a slice.

## Dev servers

- One server for Phil: **7171** (`just serve`), on 0.0.0.0 with the dev token in
  `data/token`. The app's port is 7676 (`serve`, the service, the desktop app). Frontend dev server on 5176.
  Check for a running one first, and give the LAN URL (192.168.1.239).
- Mockup server (options rounds): 5180, from `docs/options/<round>/`.

## Style and design

- No emojis in any file. Well-commented, conventional Rust and TypeScript.
- Creative calls (names, layout, icons, wording) are Phil's: propose, recommend
  one, wait. New layouts get an options round (`~/.claude/feature-design.md`).
- The family look: top bar, Gruvbox dark and light, green accent, neutral gray
  behind images, Young Serif, Outfit, Courier Prime. Lucide at stroke 1.75.
  Soft keys (style B) for actions, hardware keys (style C) for persistent
  settings (`~/.claude/patterns/keys.md`).
