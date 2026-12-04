#!/usr/bin/env bash
# Writes PKGBUILD and .SRCINFO for one Echo version from its fixed release vX.Y.Z (SHA256SUMS.txt there).
# Use: bash update.sh 2.0.37   (then copy PKGBUILD, .SRCINFO and echoclip.desktop into the AUR git repo and push)
set -euo pipefail
v="${1:?version, e.g. 2.0.37}"
cd "$(dirname "$0")"
sum=$(curl -fsSL "${SUMS_URL:-https://github.com/Resister0/echoclip/releases/download/v$v/SHA256SUMS.txt}" | awk '$2 == "Echo-linux-x86_64.tar.gz" {print $1}')
[ -n "$sum" ] || { echo "no Linux checksum in v$v (is that version out?)"; exit 1; }
desk=$(sha256sum echoclip.desktop | cut -d' ' -f1)
sed -e "s/@VERSION@/$v/" -e "s/@SHA256@/$sum/" -e "s/@DESKTOP_SHA256@/$desk/" PKGBUILD.in > PKGBUILD
# .SRCINFO by hand (makepkg --printsrcinfo needs Arch); the same fields as PKGBUILD
deps=$(sed -n "s/^depends=(\(.*\))/\1/p" PKGBUILD.in | tr -d "'" )
{
  echo "pkgbase = echoclip-bin"
  echo "	pkgdesc = $(sed -n 's/^pkgdesc="\(.*\)"/\1/p' PKGBUILD.in)"
  echo "	pkgver = $v"
  echo "	pkgrel = 1"
  echo "	url = https://echoclip.link"
  echo "	arch = x86_64"
  echo "	license = GPL-3.0-only"
  for d in $deps; do echo "	depends = $d"; done
  echo "	provides = echoclip"
  echo "	conflicts = echoclip"
  echo "	options = !strip"
  echo "	options = !debug"
  echo "	source = echoclip-$v.tar.gz::https://github.com/Resister0/echoclip/releases/download/v$v/Echo-linux-x86_64.tar.gz"
  echo "	source = echoclip.desktop"
  echo "	sha256sums = $sum"
  echo "	sha256sums = $desk"
  echo ""
  echo "pkgname = echoclip-bin"
} > .SRCINFO
echo "PKGBUILD and .SRCINFO written for $v"
