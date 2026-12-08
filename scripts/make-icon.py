#!/usr/bin/env python3
"""Draws Tabwise's icon: a line of text with the cursor, the suggestion in lighter strokes after it, and the Tab key's
arrow that takes it. Writes the 1024 px Mac master (with the squircle and shadow) and a rounded square without them for Windows and
the README.

    python3 scripts/make-icon.py OUT_DIR

Needs Pillow. scripts/make-icons.sh turns the master into the Mac and Windows icon files.
"""
import math
import sys
from pathlib import Path

from PIL import Image, ImageChops, ImageDraw, ImageFilter

SS = 4  # supersampling
SIZE = 1024
TOP = (20, 184, 166)      # teal
BOTTOM = (67, 56, 202)    # indigo
WHITE = (255, 255, 255)


def squircle_mask(size, inset, n=5.0):
    """Apple's app icon shape, approximated by a superellipse, inside a square of `size` with `inset` margin."""
    s = size * SS
    mask = Image.new("L", (s, s), 0)
    r = (size - 2 * inset) * SS / 2
    c = s / 2
    points = []
    for i in range(720):
        t = 2 * math.pi * i / 720
        ct, st = math.cos(t), math.sin(t)
        x = c + r * math.copysign(abs(ct) ** (2 / n), ct)
        y = c + r * math.copysign(abs(st) ** (2 / n), st)
        points.append((x, y))
    ImageDraw.Draw(mask).polygon(points, fill=255)
    return mask


def gradient(size):
    s = size * SS
    g = Image.new("RGB", (s, s))
    px = g.load()
    for y in range(s):
        for x in range(s):
            t = min(1.0, max(0.0, (x * 0.35 + y * 0.65) / s))
            px[x, y] = tuple(round(a + (b - a) * t) for a, b in zip(TOP, BOTTOM))
    return g


def glyph(size):
    """The white mark on a transparent square of `size`, designed on a 1024 grid."""
    s = size * SS
    k = s / 1024
    layer = Image.new("RGBA", (s, s), (0, 0, 0, 0))
    d = ImageDraw.Draw(layer)

    def bar(x0, y0, x1, y1, alpha=255, radius=None):
        rad = (radius if radius is not None else (y1 - y0) / 2) * k
        d.rounded_rectangle([x0 * k, y0 * k, x1 * k, y1 * k], radius=rad, fill=WHITE + (alpha,))

    cy = 512
    h = 84
    # What is typed: a word.
    bar(200, cy - h / 2, 388, cy + h / 2)
    # The cursor.
    bar(420, cy - 156, 456, cy + 156, radius=18)
    # The suggestion, lighter: two words.
    ghost = 125
    bar(490, cy - h / 2, 586, cy + h / 2, ghost)
    bar(616, cy - h / 2, 680, cy + h / 2, ghost, radius=30)
    # The Tab arrow: a chevron and its stop.
    w = 40 * k
    tip = (756 * k, cy * k)
    ends = ((696 * k, (cy - 62) * k), (696 * k, (cy + 62) * k))
    for end in ends:
        d.line([end, tip], fill=WHITE + (255,), width=round(w))
    for x, y in ends + (tip,):
        d.ellipse([x - w / 2, y - w / 2, x + w / 2, y + w / 2], fill=WHITE + (255,))
    bar(786, cy - 96, 822, cy + 96, radius=18)
    return layer


def main(out):
    out.mkdir(parents=True, exist_ok=True)
    s = SIZE * SS

    # Flat: the gradient square with the mark (Windows icons and the README).
    body = gradient(SIZE).convert("RGBA")
    body.alpha_composite(glyph(SIZE))

    # macOS: the squircle on the 1024 grid (824 px with a 100 px margin) with a soft shadow below it.
    mask = squircle_mask(SIZE, 100)
    shadow = Image.new("RGBA", (s, s), (0, 0, 0, 0))
    shadow_alpha = mask.filter(ImageFilter.GaussianBlur(14 * SS)).point(lambda a: a * 0.35)
    shadow.putalpha(ImageChops.offset(shadow_alpha, 0, 10 * SS))
    # A light from the top, as on Apple's icons.
    shine = Image.new("RGBA", (s, s), (255, 255, 255, 0))
    sd = ImageDraw.Draw(shine)
    for y in range(s // 2):
        sd.line([(0, y), (s, y)], fill=(255, 255, 255, round(28 * (1 - y / (s / 2)))))
    mac_body = gradient(SIZE).convert("RGBA")
    mac_body.alpha_composite(shine)
    mac_body.alpha_composite(glyph(SIZE))
    mac = shadow.copy()
    mac.paste(mac_body, (0, 0), mask)
    mac.resize((SIZE, SIZE), Image.LANCZOS).save(out / "icon-macos-1024.png")

    # Windows and the README: rounded square that fills the canvas.
    rounded = Image.new("L", (s, s), 0)
    ImageDraw.Draw(rounded).rounded_rectangle([0, 0, s - 1, s - 1], radius=200 * SS, fill=255)
    flat = Image.new("RGBA", (s, s), (0, 0, 0, 0))
    flat.paste(body, (0, 0), rounded)
    flat.resize((SIZE, SIZE), Image.LANCZOS).save(out / "icon-1024.png")


if __name__ == "__main__":
    main(Path(sys.argv[1] if len(sys.argv) > 1 else "build/icon"))
