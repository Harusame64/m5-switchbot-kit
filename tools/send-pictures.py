#!/usr/bin/env python3
"""Sends pictures, or the frames of an animated GIF, to the display of an ATOMS3R with the kit.

    pip install pillow
    python tools/send-pictures.py http://switchbot.local cat.gif               while the plug is OFF and ON
    python tools/send-pictures.py http://switchbot.local --on fire.gif --off sleeping.png

The page of the device can do the same with still pictures (Settings, LEDs). This one is for animations, and for programs:
a chart or a calendar, for example. The pictures are written to flash memory, which wears out: send new ones every hour if
you like, but not every second.
"""
import argparse
import sys
import urllib.error
import urllib.request

try:
    from PIL import Image, ImageOps, ImageSequence
except ImportError:
    sys.exit("Pillow is missing: pip install pillow")

SIDE = 128
MOST = 32  # for ON, and as many for OFF
BAYER = [0, 8, 2, 10, 12, 4, 14, 6, 3, 11, 1, 9, 15, 7, 13, 5]


def suited(rgb):
    """The display shows light colors almost white, and is a little green and blue, most in the dark"""
    grey = (rgb[0] * 77 + rgb[1] * 150 + rgb[2] * 29) / 256
    for v, much, power in zip(rgb, (1, 0.86, 0.74), (1, 1.12, 1.25)):
        c = min(1, max(0, (grey + (v - grey) * 0.88) / 255))
        yield 255 * much * (c * c * 0.8 + c * 0.2) ** power


def dots(image, as_is):
    """128x128 dots, 16 bits each: 5 of red, 6 of green, 5 of blue, the high byte first"""
    image = ImageOps.fit(image.convert("RGBA"), (SIDE, SIDE), Image.Resampling.LANCZOS)
    ground = Image.new("RGBA", image.size, "black")
    rgb = Image.alpha_composite(ground, image).convert("RGB").tobytes()
    out = bytearray()
    for i in range(SIDE * SIDE):
        color = rgb[i * 3 : i * 3 + 3]
        r, g, b = color if as_is else suited(color)
        t = BAYER[(i // SIDE % 4) * 4 + i % 4] / 16  # hides the steps between the few colors
        r, g, b = (min(m, int(v / 255 * m + t)) for v, m in ((r, 31), (g, 63), (b, 31)))
        out += (r << 11 | g << 5 | b).to_bytes(2, "big")
    return bytes(out)


def frames(files, as_is):
    every = []
    for name in files:
        with Image.open(name) as image:
            every += [ImageOps.exif_transpose(f.copy()) for f in ImageSequence.Iterator(image)]
    if len(every) > MOST:
        print(f"{len(every)} pictures: {MOST} of them are used, evenly spread")
        every = [every[i * len(every) // MOST] for i in range(MOST)]
    return [dots(f, as_is) for f in every], len(every)


def post(url, body):
    request = urllib.request.Request(url, body, {"X-SBL": "1", "Content-Type": "application/octet-stream"})
    try:
        urllib.request.urlopen(request, timeout=20).read()
    except urllib.error.HTTPError as e:
        sys.exit(f"The device refused: {e.read().decode()}")
    except OSError as e:
        sys.exit(f"No answer from {url}: {e}")


def main():
    p = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    p.add_argument("device", help="address of its page, such as http://switchbot.local")
    p.add_argument("files", nargs="*", help="for both ON and OFF")
    p.add_argument("--on", nargs="+", default=[], help="for while the plug is ON")
    p.add_argument("--off", nargs="+", default=[], help="for while the plug is OFF")
    p.add_argument("--pace", choices=["slow", "normal", "fast", "movie"], help="change every 60, 5, 1 or 0.12 seconds")
    p.add_argument("--as-is", action="store_true", help="do not adjust the colors for this display")
    a = p.parse_args()
    sets = {k: v for k, v in (("off", a.off or a.files), ("on", a.on or a.files)) if v}
    if not sets:
        p.error("no pictures")
    # All are opened before the old ones go
    ready = {which: frames(files, a.as_is) for which, files in sets.items()}
    api = a.device.rstrip("/") + "/api/"
    for which, (pictures, _) in ready.items():
        post(api + "art", f"pics={which}:".encode())
        for i, body in enumerate(pictures):
            print(f"\r{which}: {i + 1}/{len(pictures)}", end="", flush=True)
            post(f"{api}picture?on={int(which == 'on')}&i={i}&fix={int(not a.as_is)}", body)
        print()
    pace = a.pace or ("movie" if max(n for _, n in ready.values()) > 4 else "normal")
    post(api + "art", f"pace={pace}".encode())
    post(api + "art", b"look=mine")


if __name__ == "__main__":
    main()
