#!/usr/bin/env python3
"""Menyiapkan aset biner yang tidak disimpan di repo: font Rajdhani dan ikon launcher.

- Font diunduh dari repo google/fonts pada commit yang dipatok (lisensi OFL 1.1).
- Ikon dibuat prosedural dengan Pillow untuk semua kepadatan layar.
Berkas yang sudah ada tidak ditimpa. Jalankan dari akar repo:

    python3 scripts/prepare-assets.py
"""

import math
import os
import sys
import urllib.request

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
FONT_COMMIT = "d50d12f162efc7bde4ce60f64b03949c56c9f317"
FONT_BASE = f"https://raw.githubusercontent.com/google/fonts/{FONT_COMMIT}/ofl/rajdhani/"
FONT_FILES = ["Rajdhani-Bold.ttf", "Rajdhani-SemiBold.ttf", "OFL.txt"]

DENSITIES = {
    "mdpi": 48,
    "hdpi": 72,
    "xhdpi": 96,
    "xxhdpi": 144,
    "xxxhdpi": 192,
}


def fetch_fonts():
    target = os.path.join(ROOT, "assets", "fonts")
    os.makedirs(target, exist_ok=True)
    for name in FONT_FILES:
        local_name = "OFL-Rajdhani.txt" if name == "OFL.txt" else name
        path = os.path.join(target, local_name)
        if os.path.exists(path) and os.path.getsize(path) > 0:
            continue
        url = FONT_BASE + name
        print(f"mengunduh {url}")
        with urllib.request.urlopen(url, timeout=60) as res:
            data = res.read()
        with open(path, "wb") as out:
            out.write(data)


def render_icon(size):
    from PIL import Image, ImageChops, ImageDraw, ImageFilter

    s = size * 4
    img = Image.new("RGB", (s, s), (6, 9, 24))
    px = img.load()
    # Latar gradasi biru tua dengan pendar di tengah.
    for y in range(s):
        for x in range(s):
            dx = (x - s * 0.5) / (s * 0.5)
            dy = (y - s * 0.5) / (s * 0.5)
            d = math.sqrt(dx * dx + dy * dy)
            glow = max(0.0, 1.0 - d) ** 2
            r = int(6 + 10 * glow + 8 * (y / s))
            g = int(9 + 26 * glow + 10 * (y / s))
            b = int(24 + 56 * glow + 18 * (y / s))
            px[x, y] = (min(r, 255), min(g, 255), min(b, 255))

    glow = Image.new("RGB", (s, s), (0, 0, 0))
    gd = ImageDraw.Draw(glow)
    shapes = Image.new("RGB", (s, s), (0, 0, 0))
    sd = ImageDraw.Draw(shapes)

    def ellipse(cx, cy, rx, ry, col):
        box = [cx - rx, cy - ry, cx + rx, cy + ry]
        gd.ellipse(box, fill=col)
        sd.ellipse(box, fill=col)

    def ring(cx, cy, rx, ry, width, col):
        box = [cx - rx, cy - ry, cx + rx, cy + ry]
        gd.ellipse(box, outline=col, width=width * 2)
        sd.ellipse(box, outline=col, width=width)

    def line(x0, y0, x1, y1, width, col):
        gd.line([(x0, y0), (x1, y1)], fill=col, width=width * 2)
        sd.line([(x0, y0), (x1, y1)], fill=col, width=width)

    cyan = (64, 232, 255)
    magenta = (255, 70, 200)
    lime = (170, 255, 90)
    amber = (255, 190, 70)

    # Bingkai neon membulat.
    margin = s * 0.055
    radius = s * 0.20
    gd.rounded_rectangle(
        [margin, margin, s - margin, s - margin],
        radius=radius,
        outline=cyan,
        width=max(4, int(s * 0.012)),
    )
    sd.rounded_rectangle(
        [margin, margin, s - margin, s - margin],
        radius=radius,
        outline=cyan,
        width=max(2, int(s * 0.006)),
    )

    # Arena: cincin menyusut dengan pendar badai.
    ring(s * 0.5, s * 0.52, s * 0.30, s * 0.30, max(3, int(s * 0.010)), (90, 150, 255))
    ring(s * 0.5, s * 0.52, s * 0.22, s * 0.22, max(2, int(s * 0.005)), (150, 90, 255))

    # Jejak dash.
    for i, col in enumerate([(40, 90, 140), (50, 140, 190), (70, 200, 230)]):
        x0 = s * (0.26 + i * 0.035)
        line(x0, s * 0.60, x0 + s * 0.11, s * 0.44, max(3, int(s * 0.014)), col)

    # Pemain utama (cyan) dan lawan (magenta), plus percikan cahaya.
    ellipse(s * 0.42, s * 0.46, s * 0.095, s * 0.095, cyan)
    ellipse(s * 0.42, s * 0.46, s * 0.050, s * 0.050, (230, 252, 255))
    ellipse(s * 0.65, s * 0.60, s * 0.080, s * 0.080, magenta)
    ellipse(s * 0.65, s * 0.60, s * 0.040, s * 0.040, (255, 220, 245))
    ellipse(s * 0.58, s * 0.30, s * 0.030, s * 0.030, lime)
    ellipse(s * 0.33, s * 0.68, s * 0.026, s * 0.026, amber)

    blurred = glow.filter(ImageFilter.GaussianBlur(radius=s * 0.028))
    out = ImageChops.add(img, blurred)
    out = ImageChops.add(out, shapes)
    out = out.resize((size, size), Image.LANCZOS)
    return out.quantize(colors=64, method=Image.Quantize.MEDIANCUT, dither=Image.Dither.NONE)


def make_icons():
    base = os.path.join(ROOT, "android_res")
    for density, size in DENSITIES.items():
        folder = os.path.join(base, f"mipmap-{density}")
        path = os.path.join(folder, "ic_launcher.png")
        if os.path.exists(path) and os.path.getsize(path) > 0:
            continue
        try:
            icon = render_icon(size)
        except ImportError:
            sys.exit("Pillow belum terpasang. Jalankan: python3 -m pip install pillow")
        os.makedirs(folder, exist_ok=True)
        icon.save(path, optimize=True)
        print(f"membuat {os.path.relpath(path, ROOT)} ({os.path.getsize(path)} byte)")


if __name__ == "__main__":
    fetch_fonts()
    make_icons()
    print("aset siap")
