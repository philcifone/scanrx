# Syncing the docs with the Obsidian vault

ScanRx's docs (STATUS, README, CLAUDE, SPEC, ROADMAP, CHANGELOG, VOCAB
once it exists, and `docs/` but its options rounds) are kept in two places at
once: the repository, where agents read and write them, and the Obsidian
vault, where Phil reads and edits them on any device. Unison copies each
edit to the other side within a minute.

The setup is the family's, shared with glitchRx and photoRx and run by one
timer; glitchRx built it, and its `docs/vault-sync.md` is the original,
with the full workings, fixing a conflict, and setting it up on a new
machine. None of it lives in this repository. ScanRx adds one profile:

| Piece | Where |
|---|---|
| ScanRx's profile | `~/.unison/docs-scanrx.prf` |
| The vault folder | `<vault>/tech-docs/projects/scanaraxia/claude-docs` |
| Backups | `~/.local/share/unison-backups/scanrx/` (the last 10 versions of every file replaced or deleted) |
| Shared settings, script, timer | `~/.unison/docs-common.prf`, `~/.local/bin/docs-sync`, `docs-sync.timer`: glitchRx's, not changed from here |

The options rounds (`docs/options/`) stay in the repository: their pages
are HTML, which the shared settings leave out, and their fonts and
pictures would be strays in the vault without them.

## In short

- **Changed on one side:** copied to the other, the old version backed up.
- **Changed on both sides** (a conflict): skipped, both left as they are;
  everything else still syncs. A desktop notification names the file,
  `systemctl --user status docs-sync` reads failed, and
  `~/.local/state/docs-sync/problems` lists it.
- **Phil's edits** land in the repository as uncommitted changes; they are
  committed on their own, as `docs: Phil's edits from the vault`.

## Everyday commands

```bash
docs-sync scanrx                        # ScanRx only, now
systemctl --user status docs-sync       # the last run: ok or failed
journalctl --user -u docs-sync -n 20    # what it said
ls ~/.local/share/unison-backups/scanrx/    # replaced versions
```

**Fixing a conflict** (here SPEC.md): merge the two copies into the
repository's, make the vault's the same, sync.

```bash
R=~/coding/scanrx
V=$(grep '^root = .*claude-docs' ~/.unison/docs-scanrx.prf | cut -d' ' -f3)
vim -d $V/SPEC.md $R/SPEC.md
cp $R/SPEC.md $V/SPEC.md
docs-sync scanrx
```

**Stopping ScanRx's sync:** delete `~/.unison/docs-scanrx.prf`. Nothing is
deleted on either side.
