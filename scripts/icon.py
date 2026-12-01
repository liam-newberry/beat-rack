#!/usr/bin/env python3
"""Draws the app icon (a step grid on a dark tile) into assets/icon.icns."""
import os, shutil, struct, subprocess, tempfile, zlib

N = 1024
BG_TOP, BG_BOTTOM = (46, 46, 52), (20, 20, 23)
OFF, ON = (70, 70, 78), [(255, 159, 10), (255, 69, 58), (100, 210, 255), (48, 209, 88)]
PATTERN = ["x...x...", "..x...x.", "x.x.x.x.", "...x..xx"]


def inside(x, y, x0, y0, x1, y1, r):
    """Coverage (0..1) of the pixel by a rounded rectangle."""
    dx = max(x0 + r - x, 0, x - (x1 - r))
    dy = max(y0 + r - y, 0, y - (y1 - r))
    if x < x0 or x > x1 or y < y0 or y > y1:
        return 0.0
    return max(0.0, min(1.0, r - (dx * dx + dy * dy) ** 0.5 + 0.5))


def pixel(x, y):
    tile = inside(x, y, 100, 100, 924, 924, 184)
    if tile == 0:
        return (0, 0, 0, 0)
    t = (y - 100) / 824
    color = [a + (b - a) * t for a, b in zip(BG_TOP, BG_BOTTOM)]
    col, row = int((x - 176) // 84), int((y - 296) // 112)
    if 0 <= col < 8 and 0 <= row < 4:
        x0, y0 = 176 + col * 84 + 8, 296 + row * 112 + 10
        a = inside(x, y, x0, y0, x0 + 68, y0 + 92, 18)
        on = ON[row] if PATTERN[row][col] == "x" else OFF
        color = [c + (o - c) * a for c, o in zip(color, on)]
    return (*(round(c) for c in color), round(255 * tile))


def png(path):
    rows = b"".join(b"\0" + b"".join(bytes(pixel(x + 0.5, y + 0.5)) for x in range(N)) for y in range(N))
    def chunk(kind, data):
        return struct.pack(">I", len(data)) + kind + data + struct.pack(">I", zlib.crc32(kind + data))
    with open(path, "wb") as f:
        f.write(b"\x89PNG\r\n\x1a\n" + chunk(b"IHDR", struct.pack(">IIBBBBB", N, N, 8, 6, 0, 0, 0)) + chunk(b"IDAT", zlib.compress(rows, 9)) + chunk(b"IEND", b""))


work = tempfile.mkdtemp()
full = os.path.join(work, "full.png")
png(full)
iconset = os.path.join(work, "icon.iconset")
os.mkdir(iconset)
for size in (16, 32, 128, 256, 512):
    for scale in (1, 2):
        name = f"icon_{size}x{size}{'@2x' if scale == 2 else ''}.png"
        subprocess.run(["sips", "-z", str(size * scale), str(size * scale), full, "--out", os.path.join(iconset, name)], check=True, stdout=subprocess.DEVNULL)
out = os.path.join(os.path.dirname(__file__), "..", "assets", "icon.icns")
subprocess.run(["iconutil", "-c", "icns", iconset, "-o", out], check=True)
shutil.rmtree(work)
print("Wrote", os.path.normpath(out))
