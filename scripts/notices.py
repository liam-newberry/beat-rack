"""Build auditable macOS notices from locked sources. No network during packaging."""
import hashlib
import json
from pathlib import Path
import re
import subprocess
import sys

ROOT = Path(__file__).resolve().parents[1]
DOCS = ROOT / "docs"
TARGET = "aarch64-apple-darwin"
CHECK = sys.argv[1:] == ["--check"]
meta = json.loads(subprocess.check_output([
    "cargo", "metadata", "--locked", "--offline", "--format-version", "1",
    "--filter-platform", TARGET
], cwd=ROOT))
nodes = {n["id"]: n for n in meta["resolve"]["nodes"]}
root = meta["resolve"]["root"]
pending, seen = [root], set()
while pending:
    i = pending.pop()
    if i in seen:
        continue
    seen.add(i)
    for dep in nodes[i]["deps"]:
        if any(kind["kind"] in (None, "build") for kind in dep["dep_kinds"]):
            pending.append(dep["pkg"])
packages = sorted((p for p in meta["packages"] if p["id"] in seen - {root}),
                  key=lambda p: (p["name"], p["version"]))
by_name = {p["name"]: Path(p["manifest_path"]).parent for p in packages}
texts = {}
index = []
reviewed = {"0BSD", "Apache-2.0", "BSD-2-Clause", "BSD-3-Clause", "GPL-2.0-only",
            "ISC", "LGPL-3.0", "LLVM-exception", "MIT", "OFL-1.1", "Ubuntu-font-1.0",
            "Unicode-3.0", "Unlicense", "Zlib"}


def add(label, body):
    body = "\n".join(line.rstrip() for line in body.strip().splitlines())
    if not body:
        raise ValueError("Empty notice " + label)
    texts.setdefault(body, []).append(label)


def include(label, path):
    add(label, path.read_text(encoding="utf-8-sig"))


for p in packages:
    name, version, lic = p["name"], p["version"], p["license"] or ""
    label = name + " " + version
    tokens = set(re.findall(r"[a-zA-Z0-9.-]+", lic)) - {"OR", "AND", "WITH"}
    if not tokens or tokens - reviewed or ("GPL-2.0-only" in tokens and name != "self_cell"):
        raise ValueError("Review new license for " + label + " " + lic)
    source = p["repository"] or p["homepage"] or "https://crates.io/crates/" + name
    index.append(f"| {name} | {version} | {lic} | {source} |")
    base = Path(p["manifest_path"]).parent
    files = sorted(f for f in base.rglob("*") if f.is_file() and
                   re.match(r"^(licen[sc]e|copying|notice[s]?|copyright|unlicense)([._-]|$)", f.name, re.I)
                   and f.suffix not in (".rs", ".py", ".c", ".h", ".sh"))
    for f in files:
        include(label + " / " + f.relative_to(base).as_posix(), f)
    # Some workspace crates ship without the workspace-level license file.
    if name.startswith("objc") or name.startswith(("dispatch", "block2")):
        include(label + " / MIT (Steven Sheldon)", DOCS / "licenses/objc2-MIT.txt")
        if name != "dispatch":
            include(label + " / workspace terms", DOCS / "licenses/objc2-context.md")
        if p["authors"]:
            add(label + " / Cargo credits", ", ".join(p["authors"]))
    elif name == "midly":
        include(label + " / Unlicense", DOCS / "licenses/midly-Unlicense.txt")
    elif not files and "Apache-2.0" not in tokens:
        raise ValueError("Missing license file for " + label)
    if "Apache-2.0" in tokens:
        include(label + " / Apache-2.0", by_name["cpal"] / "LICENSE")
    if name == "epaint_default_fonts":
        for f in sorted((base / "fonts").glob("*.txt")):
            include(label + " / fonts/" + f.name, f)
        add("Ubuntu-Light.ttf", "Copyright 2011 Canonical Ltd. Licensed under the Ubuntu Font Licence 1.0")
    if name == "mp3lame-sys":
        notices = set()
        for f in sorted((base / "lame-4.0").rglob("*")):
            if f.suffix in (".c", ".h"):
                for line in f.read_bytes().decode("latin1").splitlines():
                    if re.search(r"copyright.*[0-9]{4}", line, re.I):
                        notices.add(line.strip(" /*\t"))
        add("LAME native sources / copyright lines", "\n".join(sorted(notices)))

intro = """# Beat Rack third-party software

The app is GPL-3.0-or-later. This inventory covers normal and build dependencies
for Apple silicon macOS. Build tools may be absent from the final binary.
See Third-party notices.txt for the grouped texts and attribution.
When offered a choice including Apache-2.0 we select Apache-2.0. Additional
mandatory terms remain applicable. In particular self_cell uses Apache-2.0.

MP3 export uses LAME (https://lame.sourceforge.io) via mp3lame-encoder and
mp3lame-sys under LGPLv3. The native sources include v2-or-later terms.
The original notices and library license texts are preserved below in the
companion notices file. See REBUILD.md for the corresponding source and relinking.

| Library | Version | License | Source |
|---|---|---|---|
"""
table = intro + "\n".join(index) + "\n"
full = "Beat Rack • notices grouped by identical text\n\n" + "\n".join(
    "========================================\n" + "\n".join(names) + "\n\n" + body + "\n"
    for body, names in texts.items())
for marker in ["John Slegers", "GNU LESSER GENERAL PUBLIC LICENSE",
               "GNU LIBRARY GENERAL PUBLIC LICENSE", "UBUNTU FONT LICENCE",
               "Apache License", "Bitstream", "Patrick Reisert", "UNICODE LICENSE"]:
    if marker.lower() not in full.lower():
        raise ValueError("Missing notice " + marker)
assets = ROOT / "assets/kits"
manifest = "".join(hashlib.sha256(f.read_bytes()).hexdigest() + "  " +
                   f.relative_to(assets).as_posix() + "\n"
                   for f in sorted(assets.rglob("*")) if f.suffix.lower() == ".wav")
if "tr808-fischer" in manifest:
    raise ValueError("Retired recordings must stay out of releases")
for path, data in [(DOCS / "THIRD_PARTY.md", table), (DOCS / "NOTICES.txt", full),
                   (assets / "SHA256SUMS", manifest)]:
    if CHECK:
        if not path.exists() or path.read_text() != data:
            raise SystemExit(f"{path.name} differs. Review sources and regenerate notices.")
    else:
        path.write_text(data)
print(f"Checked {len(packages)} dependencies, {len(texts)} notice groups and {manifest.count(chr(10))} recordings")
