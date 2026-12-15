# CLAUDE.md

Rules for agents on Scanaraxia, whose app and binary are **ScanRx** (`scanrx`).
Where things stand: `ROADMAP.md`.

## The docs: one home per fact

| File | Holds | Changes |
|---|---|---|
| `SPEC.md` | how ScanRx behaves now: invariants, formats, API, GUI | when behavior changes; no log, dates or names |
| `ROADMAP.md` | slices with their status, ideas, items for photoRx | when plans change or a slice moves |
| `docs/briefs/`, `docs/options/` | feature briefs, options rounds and mockups | while a feature is designed |
| `VOCAB.md` | terms, for Phil | **only when Phil asks** |

Search big docs (`grep -n`) and read only the section you need. One fact, one
place; nothing in memory that a doc holds.

Precedence: this file, then `~/.claude/design.md`, then `~/.claude/CLAUDE.md`.

## The family

Sister apps: **photoRx** (`~/coding/photoraxia`) and **glitchRx**
(`~/coding/glitcharaxia`).
- ScanRx is the lab, photoRx the darkroom (SPEC 1): a control about the film
  belongs here, one about the picture in photoRx. Check new controls against it.
- ScanRx copies photoRx's server shell (token guard, embedded assets, build.rs),
  design tokens and top bar, and glitchRx's Export sheet and folder picker.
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

- Local repository, GPL-3.0-or-later. **Never push**, and don't commit unless
  Phil asks.
- **Big commits:** one per working slice (or a few for a large one), never a
  half-built state. Conventional Commits. No AI attribution lines.
- Short topic branches from `main` once there is a `main` to branch from.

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
  `data/token`. The app's default port is 4343. Frontend dev server on 5176.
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
