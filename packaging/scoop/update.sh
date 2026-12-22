#!/usr/bin/env bash
# Fills in the Scoop manifest for one Echo version (later versions update by themselves: checkver + autoupdate).
# Use: bash update.sh 2.0.37   -> out/echoclip.json
set -euo pipefail
v="${1:?version, e.g. 2.0.37}"
cd "$(dirname "$0")"
sum=$(curl -fsSL "${SUMS_URL:-https://github.com/Resister0/echoclip/releases/download/v$v/SHA256SUMS.txt}" | awk '$2 == "Echo-Windows-portable.zip" {print $1}')
[ -n "$sum" ] || { echo "no portable zip checksum in v$v (is that version out?)"; exit 1; }
mkdir -p out
sed -e "s/@VERSION@/$v/g" -e "s/@SHA256@/$sum/" echoclip.json > out/echoclip.json
echo "out/echoclip.json ready for $v"
