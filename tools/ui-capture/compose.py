#!/usr/bin/env python3
"""Compose the XELOXY parity images.

Each parity image puts the reference on the left and the release build on the
right, on a white sheet with a 16 px margin and a 16 px gap. The reference is
the approved mockup for the seven mockup screens, and the OpenWork
application itself for the two OpenWork screens.

Usage:
    python tools/ui-capture/compose.py [--out docs/screenshots/parity]
"""

import argparse
import os

from PIL import Image

MARGIN = 16
GAP = 16

# reference, release build, output name
PAIRS = [
    ("docs/ui-mockup/png/home.png", "docs/screenshots/wp-b-home.png", "parity-home.png"),
    ("docs/ui-mockup/png/new-chat.png", "docs/screenshots/wp-b-new-chat.png", "parity-new-chat.png"),
    (
        "docs/ui-mockup/png/connect-a-provider.png",
        "docs/screenshots/wp-b-connect-a-provider.png",
        "parity-connect-a-provider.png",
    ),
    (
        "docs/ui-mockup/png/providers-and-models.png",
        "docs/screenshots/wp-b-providers-and-models.png",
        "parity-providers-and-models.png",
    ),
    (
        "docs/ui-mockup/png/local-models.png",
        "docs/screenshots/wp-b-local-models.png",
        "parity-local-models.png",
    ),
    (
        "docs/ui-mockup/png/permissions.png",
        "docs/screenshots/wp-b-permissions.png",
        "parity-permissions.png",
    ),
    (
        "docs/ui-mockup/png/tools-and-mcp.png",
        "docs/screenshots/wp-b-tools-and-mcp.png",
        "parity-tools-and-mcp.png",
    ),
    (
        "research/openwork-ui/02-dashboard.png",
        "docs/screenshots/wp-b-home.png",
        "parity-openwork-dashboard.png",
    ),
    (
        "research/openwork-ui/01-current.png",
        "docs/screenshots/wp-b-shell-session.png",
        "parity-openwork-session.png",
    ),
]


def compose(reference_path, app_path, out_path):
    reference = Image.open(reference_path).convert("RGB")
    app = Image.open(app_path).convert("RGB")
    width = MARGIN * 2 + reference.width + GAP + app.width
    height = MARGIN * 2 + max(reference.height, app.height)
    sheet = Image.new("RGB", (width, height), (255, 255, 255))
    sheet.paste(reference, (MARGIN, MARGIN))
    sheet.paste(app, (MARGIN + reference.width + GAP, MARGIN))
    sheet.save(out_path)
    return sheet.size


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("--out", default="docs/screenshots/parity")
    args = parser.parse_args()
    os.makedirs(args.out, exist_ok=True)

    for reference, app, name in PAIRS:
        for path in (reference, app):
            if not os.path.exists(path):
                raise SystemExit(f"missing: {path}")
        out = os.path.join(args.out, name)
        size = compose(reference, app, out)
        print(f"wrote {out} ({size[0]}x{size[1]})")


if __name__ == "__main__":
    main()
