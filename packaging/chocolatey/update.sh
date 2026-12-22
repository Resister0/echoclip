#!/usr/bin/env bash
# Fills in the Chocolatey package for one Echo version from its fixed release vX.Y.Z (SHA256SUMS.txt there).
# Use: bash update.sh 2.0.37   -> out/ holds the nuspec + tools to pack with "choco pack" on Windows
set -euo pipefail
v="${1:?version, e.g. 2.0.37}"
cd "$(dirname "$0")"
sum=$(curl -fsSL "${SUMS_URL:-https://github.com/Resister0/echoclip/releases/download/v$v/SHA256SUMS.txt}" | awk '$2 == "Echo-Setup.exe" {print $1}')
[ -n "$sum" ] || { echo "no Windows checksum in v$v (is that version out?)"; exit 1; }
rm -rf out && mkdir -p out/tools
sed "s/@VERSION@/$v/" echoclip.nuspec > out/echoclip.nuspec
sed -e "s/@VERSION@/$v/" -e "s/@SHA256@/$sum/" tools/chocolateyinstall.ps1 > out/tools/chocolateyinstall.ps1
echo "out/ ready for $v"
