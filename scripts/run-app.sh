#!/bin/sh
# Cargo's runner (.cargo/config.toml). `cargo run` starts the app from inside a Beat Rack.app
# beside the build, so macOS shows it as Beat Rack, with its icon, instead of "beat-rack".
# Test programs and anything else run as they are.
BIN=$1
shift
if [ "$(basename "$BIN")" != beat-rack ]; then
  exec "$BIN" "$@"
fi
APP="$(dirname "$BIN")/Beat Rack.app"
"$(dirname "$0")/make-app.sh" "$BIN" "$APP" || exit
exec "$APP/Contents/MacOS/Beat Rack" "$@"
