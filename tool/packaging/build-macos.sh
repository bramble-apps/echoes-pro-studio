#!/bin/bash
# Builds "Echoes Pro Studio.app" (dist/) from the release binary, signed ad hoc (no notarization).
#   tool/packaging/build-macos.sh        (CARGO_BUILD_TARGET=aarch64-apple-darwin for Apple silicon)
set -euo pipefail
cd "$(dirname "$0")/../.."
VERSION="$(grep -m1 '^version' crates/lg-app/Cargo.toml | cut -d'"' -f2)"
cargo build --release -p lg-app --bin bramble-studio
APP="dist/Echoes Pro Studio.app"
rm -rf "$APP"
mkdir -p "$APP/Contents/MacOS" "$APP/Contents/Resources"
install -m755 "target/${CARGO_BUILD_TARGET:+$CARGO_BUILD_TARGET/}release/bramble-studio" "$APP/Contents/MacOS/Echoes Pro Studio"
strip "$APP/Contents/MacOS/Echoes Pro Studio" || true
SET=target/EchoesProStudio.iconset
rm -rf "$SET"; mkdir -p "$SET"
for s in 16 32 128 256; do
  sips -z "$s" "$s" crates/lg-app/data/icons/studio-1024.png --out "$SET/icon_${s}x${s}.png" >/dev/null
  sips -z $((s * 2)) $((s * 2)) crates/lg-app/data/icons/studio-1024.png --out "$SET/icon_${s}x${s}@2x.png" >/dev/null
done
sips -z 512 512 crates/lg-app/data/icons/studio-1024.png --out "$SET/icon_512x512.png" >/dev/null
cp crates/lg-app/data/icons/studio-1024.png "$SET/icon_512x512@2x.png"
iconutil -c icns "$SET" -o "$APP/Contents/Resources/EchoesProStudio.icns"
cat > "$APP/Contents/Info.plist" <<PLIST
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0"><dict>
  <key>CFBundleName</key><string>Echoes Pro Studio</string>
  <key>CFBundleDisplayName</key><string>Echoes Pro Studio</string>
  <key>CFBundleIdentifier</key><string>io.github.bramble_apps.EchoesProStudio</string>
  <key>CFBundleExecutable</key><string>Echoes Pro Studio</string>
  <key>CFBundleIconFile</key><string>EchoesProStudio</string>
  <key>CFBundlePackageType</key><string>APPL</string>
  <key>CFBundleShortVersionString</key><string>$VERSION</string>
  <key>CFBundleVersion</key><string>$VERSION</string>
  <key>LSMinimumSystemVersion</key><string>${MACOSX_DEPLOYMENT_TARGET:-11.0}</string>
  <key>LSApplicationCategoryType</key><string>public.app-category.music</string>
  <key>NSHighResolutionCapable</key><true/>
  <key>NSMicrophoneUsageDescription</key><string>Echoes Pro Studio records audio from your input device.</string>
</dict></plist>
PLIST
codesign --force --deep -s - "$APP"
