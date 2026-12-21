# ScanRx (scanaraxia)

**Scan film and turn negatives into positives, from any browser.**

<p>
  <a href="https://github.com/philcifone/scanrx/tags"><img alt="Version" src="https://img.shields.io/github/v/tag/philcifone/scanrx?label=version&style=flat-square&labelColor=1d2021&color=79740e"></a>
  <img alt="Status: alpha" src="https://img.shields.io/badge/status-alpha-d79921?style=flat-square&labelColor=1d2021">
  <a href="LICENSE"><img alt="License: GPL-3.0-or-later" src="https://img.shields.io/badge/license-GPL--3.0--or--later-458588?style=flat-square&labelColor=1d2021"></a>
  <img alt="Rust 1.89 or newer" src="https://img.shields.io/badge/rust-1.89%2B-a89984?style=flat-square&labelColor=1d2021&logo=rust&logoColor=d5c4a1">
  <img alt="Runs on Linux, and in the browser on any device" src="https://img.shields.io/badge/runs%20on-Linux%20%C2%B7%20any%20browser-a89984?style=flat-square&labelColor=1d2021">
</p>

**[What's new](CHANGELOG.md)** · **[Roadmap](ROADMAP.md)** · **[Spec](SPEC.md)** · **[photoRx](https://github.com/philcifone/photorx)** · **[glitchRx](https://github.com/philcifone/glitchrx)**

<!-- Phil: an introduction in your own words goes here. -->

ScanRx runs on the computer the scanner is plugged into and serves a film
scanning app to any browser on your network. It is the lab of a family with
photoRx and glitchRx: it makes a correct, consistent positive with a lab's
controls, and leaves creative editing to photoRx.

## What it does

- **Scans from an Epson Perfection V600** through SANE: 35 mm and 120 film
  (645 to 6x9). A preview of the holder, frames found on each strip (or
  placed by hand), then one pass over the frames you keep, at 16 bits a
  channel with all of the scanner's data.
- **Opens negatives from disk** (16-bit TIFF, PNG, JPEG), as equals to a
  scan: the same frames, conversion and export.
- **Converts** color, black-and-white and slide film with a lab's controls:
  film base, density, contrast, cyan, magenta, yellow, per frame or over
  the whole roll.
- **Exports** the negative as is, the positive, or both, as 16-bit TIFF or
  JPEG, named by strip and frame. A project file (`.snrx`) keeps the
  negative with its conversion, to open and convert again later.
- **Never overwrites** a file and never changes a source; makes no network
  calls.

## Requirements

- Linux, with SANE (`scanimage`) and Epson's `epkowa` backend: on Arch,
  `sane` and, from the AUR, `iscan` and `iscan-plugin-gt-x820`. The scanner
  should show as `epkowa:...` in `scanimage -L`. Without a scanner, ScanRx
  still converts files.
- To build: Rust 1.89 or newer, Node.js and npm, and
  [just](https://github.com/casey/just); for the desktop app, WebKitGTK
  (`webkit2gtk-4.1`), as Tauri needs.

## Build and run

```sh
just build-all          # the web app, then the release binary
target/release/scanrx serve
```

Then open http://127.0.0.1:7676. To use it from another device, listen on
the LAN with an access token:

```sh
target/release/scanrx serve --host 0.0.0.0 --token
```

The token is printed at start. Settings live in `~/.local/share/scanrx`
(or `--data`). See `scanrx serve --help` for every option.

Before a film scan, take the white document mat out of the lid: the film
unit won't start with it in.

### Every day: the desktop app

```sh
just install-desktop      # ScanRx in the launcher; .snrx files open in it
```

Its Settings end with **Other devices:** turn on Open to other devices and
a phone on the same network opens ScanRx by scanning the QR code shown
there. **Keep running** leaves the server up with the window closed, and
from login (a systemd user service), so the phone works without the
window. Its log: `journalctl --user -u scanrx`.

On a computer that only serves, without the desktop app:

```sh
just install                                  # binary and service
systemctl --user enable --now scanrx.service
```

It listens on this computer only until `open_to_other_devices = true` is in
`~/.local/share/scanrx/settings.toml` (then restart it); the token is in
`~/.local/share/scanrx/token`. Open `http://THIS-COMPUTER:7676/?token=THE-TOKEN`
once and the browser keeps it.

**Keep it on your own network.** ScanRx is plain HTTP with one token: from
outside, reach it through a VPN, and never forward its port to the
internet.

The V600's drivers (`iscan`, `iscan-plugin-gt-x820`) are no longer
maintained: [packaging/v600](packaging/v600/README.md) keeps them, and how
to install them again.

## Development

`just check` runs the gate: formatting, clippy with warnings denied, tests,
`cargo audit`, and the web checks. Tests never need the scanner. How ScanRx
behaves is in [SPEC.md](SPEC.md); where it is going, in
[ROADMAP.md](ROADMAP.md).

## License

GPL-3.0-or-later. See [LICENSE](LICENSE).
