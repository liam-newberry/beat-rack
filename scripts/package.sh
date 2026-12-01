#!/bin/sh
# Builds a disk image to install from: drag Beat Rack onto Applications.
#
# Signed and notarized when these are set (otherwise unsigned, and on another Mac it has to be
# allowed in System Settings → Privacy & Security):
#   DEVELOPER_ID    the signing identity, e.g. "Developer ID Application: Your Name (TEAMID)"
#                   (`security find-identity -v -p codesigning` lists yours)
#   NOTARY_PROFILE  a notarytool keychain profile, made once with
#                   `xcrun notarytool store-credentials <name> --apple-id <you> --team-id <TEAMID>`
set -e
cd "$(dirname "$0")/.."
./scripts/bundle.sh
APP="target/Beat Rack.app"
VERSION=$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -1)
if [ -n "$DEVELOPER_ID" ]; then
  xattr -cr "$APP" # codesign refuses Finder info and other extended attributes
  codesign --force --timestamp --options runtime --entitlements scripts/entitlements.plist \
    --sign "$DEVELOPER_ID" "$APP"
  codesign --verify --strict --verbose=2 "$APP"
fi
STAGE=$(mktemp -d)
trap 'rm -rf "$STAGE"' EXIT
cp -R "$APP" "$STAGE/"
ln -s /Applications "$STAGE/Applications"
cp docs/GUIDE.md "$STAGE/User Guide.md"
cp docs/THIRD_PARTY.md "$STAGE/Third-Party Licenses.md"
cp LICENSE "$STAGE/License (GPL-3.0).txt"
DMG="target/Beat Rack $VERSION.dmg"
rm -f "$DMG"
hdiutil create -quiet -volname "Beat Rack" -srcfolder "$STAGE" -format UDZO "$DMG"
if [ -n "$DEVELOPER_ID" ]; then
  codesign --timestamp --sign "$DEVELOPER_ID" "$DMG"
  if [ -n "$NOTARY_PROFILE" ]; then
    xcrun notarytool submit "$DMG" --keychain-profile "$NOTARY_PROFILE" --wait
    xcrun stapler staple "$DMG"
    spctl --assess --type open --context context:primary-signature --verbose "$DMG"
  fi
fi
echo "Built $DMG"
