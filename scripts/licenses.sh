#!/bin/sh
# Writes docs/THIRD_PARTY.md: every library built into the app, its version, license and source.
set -e
cd "$(dirname "$0")/.."
cargo metadata --format-version 1 --filter-platform aarch64-apple-darwin | python3 -c '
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
print("MP3 export uses LAME (mp3lame-sys), licensed under the GNU LGPL. Its source is at")
print("https://lame.sourceforge.io; contact the publisher for the object files needed to relink")
print("Beat Rack against a modified LAME.\n")
print("| Library | Version | License | Source |")
print("|---|---|---|---|")
for p in pkgs:
    src = p.get("repository") or p.get("homepage") or ""
    name, version, lic = p["name"], p["version"], p.get("license") or "see source"
    print(f"| {name} | {version} | {lic} | {src} |")
' > docs/THIRD_PARTY.md
echo "Wrote docs/THIRD_PARTY.md"
