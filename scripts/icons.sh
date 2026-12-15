#!/bin/sh
# Make ScanRx's icon PNGs from web/public/icon.svg (full bleed, for the
# PWA and iOS). favicon.svg (rounded, for browser tabs) is used as it is.
# Run after changing the icon; needs rsvg-convert (librsvg), which only
# this script uses. (photoRx's scripts/icons.sh, without the desktop app's
# icons, which come with slice 7.)
set -eu
cd "$(dirname "$0")/.."
pub=web/public
png() { rsvg-convert -w "$2" -h "$2" "$1" -o "$3"; }
png $pub/icon.svg 512 $pub/icon-512.png
png $pub/icon.svg 512 $pub/icon-maskable-512.png
png $pub/icon.svg 192 $pub/icon-192.png
png $pub/icon.svg 180 $pub/apple-touch-icon.png
echo "icons written"
