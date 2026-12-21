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

- **Slice 16, release 0.2.0,** on `release-0.2.0`: the version, the
  CHANGELOG's `[0.2.0] - 2026-12-21`, `check.yml` and `release.yml`
  (from photoRx's), the runbooks below. Committed; Phil pushes the branch.

## Next up

- **0.2.0:** the release branch merged, a test build of `release.yml`,
  the tag (the runbooks below).
- **0.2.1:** 17 the Mac app; 18 depth and quieter keys, an options round
  first (ROADMAP).
- **v0.3.0, the copy stand:** a brief and an options round first. Needs
  linear output from photoRx's `rx-raw` (ROADMAP, "To bring to photoRx":
  a photoRx session's work).

## Release runbook: the release branch (agent)

On `release-X.Y.Z`, cut from `main`:

1. The CHANGELOG's Unreleased becomes `[X.Y.Z] - date`, with an empty
   Unreleased above it and both compare links at the bottom; update the
   README where it changes.
2. Bump the version in `Cargo.toml` (every crate takes it from the
   workspace; then `cargo update --workspace --offline`),
   `crates/scanrx-desktop/tauri.conf.json`, `web/package.json` and
   `web/package-lock.json` (two places).
3. Mark the release's slices done in `ROADMAP.md`.
4. `just check`, commit `chore(release): X.Y.Z`. When Phil asks: merge as
   `Merge branch 'release-X.Y.Z': ScanRx X.Y.Z`. Phil pushes `main`, runs
   `release.yml` by hand on it (Actions, release, Run workflow: a test
   build, kept as the run's artifact; GitHub offers the button only for a
   workflow on `main`), then tags the merge `git tag -a vX.Y.Z -m "ScanRx
   X.Y.Z"` and pushes the tag, which runs `.github/workflows/release.yml`
   (the GitHub Release).

## Release runbook: the desktop package (Phil)

After you push a tag and the GitHub Release is up. Nothing goes to the
AUR (CLAUDE.md): `~/aur/scanrx` is a local package build folder that
pacman installs from.

```bash
cd ~/coding/scanrx

# Update the PKGBUILD and copy it to ~/aur/scanrx.
just aur X.Y.Z

cd ~/aur/scanrx

# Build and install with pacman.
makepkg -si

# Run the new server under Keep running, then quit and reopen the app.
systemctl --user restart scanrx.service

cd ~/coding/scanrx

# Commit the updated PKGBUILD.
git add packaging/aur/PKGBUILD
git commit -m "chore(aur): X.Y.Z"
```

## Phil's notes

Notes left while using ScanRx, for the next session: bugs, ideas, things
to remember, in any form. The agent reads them at the start of every
session and removes a note only once it is fixed or written into
`ROADMAP.md`, saying which.

- 
