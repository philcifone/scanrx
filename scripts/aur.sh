#!/usr/bin/env bash
# Update the local package build (~/aur/scanrx) to a released version.
# Kept the same as photoRx's (scripts/aur.sh there); only APP and REPO differ.
#
#   scripts/aur.sh 0.2.0      (or: just aur 0.2.0)
#
# 1. Reads the release's SHA256SUMS from GitHub (the release workflow made
#    it), and sets pkgver, pkgrel and the source checksum in
#    packaging/aur/PKGBUILD.
# 2. Copies the PKGBUILD into the package build folder (~/aur/scanrx,
#    or $AUR_DIR; made if missing) and writes .SRCINFO there with makepkg.
# 3. Prints the install line. It never pushes or commits.
set -euo pipefail
cd "$(dirname "$0")/.."

APP=scanrx
REPO=philcifone/scanrx
VERSION="${1:?usage: scripts/aur.sh X.Y.Z}"
VERSION="${VERSION#v}"
AUR_DIR="${AUR_DIR:-$HOME/aur/$APP}"
PKGBUILD=packaging/aur/PKGBUILD
TARBALL="$APP-$VERSION.tar.gz"

# The checksum the release published for its source tarball.
sums="$(curl -fsSL "https://github.com/$REPO/releases/download/v$VERSION/SHA256SUMS")" || {
  echo "No release v$VERSION with SHA256SUMS yet: has the release workflow finished?" >&2
  exit 1
}
sum="$(awk -v f="$TARBALL" '$2 == f { print $1 }' <<<"$sums")"
[[ -n "$sum" ]] || { echo "SHA256SUMS has no $TARBALL" >&2; exit 1; }

# The version, a fresh pkgrel and the checksum, in the repository's copy.
sed -i \
  -e "s/^pkgver=.*/pkgver=$VERSION/" \
  -e "s/^pkgrel=.*/pkgrel=1/" \
  -e "s/^sha256sums=.*/sha256sums=('$sum')/" \
  "$PKGBUILD"

# The local package build folder: made here if missing, no git needed.
mkdir -p "$AUR_DIR"

cp "$PKGBUILD" "$AUR_DIR/PKGBUILD"
(cd "$AUR_DIR" && makepkg --printsrcinfo > .SRCINFO)

# Nothing is pushed to the AUR: new-account registration is closed, so
# $AUR_DIR is a local package build folder (pacman installs from it).
cat <<MSG
$APP $VERSION is ready in $AUR_DIR. Build and install it with pacman:

  cd $AUR_DIR && makepkg -si

And commit the updated $PKGBUILD here (chore(aur): $VERSION).
MSG
