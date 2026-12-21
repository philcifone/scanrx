#!/bin/sh
# Make ScanRx's icon PNGs from web/public/icon.svg (full bleed, for the
# PWA and iOS). favicon.svg (rounded, for browser tabs) is used as it is.
# Run after changing the icon; needs rsvg-convert (librsvg), which only
# this script uses. (photoRx's scripts/icons.sh; the Mac's icon.icns comes
# with the Mac app, slice 17.)
set -eu
cd "$(dirname "$0")/.."
pub=web/public
desk=crates/scanrx-desktop/icons
png() { rsvg-convert -w "$2" -h "$2" "$1" -o "$3"; }
png $pub/icon.svg 512 $pub/icon-512.png
png $pub/icon.svg 512 $pub/icon-maskable-512.png
png $pub/icon.svg 192 $pub/icon-192.png
png $pub/icon.svg 180 $pub/apple-touch-icon.png
# The desktop app's (Tauri's names). 32 px is a tab's or a panel's size:
# the favicon's larger drawing.
png $pub/icon.svg 512 $desk/icon.png
png $pub/icon.svg 256 $desk/128x128@2x.png
png $pub/icon.svg 128 $desk/128x128.png
png $pub/favicon.svg 32 $desk/32x32.png
echo "icons written"
