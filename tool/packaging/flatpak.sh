#!/bin/sh
# Echoes Pro Studio as a Flatpak: flatpak.sh <version> <bramble-studio binary> <repo folder> <out.flatpak>
#
# Wraps the Linux build's program (built on Ubuntu 22.04) for the org.freedesktop.Platform runtime,
# which has everything it calls (ffmpeg with MP3 and AAC, curl, tar, unzip) except lilv for LV2,
# bundled below. Exports it into the
# Flatpak repository <repo folder> (made if missing), signed when FLATPAK_GPG_KEY names a key in
# FLATPAK_GPG_HOME, and writes a single-file bundle whose updates come from that repository
# (FLATPAK_REPO_URL). Needs flatpak and the runtime installed; no flatpak-builder or SDK.
# Run from the repository's root.
#
# Sandbox: sound (PulseAudio/PipeWire), MIDI and audio devices, the graphics card, X11 as well as
# Wayland (plug-in editors are X11 windows), the network (the sound library and update checks), the
# Music, Documents and Downloads folders, Echoes' own settings and sound library folders (shared with
# the AppImage and .deb), and read-only: the plug-in folders (~/.lv2, ~/.vst3, ~/.clap, ~/.ladspa)
# and the system's (host-os, seen under /run/host). Other folders open through the file chooser;
# Flatseal or `flatpak override` changes any of it.
set -eu
RUNTIME=26.08
ID=io.github.bramble_apps.EchoesProStudio
ver=$1; bin=$2; repo=$3; out=$4
here=$(cd "$(dirname "$0")" && pwd)
d=$(mktemp -d)
trap 'rm -rf "$d"' EXIT
flatpak build-init "$d/app" "$ID" org.freedesktop.Platform org.freedesktop.Platform "$RUNTIME"
install -Dm755 "$bin" "$d/app/files/bin/bramble-studio"
install -Dm644 "$here/flatpak/$ID.desktop" "$d/app/files/share/applications/$ID.desktop"
mkdir -p "$d/app/files/share/metainfo"
sed -e "s/@VERSION@/$ver/" -e "s/@DATE@/$(date -u +%F)/" "$here/flatpak/$ID.metainfo.xml" > "$d/app/files/share/metainfo/$ID.metainfo.xml"
for s in 16 24 32 48 64 128 256 512; do
  f=crates/lg-app/data/icons/studio-$s.png
  [ -f "$f" ] && install -Dm644 "$f" "$d/app/files/share/icons/hicolor/${s}x$s/apps/$ID.png"
done
# (LV2 plug-ins load through lilv, which the runtime lacks: the build machine's, with serd, sord,
# sratom and zix, in /app/lib, where the app finds it)
lilv=$(ldconfig -p | awk '/liblilv-0.so.0 / && /x86-64/ {print $NF; exit}')
[ -n "$lilv" ] || { echo "liblilv-0.so.0 not installed (apt install liblilv-0-0)"; exit 1; }
mkdir -p "$d/app/files/lib"
for lib in "$lilv" $(ldd "$lilv" | awk '/lib(serd|sord|sratom|zix)-/ {print $3}'); do
  cp -L "$lib" "$d/app/files/lib/$(basename "$lib")"
done
mkdir -p "$d/app/files/share/mime/packages"
cat > "$d/app/files/share/mime/packages/$ID.xml" <<MIME
<?xml version="1.0" encoding="UTF-8"?>
<mime-info xmlns="http://www.freedesktop.org/standards/shared-mime-info">
  <mime-type type="application/x-logicx">
    <comment>Logic Pro project</comment>
    <glob pattern="*.logicx"/>
  </mime-type>
</mime-info>
MIME
flatpak build-finish "$d/app" --command=bramble-studio \
  --share=ipc --socket=wayland --socket=x11 --device=all \
  --socket=pulseaudio --share=network \
  --filesystem=xdg-music --filesystem=xdg-documents --filesystem=xdg-download \
  --filesystem=~/.config/bramble-studio:create --filesystem=~/.local/share/bramble-studio:create --filesystem=xdg-data/Trash \
  --filesystem=~/.lv2:ro --filesystem=~/.vst3:ro --filesystem=~/.clap:ro --filesystem=~/.ladspa:ro --filesystem=host-os:ro
sign=""
[ -n "${FLATPAK_GPG_KEY:-}" ] && sign="--gpg-sign=$FLATPAK_GPG_KEY --gpg-homedir=${FLATPAK_GPG_HOME:-$HOME/.gnupg}"
# shellcheck disable=SC2086
flatpak build-export $sign --subject="Echoes Pro Studio $ver" "$repo" "$d/app" stable
# shellcheck disable=SC2086
flatpak build-update-repo $sign --generate-static-deltas --prune --prune-depth=0 "$repo"
url=${FLATPAK_REPO_URL:-https://bramble-apps.github.io/echoes-pro-studio/repo}
keys=""
[ -n "${FLATPAK_GPG_KEY:-}" ] && keys="--gpg-keys=$here/deb/echoes-pro-studio.gpg"
# shellcheck disable=SC2086
flatpak build-bundle $sign $keys --repo-url="$url" --runtime-repo=https://dl.flathub.org/repo/flathub.flatpakrepo "$repo" "$out" "$ID" stable
ls -la "$out"
