"""Render the PWA icons from static/icon.svg.

Run from the frontend directory:
    uv run --no-project --with pymupdf python scripts/make-icons.py

The PNGs are committed, so this only needs to run when static/icon.svg changes.
"""

from pathlib import Path

import pymupdf

STATIC = Path(__file__).resolve().parent.parent / "static"
SOURCE = STATIC / "icon.svg"

# (file name, pixel size). The artwork already keeps to the maskable safe zone,
# so the same drawing serves the "any" and "maskable" purposes.
OUTPUTS = [
    ("icon-192.png", 192),
    ("icon-512.png", 512),
    ("icon-maskable-512.png", 512),
    ("apple-touch-icon.png", 180),
]


def render(size: int) -> bytes:
    svg = pymupdf.open(SOURCE)
    page = svg[0]
    scale = size / page.rect.width
    pixmap = page.get_pixmap(matrix=pymupdf.Matrix(scale, scale), alpha=False)
    return pixmap.tobytes("png")


for name, size in OUTPUTS:
    (STATIC / name).write_bytes(render(size))
    print(f"wrote {name} ({size}x{size})")
