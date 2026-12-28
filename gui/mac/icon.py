"""Draws the app icon, a bound script with the cursor as the I of INT.

    uvx --with pillow --with numpy python mac/icon.py mac/Scribe.icns
"""
import sys

import numpy as np
from PIL import Image

S = 2  # supersampling
N = 1024 * S
Y, X = np.mgrid[0:N, 0:N].astype(np.float32)
X, Y = (X + 0.5) / S, (Y + 0.5) / S
rgb = np.zeros((N, N, 3), np.float32)
alpha = np.zeros((N, N), np.float32)


# shapes are signed distances: negative inside
def rect(x, y, w, h, r):
    qx = np.abs(X - x - w / 2) - w / 2 + r
    qy = np.abs(Y - y - h / 2) - h / 2 + r
    return np.hypot(np.maximum(qx, 0), np.maximum(qy, 0)) + np.minimum(np.maximum(qx, qy), 0) - r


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

# the I
for x, y, w, h in ((503, 297, 250, 58), (503, 669, 250, 58), (595, 297, 66, 430)):
    put(255, fill(rect(x, y, w, h, 6)))

px = np.dstack([np.clip(rgb, 0, 255), alpha * 255]).astype(np.uint8)
Image.fromarray(px, "RGBA").resize((1024, 1024), Image.LANCZOS).save(sys.argv[1])
