#!/usr/bin/env python3
"""
Generate the Aurora launcher icon.

Producing the icon from code keeps it reproducible and lets us emit every
density exactly, instead of hand-editing binaries. Run from the project root:

    python3 tools/make_icon.py

Outputs
-------
app/src/main/res/mipmap-*/ic_launcher.webp            legacy square icon
app/src/main/res/mipmap-*/ic_launcher_round.webp      legacy round icon
app/src/main/res/mipmap-*/ic_launcher_foreground.webp adaptive foreground
app/src/main/res/drawable/ic_launcher_monochrome.png  themed (Android 13+) icon
app/src/main/ic_launcher-playstore.png                512x512 store listing
app/src/main/ic_launcher-web.png                      512x512 web/preview
"""

from __future__ import annotations

import math
import os

from PIL import Image, ImageDraw, ImageFilter

# ── palette (matches rust/src/lib.rs) ────────────────────────────────
BG = (0x0B, 0x0D, 0x14)
VIOLET = (0x7C, 0x5C, 0xFF)
INDIGO = (0x4F, 0x6B, 0xFF)
TEAL = (0x23, 0xC4, 0xB9)

SUPERSAMPLE = 4  # draw large, downscale for clean anti-aliased edges

DENSITIES = {
    "ldpi": 36,
    "mdpi": 48,
    "hdpi": 72,
    "xhdpi": 96,
    "xxhdpi": 144,
    "xxxhdpi": 192,
}


def lerp3(t: float) -> tuple[int, int, int]:
    """Violet → indigo → teal gradient, same stops as the app's accent rule."""
    if t < 0.5:
        a, b, u = VIOLET, INDIGO, t * 2.0
    else:
        a, b, u = INDIGO, TEAL, (t - 0.5) * 2.0
    return tuple(round(a[i] + (b[i] - a[i]) * u) for i in range(3))


def draw_mark(size: int, bg: tuple | None, scale: float = 1.0) -> Image.Image:
    """
    Draw the 'A' mark on a square canvas.

    `scale` shrinks the mark toward the centre — adaptive icons need the
    artwork inside the safe zone because launchers mask the outer edge.
    """
    s = size * SUPERSAMPLE
    img = Image.new("RGBA", (s, s), (0, 0, 0, 0))
    d = ImageDraw.Draw(img)

    if bg is not None:
        d.rounded_rectangle([0, 0, s - 1, s - 1], radius=int(s * 0.22), fill=bg)

    # Gradient layer for the letterform only.
    grad = Image.new("RGBA", (s, s), (0, 0, 0, 0))
    gd = ImageDraw.Draw(grad)
    steps = 256
    for i in range(steps):
        t = i / (steps - 1)
        y0 = int(s * i / steps)
        y1 = int(s * (i + 1) / steps) + 1
        gd.rectangle([0, y0, s, y1], fill=lerp3(t) + (255,))

    # Letterform geometry (fractions of the canvas).
    u = s / 100.0 * scale
    cx, cy = s / 2.0, s / 2.0

    def P(x: float, y: float) -> tuple[float, float]:
        return (cx + (x - 50.0) * u, cy + (y - 50.0) * u)

    stroke = 9.0 * u  # half-width of each diagonal

    # Mask: two diagonals forming an A + a crossbar below the counter.
    mask = Image.new("L", (s, s), 0)
    md = ImageDraw.Draw(mask)

    apex, left_foot, right_foot = P(50, 14), P(20, 84), P(80, 84)
    w = int(stroke * 2)

    md.line([apex, left_foot], fill=255, width=w, joint="curve")
    md.line([apex, right_foot], fill=255, width=w, joint="curve")

    # Round the apex: the two strokes meet at an angle, leaving a notch.
    ax, ay = apex
    r = w / 2.0
    md.ellipse([ax - r, ay - r, ax + r, ay + r], fill=255)

    # Flat feet: cut the round caps just at the baseline.
    base = left_foot[1]
    md.rectangle([0, base, s, s], fill=0)

    # Crossbar: a clean horizontal bar between the two strokes, sitting
    # below the counter and above the feet.
    bar_y = P(50, 68)[1]
    bar_half = stroke * 0.85
    md.rectangle(
        [left_foot[0], bar_y - bar_half, right_foot[0], bar_y + bar_half],
        fill=255,
    )
    # Soft glow behind the mark.
    if bg is not None:
        glow = mask.filter(ImageFilter.GaussianBlur(radius=6 * u))
        glow_layer = Image.new("RGBA", (s, s), (0, 0, 0, 0))
        glow_layer.paste(
            Image.new("RGBA", (s, s), lerp3(0.5) + (90,)),
            (0, 0),
            glow.point(lambda v: int(v * 0.35)),
        )
        img.alpha_composite(glow_layer)

    img.paste(grad, (0, 0), mask)
    return img.resize((size, size), Image.LANCZOS)


def round_mask(img: Image.Image) -> Image.Image:
    s = img.size[0]
    mask = Image.new("L", (s * 4, s * 4), 0)
    ImageDraw.Draw(mask).ellipse([0, 0, s * 4 - 1, s * 4 - 1], fill=255)
    mask = mask.resize((s, s), Image.LANCZOS)
    out = img.copy()
    out.putalpha(mask)
    return out


def monochrome(size: int) -> Image.Image:
    """Android 13+ themed icon: white mark on transparent, no gradient."""
    img = draw_mark(size, bg=None)
    px = img.load()
    for y in range(size):
        for x in range(size):
            r, g, b, a = px[x, y]
            if a:
                px[x, y] = (255, 255, 255, a)
    return img


def main() -> None:
    root = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
    res = os.path.join(root, "app", "src", "main", "res")

    for density, px in DENSITIES.items():
        out = os.path.join(res, f"mipmap-{density}")
        os.makedirs(out, exist_ok=True)

        full = draw_mark(px, bg=BG)
        full.save(os.path.join(out, "ic_launcher.webp"), "WEBP", lossless=True)
        round_mask(full).save(
            os.path.join(out, "ic_launcher_round.webp"), "WEBP", lossless=True
        )

        # Adaptive foreground: transparent, artwork scaled into the safe zone.
        fg = draw_mark(px * 2, bg=None, scale=0.62)
        fg.save(os.path.join(out, "ic_launcher_foreground.webp"), "WEBP", lossless=True)
        print(f"  {density}: {px}px")

    drawable = os.path.join(res, "drawable")
    os.makedirs(drawable, exist_ok=True)
    monochrome(432).save(os.path.join(drawable, "ic_launcher_monochrome.png"))

    store = draw_mark(512, bg=BG)
    store.save(os.path.join(root, "app", "src", "main", "ic_launcher-playstore.png"))
    store.save(os.path.join(root, "app", "src", "main", "ic_launcher-web.png"))
    print("  store + web: 512px")


if __name__ == "__main__":
    main()
