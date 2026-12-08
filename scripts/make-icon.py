#!/usr/bin/env python3
"""Draws Tabwise's icon: the Tab key's arrow (→|), whose shaft starts as gray suggestion text and turns solid where Tab
takes it. White on graphite. Writes the 1024 px Mac master (squircle, light from the top, soft shadow) and a
rounded square without the shadow for Windows and the README.

    python3 scripts/make-icon.py OUT_DIR

Needs Pillow. scripts/make-icons.sh turns the master into the Mac and Windows icon files.
"""
import math
import sys
from pathlib import Path

from PIL import Image, ImageChops, ImageDraw, ImageFilter

SS = 4  # supersampling
SIZE = 1024
S = SIZE * SS
K = S / 1024  # the design grid is 1024

TOP = (52, 57, 64)       # graphite, lit
BOTTOM = (14, 16, 19)    # ink
WHITE = (255, 255, 255)

# The mark on the 1024 grid: one stroke width, round caps, centered on the visual weight of the arrow.
STROKE = 72
CY = 512
SHAFT = (236, 640)       # x from, x to: ends inside the chevron's tip
TIP = 676
CHEVRON_X = 536          # where the chevron's arms start
CHEVRON_H = 140          # how far they reach up and down
STOP = 782               # the Tab stop
STOP_H = 164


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


def background():
    """Graphite, lighter at the top, with a soft light falling in from the upper left."""
    # Drawn larger and cropped, so the slight tilt leaves no empty corners.
    big = Image.linear_gradient("L").resize((2 * S, 2 * S), Image.BICUBIC).rotate(-14, resample=Image.BICUBIC)
    ramp = big.crop((S // 2, S // 2, S // 2 + S, S // 2 + S))
    body = Image.composite(Image.new("RGB", (S, S), BOTTOM), Image.new("RGB", (S, S), TOP), ramp).convert("RGBA")
    light = Image.new("L", (S, S), 0)
    ImageDraw.Draw(light).ellipse([(-140) * K, (-260) * K, 760 * K, 520 * K], fill=22)
    light = light.filter(ImageFilter.GaussianBlur(170 * K))
    glow = Image.new("RGBA", (S, S), WHITE + (0,))
    glow.putalpha(light)
    body.alpha_composite(glow)
    return body


def stroke(draw, a, b, fill):
    draw.line([(a[0] * K, a[1] * K), (b[0] * K, b[1] * K)], fill=fill, width=round(STROKE * K))
    for x, y in (a, b):
        draw.ellipse([(x - STROKE / 2) * K, (y - STROKE / 2) * K, (x + STROKE / 2) * K, (y + STROKE / 2) * K], fill=fill)


def mark():
    layer = Image.new("RGBA", (S, S), (0, 0, 0, 0))
    # The shaft: suggestion gray on the left, solid where it meets the arrow.
    shaft = Image.new("RGBA", (S, S), (0, 0, 0, 0))
    stroke(ImageDraw.Draw(shaft), (SHAFT[0], CY), (SHAFT[1], CY), WHITE + (255,))
    ramp = Image.new("L", (S, S), 0)
    rd = ImageDraw.Draw(ramp)
    x0, x1 = (SHAFT[0] - STROKE / 2) * K, SHAFT[1] * K
    for x in range(S):
        t = min(1.0, max(0.0, (x - x0) / (x1 - x0)))
        rd.line([(x, 0), (x, S)], fill=round(255 * (0.34 + 0.66 * t ** 1.6)))
    shaft.putalpha(ImageChops.multiply(shaft.getchannel("A"), ramp))
    layer.alpha_composite(shaft)
    d = ImageDraw.Draw(layer)
    solid = WHITE + (255,)
    stroke(d, (CHEVRON_X, CY - CHEVRON_H), (TIP, CY), solid)
    stroke(d, (CHEVRON_X, CY + CHEVRON_H), (TIP, CY), solid)
    stroke(d, (STOP, CY - STOP_H), (STOP, CY + STOP_H), solid)
    # A faint shadow under the mark lifts it off the background.
    shadow = Image.new("RGBA", (S, S), (0, 0, 0, 0))
    shadow.putalpha(ImageChops.offset(layer.getchannel("A"), 0, round(10 * K)).filter(ImageFilter.GaussianBlur(14 * K)).point(lambda a: a * 0.28))
    shadow.alpha_composite(layer)
    return shadow


def main(out):
    out.mkdir(parents=True, exist_ok=True)
    art = background()
    art.alpha_composite(mark())

    # macOS: the squircle on the 1024 grid (824 px with a 100 px margin), a hairline of light on its edge, and a soft
    # shadow below it.
    shape = squircle(100)
    mac = Image.new("RGBA", (S, S), (0, 0, 0, 0))
    mac.putalpha(ImageChops.offset(shape, 0, 12 * SS).filter(ImageFilter.GaussianBlur(16 * SS)).point(lambda a: a * 0.32))
    mac.paste(art, (0, 0), shape)
    edge = ImageChops.subtract(shape, shape.filter(ImageFilter.MinFilter(2 * SS + 1))).point(lambda a: a * 0.22)
    rim = Image.new("RGBA", (S, S), WHITE + (0,))
    rim.putalpha(edge)
    mac.alpha_composite(rim)
    mac.resize((SIZE, SIZE), Image.LANCZOS).save(out / "icon-macos-1024.png")

    # Windows and the README: a rounded square that fills the canvas.
    rounded = Image.new("L", (S, S), 0)
    ImageDraw.Draw(rounded).rounded_rectangle([0, 0, S - 1, S - 1], radius=220 * SS, fill=255)
    flat = Image.new("RGBA", (S, S), (0, 0, 0, 0))
    flat.paste(art, (0, 0), rounded)
    flat.resize((SIZE, SIZE), Image.LANCZOS).save(out / "icon-1024.png")


if __name__ == "__main__":
    main(Path(sys.argv[1] if len(sys.argv) > 1 else "build/icon"))
