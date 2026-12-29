"""Draws the app icon, a cat peeking over a script page, as pixel art.

    uvx --with pillow --with numpy python mac/icon.py mac/Guion.icns ../docs/icon.png

The file has no 16 and 32 pixel versions on purpose: with them, macOS 26 puts
the small sizes in a grey frame. Without them it shrinks the big one, which
looks better anyway.
"""
import subprocess
import sys
import tempfile
from pathlib import Path

import numpy as np
from PIL import Image, ImageChops, ImageDraw

C = {
    "B": (238, 154, 84), "S": (200, 106, 56), "C": (255, 234, 204), "K": (232, 122, 122),
    "O": (46, 30, 40), "W": (255, 255, 255),  # cat: fur, stripes, cream, pink, outline, glint
    "P": (250, 244, 232), "I": (58, 46, 56), "G": (188, 176, 170), "A": (214, 120, 60),  # page
}
SKY = [(0.22, (50, 40, 88)), (0.41, (92, 58, 108)), (0.58, (150, 82, 112)), (1, (214, 122, 100))]
N = 64


def sky(n):
    im = Image.new("RGBA", (n, n))
    d, top = ImageDraw.Draw(im), 0
    for end, c in SKY:
        d.rectangle((0, top, n, n), fill=c)
        top = round(end * n)
    return im


def layer():
    im = Image.new("RGBA", (N, N))
    return im, ImageDraw.Draw(im)


def outline(im):
    a = im.getchannel("A")
    grown = a.copy()
    for at in ((1, 0), (-1, 0), (0, 1), (0, -1)):
        moved = Image.new("L", a.size)
        moved.paste(a, at)
        grown = ImageChops.lighter(grown, moved)
    out = Image.new("RGBA", a.size, C["O"])
    out.putalpha(grown)
    out.alpha_composite(im)
    return out


def head(x, y):
    im, d = layer()
    for s in (-1, 1):  # ears
        d.polygon([(x + s * 17, y - 1), (x + s * 16, y - 22), (x + s * 3, y - 12)], fill=C["B"])
        d.polygon([(x + s * 14, y - 10), (x + s * 14, y - 17), (x + s * 8, y - 12)], fill=C["K"])
    d.ellipse((x - 18, y - 14, x + 18, y + 13), fill=C["B"])
    for dx, long in ((-6, 4), (0, 6), (6, 4)):  # stripes
        d.line((x + dx, y - 14, x + dx, y - 14 + long), fill=C["S"])
    d.ellipse((x - 8, y + 1, x + 8, y + 12), fill=C["C"])
    d.line((x - 2, y + 3, x + 2, y + 3), fill=C["K"])
    d.line((x - 1, y + 4, x + 1, y + 4), fill=C["K"])
    d.line((x, y + 5, x, y + 6), fill=C["O"])
    for s in (-1, 1):
        for dy in (0, 4):
            d.line((x + s * 18, y + dy, x + s * 14, y + dy), fill=C["S"])
        d.line([(x + s, y + 7), (x + s * 3, y + 7), (x + s * 4, y + 6)], fill=C["O"])
        d.rectangle((x + s * 10 - 2, y - 4, x + s * 10 + 2, y + 1), fill=C["O"])
        d.point((x + s * 10 - 2, y - 4), fill=C["W"])
    return outline(im)


def page():
    im, d = layer()
    d.rectangle((10, 39, 53, N), fill=C["P"])
    im = outline(im)
    d = ImageDraw.Draw(im)
    for x, y, w, c in ((14, 48, 18, "I"), (26, 53, 12, "A"), (20, 57, 24, "G")):
        d.rectangle((x, y, x + w - 1, y + 1), fill=C[c])
    return im


def paw(x, y):
    im, d = layer()
    d.rounded_rectangle((x, y, x + 9, y + 8), 3, fill=C["C"])
    d.rectangle((x + 1, y, x + 8, y + 2), fill=C["B"])
    for dx in (3, 6):
        d.line((x + dx, y + 6, x + dx, y + 8), fill=C["S"])
    return outline(im)


def cat():
    im = sky(N)
    for at in ((9, 20), (55, 12), (57, 25)):
        im.putpixel(at, C["C"] + (255,))
    for part in (head(32, 26), page(), paw(14, 36), paw(41, 36)):
        im.alpha_composite(part)
    return im


def icon(size):
    n = size * 4
    side = round(n * 0.8125)
    im = Image.new("RGBA", (n, n))
    im.paste(cat().resize((side, side), Image.NEAREST), ((n - side) // 2,) * 2)
    half = n * 412 / 1024  # the Mac icon shape
    y, x = np.abs(np.mgrid[0:n, 0:n] + 0.5 - n / 2) / half
    shape = np.clip(0.5 - ((x**5 + y**5) ** 0.2 - 1) * half, 0, 1)
    im.putalpha(Image.fromarray((shape * 255).astype(np.uint8)))
    return im.resize((size, size), Image.LANCZOS)


if __name__ == "__main__":
    with tempfile.TemporaryDirectory() as tmp:
        folder = Path(tmp) / "Guion.iconset"
        folder.mkdir()
        for s in (128, 256, 512):
            icon(s).save(folder / f"icon_{s}x{s}.png")
            icon(s * 2).save(folder / f"icon_{s}x{s}@2x.png")
        subprocess.run(["iconutil", "-c", "icns", folder, "-o", sys.argv[1]], check=True)
    if len(sys.argv) > 2:
        icon(256).save(sys.argv[2], optimize=True)
