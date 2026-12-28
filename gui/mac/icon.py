"""Draws the app icon: uvx --with pillow python mac/icon.py out.png"""
import sys
from PIL import Image, ImageDraw, ImageFilter

S = 4  # supersampling
N = 1024 * S
BG, EDGE = (17, 17, 17), (58, 58, 58)
WHITE, SPEECH, ACTION = (255, 255, 255), (208, 208, 208), (104, 104, 104)


def box(d, x, y, w, h, r, fill):
    d.rounded_rectangle([x * S, y * S, (x + w) * S, (y + h) * S], r * S, fill=fill)


img = Image.new("RGBA", (N, N))
shadow = Image.new("RGBA", (N, N))
box(ImageDraw.Draw(shadow), 100, 112, 824, 824, 186, (0, 0, 0, 90))
img.alpha_composite(shadow.filter(ImageFilter.GaussianBlur(14 * S)))
d = ImageDraw.Draw(img)
box(d, 100, 100, 824, 824, 186, EDGE)
box(d, 104, 104, 816, 816, 182, BG)

# scene heading, action, then a centred name and speech with the caret
box(d, 232, 254, 336, 60, 14, WHITE)
box(d, 232, 382, 560, 44, 14, ACTION)
box(d, 424, 510, 176, 44, 14, WHITE)
box(d, 328, 598, 368, 44, 14, SPEECH)
box(d, 328, 704, 208, 44, 14, SPEECH)
box(d, 566, 680, 30, 92, 8, WHITE)

img.resize((1024, 1024), Image.LANCZOS).save(sys.argv[1])
