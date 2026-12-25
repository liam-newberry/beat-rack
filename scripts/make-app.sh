#!/bin/sh
# Wraps a built program in a macOS app bundle: make-app.sh <program> <Beat Rack.app>.
# macOS takes the app's name and icon from here (the Dock, menu bar, Activity Monitor).
set -e
cd "$(dirname "$0")/.."
BIN=$1
APP=$2
mkdir -p "$APP/Contents/MacOS" "$APP/Contents/Resources"
LEGAL="$APP/Contents/Resources/Legal"
mkdir -p "$LEGAL"
cp LICENSE "$LEGAL/GPL-3.0.txt"
cp docs/NOTICES.txt "$LEGAL/Third-party notices.txt"
cp docs/THIRD_PARTY.md docs/PRIVACY.md docs/REBUILD.md "$LEGAL/"
cp assets/kits/CREDITS.md "$LEGAL/Sample Credits.md"
cp assets/kits/sonic-pi/CREDITS.md "$LEGAL/Sonic Pi Credits.md"
cp assets/kits/upright-piano-kw/LICENSE "$LEGAL/CC0.txt"
cp "$(rustc --print sysroot)/share/doc/rust/COPYRIGHT-library.html" "$LEGAL/Rust library.html"
cp assets/icon.icns "$APP/Contents/Resources/icon.icns"
# A fresh file each time: macOS caches a program's signature by file, and overwriting one it has
# already run in place gets the next launch killed ("Code Signature Invalid").
rm -f "$APP/Contents/MacOS/Beat Rack"
cp "$BIN" "$APP/Contents/MacOS/Beat Rack"
VERSION=$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -1)
DISPLAY_NAME="Beat Rack"
BASE=${VERSION%%-*}
BUILD="$BASE"
case "$VERSION" in
  *-beta.*) DISPLAY_NAME="Beat Rack Beta"; BUILD=${VERSION##*.} ;;
esac
cat > "$APP/Contents/Info.plist" <<PLIST
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0"><dict>
  <key>CFBundleName</key><string>Beat Rack</string>
  <key>CFBundleDisplayName</key><string>$DISPLAY_NAME</string>
  <key>CFBundleIdentifier</key><string>com.writingforrights.beatrack</string>
  <key>CFBundleExecutable</key><string>Beat Rack</string>
  <key>CFBundlePackageType</key><string>APPL</string>
  <key>CFBundleIconFile</key><string>icon</string>
  <key>CFBundleShortVersionString</key><string>$BASE</string>
  <key>CFBundleVersion</key><string>$BUILD</string>
  <key>BeatRackVersion</key><string>$VERSION</string>
  <key>NSHighResolutionCapable</key><true/>
  <key>LSMinimumSystemVersion</key><string>11.0</string>
  <key>NSMicrophoneUsageDescription</key><string>Beat Rack records audio from your input when you arm it and press Record.</string>
</dict></plist>
PLIST
