#!/usr/bin/env bash
# The ready-made Skia library for a build with `--features skia` (the drawing engine with sharper text, 23 Dec 2026), from
# github.com/rust-skia/skia-binaries (BSD-3). skia-bindings would fetch it by itself and check nothing; here the version is
# pinned and the file only used when its SHA-256 is right (STANDARDS C14).
#   S=$(bash ci/skia.sh) && eval "$S" && cargo build --release $SKIA_ARGS     (S first: eval "$(...)" goes on after an error)
# A new Slint brings a new skia-bindings: then VER, HASH and the two sums change together (the build says which file it wants).
set -euo pipefail
VER=0.153.3 HASH=b7f043e0b1e2a850e702
case "${1:-$(uname -s)}" in
  Linux | linux) KEY=x86_64-unknown-linux-gnu-ganesh-gl-jpegd-jpege-pdf-vulkan SUM=9ebe4c448cc9f789bad241cbd11739cdf759e27db5719c23a7635e096d5807b3 ;;
  MINGW* | MSYS* | windows) KEY=x86_64-pc-windows-msvc-d3d-ganesh-gl-jpegd-jpege-pdf SUM=a19adbcb3c8e9d691ce4e9350fcc3e3ce066a0793263d5358185efbceae46f30 ;;
  *) echo "no Skia file for this system" >&2; exit 1 ;;
esac
DIR="${SKIA_DIR:-$HOME/.cache/skia-binaries/$VER}" FILE="skia-binaries-$HASH-$KEY.tar.gz"
mkdir -p "$DIR"
right() { echo "$SUM  $DIR/$FILE" | sha256sum -c --status 2>/dev/null; }
if ! right; then
  curl -fsSL --retry 3 -o "$DIR/$FILE" "https://github.com/rust-skia/skia-binaries/releases/download/$VER/$FILE" >&2
  right || { echo "Skia: the file isn't the one it should be, nothing is used" >&2; rm -f "$DIR/$FILE"; exit 1; }
fi
# Slint's own part of it, with the small change for letters smoothed in colour (skia-letters.patch). Version and checksum are
# the ones in Cargo.lock; a new Slint the patch doesn't fit stops the build here
HERE="$(cd "$(dirname "$0")" && pwd)" N=i-slint-renderer-skia
read -r SV SSUM < <(tr -d '\r' < "$HERE/../prototype-native/Cargo.lock" | awk -v n="name = \"$N\"" '$0==n{on=1} on&&/^version/{v=$3} on&&/^checksum/{print v,$3;exit}' | tr -d '"')
CRATE="$DIR/$N-$SV.crate"
fits() { echo "$SSUM  $CRATE" | sha256sum -c --status 2>/dev/null; }
if ! fits; then
  curl -fsSL --retry 3 -o "$CRATE" "https://static.crates.io/crates/$N/$N-$SV.crate" >&2
  fits || { echo "$N: not the file Cargo.lock names, nothing is used" >&2; rm -f "$CRATE"; exit 1; }
fi
rm -rf "${DIR:?}/slint"; mkdir -p "$DIR/slint"
tar -xzf "$CRATE" -C "$DIR/slint" --strip-components=1
(cd "$DIR/slint" && patch -p1 --no-backup-if-mismatch < "$HERE/skia-letters.patch") >&2
command -v cygpath > /dev/null && DIR="$(cygpath -m "$DIR")"   # file://C:/...: skia-bindings only takes "file://" off
echo "export SKIA_BINARIES_URL='file://$DIR/skia-binaries-{key}.tar.gz'"
echo "export SKIA_ARGS=\"--features skia --config patch.crates-io.$N.path='$DIR/slint'\""
# There is no ready-made Skia with the C runtime inside, so this build can't have it inside either: ci/public-build.yml puts the
# three runtime files next to the exe. RUSTFLAGS takes the place of the flags in prototype-native/.cargo/config.toml as a whole
# (a second crt-static next to the first does nothing), so its other two are here again; with a dash, or Git Bash makes a path of them
case "$KEY" in *windows*) echo "export RUSTFLAGS='-C target-feature=-crt-static -C link-arg=-DELAYLOAD:mfplat.dll -C link-arg=delayimp.lib'" ;; esac
