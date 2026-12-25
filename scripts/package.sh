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
if [ -n "$NOTARY_PROFILE" ] && [ -z "$DEVELOPER_ID" ]; then
  echo "Set DEVELOPER_ID before requesting notarization." >&2
  exit 1
fi
./scripts/bundle.sh
./scripts/licenses.sh --check
APP="target/Beat Rack.app"
VERSION=$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -1)
if [ -n "$DEVELOPER_ID" ]; then
  xattr -cr "$APP" # codesign refuses Finder info and other extended attributes
  codesign --force --timestamp --options runtime --entitlements scripts/entitlements.plist \
    --sign "$DEVELOPER_ID" "$APP"
  codesign --verify --strict --verbose=2 "$APP"
fi
WORK=$(mktemp -d target/package.XXXXXX)
trap 'rm -rf "$WORK"' EXIT
STAGE="$WORK/installer"
mkdir "$STAGE"
cp -R "$APP" "$STAGE/"
ln -s /Applications "$STAGE/Applications"
mkdir "$STAGE/.background"
cp assets/install-background.png "$STAGE/.background/background.png"
DMG="$WORK/Beat Rack.dmg"
DEST="target/Beat Rack $VERSION.dmg"
if [ -z "$DEVELOPER_ID" ]; then
  DEST="target/Beat Rack $VERSION - unsigned.dmg"
fi
# Finder stores the window's layout in the image, so lay it out in a writable copy first.
VOLUME="Beat Rack $VERSION"
if [ -e "/Volumes/$VOLUME" ]; then
  echo "Eject \"$VOLUME\" first." >&2
  exit 1
fi
hdiutil create -quiet -volname "$VOLUME" -srcfolder "$STAGE" -fs HFS+ -format UDRW "$WORK/layout.dmg"
hdiutil attach -quiet -noautoopen "$WORK/layout.dmg"
trap 'hdiutil detach -quiet -force "/Volumes/$VOLUME" 2>/dev/null || true; rm -rf "$WORK"' EXIT
osascript - "$VOLUME" <<'LAYOUT'
on run argv
  tell application "Finder" to tell disk (item 1 of argv)
    open
    set w to container window
    set current view of w to icon view
    set toolbar visible of w to false
    set statusbar visible of w to false
    set bounds of w to {200, 140, 860, 612}
    set o to icon view options of w
    set arrangement of o to not arranged
    set icon size of o to 128
    set text size of o to 13
    set background picture of o to file ".background:background.png"
    set position of item "Beat Rack.app" to {170, 205}
    set position of item "Applications" to {490, 205}
    update without registering applications
    delay 2
    close
  end tell
end run
LAYOUT
sync
[ -s "/Volumes/$VOLUME/.DS_Store" ] || { echo "Finder did not save the window layout" >&2; exit 1; }
hdiutil detach -quiet "/Volumes/$VOLUME"
hdiutil convert -quiet "$WORK/layout.dmg" -format UDZO -o "$DMG"
if [ -n "$DEVELOPER_ID" ]; then
  codesign --timestamp --sign "$DEVELOPER_ID" "$DMG"
  if [ -n "$NOTARY_PROFILE" ]; then
    xcrun notarytool submit "$DMG" --keychain-profile "$NOTARY_PROFILE" --wait
    xcrun stapler staple "$DMG"
    spctl --assess --type open --context context:primary-signature --verbose "$DMG"
  fi
fi
hdiutil verify "$DMG"
mv -f "$DMG" "$DEST"
echo "Built $DEST"
