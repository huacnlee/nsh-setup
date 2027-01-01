#!/usr/bin/env python3
"""Draws the logo: three blocks in place, and the last one on its way.

Writes the icons of installers, the default pictures of the wizard, and the icons of the website. Needs rsvg-convert and
ImageMagick. The files are in the repository, so that a build needs neither.
"""

import struct
import subprocess
from pathlib import Path

ROOT = Path(__file__).parent.parent
ASSETS = ROOT / "crates/setup-resources/assets"
# The color of the tile, and that of its edge.
LIGHT = ("#0b0b0c", "#0b0b0c")
# Black would be lost on a dark window.
DARK = ("#232427", "#37383c")
ICONS = {("Setup.icon.res", "MAINICON"): LIGHT, ("Setup.icon.dark.res", "MAINICON_DARK"): DARK}
PICTURES = {
    "crates/iss-compiler/assets/WizardImage150.png": (LIGHT, 384),
    "crates/iss-compiler/assets/WizardImage150_Dark.png": (DARK, 384),
    "crates/iss-compiler/assets/WizardSmallImage250.png": (LIGHT, 147),
    "crates/iss-compiler/assets/WizardSmallImage250_Dark.png": (DARK, 147),
    "website/public/icon.png": (LIGHT, 180),
}
SIZES = [256, 64, 48, 40, 32, 24, 20, 16]
RT_ICON, RT_GROUP_ICON, ENGLISH = 3, 14, 1033
# Left, top and turn of each block.
BLOCKS = [(54, 54, 0), (54, 126, 0), (126, 126, 0), (136, 44, 14)]
BLOCK, CORNER = 60, 15


def svg(colors, size=256):
    # Small icons have less room around the blocks.
    scale = 1.25 if size <= 24 else 1.12 if size <= 48 else 1
    tile, edge = colors
    blocks = "".join(
        f'<rect x="{x}" y="{y}" width="{BLOCK}" height="{BLOCK}" rx="{CORNER}"'
        + (f' transform="rotate({turn} {x + BLOCK // 2} {y + BLOCK // 2})"/>' if turn else "/>")
        for x, y, turn in BLOCKS
    )
    return f"""<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 240 240">
<rect x="2" y="2" width="236" height="236" rx="54" fill="{tile}" stroke="{edge}" stroke-width="4"/>
<g transform="translate(120 120) scale({scale}) translate(-124 -116)" fill="#fff">{blocks}</g></svg>
""".encode()


def image(colors, size):
    png = subprocess.run(
        ["rsvg-convert", "-w", str(size), "-h", str(size)], input=svg(colors, size), stdout=subprocess.PIPE, check=True
    ).stdout
    if size == 256:
        return subprocess.run(["magick", "png:-", "-strip", "png32:-"], input=png, stdout=subprocess.PIPE, check=True).stdout
    dots = subprocess.run(
        ["magick", "png:-", "-flip", "-depth", "8", "bgra:-"], input=png, stdout=subprocess.PIPE, check=True
    ).stdout
    mask = bytes((size + 31) // 32 * 4 * size)
    return struct.pack("<IiiHHIIiiII", 40, size, size * 2, 1, 32, 0, len(dots) + len(mask), 0, 0, 0, 0) + dots + mask


def resource(kind, name, data, flags):
    def encode(value):
        return struct.pack("<HH", 0xFFFF, value) if isinstance(value, int) else (value + "\0").encode("utf-16-le")

    def pad(data):
        return data + bytes(-len(data) % 4)

    header = pad(encode(kind) + encode(name)) + struct.pack("<IHHII", 0, flags, ENGLISH if kind else 0, 0, 0)
    return struct.pack("<II", len(data), len(header) + 8) + header + pad(data)


for (file, name), colors in ICONS.items():
    out = resource(0, 0, b"", 0)
    group = struct.pack("<HHH", 0, 1, len(SIZES))
    for number, size in enumerate(SIZES, 1):
        data = image(colors, size)
        out += resource(RT_ICON, number, data, 0x1010)
        group += struct.pack("<BBBBHHIH", size % 256, size % 256, 0, 0, 1, 32, len(data), number)
    out += resource(RT_GROUP_ICON, name, group, 0x1030)
    (ASSETS / file).write_bytes(out)

for file, (colors, size) in PICTURES.items():
    png = ["rsvg-convert", "-w", str(size), "-h", str(size)]
    drawn = subprocess.run(png, input=svg(colors, size), stdout=subprocess.PIPE, check=True).stdout
    subprocess.run(["magick", "png:-", "-strip", f"png32:{ROOT / file}"], input=drawn, check=True)
(ROOT / "website/public/icon.svg").write_bytes(svg(LIGHT))
