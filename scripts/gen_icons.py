"""Generates UniRGB app icons (src-tauri/icons) and Nothing OS NSIS installer bitmaps (src-tauri/nsis)."""
import math
import os
import sys

from PIL import Image, ImageDraw

out_dir = sys.argv[1]
os.makedirs(out_dir, exist_ok=True)

S = 1024
img = Image.new("RGBA", (S, S), (0, 0, 0, 0))
d = ImageDraw.Draw(img)
d.rounded_rectangle([40, 40, S - 40, S - 40], radius=230, fill=(10, 10, 10, 255))

cx = cy = S / 2
n, R, r = 28, 300, 26
for i in range(n):
    a = -math.pi / 2 + i * 2 * math.pi / n
    x, y = cx + R * math.cos(a), cy + R * math.sin(a)
    col = (215, 25, 33, 255) if i == 0 else (245, 245, 245, 255)
    d.ellipse([x - r, y - r, x + r, y + r], fill=col)

n2, R2, r2 = 16, 170, 22
for i in range(n2):
    a = -math.pi / 2 + i * 2 * math.pi / n2
    x, y = cx + R2 * math.cos(a), cy + R2 * math.sin(a)
    d.ellipse([x - r2, y - r2, x + r2, y + r2], fill=(120, 120, 120, 255))
d.ellipse([cx - 34, cy - 34, cx + 34, cy + 34], fill=(245, 245, 245, 255))


def save(size, name):
    img.resize((size, size), Image.LANCZOS).save(os.path.join(out_dir, name))


save(32, "32x32.png")
save(128, "128x128.png")
save(256, "128x128@2x.png")
save(512, "icon.png")
img.save(
    os.path.join(out_dir, "icon.ico"),
    sizes=[(16, 16), (24, 24), (32, 32), (48, 48), (64, 64), (128, 128), (256, 256)],
)

# --- Nothing OS 5x7 dot-matrix glyphs for NSIS bitmaps ---
GLYPHS = {
    "U": ["10001", "10001", "10001", "10001", "10001", "10001", "01110"],
    "N": ["10001", "11001", "10101", "10101", "10011", "10001", "10001"],
    "I": ["01110", "00100", "00100", "00100", "00100", "00100", "01110"],
    ".": ["000", "000", "000", "010", "000", "000", "000"],
    "R": ["11110", "10001", "10001", "11110", "10100", "10010", "10001"],
    "G": ["01110", "10001", "10000", "10111", "10001", "10001", "01110"],
    "B": ["11110", "10001", "10001", "11110", "10001", "10001", "11110"],
}


def draw_wordmark(draw, ox, oy, step=3, dot_r=1.0):
    cur = 0
    for ch in "UNI.RGB":
        rows = GLYPHS[ch]
        for y, row in enumerate(rows):
            for x, bit in enumerate(row):
                if bit == "1":
                    px = ox + (cur + x) * step
                    py = oy + y * step
                    color = (215, 25, 33) if ch == "." else (242, 242, 242)
                    draw.ellipse([px - dot_r, py - dot_r, px + dot_r, py + dot_r], fill=color)
        cur += len(rows[0]) + 2


nsis_dir = os.path.join(os.path.dirname(out_dir.rstrip("/")), "nsis")
os.makedirs(nsis_dir, exist_ok=True)

# Sidebar: 164 x 314, 24-bit RGB BMP
side = Image.new("RGB", (164, 314), (8, 8, 8))
sd = ImageDraw.Draw(side)
for gy in range(16, 304, 14):
    for gx in range(16, 152, 14):
        sd.point((gx, gy), fill=(28, 28, 28))

draw_wordmark(sd, 22, 26, step=3, dot_r=1.1)

scx, scy = 82, 168
for i in range(24):
    a = -math.pi / 2 + i * 2 * math.pi / 24
    x, y = scx + 46 * math.cos(a), scy + 46 * math.sin(a)
    col = (215, 25, 33) if i == 0 else (235, 235, 235) if i < 16 else (60, 60, 60)
    sd.ellipse([x - 3.2, y - 3.2, x + 3.2, y + 3.2], fill=col)
for i in range(12):
    a = -math.pi / 2 + i * 2 * math.pi / 12
    x, y = scx + 25 * math.cos(a), scy + 25 * math.sin(a)
    sd.ellipse([x - 2.2, y - 2.2, x + 2.2, y + 2.2], fill=(110, 110, 110))
sd.ellipse([scx - 4, scy - 4, scx + 4, scy + 4], fill=(242, 242, 242))
sd.line([(163, 0), (163, 313)], fill=(38, 38, 38))
side.save(os.path.join(nsis_dir, "sidebar.bmp"), format="BMP")

# Header: 150 x 57, 24-bit RGB BMP
hdr = Image.new("RGB", (150, 57), (10, 10, 10))
hd = ImageDraw.Draw(hdr)
draw_wordmark(hd, 18, 20, step=2.6, dot_r=0.95)
hd.line([(0, 56), (149, 56)], fill=(38, 38, 38))
hdr.save(os.path.join(nsis_dir, "header.bmp"), format="BMP")

print("icons written to", out_dir, "and nsis bitmaps to", nsis_dir)
