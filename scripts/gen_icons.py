"""Generates UniRGB app icons (Nothing-style dot ring) into src-tauri/icons."""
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
# Outer ring of dots
n, R, r = 28, 300, 26
for i in range(n):
    a = -math.pi / 2 + i * 2 * math.pi / n
    x, y = cx + R * math.cos(a), cy + R * math.sin(a)
    col = (215, 25, 33, 255) if i == 0 else (245, 245, 245, 255)
    d.ellipse([x - r, y - r, x + r, y + r], fill=col)
# Inner ring, dimmer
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
img.save(os.path.join(out_dir, "icon.ico"), sizes=[(16, 16), (24, 24), (32, 32), (48, 48), (64, 64), (128, 128), (256, 256)])
print("icons written to", out_dir)
