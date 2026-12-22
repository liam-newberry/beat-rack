#!/bin/sh
# Builds target/Beat Rack.app so the app can be opened from Finder (and targeted by macOS automation).
set -e
cd "$(dirname "$0")/.."
cargo build --release --locked
APP="target/Beat Rack.app"
rm -rf "$APP"
./scripts/make-app.sh target/release/beat-rack "$APP"
echo "Built $APP"
