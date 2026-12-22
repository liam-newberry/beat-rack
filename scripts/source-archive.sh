#!/bin/sh
# Include exact sources and build scripts without exporting local project files.
set -eu
cd "$(dirname "$0")/.."
git diff --quiet HEAD -- || { echo "Commit source changes before packaging" >&2; exit 1; }
version=$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -1)
name="Beat-Rack-$version-source"
mkdir -p target
tmp=$(mktemp -d target/source.XXXXXX)
trap 'rm -rf "$tmp"' EXIT
dir="$tmp/$name"
mkdir "$dir"
git archive HEAD > "$tmp/files.tar"
tar -xf "$tmp/files.tar" -C "$dir"
cargo vendor --locked --versioned-dirs "$dir/vendor" > "$tmp/vendor.cfg"
sed 's|^directory = .*|directory = "vendor"|' "$tmp/vendor.cfg" >> "$dir/.cargo/config.toml"
{ git rev-parse HEAD; rustc -Vv; cargo -V; xcrun --show-sdk-version; } > "$dir/BUILD-INFO.txt"
(cd "$dir" && cargo metadata --format-version 1 --locked --offline --filter-platform aarch64-apple-darwin >/dev/null && ./scripts/licenses.sh --check)
COPYFILE_DISABLE=1 tar -czf "$tmp/source.tar.gz" -C "$tmp" "$name"
mv "$tmp/source.tar.gz" "target/$name.tar.gz"
echo "Built target/$name.tar.gz"
