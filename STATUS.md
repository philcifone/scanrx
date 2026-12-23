# ScanRx status

Where things stand, kept current by the agent at the end of every block of
work. Short: the slices themselves are in `ROADMAP.md`, what changed in
`CHANGELOG.md`. Synced two-way with the Obsidian vault
(`tech-docs/projects/scanaraxia/claude-docs/`): edit it there or here.

Updated 2026-12-22.

## Released

- **0.1.0** (2026-12-16), tagged `v0.1.0` and on GitHub (public), with
  no GitHub Release: convert negatives from files, and scan them on the
  V600.
- **0.2.0** (2026-12-21), tagged `v0.2.0`, with a GitHub Release: files,
  documents, 120, the desktop app (`CHANGELOG.md`). Installed on Phil's
  computer as the pacman package (7676). The dev server on 7171
  (http://192.168.1.239:7171) is separate, restarted by the agent on each
  new build.

## Waiting on Phil

- **Depth (slice 18):** approved on your iPhone; still to see in the
  desktop app's window, and while a preview and a scan run.
- **The look from `rx-ui` 0.2.2:** wells, Adjust's header staying put, the
  desktop's layout on a phone on its side; to see on your iPhone.

## In progress

- **0.2.1:** the look, on `rx-ui` 0.2.2, merged into `main`, not pushed. The family's copy
  of it is `~/.claude/patterns/depth.md`.

## Next up

- **0.2.1:** the release (the runbook below); before or after it, `rx-ui`
  0.2.3, whose three pieces replace copies here (`just shared`).
- **0.2.2:** 17 the Mac app, on Phil's M4, where photoRx and glitchRx
  already build: an agent session there follows ScanRx's own
  `docs/macos.md` (written with the slice).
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
