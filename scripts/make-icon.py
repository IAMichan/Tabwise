#!/usr/bin/env python3
"""Draws Tabwise's icon: the Tab key's arrow (→|). Two faint dots before it are the suggestion still to come, the ink
arrow is what Tab takes, and a coral bar is the Tab stop. Ink on cream, and a dark version in cream on warm ink. Writes,
for each, the 1024 px Mac master (squircle, light from the top, soft shadow), a rounded square without the shadow for
Windows, Linux and the README, and the mark alone as the layer of the Icon Composer icon macOS 26 uses.

    python3 scripts/make-icon.py OUT_DIR

Needs Pillow. scripts/make-icons.sh turns the masters into the Mac, Windows and Linux icon files.
"""
import math
import sys
from pathlib import Path

from PIL import Image, ImageChops, ImageDraw, ImageFilter

SS = 4  # supersampling
SIZE = 1024
S = SIZE * SS
K = S / 1024  # the design grid is 1024

# The palette, the same as TabwiseTheme.Brand in the app.
LIGHT = {
    "top": (250, 247, 240),     # cream, lit
    "bottom": (234, 228, 215),  # cream, shaded
    "mark": (20, 20, 20),       # ink
    "stop": (255, 90, 54),      # coral
    "ghost": 0.20,              # how strong the dots are
    "rim": 0.55,                # the light on the squircle's edge
    "light": 30,                # the glow from the upper left
}
DARK = {
    "top": (46, 43, 40),        # warm ink, lit
    "bottom": (21, 20, 18),     # warm ink, shaded
    "mark": (245, 241, 232),    # cream
    "stop": (255, 106, 71),     # coral, a step lighter on dark
    "ghost": 0.26,
    "rim": 0.20,
    "light": 18,
}

# The mark on the 1024 grid, drawn larger and scaled into the squircle around the center. One stroke width, round caps.
# The parts stand one GAP apart; the whole is centered on the grid. SCALE fits it in the 824 px squircle drawn here;
# LAYER_SCALE in the full 1024 px canvas of the Icon Composer layer, which macOS masks to its own shape (with a little
# more room, as macOS draws that shape nearly edge to edge).
SCALE = 0.78
LAYER_SCALE = 0.88
STROKE = 96
GAP = 52
CY = 512
DOTS = (169, 169 + STROKE + GAP)  # the suggestion still to come
SHAFT = (465, 695)              # ends inside the chevron's tip
CHEVRON_X = 555                 # where the chevron's arms start
CHEVRON_H = 152                 # how far they reach up and down
TIP = 707
STOP = TIP + STROKE + GAP       # the Tab stop
STOP_H = 182


def at(x, y, scale):
    """A point of the design grid on the supersampled canvas, scaled about the center."""
    return ((512 + (x - 512) * scale) * K, (512 + (y - 512) * scale) * K)


def squircle(inset, n=5.0):
    """Apple's app icon shape, a superellipse, inside the canvas with `inset` margin on the 1024 grid."""
    mask = Image.new("L", (S, S), 0)
    r = (SIZE - 2 * inset) * SS / 2
    c = S / 2
    points = []
    for i in range(1440):
        t = 2 * math.pi * i / 1440
        ct, st = math.cos(t), math.sin(t)
        points.append((c + r * math.copysign(abs(ct) ** (2 / n), ct), c + r * math.copysign(abs(st) ** (2 / n), st)))
    ImageDraw.Draw(mask).polygon(points, fill=255)
    return mask


def background(p):
    """Lighter at the top, with a soft light falling in from the upper left."""
    big = Image.linear_gradient("L").resize((2 * S, 2 * S), Image.BICUBIC).rotate(-14, resample=Image.BICUBIC)
    ramp = big.crop((S // 2, S // 2, S // 2 + S, S // 2 + S))
    body = Image.composite(Image.new("RGB", (S, S), p["bottom"]), Image.new("RGB", (S, S), p["top"]), ramp).convert("RGBA")
    light = Image.new("L", (S, S), 0)
    ImageDraw.Draw(light).ellipse([(-140) * K, (-260) * K, 760 * K, 520 * K], fill=p["light"])
    light = light.filter(ImageFilter.GaussianBlur(170 * K))
    glow = Image.new("RGBA", (S, S), (255, 255, 255, 0))
    glow.putalpha(light)
    body.alpha_composite(glow)
    return body


def stroke(draw, a, b, fill, scale):
    w = STROKE * scale * K
    pa, pb = at(*a, scale), at(*b, scale)
    draw.line([pa, pb], fill=fill, width=round(w))
    for x, y in (pa, pb):
        draw.ellipse([x - w / 2, y - w / 2, x + w / 2, y + w / 2], fill=fill)


def dot(draw, x, fill, scale):
    w = STROKE * scale * K
    cx, cy = at(x, CY, scale)
    draw.ellipse([cx - w / 2, cy - w / 2, cx + w / 2, cy + w / 2], fill=fill)


def mark(p, scale=SCALE):
    layer = Image.new("RGBA", (S, S), (0, 0, 0, 0))
    d = ImageDraw.Draw(layer)
    ink = p["mark"] + (255,)
    stroke(d, (SHAFT[0], CY), (SHAFT[1], CY), ink, scale)
    stroke(d, (CHEVRON_X, CY - CHEVRON_H), (TIP, CY), ink, scale)
    stroke(d, (CHEVRON_X, CY + CHEVRON_H), (TIP, CY), ink, scale)
    stroke(d, (STOP, CY - STOP_H), (STOP, CY + STOP_H), p["stop"] + (255,), scale)
    # A faint shadow under the solid mark lifts it off the background; the dots stay flat, like gray suggestion text.
    shadow = Image.new("RGBA", (S, S), (0, 0, 0, 0))
    shadow.putalpha(ImageChops.offset(layer.getchannel("A"), 0, round(8 * K)).filter(ImageFilter.GaussianBlur(12 * K)).point(lambda a: a * 0.16))
    shadow.alpha_composite(layer)
    ghosts = Image.new("RGBA", (S, S), (0, 0, 0, 0))
    gd = ImageDraw.Draw(ghosts)
    for x in DOTS:
        dot(gd, x, p["mark"] + (round(255 * p["ghost"]),), scale)
    shadow.alpha_composite(ghosts)
    return shadow


def render(p, out, suffix):
    art = background(p)
    art.alpha_composite(mark(p))

    # macOS: the squircle on the 1024 grid (824 px with a 100 px margin), a hairline of light on its edge, and a soft
    # shadow below it.
    shape = squircle(100)
    mac = Image.new("RGBA", (S, S), (0, 0, 0, 0))
    mac.putalpha(ImageChops.offset(shape, 0, 12 * SS).filter(ImageFilter.GaussianBlur(16 * SS)).point(lambda a: a * 0.32))
    mac.paste(art, (0, 0), shape)
    edge = ImageChops.subtract(shape, shape.filter(ImageFilter.MinFilter(2 * SS + 1))).point(lambda a: a * p["rim"])
    rim = Image.new("RGBA", (S, S), (255, 255, 255, 0))
    rim.putalpha(edge)
    mac.alpha_composite(rim)
    mac.resize((SIZE, SIZE), Image.LANCZOS).save(out / f"icon-macos{suffix}-1024.png")

    # Windows, Linux and the README: a rounded square that fills the canvas.
    rounded = Image.new("L", (S, S), 0)
    ImageDraw.Draw(rounded).rounded_rectangle([0, 0, S - 1, S - 1], radius=220 * SS, fill=255)
    flat = Image.new("RGBA", (S, S), (0, 0, 0, 0))
    flat.paste(art, (0, 0), rounded)
    flat.resize((SIZE, SIZE), Image.LANCZOS).save(out / f"icon{suffix}-1024.png")

    # The Icon Composer layer for macOS 26 and later: the mark alone on a clear canvas; the background is the icon's
    # fill (scripts/make-icons.sh writes it into icon.json).
    mark(p, LAYER_SCALE).resize((SIZE, SIZE), Image.LANCZOS).save(out / f"mark{suffix}-1024.png")


def main(out):
    out.mkdir(parents=True, exist_ok=True)
    render(LIGHT, out, "")
    render(DARK, out, "-dark")


if __name__ == "__main__":
    main(Path(sys.argv[1] if len(sys.argv) > 1 else "build/icon"))
