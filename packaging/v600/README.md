# Keeping the V600 alive

ScanRx drives the Epson Perfection V600 through SANE's `epkowa` backend,
from two AUR packages. The plugin is closed, 32-bit-era code from Epson
(AVASYS), no longer maintained: if a future Arch update breaks it, these
are what to build or install again.

| Package | Version | AUR commit | License |
|---|---|---|---|
| `iscan` | 2.30.4.2-4 | a8bccbc (2025-05-03) | GPL2, custom:AVASYSPL |
| `iscan-plugin-gt-x820` | 2.2.1-2 | bc363a7 (2021-05-03) | custom (Epson) |

Each folder has the PKGBUILD and its patches (in git), and the source
tarball and the package built from it on 2025-11-12 (on disk only,
`.gitignore`d: the plugin's license doesn't allow passing it on).
`SHA256SUMS` checks them.

## Installing again

```sh
sudo pacman -U iscan/iscan-2.30.4.2-4-x86_64.pkg.tar.zst \
  iscan-plugin-gt-x820/iscan-plugin-gt-x820-2.2.1-2-x86_64.pkg.tar.zst
scanimage -L    # the scanner shows as epkowa:interpreter:...
```

Or build from the PKGBUILDs with `makepkg -si` in each folder (iscan
first), with the tarballs beside them.

## If that stops working

Run `scanimage` in a container of an older distribution with the USB
device passed through, and point ScanRx's scanner at it (ROADMAP, Later).
