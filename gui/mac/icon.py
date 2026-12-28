"""Draws the app icon, a bound script with the app's initial.

    uvx --with pillow --with numpy python mac/icon.py mac/Guion.icns
"""
import sys
from pathlib import Path

import numpy as np
from PIL import Image, ImageDraw, ImageFont

S = 2  # supersampling
N = 1024 * S
Y, X = np.mgrid[0:N, 0:N].astype(np.float32)
X, Y = (X + 0.5) / S, (Y + 0.5) / S
rgb = np.zeros((N, N, 3), np.float32)
alpha = np.zeros((N, N), np.float32)


# shapes are signed distances: negative inside
def circle(x, y, r):
    return np.hypot(X - x, Y - y) - r


def fill(shape):
    return np.clip(0.5 - shape * S, 0, 1)


def put(grey, mask):
    global rgb, alpha
    grey, mask = np.broadcast_to(np.float32(grey), (N, N))[..., None], mask[..., None]
    a = alpha[..., None]
    out = mask + a * (1 - mask)
    rgb = (grey * mask + rgb * a * (1 - mask)) / np.maximum(out, 1e-6)
    alpha = out[..., 0]


# cover: black card with a crease along the spine
u, v = np.abs(X - 512) / 412, np.abs(Y - 512) / 412
cover = fill(((u**5 + v**5) ** 0.2 - 1) * 412)
put(46 - 26 * np.clip((Y - 100) / 824, 0, 1), cover)
put(0, np.exp(-(((X - 338) / 7) ** 2)) * 0.55 * cover)
put(255, np.exp(-(((X - 349) / 5) ** 2)) * 0.10 * cover)

# two brads, and the middle hole left empty, as is the custom
for y in (262, 762):
    x, r = 222, 50
    put(0, 0.55 * cover / (1 + np.exp(np.clip(circle(x + 4, y + 14, r + 2) / 9, -30, 30))))
    disc = fill(circle(x, y, r))
    light = ((x - X) * 0.45 + (y - Y) * 0.9) / r
    put(np.clip(168 + 78 * light - 26 * (np.hypot(X - x, Y - y) / r) ** 4, 40, 255), disc)
    put(255, 0.75 * disc * np.exp(-(((X - x + 14) / 21) ** 2 + ((Y - y + 21) / 13) ** 2)))
put(70, fill(circle(222, 515, 32)))
put(6, fill(circle(222, 512, 30)))

# the G, in the editor's own typeface
def letter(c, x, y, height):
    path = Path(__file__).parent.parent / "fonts/IBMPlexMono-Bold.ttf"
    size = 1000
    l, t, r, b = ImageFont.truetype(path, size).getbbox(c)
    font = ImageFont.truetype(path, size * height * S / (b - t))
    img = Image.new("L", (N, N))
    l, t, r, b = font.getbbox(c)
    ImageDraw.Draw(img).text((x * S - (l + r) / 2, y * S - (t + b) / 2), c, 255, font)
    return np.asarray(img, np.float32) / 255


put(255, letter("G", 628, 512, 430))

px = np.dstack([np.clip(rgb, 0, 255), alpha * 255]).astype(np.uint8)
Image.fromarray(px, "RGBA").resize((1024, 1024), Image.LANCZOS).save(sys.argv[1])
