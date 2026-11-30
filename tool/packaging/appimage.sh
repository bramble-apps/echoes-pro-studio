#!/bin/sh
# Echoes Pro Studio as an AppImage: appimage.sh <binary> <out.AppImage>   (needs appimagetool in $APPIMAGETOOL)
# Bundles the small libraries a minimal system may lack (keyboard layouts, X11 cursors); graphics drivers,
# X11, Wayland, ALSA and the C library come from the system.
set -eu
bin=$1; out=$2; id=echoes-pro-studio; name="Echoes Pro Studio"
icon=crates/lg-app/data/icons/studio-256.png
dir=$(mktemp -d)/EchoesProStudio.AppDir
mkdir -p "$dir/usr/bin" "$dir/usr/lib" "$dir/usr/share/applications" "$dir/usr/share/icons/hicolor/256x256/apps"
install -m755 "$bin" "$dir/usr/bin/bramble-studio"
cp "$icon" "$dir/$id.png"
cp "$icon" "$dir/usr/share/icons/hicolor/256x256/apps/$id.png"
cat > "$dir/$id.desktop" <<DESK
[Desktop Entry]
Type=Application
Name=$name
GenericName=Music production
Comment=Opens your Logic Pro and GarageBand projects
Exec=bramble-studio %F
Icon=$id
Terminal=false
Categories=AudioVideo;Audio;Midi;Sequencer;Music;
MimeType=application/x-logicx;
StartupWMClass=bramble-studio
DESK
cp "$dir/$id.desktop" "$dir/usr/share/applications/"
for lib in libxkbcommon.so.0 libxkbcommon-x11.so.0 libXcursor.so.1 libXrandr.so.2 libXi.so.6 libXrender.so.1 libXfixes.so.3 libwayland-cursor.so.0; do
  path=$(ldconfig -p | awk -v l="$lib" '$1 == l && /x86-64/ {print $NF; exit}')
  [ -n "$path" ] && cp -L "$path" "$dir/usr/lib/$lib"
done
cat > "$dir/AppRun" <<'RUN'
#!/bin/sh
HERE=$(dirname "$(readlink -f "$0")")
export LD_LIBRARY_PATH="$HERE/usr/lib${LD_LIBRARY_PATH:+:$LD_LIBRARY_PATH}"
exec "$HERE/usr/bin/bramble-studio" "$@"
RUN
chmod +x "$dir/AppRun"
ARCH=x86_64 "${APPIMAGETOOL:-appimagetool}" "$dir" "$out"
