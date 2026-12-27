"""Draws Atoll's logo: the suite tile and its hanging island, with a broken reef ring below.

Usage: python assets/logo.py   (needs cairosvg and pillow)
"""
import io
import math
import os

import cairosvg
from PIL import Image

HERE = os.path.dirname(os.path.abspath(__file__))
SIZES = [16, 20, 24, 32, 40, 48, 64, 128, 256]


def tile(inset):
    r, points = 128 - inset, []
    for step in range(180):
        a = step * math.tau / 180
        x, y = math.cos(a), math.sin(a)
        points.append(f"{128 + r * math.copysign(abs(x) ** 0.4, x):.2f},{128 + r * math.copysign(abs(y) ** 0.4, y):.2f}")
    return " ".join(points)


def reef(small):
    """Arcs of one ellipse; the gaps are the channels into the lagoon."""
    cx, cy, rx, ry = 128, 162, 74, 50
    width = 30 if small else 21
    arcs = [(20, 168), (212, 338)] if small else [(8, 82), (106, 196), (222, 268), (292, 342)]
    out = "" if small else f'<ellipse cx="{cx}" cy="{cy}" rx="{rx - 22}" ry="{ry - 20}" fill="url(#lagoon)" opacity="0.28"/>'
    for start, end in arcs:
        a, b = math.radians(start), math.radians(end)
        x0, y0 = cx + rx * math.cos(a), cy + ry * math.sin(a)
        x1, y1 = cx + rx * math.cos(b), cy + ry * math.sin(b)
        out += f'<path d="M{x0:.1f} {y0:.1f} A{rx} {ry} 0 0 1 {x1:.1f} {y1:.1f}" fill="none" stroke="url(#lagoon)" stroke-width="{width}" stroke-linecap="round"/>'
    return out


def svg(small=False):
    w, h, r = (66, 56, 24) if small else (60, 50, 24)
    left, right = 128 - w, 128 + w
    island = f"M{left - 16} 0 H{right + 16} Q{right} 2 {right} 20 V{h - r} Q{right} {h} {right - r} {h} H{left + r} Q{left} {h} {left} {h - r} V20 Q{left} 2 {left - 16} 0Z"
    return f"""<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 256 256"><defs>
<clipPath id="tile"><polygon points="{tile(6)}"/></clipPath>
<linearGradient id="night" x1="0" y1="0" x2="0" y2="1"><stop offset="0" stop-color="#17181c"/><stop offset="1" stop-color="#050506"/></linearGradient>
<linearGradient id="lagoon" gradientUnits="userSpaceOnUse" x1="0" y1="225" x2="0" y2="100"><stop offset="0" stop-color="#17a8a0"/><stop offset="1" stop-color="#93f0dd"/></linearGradient></defs>
<polygon points="{tile(6)}" fill="url(#night)"/>
<g clip-path="url(#tile)">{reef(small)}<path transform="translate(0 6)" d="{island}" fill="#f5f6f8"/></g>
<polygon points="{tile(8)}" fill="none" stroke="#fff" stroke-opacity="0.16" stroke-width="{6 if small else 4}"/></svg>"""


def picture(size):
    data = cairosvg.svg2png(bytestring=svg(size <= 32).encode(), output_width=size * 4, output_height=size * 4)
    return Image.open(io.BytesIO(data)).convert("RGBA").resize((size, size), Image.LANCZOS)


if __name__ == "__main__":
    images = [picture(size) for size in SIZES]
    images[-1].save(f"{HERE}/icon.ico", sizes=[(s, s) for s in SIZES], append_images=images[:-1])
    images[-1].save(f"{HERE}/icon.png")
    with open(f"{HERE}/icon.svg", "w") as file:
        file.write(svg())
