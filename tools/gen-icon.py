#!/usr/bin/env python3
"""Launcher icons for harbour-translate: Sailfish "leaf" + gradient + glyph.

The leaf outline is the same one used by harbour-opencode / harbour-glas /
harbour-georeminder; only the glyph changes. The gradient palette is picked
by --seed from the shared set of pairs.

    python3 tools/gen-icon.py --final
    python3 tools/gen-icon.py --drafts

Drafts get unique icon names so lipstick's icon cache can't mix them up.
"""

import argparse
import math
from pathlib import Path
import random

import numpy as np
from PIL import Image, ImageDraw, ImageFont

SIZES = (86, 108, 128, 172)
ROOT = Path(__file__).resolve().parent.parent

# Shared palette pairs (the classic lime -> teal is option 0).
PALETTES = [
    ("#a3e635", "#0d9488"),
    ("#2d18b4", "#d610e5"),
    ("#2563eb", "#4f46e5"),
    ("#0891b2", "#0e7490"),
    ("#7c3aed", "#be185d"),
    ("#0f766e", "#065f46"),
    ("#b45309", "#9a3412"),
    ("#1d4ed8", "#0f172a"),
]

GLYPHS = (
    "two_bubbles_lang", "bubble_swap", "two_bubbles", "mic_bubble",
    "bubble_lang", "swap_arrows", "mic_swap", "bubble_waves", "two_mics",
    "bubble_arrow",
)

DRAFTS = [
    ("ht-bubble-swap", "bubble_swap", 7, "bubble + swap"),
    ("ht-two-bubbles", "two_bubbles", 23, "two bubbles"),
    ("ht-mic-bubble", "mic_bubble", 41, "mic + bubble"),
    ("ht-bubble-lang", "bubble_lang", 67, "bubble + language"),
    ("ht2-swap-arrows", "swap_arrows", 101, "two-way arrows"),
    ("ht2-mic-swap", "mic_swap", 113, "mic in a circular arrow"),
    ("ht2-bubble-waves", "bubble_waves", 127, "bubble + sound waves"),
    ("ht2-two-mics", "two_mics", 139, "two mics + arrow"),
    ("ht2-bubble-arrow", "bubble_arrow", 151, "bubble + arrow"),
]

# Exact Sailfish silhouette from harbour-opencode.svg (86x86 viewBox).
LEAF_PATH = [
    ("M", (84.277, 0.4)),
    ("L", (43, 0.4)),
    ("C", ((43, 0.4), (19.417, 0.4), (0.3, 19.466), (0.3, 42.995))),
    ("L", (0.3, 84.18)),
    ("C", ((0.3, 84.18), (0.3, 84.964), (0.937, 85.6), (1.723, 85.6))),
    ("L", (43, 85.6)),
    ("C", ((43, 85.6), (66.583, 85.6), (85.7, 66.524), (85.7, 42.994))),
    ("L", (85.7, 1.82)),
    ("C", ((85.7, 1.82), (85.7, 1.035), (85.063, 0.4), (84.277, 0.4))),
]

FONT_CANDIDATES = (
    "/usr/share/fonts/dejavu/DejaVuSans-Bold.ttf",
    "/usr/share/fonts/truetype/dejavu/DejaVuSans-Bold.ttf",
    "/usr/share/fonts/liberation/LiberationSans-Bold.ttf",
)

# «文» (text/language) is deliberately unfamiliar to a Latin-alphabet reader;
# the arrow turns it into a plain «A». Droid Sans Fallback covers CJK.
CJK_FONT_CANDIDATES = (
    "/usr/share/fonts/truetype/droid/DroidSansFallbackFull.ttf",
    "/usr/share/fonts/opentype/noto/NotoSansCJK-Regular.ttc",
)


def bezier(p0, p1, p2, p3, steps=48):
    for i in range(1, steps + 1):
        t = i / steps
        u = 1 - t
        yield (
            u**3 * p0[0] + 3 * u * u * t * p1[0] + 3 * u * t * t * p2[0] + t**3 * p3[0],
            u**3 * p0[1] + 3 * u * u * t * p1[1] + 3 * u * t * t * p2[1] + t**3 * p3[1],
        )


def leaf_mask(size: int) -> Image.Image:
    scale = size / 86
    points = []
    for kind, value in LEAF_PATH:
        if kind == "M":
            points.append(value)
        elif kind == "L":
            points.append(value)
        else:
            points.extend(bezier(*value))
    mask = Image.new("L", (size, size), 0)
    ImageDraw.Draw(mask).polygon(
        [(round(x * scale), round(y * scale)) for x, y in points], fill=255
    )
    return mask


def diagonal_gradient(size: int, seed: int) -> Image.Image:
    top, bottom = random.Random(seed).choice(PALETTES)
    c1 = np.array([int(top[i : i + 2], 16) for i in (1, 3, 5)], dtype=np.float32)
    c2 = np.array([int(bottom[i : i + 2], 16) for i in (1, 3, 5)], dtype=np.float32)
    axis = np.linspace(0, 1, size, dtype=np.float32)
    t = ((axis[:, None] + axis[None, :]) / 2)[..., None]
    pixels = (c1[None, None, :] * (1 - t) + c2[None, None, :] * t).clip(0, 255)
    return Image.fromarray(pixels.astype(np.uint8), "RGB")


def arrow(draw, x1, y1, x2, y2, fill, width, head):
    """Horizontal arrow with a triangular head (both directions supported)."""
    draw.line([(x1, y1), (x2, y2)], fill=fill, width=width)
    sign = 1 if x2 > x1 else -1
    draw.polygon(
        [
            (x2, y2),
            (x2 - sign * head, y2 - head * 0.75),
            (x2 - sign * head, y2 + head * 0.75),
        ],
        fill=fill,
    )


def arc_arrow(draw, cx, cy, r, start_deg, end_deg, fill, width, head):
    """Circular arrow with a triangular head (for mic_swap)."""
    draw.arc(
        [cx - r, cy - r, cx + r, cy + r],
        start=start_deg,
        end=end_deg,
        fill=fill,
        width=width,
    )
    a = math.radians(end_deg)
    ex, ey = cx + r * math.cos(a), cy + r * math.sin(a)
    tx, ty = -math.sin(a), math.cos(a)  # tangent, direction of increasing angle
    nx, ny = math.cos(a), math.sin(a)  # radial
    draw.polygon(
        [
            (ex, ey),
            (ex - head * tx + head * 0.6 * nx, ey - head * ty + head * 0.6 * ny),
            (ex - head * tx - head * 0.6 * nx, ey - head * ty - head * 0.6 * ny),
        ],
        fill=fill,
    )


def glyph_bubble_swap(draw, s, accent):
    """One speech bubble with a two-way arrow inside — conversation + translation."""
    draw.rounded_rectangle(
        [s * 0.17, s * 0.25, s * 0.83, s * 0.67], radius=s * 0.11, fill="white"
    )
    draw.polygon(
        [(s * 0.31, s * 0.65), (s * 0.23, s * 0.80), (s * 0.45, s * 0.65)],
        fill="white",
    )
    w = max(3, int(s * 0.030))
    h = s * 0.038
    arrow(draw, s * 0.31, s * 0.39, s * 0.68, s * 0.39, accent, w, h)
    arrow(draw, s * 0.68, s * 0.54, s * 0.31, s * 0.54, accent, w, h)


def glyph_two_bubbles(draw, s, accent):
    """Two overlapping bubbles — two people, two languages."""
    back = "#dbe6ff"
    draw.rounded_rectangle(
        [s * 0.44, s * 0.22, s * 0.87, s * 0.56], radius=s * 0.10, fill=back
    )
    draw.polygon(
        [(s * 0.72, s * 0.54), (s * 0.81, s * 0.68), (s * 0.62, s * 0.54)],
        fill=back,
    )
    draw.rounded_rectangle(
        [s * 0.13, s * 0.34, s * 0.60, s * 0.68], radius=s * 0.10, fill="white"
    )
    draw.polygon(
        [(s * 0.26, s * 0.66), (s * 0.19, s * 0.81), (s * 0.40, s * 0.66)],
        fill="white",
    )
    w = max(2, int(s * 0.018))
    draw.line([(s * 0.31, s * 0.46), (s * 0.46, s * 0.46)], fill=accent, width=w)
    draw.line([(s * 0.57, s * 0.40), (s * 0.72, s * 0.40)], fill=accent, width=w)


def glyph_mic_bubble(draw, s, accent):
    """Microphone + small bubble — voice in, translation out."""
    cx = s * 0.34
    draw.rounded_rectangle(
        [cx - s * 0.085, s * 0.22, cx + s * 0.085, s * 0.53],
        radius=s * 0.085,
        fill="white",
    )
    w = max(3, int(s * 0.030))
    draw.line([(cx, s * 0.52), (cx, s * 0.70)], fill="white", width=w)
    draw.line([(cx - s * 0.11, s * 0.71), (cx + s * 0.11, s * 0.71)], fill="white", width=w)
    draw.rounded_rectangle(
        [s * 0.53, s * 0.33, s * 0.86, s * 0.61], radius=s * 0.075, fill="white"
    )
    draw.polygon(
        [(s * 0.59, s * 0.59), (s * 0.55, s * 0.71), (s * 0.68, s * 0.59)],
        fill="white",
    )
    arrow(draw, s * 0.60, s * 0.47, s * 0.79, s * 0.47, accent, w, s * 0.035)


def glyph_bubble_lang(draw, s, accent):
    """Speech bubble with 文 → A: an unfamiliar symbol becomes a familiar one."""
    draw.rounded_rectangle(
        [s * 0.13, s * 0.25, s * 0.87, s * 0.67], radius=s * 0.11, fill="white"
    )
    draw.polygon(
        [(s * 0.28, s * 0.65), (s * 0.20, s * 0.80), (s * 0.42, s * 0.65)],
        fill="white",
    )
    cjk = next((p for p in CJK_FONT_CANDIDATES if Path(p).exists()), None)
    latin = next((p for p in FONT_CANDIDATES if Path(p).exists()), None)
    if cjk:
        draw.text(
            (s * 0.30, s * 0.49), "文",
            font=ImageFont.truetype(cjk, int(s * 0.23)),
            fill=accent, anchor="ms",
        )
    if latin:
        draw.text(
            (s * 0.70, s * 0.49), "A",
            font=ImageFont.truetype(latin, int(s * 0.25)),
            fill=accent, anchor="ms",
        )
    w = max(2, int(s * 0.020))
    arrow(draw, s * 0.41, s * 0.39, s * 0.59, s * 0.39, accent, w, s * 0.028)


def glyph_two_bubbles_lang(draw, s, accent):
    """Classic translator glyph: two speech bubbles with «A» and «文»."""
    back = "#efe5ff"
    draw.rounded_rectangle(
        [s * 0.44, s * 0.17, s * 0.84, s * 0.54],
        radius=s * 0.095,
        fill=back,
    )
    draw.polygon(
        [(s * 0.64, s * 0.53), (s * 0.76, s * 0.65), (s * 0.55, s * 0.53)],
        fill=back,
    )
    cjk = next((p for p in CJK_FONT_CANDIDATES if Path(p).exists()), None)
    if cjk:
        draw.text(
            (s * 0.635, s * 0.36),
            "文",
            font=ImageFont.truetype(cjk, int(s * 0.205)),
            fill="#6d28d9",
            anchor="mm",
        )

    draw.rounded_rectangle(
        [s * 0.14, s * 0.31, s * 0.60, s * 0.66],
        radius=s * 0.10,
        fill="white",
    )
    draw.polygon(
        [(s * 0.26, s * 0.65), (s * 0.18, s * 0.79), (s * 0.41, s * 0.65)],
        fill="white",
    )
    latin = next((p for p in FONT_CANDIDATES if Path(p).exists()), None)
    if latin:
        draw.text(
            (s * 0.365, s * 0.49),
            "A",
            font=ImageFont.truetype(latin, int(s * 0.24)),
            fill="#4f46e5",
            anchor="mm",
        )


def glyph_swap_arrows(draw, s, accent):
    """Bold two-way arrow alone — no bubble, no text."""
    w = max(4, int(s * 0.048))
    h = s * 0.055
    arrow(draw, s * 0.24, s * 0.40, s * 0.76, s * 0.40, "white", w, h)
    arrow(draw, s * 0.76, s * 0.60, s * 0.24, s * 0.60, "white", w, h)


def glyph_mic_swap(draw, s, accent):
    """Microphone wrapped in a circular arrow — voice + translation."""
    cx, cy = s * 0.50, s * 0.50
    w = max(3, int(s * 0.032))
    arc_arrow(draw, cx, cy, s * 0.31, 40, 320, "white", w, s * 0.055)
    draw.rounded_rectangle(
        [cx - s * 0.085, cy - s * 0.16, cx + s * 0.085, cy + s * 0.10],
        radius=s * 0.085,
        fill="white",
    )
    draw.line([(cx, cy + s * 0.09), (cx, cy + s * 0.24)], fill="white", width=w)
    draw.line(
        [(cx - s * 0.11, cy + s * 0.25), (cx + s * 0.11, cy + s * 0.25)],
        fill="white",
        width=w,
    )


def glyph_bubble_waves(draw, s, accent):
    """Speech bubble with sound waves — hear it, read it translated."""
    draw.rounded_rectangle(
        [s * 0.14, s * 0.26, s * 0.86, s * 0.66], radius=s * 0.11, fill="white"
    )
    draw.polygon(
        [(s * 0.29, s * 0.64), (s * 0.21, s * 0.79), (s * 0.43, s * 0.64)],
        fill="white",
    )
    w = max(3, int(s * 0.028))
    draw.ellipse(
        [s * 0.27 - s * 0.025, s * 0.46 - s * 0.025, s * 0.27 + s * 0.025, s * 0.46 + s * 0.025],
        fill=accent,
    )
    for r in (0.10, 0.17):
        draw.arc(
            [s * (0.27 - r), s * (0.46 - r), s * (0.27 + r), s * (0.46 + r)],
            start=290,
            end=70,
            fill=accent,
            width=w,
        )


def glyph_two_mics(draw, s, accent):
    """Two microphones facing each other with a two-way arrow between."""
    w = max(3, int(s * 0.028))
    for cx in (s * 0.26, s * 0.74):
        draw.rounded_rectangle(
            [cx - s * 0.075, s * 0.28, cx + s * 0.075, s * 0.55],
            radius=s * 0.075,
            fill="white",
        )
        draw.line([(cx, s * 0.54), (cx, s * 0.66)], fill="white", width=w)
        draw.line(
            [(cx - s * 0.10, s * 0.67), (cx + s * 0.10, s * 0.67)],
            fill="white",
            width=w,
        )
    h = s * 0.033
    arrow(draw, s * 0.38, s * 0.37, s * 0.62, s * 0.37, accent, w, h)
    arrow(draw, s * 0.62, s * 0.51, s * 0.38, s * 0.51, accent, w, h)


def glyph_bubble_arrow(draw, s, accent):
    """Speech bubble with one bold arrow going out — translated result."""
    draw.rounded_rectangle(
        [s * 0.14, s * 0.25, s * 0.86, s * 0.67], radius=s * 0.11, fill="white"
    )
    draw.polygon(
        [(s * 0.28, s * 0.65), (s * 0.20, s * 0.80), (s * 0.42, s * 0.65)],
        fill="white",
    )
    w = max(4, int(s * 0.042))
    arrow(draw, s * 0.30, s * 0.46, s * 0.70, s * 0.46, accent, w, s * 0.050)


DRAWERS = {
    "two_bubbles_lang": glyph_two_bubbles_lang,
    "bubble_swap": glyph_bubble_swap,
    "two_bubbles": glyph_two_bubbles,
    "mic_bubble": glyph_mic_bubble,
    "bubble_lang": glyph_bubble_lang,
    "swap_arrows": glyph_swap_arrows,
    "mic_swap": glyph_mic_swap,
    "bubble_waves": glyph_bubble_waves,
    "two_mics": glyph_two_mics,
    "bubble_arrow": glyph_bubble_arrow,
}


def make(size: int, glyph: str, seed: int) -> Image.Image:
    scale = 4
    hi = size * scale
    icon = Image.new("RGBA", (hi, hi), (0, 0, 0, 0))
    icon.paste(diagonal_gradient(hi, seed), (0, 0), leaf_mask(hi))
    bottom = random.Random(seed).choice(PALETTES)[1]
    accent = tuple(int(bottom[i : i + 2], 16) for i in (1, 3, 5))
    DRAWERS[glyph](ImageDraw.Draw(icon), hi, accent)
    return icon.resize((size, size), Image.Resampling.LANCZOS)


def write_icon(path: Path, glyph: str, seed: int) -> None:
    path.parent.mkdir(parents=True, exist_ok=True)
    make(int(path.parent.name.split("x")[0]), glyph, seed).save(path)


def contact_sheet(path: Path) -> None:
    """One image with all draft glyphs, for choosing an icon quickly."""
    cell = 180
    pad = 16
    sheet = Image.new("RGB", (cell * len(DRAFTS) + pad * (len(DRAFTS) + 1), cell + 2 * pad), "white")
    path.parent.mkdir(parents=True, exist_ok=True)
    path_font = next((p for p in FONT_CANDIDATES if Path(p).exists()), None)
    font = ImageFont.truetype(path_font, 15) if path_font else None
    d = ImageDraw.Draw(sheet)
    for i, (icon_id, glyph, seed, label) in enumerate(DRAFTS):
        x = pad + i * (cell + pad)
        sheet.paste(make(cell, glyph, seed).convert("RGB"), (x, pad))
        if font:
            d.text((x + cell / 2, cell + pad - 4), label, font=font, fill="#0f172a", anchor="mt")
    sheet.save(path)
    print(path)


def desktop(icon_id: str, label: str) -> str:
    return (
        "[Desktop Entry]\n"
        "Type=Application\n"
        f"Name={label}\n"
        f"Comment=Draft icon {icon_id}\n"
        f"Icon={icon_id}\n"
        "Exec=harbour-translate\n"
        "\n[X-Sailjail]\nSandboxing=Disabled\n"
    )


def main() -> None:
    parser = argparse.ArgumentParser()
    parser.add_argument("--final", action="store_true", help="write the shipping icon")
    parser.add_argument("--drafts", action="store_true", help="write preview variants")
    parser.add_argument("--glyph", choices=GLYPHS, default="two_bubbles_lang")
    parser.add_argument("--seed", type=int, default=6)
    args = parser.parse_args()
    if not args.final and not args.drafts:
        parser.error("pass --final or --drafts")

    if args.final:
        for size in SIZES:
            target = ROOT / "icons" / f"{size}x{size}" / "harbour-translate.png"
            write_icon(target, args.glyph, args.seed)
            print(target)

    if args.drafts:
        for icon_id, glyph, seed, label in DRAFTS:
            folder = ROOT / "icon-drafts" / icon_id
            for size in SIZES:
                write_icon(folder / f"{size}x{size}" / f"{icon_id}.png", glyph, seed)
            (folder / f"{icon_id}.desktop").write_text(desktop(icon_id, label))
            print(folder)
        contact_sheet(ROOT / "icon-drafts" / "contact.png")


if __name__ == "__main__":
    main()
