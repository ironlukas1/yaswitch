#!/usr/bin/env python3
"""Draw the starter wallpapers from each theme's own palette.

    python3 scripts/generate-wallpapers.py [slug ...]

Reads themes/<slug>/theme.yaml and writes themes/<slug>/wallpaper.jpg.
Needs numpy and Pillow. Output is deterministic.
"""

import re
import sys
from pathlib import Path

import numpy as np
from PIL import Image

W, H = 2560, 1440
THEMES = Path(__file__).resolve().parent.parent / "themes"
Y, X = np.mgrid[0:H, 0:W].astype(np.float32)
U, V = X / W, Y / H


def load_palette(slug):
    text = (THEMES / slug / "theme.yaml").read_text()
    return {
        key: np.array([int(value[i : i + 2], 16) for i in (0, 2, 4)], np.float32) / 255
        for key, value in re.findall(r'(base0[0-9A-F]): "#([0-9a-fA-F]{6})"', text)
    }


def mix(a, b, t):
    return a + (b - a) * np.asarray(t, np.float32)[..., None]


def smooth(edge0, edge1, x):
    t = np.clip((x - edge0) / (edge1 - edge0), 0, 1)
    return t * t * (3 - 2 * t)


def below(line):
    """Anti-aliased mask of everything under a height line given in pixels."""
    return np.clip(Y - line + 0.5, 0, 1)


def disc(cx, cy, r):
    return np.clip(r - np.hypot(X - cx, Y - cy) + 0.5, 0, 1)


def glow(cx, cy, rx, ry):
    return np.exp(-(((X - cx) / rx) ** 2) - ((Y - cy) / ry) ** 2)


def sky(*stops):
    """Vertical gradient through (position, colour) stops."""
    at = [s[0] for s in stops]
    return np.stack(
        [np.interp(V, at, [s[1][c] for s in stops]) for c in range(3)], -1
    ).astype(np.float32)


def ridge(rng, base, height, octaves=7, rough=0.5):
    """Midpoint-style noise line made from summed random-phase sines."""
    x = np.arange(W, dtype=np.float32) / W
    line = sum(
        rough**i * np.sin(2 * np.pi * (1.3 * 2**i * x + rng.random()))
        for i in range(octaves)
    )
    return (base - height * line / 2).astype(np.float32)


def tokyo_night(p, rng):
    img = sky((0, p["base01"]), (0.45, p["base02"]), (0.8, mix(p["base02"], p["base0E"], 0.55)))
    img = mix(img, p["base08"], 0.6 * glow(W * 0.66, H * 0.82, W * 0.38, H * 0.3))
    img = mix(img, p["base09"], 0.55 * glow(W * 0.66, H * 0.86, W * 0.2, H * 0.16))
    for depth, (top, width) in enumerate([(0.56, 70), (0.66, 100), (0.79, 150)]):
        shade = mix(p["base01"], p["base0D"], 0.34 - 0.14 * depth)
        lights = [p["base0A"], p["base0C"], p["base0E"]]
        x = -rng.integers(0, width)
        while x < W:
            w = int(width * rng.uniform(0.6, 1.5))
            y = int(H * (top + rng.uniform(-0.11, 0.09)))
            x0, x1 = max(x, 0), min(x + w, W)
            if x1 > x0:
                img[y:, x0:x1] = shade
            cell = 14 + 5 * depth
            for wy in range(y + cell, H, cell * 2):
                for wx in range(x + cell, x + w - cell, cell + 6):
                    if wx >= 0 and rng.random() < 0.16:
                        color = lights[rng.choice(3, p=[0.6, 0.25, 0.15])]
                        size = cell // 2
                        img[wy : wy + size, wx : wx + size] = mix(shade, color, 0.35 + 0.2 * depth)
            x += w + int(rng.integers(0, 12))
    return img


def catppuccin_mocha(p, rng):
    img = sky((0, p["base01"]), (1, p["base00"]))
    colors = ["base0D", "base07", "base0E", "base08", "base09"]
    for i, key in enumerate(colors):
        t = i / (len(colors) - 1)
        center = H * (0.26 + 0.5 * t) + H * 0.17 * np.sin(2 * np.pi * (U * 0.8 + 0.13 * i)) - H * 0.22 * (U - 0.5)
        half = H * (0.085 + 0.05 * np.sin(2 * np.pi * (U * 0.6 + 0.21 * i + 0.3)))
        d = (Y - center) / half
        # A crisp upper edge fading out downwards reads as a fold of silk.
        fold = np.clip((d + 1) * half + 0.5, 0, 1) * np.exp(-np.clip(d + 1, 0, None) * 1.15)
        img = mix(img, p[key], 0.8 * fold)
    return img


def catppuccin_latte(p, rng):
    img = sky((0, p["base00"]), (1, p["base01"]))
    layers = [("base0D", 0.30), ("base0C", 0.45), ("base07", 0.60), ("base0E", 0.76), ("base06", 0.90)]
    for i, (key, at) in enumerate(layers):
        edge = W * at + W * 0.07 * np.sin(2 * np.pi * (V * 0.75 + 0.19 * i)) + W * 0.025 * np.sin(2 * np.pi * (V * 1.7 + 0.37 * i))
        shadow = np.exp(-np.clip(edge - X, 0, None) / 38) * 0.22
        img = mix(img, p["base04"], shadow)
        paper = mix(p["base00"], p[key], 0.34 + 0.16 * V)
        img = img + (paper - img) * np.clip(X - edge + 0.5, 0, 1)[..., None]
    return img


def gruvbox_dark(p, rng):
    img = sky((0, p["base00"]), (1, p["base01"]))
    cx, cy = W * 0.72, H * 1.02
    bands = ["base08", "base0F", "base09", "base0A", "base0B", "base0C"]
    step = H * 0.105
    outer = H * 0.93
    img = mix(img, p["base09"], 0.13 * glow(cx, cy, W * 0.5, H * 1.05))
    for i, key in enumerate(bands):
        r = outer - i * step
        img = mix(img, p["base00"], disc(cx, cy, r + 7))
        img = mix(img, mix(p[key], p["base00"], 0.12), disc(cx, cy, r))
    img = mix(img, p["base00"], disc(cx, cy, outer - len(bands) * step + 7))
    img = mix(img, p["base06"], disc(cx, cy, outer - len(bands) * step - 16))
    return img


def nord(p, rng):
    img = sky((0, p["base00"] * 0.8), (0.6, p["base02"]), (1, p["base0F"]))
    for key, at, phase, power in [("base0E", 0.22, 0.55, 0.45), ("base07", 0.30, 0.3, 0.6), ("base0B", 0.40, 0.0, 0.75)]:
        curtain = H * (at + 0.08 * np.sin(2 * np.pi * (U * 0.8 + phase)) + 0.025 * np.sin(2 * np.pi * (U * 1.9 + phase)))
        d = curtain - Y
        light = np.where(d > 0, np.exp(-d / (H * 0.12)), np.exp(-((d / (H * 0.03)) ** 2)))
        fade = 0.55 + 0.45 * np.sin(2 * np.pi * (U * 0.7 + phase * 1.7))
        rays = 0.85 + 0.15 * np.sin(2 * np.pi * (U * 9 + 1.5 * np.sin(2 * np.pi * (U * 1.3 + phase))))
        # Adding light instead of mixing keeps overlapping curtains from going grey.
        img = np.clip(img + p[key] * (power * light * fade * rays)[..., None] * 0.6, 0, 1)
    for i in range(5):
        line = ridge(rng, H * (0.56 + 0.1 * i), H * (0.17 - 0.015 * i), rough=0.47)
        rock = mix(p["base0D"], p["base00"] * 0.75, 0.25 + 0.75 * i / 4)
        fog = np.clip((Y - line) / (H * 0.32), 0, 1) * (0.35 - 0.07 * i)
        layer = mix(rock, p["base04"], fog)
        img = img + (layer - img) * below(line)[..., None]
    return img


def rose_pine(p, rng):
    img = sky((0, p["base00"]), (1, p["base02"]))
    cx, cy = W * 0.5, H * 0.52
    img = mix(img, p["base0D"], 0.16 * glow(cx, cy, W * 0.4, H * 0.6))
    rings = [(12, 0.40, 0.235, "base0B", 0.30), (10, 0.27, 0.19, "base0D", 0.27), (8, 0.16, 0.14, "base08", 0.30), (6, 0.08, 0.085, "base0A", 0.34)]
    for ring, (count, dist, size, key, alpha) in enumerate(rings):
        for k in range(count):
            a = 2 * np.pi * (k / count + 0.04 * ring)
            dx, dy = X - cx - H * dist * np.cos(a), Y - cy - H * dist * np.sin(a)
            along = dx * np.cos(a) + dy * np.sin(a)
            across = -dx * np.sin(a) + dy * np.cos(a)
            r = np.hypot(along, across / 0.62)
            petal = np.clip((H * size - r) * 0.7 + 0.5, 0, 1)
            img = mix(img, p[key], petal * alpha * (0.25 + 0.75 * (r / (H * size)).clip(0, 1) ** 2))
    return mix(img, p["base09"], 0.9 * disc(cx, cy, H * 0.03))


def everforest(p, rng):
    img = sky((0, mix(p["base00"], p["base0C"], 0.35)), (0.55, mix(p["base0B"], p["base06"], 0.45)), (1, p["base0B"]))
    sun = (W * 0.3, H * 0.3)
    img = mix(img, p["base0A"], 0.55 * glow(*sun, W * 0.25, H * 0.4))
    img = mix(img, p["base07"], 0.85 * disc(*sun, H * 0.075))
    x = np.arange(W, dtype=np.float32)
    for i in range(5):
        ground = ridge(rng, H * (0.60 + 0.11 * i), H * 0.09, octaves=3)
        line = ground.copy()
        tall = H * (0.07 + 0.045 * i)
        at = 0.0
        while at < W:
            h = tall * rng.uniform(0.55, 1.15)
            half = h * 0.24
            d = np.abs(x - at)
            # Stepped boughs: a cone whose width saws in and out towards the tip.
            cone = np.clip(1 - d / half, 0, 1)
            saw = cone + 0.09 * np.abs(((cone * 5) % 1) - 0.5) * (cone > 0)
            line = np.where(cone > 0, np.minimum(line, ground[int(at)] - h * saw + H * 0.02), line)
            at += half * rng.uniform(0.7, 1.7)
        tree = mix(mix(p["base0C"], p["base0B"], 0.5), p["base00"] * 0.62, 0.3 + 0.7 * i / 4)
        mist = np.clip((Y - line) / (H * 0.3), 0, 1) * (0.42 - 0.1 * i)
        layer = mix(tree, p["base06"], mist)
        img = img + (layer - img) * below(line)[..., None]
    return img


def kanagawa(p, rng):
    img = sky((0, p["base01"]), (1, p["base02"]))
    r = H / 7.5
    rows = int(H / (r / 2)) + 4
    for row in range(rows):
        cy = row * r / 2
        for col in range(-1, int(W / (2 * r)) + 2):
            cx = col * 2 * r + (row % 2) * r
            x0, x1 = int(max(cx - r - 1, 0)), int(min(cx + r + 2, W))
            y0, y1 = int(max(cy - r - 1, 0)), int(min(cy + r + 2, H))
            if x0 >= x1 or y0 >= y1:
                continue
            box = np.s_[y0:y1, x0:x1]
            d = np.hypot(X[box] - cx, Y[box] - cy)
            u, v = cx / W, cy / H
            crest = np.exp(-(((v - 0.62 + 0.28 * np.sin(2 * np.pi * (u * 0.9 + 0.1))) / 0.2) ** 2))
            hue = mix(p["base0D"], p["base0C"], np.clip(v * 1.2 - 0.1, 0, 1))
            tone = mix(p["base02"], hue, 0.12 + 0.62 * crest)
            if rng.random() < 0.035:
                tone = p["base09"] if rng.random() < 0.5 else p["base08"]
            patch = img[box]
            for k, frac in enumerate([1.0, 0.76, 0.52, 0.28]):
                rim = mix(tone, p["base05"], 0.10 + 0.45 * crest)
                patch = mix(patch, rim, np.clip(r * frac - d + 0.5, 0, 1))
                fill = mix(p["base01"], tone, 0.92 - 0.2 * k)
                patch = mix(patch, fill, np.clip(r * frac - 4 - d + 0.5, 0, 1))
            img[box] = patch
    return img


DESIGNS = {
    "tokyo-night": tokyo_night,
    "catppuccin-mocha": catppuccin_mocha,
    "catppuccin-latte": catppuccin_latte,
    "gruvbox-dark": gruvbox_dark,
    "nord": nord,
    "rose-pine": rose_pine,
    "everforest": everforest,
    "kanagawa": kanagawa,
}


def main():
    for slug in sys.argv[1:] or DESIGNS:
        rng = np.random.default_rng(7)
        img = DESIGNS[slug](load_palette(slug), rng) * 255
        # Fine grain before rounding to 8 bits is what keeps the gradients free of banding.
        img += rng.normal(0, 0.9, (H, W, 1)).astype(np.float32)
        out = THEMES / slug / "wallpaper.jpg"
        Image.fromarray(np.clip(img + 0.5, 0, 255).astype(np.uint8)).save(
            out, quality=92, optimize=True, progressive=True
        )
        print(f"{out.relative_to(THEMES.parent)}  {out.stat().st_size // 1024} KB")


if __name__ == "__main__":
    main()
