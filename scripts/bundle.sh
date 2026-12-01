#!/bin/sh
# Builds target/Beat Rack.app so the app can be opened from Finder (and targeted by macOS automation).
set -e
cd "$(dirname "$0")/.."
cargo build --release
APP="target/Beat Rack.app"
rm -rf "$APP"
mkdir -p "$APP/Contents/MacOS" "$APP/Contents/Resources"
cp assets/icon.icns "$APP/Contents/Resources/icon.icns"
cp target/release/beat-rack "$APP/Contents/MacOS/beat-rack"
VERSION=$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -1)
cat > "$APP/Contents/Info.plist" <<PLIST
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0"><dict>
  <key>CFBundleName</key><string>Beat Rack</string>
  <key>CFBundleIdentifier</key><string>com.writingforrights.beatrack</string>
  <key>CFBundleExecutable</key><string>beat-rack</string>
  <key>CFBundlePackageType</key><string>APPL</string>
  <key>CFBundleIconFile</key><string>icon</string>
  <key>CFBundleShortVersionString</key><string>$VERSION</string>
  <key>CFBundleVersion</key><string>$VERSION</string>
  <key>NSHighResolutionCapable</key><true/>
  <key>NSMicrophoneUsageDescription</key><string>Beat Rack records audio from your input when you arm it and press Record.</string>
</dict></plist>
PLIST
echo "Built $APP"
