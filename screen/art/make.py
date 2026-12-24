"""Makes ../src/anime.bin and ../src/digits.bin (needs Pillow and numpy): python make.py <Jost[wght].ttf>

The pictures (128x128) are our own, made with an image generator: for every season one awake and one asleep. The faces
of blink.png and cold.png fit all of them, because the head is in the same place.
Without a typeface only anime.bin is made.
The digits are drawn from the typeface Jost (SIL Open Font License 1.1, https://github.com/indestructible-type/Jost).
"""
import pathlib
import sys

import numpy as np
from PIL import Image, ImageDraw, ImageFont

here = pathlib.Path(__file__).parent
# The part of the face that changes: left, top, right, bottom. Also in ../src/anime.rs
FACE = (64, 50, 100, 76)


def colors(image):
    """256 colors, no dithering"""
    q = image.quantize(256, method=Image.Quantize.MEDIANCUT, dither=Image.Dither.NONE)
    pal = np.zeros(768, np.uint8)
    got = np.array(q.getpalette(), np.uint8)[:768]
    pal[: len(got)] = got
    return pal, np.asarray(q, np.uint8)


def grey(pal):
    c = pal.reshape(256, 3).astype(int)
    return c, (c @ [77, 150, 29] >> 8)[:, None]


def strong(pal):
    """The display shows light colors almost white, and all a little blue. So the light ones are sent darker, which leaves
    room for their color, and with less blue. On a PC this looks too orange"""
    c, g = grey(pal)
    color = np.clip(g + np.trunc((c - g) * 125 / 100).astype(int), 0, 255)
    darker = (color * color // 255 * 80 + color * 20) // 100
    return (darker * [100, 86, 74] // 100).astype(np.uint8)


def cool(pal):
    """Without the light of the stove. Only a little: the display itself is bluish, and more left no color in the face"""
    c, g = grey(pal)
    return ((c * 90 + g * [60, 76, 100] // 100 * 10) // 100).astype(np.uint8)


def picture(name):
    return Image.open(here / f"{name}.png").convert("RGB")


faces = [picture(n).crop(FACE) for n in ("blink", "cold")]
w, h = faces[0].size
out = b""
for season in ("spring", "summer", "autumn", "winter"):
    sheet = Image.new("RGB", (128, 128 + h))
    sheet.paste(picture(season), (0, 0))
    for i, f in enumerate(faces):
        sheet.paste(f, (i * w, 128))
    pal, dots = colors(sheet)
    lit = strong(pal)
    out += lit.tobytes() + cool(lit).tobytes() + dots[:128].tobytes() + b"".join(dots[128:, i * w : (i + 1) * w].tobytes() for i in range(2))
    pal, dots = colors(picture(f"{season}-sleep"))
    out += strong(pal).tobytes() + dots.tobytes()
(here / "../src/anime.bin").write_bytes(out)
if len(sys.argv) < 2:
    sys.exit()

# Digits: for each size the width of every one, then how much each dot is covered. All cells are as large as the largest
out = b""
for px, chars in ((28, "0123456789-"), (16, "0123456789-.")):
    font = ImageFont.truetype(sys.argv[1], px)
    font.set_variation_by_axes([500])
    wide, high = px * 3 // 4, px * 3 // 4
    for c in chars:
        cell = Image.new("L", (wide, high))
        ImageDraw.Draw(cell).text((0, high - 1), c, fill=255, font=font, anchor="ls")
        out += bytes([round(font.getlength(c))]) + cell.tobytes()
(here / "../src/digits.bin").write_bytes(out)
