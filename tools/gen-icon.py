#!/usr/bin/env python3
"""Generate launcher icons for harbour-translate (86/108/128/172 px PNG).

The icon is drawn from scratch (no SVG rasterizer needed): a rounded-square
gradient plate with a white speech bubble and «Я → A» inside. Coordinates are
written in the 86×86 space of `harbour-translate.svg` and scaled to each size.

Usage:
    python3 tools/gen-icon.py [--out DIR]

Requirements: Pillow (`pip install pillow`). The generated PNGs are committed,
so a normal build does not need Python at all — run this only when the icon
changes.
"""

import argparse
import os
import sys

from PIL import Image, ImageDraw, ImageFont

# Icon geometry, in the 86×86 space of the SVG.
VIEW = 86
TOP = (0x38, 0xBD, 0xF8)  # #38bdf8
BOTTOM = (0x4F, 0x46, 0xE5)  # #4f46e5
INK = (0x0F, 0x17, 0x2A)  # #0f172a
ACCENT = (0x4F, 0x46, 0xE5)

SIZES = (86, 108, 128, 172)
SS = 4  # supersampling factor

FONT_CANDIDATES = (
    "/usr/share/fonts/dejavu/DejaVuSans-Bold.ttf",
    "/usr/share/fonts/truetype/dejavu/DejaVuSans-Bold.ttf",
    "/usr/share/fonts/liberation/LiberationSans-Bold.ttf",
)


def font(size):
    for path in FONT_CANDIDATES:
        if os.path.exists(path):
            return ImageFont.truetype(path, size)
    raise SystemExit(
        "gen-icon: no bold sans font found (looked for: %s)" % ", ".join(FONT_CANDIDATES)
    )


def gradient(size):
    """Diagonal TOP → BOTTOM gradient, `size`×`size`."""
    img = Image.new("RGB", (size, size))
    px = img.load()
    for y in range(size):
        for x in range(size):
            t = (x + y) / (2 * (size - 1))
            px[x, y] = tuple(
                round(TOP[i] + (BOTTOM[i] - TOP[i]) * t) for i in range(3)
            )
    return img


def rounded_mask(size, box, radius):
    mask = Image.new("L", (size, size), 0)
    ImageDraw.Draw(mask).rounded_rectangle(box, radius=radius, fill=255)
    return mask


def render(size):
    """One icon at `size`×`size` (RGBA)."""
    k = size / VIEW
    big = size * SS
    s = lambda v: round(v * k * SS)  # noqa: E731 — 86-space → supersampled px

    # Plate: gradient clipped by a rounded rectangle.
    plate = gradient(big)
    plate.putalpha(rounded_mask(big, (s(3), s(3), s(83), s(83)), s(18)))

    # Speech bubble with a tail, in white.
    bubble = Image.new("RGBA", (big, big), (0, 0, 0, 0))
    d = ImageDraw.Draw(bubble)
    d.rounded_rectangle((s(14), s(16), s(72), s(58)), radius=s(12), fill=(255, 255, 255, 255))
    d.polygon([(s(42), s(54)), (s(30), s(69)), (s(30), s(54))], fill=(255, 255, 255, 255))

    img = Image.alpha_composite(plate, bubble)

    # «Я → A»
    d = ImageDraw.Draw(img)
    f = font(s(22))
    for text, cx in (("Я", 26.5), ("A", 57.5)):
        d.text((s(cx), s(45.5)), text, font=f, fill=INK + (255,), anchor="ms")
    # Arrow between the letters.
    d.line([(s(36.5), s(37.5)), (s(48), s(37.5))], fill=ACCENT + (255,), width=max(1, s(2.6)))
    d.line(
        [(s(44), s(33.8)), (s(48), s(37.5)), (s(44), s(41.2))],
        fill=ACCENT + (255,),
        width=max(1, s(2.6)),
        joint="curve",
    )

    return img.resize((size, size), Image.LANCZOS)


def main():
    ap = argparse.ArgumentParser(description="Generate harbour-translate launcher icons")
    ap.add_argument("--out", default="icons", help="output directory (default: icons)")
    args = ap.parse_args()

    for size in SIZES:
        dir = os.path.join(args.out, f"{size}x{size}")
        os.makedirs(dir, exist_ok=True)
        path = os.path.join(dir, "harbour-translate.png")
        render(size).save(path)
        print(f"png: {path}")


if __name__ == "__main__":
    sys.exit(main())
