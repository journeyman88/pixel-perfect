# SPDX-License-Identifier: Apache-2.0
# Copyright 2026 The pixel-perfect Authors

"""The command line."""

import argparse
import json
import sys
from pathlib import Path

from . import PackError, manifest
from .atlas import IMAGE_NAME, build


def padding(text: str) -> int:
    value = int(text)
    if value < 0:
        raise ValueError
    return value


def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(
        prog="atlas-packer",
        description="Pack the images of a pixel-perfect render into a texture atlas.",
    )
    parser.add_argument("manifest", type=Path, help="manifest.json of the render")
    parser.add_argument(
        "-o",
        "--output-path",
        type=Path,
        required=True,
        help="directory for atlas.png and atlas.json, created if missing",
    )
    parser.add_argument(
        "--padding",
        type=padding,
        default=2,
        metavar="PIXELS",
        help="transparent pixels between images (default: %(default)s)",
    )
    args = parser.parse_args(argv)

    try:
        document = manifest.load(args.manifest)
        atlas, description = build(document, args.manifest.parent, args.padding)
        args.output_path.mkdir(parents=True, exist_ok=True)
        atlas.save(args.output_path / IMAGE_NAME)
        (args.output_path / "atlas.json").write_text(
            json.dumps(description, indent=2, ensure_ascii=False) + "\n",
            encoding="utf-8",
            newline="\n",
        )
    except (PackError, OSError) as e:
        print(f"error: {e}", file=sys.stderr)
        return 1
    print(
        f"{len(description['frames'])} images in a "
        f"{atlas.width}x{atlas.height} atlas: {args.output_path / IMAGE_NAME}"
    )
    return 0
