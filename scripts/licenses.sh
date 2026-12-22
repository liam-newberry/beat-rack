#!/bin/sh
# Writes docs/THIRD_PARTY.md: every library built into the app, its version, license and source.
set -e
cd "$(dirname "$0")/.."
tmp=$(mktemp docs/.notices.XXXXXX)
trap 'rm -f "$tmp"' EXIT
cargo metadata --locked --format-version 1 --filter-platform aarch64-apple-darwin | python3 -c '
import json, sys
m = json.load(sys.stdin)
nodes = {n["id"]: n for n in m["resolve"]["nodes"]}
root = m["resolve"]["root"]
seen, stack = set(), [root]
while stack:  # what the app links: normal and build dependencies, not dev ones
    i = stack.pop()
    if i in seen:
        continue
    seen.add(i)
    for d in nodes[i]["deps"]:
        if any(k["kind"] in (None, "build") for k in d["dep_kinds"]):
            stack.append(d["pkg"])
pkgs = sorted((p for p in m["packages"] if p["id"] in seen - {root}), key=lambda p: p["name"])
print("# Third-party software\n")
print("Beat Rack is built with the libraries below, each under its own license. Recorded drum")
print("samples are listed in assets/kits/CREDITS.md.\n")
print("Beat Rack itself is free software under the GNU GPL, version 3 or later (see LICENSE).")
print("MP3 export uses LAME (mp3lame-sys) under the GNU LGPL; its source is at")
print("https://lame.sourceforge.io, and Beat Rack\u2019s own source lets you rebuild it against any LAME.\n")
print("| Library | Version | License | Source |")
print("|---|---|---|---|")
for p in pkgs:
    src = p.get("repository") or p.get("homepage") or ""
    name, version, lic = p["name"], p["version"], p.get("license") or "see source"
    print(f"| {name} | {version} | {lic} | {src} |")
' > "$tmp"
chmod 644 "$tmp"
mv "$tmp" docs/THIRD_PARTY.md
echo "Wrote docs/THIRD_PARTY.md"
