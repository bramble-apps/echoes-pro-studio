#!/bin/sh
# Echoes Pro Studio as a Debian/Ubuntu package: deb.sh <version> <bramble-studio binary> <out.deb>
#
# Double-click it (App Center / Software Install) and Echoes Pro Studio is in the app menu. The
# package also brings Echoes' apt repository and Bramble Apps' public key
# (/etc/apt/sources.list.d/echoes-pro-studio.sources, /usr/share/keyrings/echoes-pro-studio.gpg), so
# every later release comes through Software Updater / apt upgrade with nothing to type. The
# repository is the GitHub release tagged "apt" (apt_publish.sh); the key is
# tool/packaging/deb/echoes-pro-studio.gpg, the same as Bramble Office's (its private half only in the
# APT_SIGNING_KEY secret). Run from the repository's root. (ECHOES_APT_URI points elsewhere, for tests.)
set -eu
ver=$1; bin=$2; out=$3
here=$(cd "$(dirname "$0")" && pwd)
id=echoes-pro-studio
root=$(mktemp -d)/pkg
mkdir -p "$root/DEBIAN" "$root/usr/bin" "$root/usr/share/applications" "$root/usr/share/doc/$id" \
  "$root/etc/apt/sources.list.d" "$root/usr/share/keyrings"
install -m755 "$bin" "$root/usr/bin/bramble-studio"
for s in 16 24 32 48 64 128 256 512 1024; do
  f=crates/lg-app/data/icons/studio-$s.png
  [ -f "$f" ] && install -D -m644 "$f" "$root/usr/share/icons/hicolor/${s}x$s/apps/$id.png"
done
cat > "$root/usr/share/applications/$id.desktop" <<DESK
[Desktop Entry]
Type=Application
Name=Echoes Pro Studio
GenericName=Music production
Comment=Opens your Logic Pro and GarageBand projects
Exec=bramble-studio %F
Icon=$id
Terminal=false
Categories=AudioVideo;Audio;Midi;Sequencer;Music;
MimeType=application/x-logicx;
StartupWMClass=bramble-studio
DESK
install -m644 "$here/deb/$id.gpg" "$root/usr/share/keyrings/$id.gpg"
cat > "$root/etc/apt/sources.list.d/$id.sources" <<SRC
# Echoes Pro Studio: updates from its GitHub releases.
# Added by the echoes-pro-studio package; purging the package (apt purge) removes it.
Types: deb
URIs: ${ECHOES_APT_URI:-https://github.com/bramble-apps/echoes-pro-studio/releases/download/apt/}
Suites: ./
Signed-By: /usr/share/keyrings/$id.gpg
SRC
cp LICENSE "$root/usr/share/doc/$id/copyright"
size=$(du -sk "$root" | cut -f1)
# (the newest C library the program asks for: 2.35 when built on Ubuntu 22.04, as the release is)
glibc=$(objdump -T "$root/usr/bin/bramble-studio" | grep -o 'GLIBC_[0-9.]*' | sed 's/GLIBC_//' | sort -uV | tail -1)
cat > "$root/DEBIAN/control" <<CTL
Package: $id
Version: $ver
Architecture: amd64
Maintainer: Bramble Apps <180196315+StephanRD@users.noreply.github.com>
Installed-Size: $size
Section: sound
Priority: optional
Homepage: https://github.com/bramble-apps/echoes-pro-studio
Depends: libc6 (>= $glibc), libgcc-s1, libasound2t64 | libasound2, libxkbcommon0, libxkbcommon-x11-0, libwayland-client0, libwayland-cursor0, libwayland-egl1, libx11-6, libxcursor1, libxrandr2, libxi6, libvulkan1 | libegl1
Recommends: mesa-vulkan-drivers | libegl-mesa0
Suggests: pipewire-jack | jackd2
Description: Music production that opens Logic Pro and GarageBand projects
 Echoes Pro Studio records, arranges and mixes music, with software
 instruments, effects and VST3, CLAP and LV2 plug-ins, and opens and saves
 Logic Pro (.logicx) and GarageBand projects. Installing this package also
 sets up the Echoes apt repository, so new versions arrive with system
 updates. Its sound library is downloaded on first launch, when asked.
CTL
echo "/etc/apt/sources.list.d/$id.sources" > "$root/DEBIAN/conffiles"
dpkg-deb --root-owner-group --build -Zxz "$root" "$out"
