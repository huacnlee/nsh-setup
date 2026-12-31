#!/usr/bin/env python3
"""Draws the icon of installers, and writes crates/setup-resources/assets/Setup.icon{,.dark}.res.

Needs rsvg-convert and ImageMagick. The files are in the repository, so that a build needs neither.
"""

import struct
import subprocess
from pathlib import Path

ASSETS = Path(__file__).parent.parent / "crates/setup-resources/assets"
ICONS = {
    ("Setup.icon.res", "MAINICON"): ("#d63c1d", "#7337e1", "#0050f4"),
    ("Setup.icon.dark.res", "MAINICON_DARK"): ("#ff7352", "#b276ff", "#0082ff"),
}
SIZES = [256, 64, 48, 40, 32, 24, 20, 16]
RT_ICON, RT_GROUP_ICON, ENGLISH = 3, 14, 1033


def svg(colors, size):
    # Small icons have less room around the arrow, and thicker lines.
    scale, stroke = (6.4, 2.6) if size <= 24 else (5.6, 2.2) if size <= 48 else (5, 2)
    start = 120 - 12 * scale
    stops = "".join(f'<stop offset="{at}" stop-color="{color}"/>' for at, color in zip((0, 0.55, 1), colors))
    return f"""<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 240 240">
<defs><linearGradient id="g" x1="0" y1="0" x2="1" y2="1">{stops}</linearGradient></defs>
<rect width="240" height="240" rx="56.4" fill="url(#g)"/>
<path transform="translate({start} {start}) scale({scale})" d="M12 3v12m-5-5 5 5 5-5M4.5 20.5h15" fill="none"
 stroke="#fff" stroke-width="{stroke}" stroke-linecap="round" stroke-linejoin="round"/></svg>""".encode()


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
