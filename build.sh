#!/bin/bash
# Echo - Linux build (Nobara/Fedora). Run: bash build.sh
# 2.0.0 (10 Nov 2026): builds the native app (prototype-native: Slint + mpv) - the only Echo now (no Tauri build).
cd "$(dirname "$0")"
[ -f "$HOME/.cargo/env" ] && source "$HOME/.cargo/env"
if ! command -v cargo >/dev/null; then
  echo "Installing Rust..."; curl -sSf https://sh.rustup.rs | sh -s -- -y; source "$HOME/.cargo/env"
fi
# gcc = the linker Rust needs (missing on a fresh Fedora toolbox, 17 Nov 2026); mpv-libs = libmpv.so.2, the video player (loaded at runtime); fontconfig + xkbcommon for Slint; D-Bus + ALSA for echo-core
need="gcc dbus-devel pkgconf-pkg-config alsa-lib-devel fontconfig-devel libxkbcommon-devel mpv-libs wl-clipboard unzip libnotify"
missing=""; for p in $need; do rpm -q $p >/dev/null 2>&1 || missing="$missing $p"; done
command -v ffmpeg >/dev/null || missing="$missing ffmpeg-free"
[ -n "$missing" ] && { echo "Installing:$missing"; sudo dnf install -y --skip-broken $missing || exit 1; }
# speech recognition for auto captions (optional - the build goes on without it)
command -v whisper-cli >/dev/null || command -v whisper-cpp >/dev/null || rpm -q whisper-cpp >/dev/null 2>&1 || { echo "Installing whisper-cpp (auto captions)..."; sudo dnf install -y whisper-cpp || echo "(whisper-cpp not available - captions won't work until it's installed)"; }
(cd prototype-native && cargo build --release) || { echo "BUILD FAILED - the errors are above"; exit 1; }
bin=prototype-native/target/release/echo-native-proto
pkill -x Echo 2>/dev/null; pkill -x echo 2>/dev/null
# the installed AppImage runs as "AppRun" / "Echo.AppImage", not "Echo" (10 Dec 2026: it stayed and the dev copy only handed over to it)
pkill -xf "$HOME/Applications/Echo\.AppImage( .*)?" 2>/dev/null; sleep 2
cp "$bin" ./Echo || exit 1
# app menu entry + icon (Wayland shows the window/taskbar icon from the .desktop file). The window's Wayland app_id /
# X11 class is "link.echoclip.Echo" (popup.rs; Echo itself writes link.echoclip.Echo.desktop) -> StartupWMClass finds the icon.
mkdir -p ~/.local/share/applications ~/.local/share/icons/hicolor/256x256/apps
cp src-tauri/icons/icon.png ~/.local/share/icons/hicolor/256x256/apps/echo-clips.png
# 24 Nov 2026: the visible dev entry was named after the app's old id (dk.<...>.clipper) - that one goes, echo-dev replaces it
rm -f ~/.local/share/applications/dk.*.clipper.desktop
for id in echo-dev echo; do
  nd=false; [ "$id" = echo ] && nd=true
  cat > ~/.local/share/applications/$id.desktop <<EOF
[Desktop Entry]
Type=Application
Name=Echo (Dev)
Comment=Your own build from this folder
Exec=$PWD/Echo
Path=$PWD
Icon=echo-clips
Terminal=false
Categories=AudioVideo;Video;
StartupWMClass=link.echoclip.Echo
NoDisplay=$nd
EOF
done
update-desktop-database ~/.local/share/applications 2>/dev/null
echo "Done: run ./Echo (or open Echo from the app menu)"
