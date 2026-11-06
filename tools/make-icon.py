"""Draw the XELOXY source icon.

The mark is a hexagonal aperture with a bright core, drawn from the same
palette the application uses. It is generated rather than hand-drawn so
the shape stays identical on every machine that builds the project.

Run:  python tools/make-icon.py
Out:  crates/xeloxy-desktop/icons/source.png  (1024x1024)
"""

from __future__ import annotations

import math
from pathlib import Path

from PIL import Image, ImageDraw

SIZE = 1024
ROOT = Path(__file__).resolve().parent.parent
OUT = ROOT / "crates" / "xeloxy-desktop" / "icons" / "source.png"

BACKGROUND = (5, 7, 13, 255)
RING = (34, 211, 238, 255)
RING_SOFT = (99, 102, 241, 255)
CORE = (224, 242, 254, 255)


def hexagon(cx: float, cy: float, radius: float, rotation: float) -> list[tuple[float, float]]:
    """The six corners of a hexagon, flat side up."""
    return [
        (
            cx + radius * math.cos(rotation + index * math.pi / 3),
            cy + radius * math.sin(rotation + index * math.pi / 3),
        )
        for index in range(6)
    ]


def main() -> None:
    # A supersampled canvas keeps the edges clean when it is scaled down.
    scale = 4
    canvas = Image.new("RGBA", (SIZE * scale, SIZE * scale), BACKGROUND)
    draw = ImageDraw.Draw(canvas)

    centre = SIZE * scale / 2
    unit = SIZE * scale

    # The outer hexagon.
    draw.polygon(
        hexagon(centre, centre, unit * 0.40, math.pi / 6),
        outline=RING_SOFT,
        width=int(unit * 0.012),
    )

    # The inner hexagon, turned the other way.
    draw.polygon(
        hexagon(centre, centre, unit * 0.29, -math.pi / 6),
        outline=RING,
        width=int(unit * 0.016),
    )

    # Six spokes from the inner ring towards the outer one.
    for index in range(6):
        angle = math.pi / 6 + index * math.pi / 3
        inner = (
            centre + unit * 0.29 * math.cos(angle),
            centre + unit * 0.29 * math.sin(angle),
        )
        outer = (
            centre + unit * 0.40 * math.cos(angle),
            centre + unit * 0.40 * math.sin(angle),
        )
        draw.line([inner, outer], fill=RING_SOFT, width=int(unit * 0.010))

    # The core.
    core_radius = unit * 0.115
    draw.ellipse(
        [
            centre - core_radius,
            centre - core_radius,
            centre + core_radius,
            centre + core_radius,
        ],
        fill=CORE,
    )

    # A soft halo so the mark does not look flat on a dark task bar.
    halo = Image.new("RGBA", canvas.size, (0, 0, 0, 0))
    halo_draw = ImageDraw.Draw(halo)
    halo_radius = unit * 0.20
    halo_draw.ellipse(
        [
            centre - halo_radius,
            centre - halo_radius,
            centre + halo_radius,
            centre + halo_radius,
        ],
        fill=(34, 211, 238, 70),
    )
    halo = halo.filter(__import__("PIL.ImageFilter", fromlist=["ImageFilter"]).GaussianBlur(unit * 0.05))
    canvas = Image.alpha_composite(halo, canvas)

    canvas = canvas.resize((SIZE, SIZE), Image.LANCZOS)
    OUT.parent.mkdir(parents=True, exist_ok=True)
    canvas.save(OUT)
    print(f"wrote {OUT} ({OUT.stat().st_size} bytes)")


if __name__ == "__main__":
    main()
