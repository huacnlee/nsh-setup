#!/usr/bin/env python3
"""Draws the logo: a parcel with one strip of tape, and a hole for the hand at the top of its right side.

Writes the icons of installers, the default pictures of the wizard, and the icons of the website. Needs rsvg-convert and
ImageMagick. The files are in the repository, so that a build needs neither.
"""

import struct
import subprocess
from pathlib import Path

ROOT = Path(__file__).parent.parent
ASSETS = ROOT / "crates/setup-resources/assets"
ICONS = {"Setup.icon.res": "MAINICON", "Setup.icon.dark.res": "MAINICON_DARK"}
# The same on light and on dark windows.
PICTURES = {
    "crates/iss-compiler/assets/WizardImage150.png": 384,
    "crates/iss-compiler/assets/WizardImage150_Dark.png": 384,
    "crates/iss-compiler/assets/WizardSmallImage250.png": 147,
    "crates/iss-compiler/assets/WizardSmallImage250_Dark.png": 147,
    "website/public/icon.png": 180,
}
SIZES = [256, 64, 48, 40, 32, 24, 20, 16]
RT_ICON, RT_GROUP_ICON, ENGLISH = 3, 14, 1033
PARTS = [
    # The left side, and the ground of the others
    (
        "#C68642",
        "M113.8 17.3Q120 14 126.2 17.3L209.8 61.7Q216 65 216 72L216 168Q216 175 209.8 178.3L126.2 222.7"
        "Q120 226 113.8 222.7L30.2 178.3Q24 175 24 168L24 72Q24 65 30.2 61.7Z",
    ),
    # The right side
    ("#A0662E", "M120 116L214.5 65.9Q216 68.5 216 72L216 168Q216 175 209.8 178.3L126.2 222.7Q123.1 224.4 120 224.4Z"),
    # The top
    (
        "#DFA464",
        "M120 116L25.5 65.9Q27.1 63.4 30.2 61.7L113.8 17.3Q120 14 126.2 17.3L209.8 61.7Q212.9 63.4 214.5 65.9"
        "Z",
    ),
    # The tape on the top
    ("#FBE3B5", "M58.6 83.4L85.4 97.6L181.4 46.6L154.6 32.4Z"),
    # Its end on the left side
    ("#EAC48A", "M58.6 83.4L85.4 97.6V141.6L58.6 127.4Z"),
]
# The hole, on the right side as if it were seen from the front: 96 wide, with its middle at 48.
HOLE = "#4E2D12"


def svg(size=256):
    parts = "\n".join(f'<path fill="{color}" d="{path}"/>' for color, path in PARTS)
    # A small icon needs a larger hole.
    width, height = (44, 16) if size <= 24 else (34, 11)
    hole = f'<rect x="{48 - width // 2}" y="26" width="{width}" height="{height}" rx="{height / 2}" fill="{HOLE}"'
    return f"""<svg xmlns="http://www.w3.org/2000/svg" viewBox="10 10 220 220">
{parts}
{hole} transform="matrix(1 -.529 0 1 120 116)"/>
</svg>
""".encode()


def image(size):
    png = subprocess.run(
        ["rsvg-convert", "-w", str(size), "-h", str(size)], input=svg(size), stdout=subprocess.PIPE, check=True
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


for file, name in ICONS.items():
    out = resource(0, 0, b"", 0)
    group = struct.pack("<HHH", 0, 1, len(SIZES))
    for number, size in enumerate(SIZES, 1):
        data = image(size)
        out += resource(RT_ICON, number, data, 0x1010)
        group += struct.pack("<BBBBHHIH", size % 256, size % 256, 0, 0, 1, 32, len(data), number)
    out += resource(RT_GROUP_ICON, name, group, 0x1030)
    (ASSETS / file).write_bytes(out)

for file, size in PICTURES.items():
    png = ["rsvg-convert", "-w", str(size), "-h", str(size)]
    drawn = subprocess.run(png, input=svg(), stdout=subprocess.PIPE, check=True).stdout
    subprocess.run(["magick", "png:-", "-strip", f"png32:{ROOT / file}"], input=drawn, check=True)
(ROOT / "website/public/icon.svg").write_bytes(svg())
