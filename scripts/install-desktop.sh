#!/usr/bin/env bash
# Build the desktop app and install it for the current user, so it shows up
# in the application launcher with its icon and opens .snrx files. Nothing
# goes outside ~/.local, and no root is needed. As photoRx's script.
#
#   scripts/install-desktop.sh            build and install
#   scripts/install-desktop.sh --remove   uninstall (your data folder stays)
#
# Installs:
#   ~/.local/bin/scanrx                 the server, which the app runs
#   ~/.local/bin/scanrx-desktop         the app
#   ~/.local/share/applications/scanrx-desktop.desktop
#   ~/.local/share/icons/hicolor/{32x32,128x128,256x256,512x512}/apps/app.scanrx.png
#   ~/.local/share/mime/packages/app.scanrx.xml   (what a .snrx is)
#
# The launcher entry is named after the binary, which is the window's app
# id on Wayland (and its class on X11), so the desktop can match a running
# window to its icon.
set -euo pipefail
cd "$(dirname "$0")/.."

ID=app.scanrx
ENTRY=scanrx-desktop.desktop
BIN_DIR="$HOME/.local/bin"
APPS="$HOME/.local/share/applications"
ICONS="$HOME/.local/share/icons/hicolor"
SIZES=(32x32 128x128 256x256 512x512)
SOURCES=(32x32.png 128x128.png 128x128@2x.png icon.png)
MIME="$HOME/.local/share/mime"

refresh() {
  # Optional caches; harmless when the tools are missing.
  update-desktop-database "$APPS" 2>/dev/null || true
  gtk-update-icon-cache -q -t "$ICONS" 2>/dev/null || true
  update-mime-database "$MIME" 2>/dev/null || true
}

if [[ "${1:-}" == "--remove" ]]; then
  # Keep running's service, if the app (or `just install`) wrote one here.
  UNIT="${XDG_CONFIG_HOME:-$HOME/.config}/systemd/user/scanrx.service"
  if [[ -f "$UNIT" ]]; then
    systemctl --user disable --now scanrx.service 2>/dev/null || true
    rm -f "$UNIT"
    systemctl --user daemon-reload 2>/dev/null || true
  fi
  rm -f "$BIN_DIR/scanrx" "$BIN_DIR/scanrx-desktop" "$APPS/$ENTRY" "$MIME/packages/$ID.xml"
  for s in "${SIZES[@]}"; do rm -f "$ICONS/$s/apps/$ID.png"; done
  refresh
  echo "ScanRx desktop removed (the data folder, ~/.local/share/scanrx, is kept)"
  exit 0
fi

# The web app is embedded in the server at build time, so build it first.
(cd web && { [[ -d node_modules ]] || npm ci; } && npm run build)
cargo build --release -p scanrx -p scanrx-desktop

install -Dm755 target/release/scanrx "$BIN_DIR/scanrx"
install -Dm755 target/release/scanrx-desktop "$BIN_DIR/scanrx-desktop"
for i in "${!SIZES[@]}"; do
  install -Dm644 "crates/scanrx-desktop/icons/${SOURCES[$i]}" "$ICONS/${SIZES[$i]}/apps/$ID.png"
done
install -Dm644 "crates/scanrx-desktop/mime/$ID.xml" "$MIME/packages/$ID.xml"
install -d "$APPS"
# The package's entry (packaging/scanrx-desktop.desktop), with this path.
sed "s|^Exec=scanrx-desktop|Exec=$BIN_DIR/scanrx-desktop|" packaging/scanrx-desktop.desktop > "$APPS/$ENTRY"
refresh
echo "installed: $BIN_DIR/scanrx-desktop (and scanrx beside it)"
echo "launcher entry: $APPS/$ENTRY"
