# ScanRx status

Where things stand, kept current by the agent at the end of every block of
work. Short: the slices themselves are in `ROADMAP.md`, what changed in
`CHANGELOG.md`. Synced two-way with the Obsidian vault
(`tech-docs/projects/scanaraxia/claude-docs/`): edit it there or here.

Updated 2026-12-21.

## Released

- **0.1.0** (2026-12-16), tagged `v0.1.0` and on GitHub (public), with
  no GitHub Release: convert negatives from files, and scan them on the
  V600.
- **On `main` since, not released:** working on files (slice 9), two
  pages (10), 120 frames and Settings (11), documents (12), holding up
  (13), the desktop app (14). See `CHANGELOG.md`, Unreleased.
- **Installed on Phil's computer** as the pacman package (slice 15,
  0.1.0-1 built from a local `git archive` of slice 15, in
  `~/aur/scanrx`); the `~/.local` install is gone. The dev server on
  7171 (http://192.168.1.239:7171) is separate, restarted by the agent on
  each new build.

## Waiting on Phil

- **Push `main`** (slices 9 to 15 and bugs A to C, merged; GitHub's `main` is at
  `9156f48`, 0.1.0). The look is **frozen**:
  no more look or layout changes before 0.2.0; new ideas go to ROADMAP's
  Later.
- **Install 0.1.0-2** (bugs A, B and C fixed, built in `~/aur/scanrx`):
  `sudo pacman -U ~/aur/scanrx/scanrx-0.1.0-2-x86_64.pkg.tar.zst
  ~/aur/scanrx/scanrx-desktop-0.1.0-2-x86_64.pkg.tar.zst`.
- **The Mac app (0.2.1), on your M4 at home,** where photoRx and
  glitchRx already build: after 0.2.0, an agent session there follows
  ScanRx's own `docs/macos.md` (written with slice 17).

## In progress

- Nothing: bugs A, B and C are merged (1200 dpi pages out, a saved 1200
  becomes 600; a hung scanner stopped after 180 s with no data; C taken
  as B's).

## Next up

- **0.2.0, in ROADMAP's order:** 16 release 0.2.0 for Linux, with a release runbook here as photoRx's and
  glitchRx's have; 17 the Mac app, released as 0.2.1.
- **v0.3.0, the copy stand:** a brief and an options round first. Needs
  linear output from photoRx's `rx-raw` (ROADMAP, "To bring to photoRx":
  a photoRx session's work).

## Phil's notes

Notes left while using ScanRx, for the next session: bugs, ideas, things
to remember, in any form. The agent reads them at the start of every
session and removes a note only once it is fixed or written into
`ROADMAP.md`, saying which.

- 
