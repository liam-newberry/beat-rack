#!/bin/sh
# Builds a disk image to install from: drag Beat Rack onto Applications. The app isn't signed or
# notarized, so on another Mac it has to be allowed in System Settings → Privacy & Security.
set -e
cd "$(dirname "$0")/.."
./scripts/bundle.sh
VERSION=$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -1)
STAGE=$(mktemp -d)
trap 'rm -rf "$STAGE"' EXIT
cp -R "target/Beat Rack.app" "$STAGE/"
ln -s /Applications "$STAGE/Applications"
cp docs/GUIDE.md "$STAGE/User Guide.md"
DMG="target/Beat Rack $VERSION.dmg"
rm -f "$DMG"
hdiutil create -quiet -volname "Beat Rack" -srcfolder "$STAGE" -format UDZO "$DMG"
echo "Built $DMG"
