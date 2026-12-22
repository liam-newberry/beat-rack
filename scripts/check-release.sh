#!/bin/sh
# Validate locally without publishing, signing or touching the installed app.
set -eu
cd "$(dirname "$0")/.."
cargo fmt --check
cargo clippy --locked --all-targets -- -D warnings
./scripts/licenses.sh --check
cargo test --locked --release
cargo build --locked --release
app="target/Beat Rack.app"
./scripts/make-app.sh target/release/beat-rack "$app"
plutil -lint "$app/Contents/Info.plist"
test -x "$app/Contents/MacOS/Beat Rack"
test -s "$app/Contents/Resources/icon.icns"
cmp target/release/beat-rack "$app/Contents/MacOS/Beat Rack"
cmp docs/NOTICES.txt "$app/Contents/Resources/Legal/Third-party notices.txt"
cmp docs/PRIVACY.md "$app/Contents/Resources/Legal/PRIVACY.md"
test -s "$app/Contents/Resources/Legal/Rust library.html"
echo "Verified $app"
