# ScanRx status

Where things stand, kept current by the agent at the end of every block of
work. Short: the slices themselves are in `ROADMAP.md`, what changed in
`CHANGELOG.md`. Synced two-way with the Obsidian vault
(`tech-docs/projects/scanaraxia/claude-docs/`): edit it there or here.

Updated 2026-12-20.

## Released

- **0.1.0** (2026-12-16), tagged `v0.1.0`, local only (never pushed):
  convert negatives from files, and scan them on the V600.
- **On `main` since, not released:** working on files (slice 9), two
  pages (10), 120 frames and Settings (11), holding up (13), in
  `5b5855a` and `6ef0989`. See `CHANGELOG.md`, Unreleased.
- **Not installed anywhere yet.** ScanRx runs as the dev server on 7171
  (http://192.168.1.239:7171), restarted by the agent on each new build;
  a restart forgets the holder's preview. The user service and the
  pacman package come with 0.2.0.

## Waiting on Phil

- **Merge slice 12** (`slice-12-documents`, committed) into `main`,
  then the scanner fix below, then packaging. Slice 12 is **frozen**: no
  more look or layout changes before 0.2.0; new ideas go to ROADMAP's
  Later.
- **A real 120 scan at 3200 dpi on 7171,** to see the new on-disk scan
  path on the V600 itself (tested only with the fake scanner): it should
  finish as before, and `~/.cache/scanrx/scans` should be empty after.
- **The Mac app (0.2.1), on your M4 at home,** where photoRx and
  glitchRx already build: after 0.2.0, an agent session there follows
  ScanRx's own `docs/macos.md` (written with slice 17).

## In progress

- **The scanner that stops answering,** on branch
  `fix/scanner-not-responding` (worktree `../scanrx-fix-scanner`): reset
  on USB and tried once more, its address looked up again. Built and
  tested (the reset checked on the V600 without sudo), not committed.


## Next up

- **0.2.0, in ROADMAP's order:** 14 the desktop
  app (Keep running, the QR code, the LAN address, port 7676); 15 the
  pacman package; 16 release 0.2.0 for Linux, with a release runbook here
  as photoRx's and glitchRx's have; 17 the Mac app, released as 0.2.1.
- **v0.3.0, the copy stand:** a brief and an options round first. Needs
  linear output from photoRx's `rx-raw` (ROADMAP, "To bring to photoRx":
  a photoRx session's work).

## Phil's notes

Notes left while using ScanRx, for the next session: bugs, ideas, things
to remember, in any form. The agent reads them at the start of every
session and removes a note only once it is fixed or written into
`ROADMAP.md`, saying which.

- 
