#!/bin/sh
# Validate locally without publishing, signing or touching the installed app.
set -eu
cd "$(dirname "$0")/.."
cargo fmt --check
cargo clippy --locked --all-targets -- -D warnings
cargo test --locked --release
cargo build --locked --release
app="target/Beat Rack.app"
./scripts/make-app.sh target/release/beat-rack "$app"
plutil -lint "$app/Contents/Info.plist"
test -x "$app/Contents/MacOS/Beat Rack"
test -s "$app/Contents/Resources/icon.icns"
cmp target/release/beat-rack "$app/Contents/MacOS/Beat Rack"
echo "Verified $app"
