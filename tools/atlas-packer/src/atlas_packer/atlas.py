# SPDX-License-Identifier: Apache-2.0
# Copyright 2026 The pixel-perfect Authors

"""Builds the atlas image and its description from a manifest."""

import math
from dataclasses import dataclass
from fractions import Fraction
from importlib.metadata import version
from pathlib import Path
from typing import Any

from PIL import Image

from . import PackError
from .packing import Rect, pack

IMAGE_NAME = "atlas.png"


@dataclass
class Sprite:
    """One image to pack: a static resource or a frame of an animation."""

    name: str
    image: Image.Image
    duration: int | None = None


def build(
    manifest: dict[str, Any], root: Path, padding: int
) -> tuple[Image.Image, dict[str, Any]]:
    """Packs the images of `manifest`, whose paths are relative to `root`.

    Returns the atlas and its description in TexturePacker's "JSON (Hash)"
    format.
    """
    sprites: list[Sprite] = []
    animations: dict[str, list[str]] = {}
    for entry in manifest["files"]:
        name = entry["id"]
        size = (entry["width"], entry["height"])
        if entry["kind"] == "static":
            sprites.append(Sprite(name, read_image(root / entry["path"], size)))
            continue
        frames = [
            Sprite(
                f"{name}/{frame['index']}", read_image(root / frame["path"], size), ms
            )
            for frame, ms in zip(
                entry["frames"], milliseconds(entry["frames"]), strict=True
            )
        ]
        sprites += frames
        animations[name] = [frame.name for frame in frames]

    if not sprites:
        raise PackError("the manifest lists no images")
    names: set[str] = set()
    for sprite in sprites:
        if sprite.name in names:
            raise PackError(f"two images would both be called {sprite.name}")
        names.add(sprite.name)

    rects, width, height = pack([s.image.size for s in sprites], padding)
    atlas = Image.new("RGBA", (width, height))
    for sprite, rect in zip(sprites, rects, strict=True):
        atlas.paste(sprite.image, (rect.x, rect.y))

    description = {
        "frames": {
            s.name: describe(s, rect) for s, rect in zip(sprites, rects, strict=True)
        },
        "animations": animations,
        "meta": {
            "app": "atlas-packer",
            "version": version("atlas-packer"),
            "image": IMAGE_NAME,
            "format": "RGBA8888",
            "size": {"w": width, "h": height},
            "scale": "1",
        },
    }
    return atlas, description


def read_image(path: Path, size: tuple[int, int]) -> Image.Image:
    try:
        with Image.open(path) as file:
            image = file.convert("RGBA")
    except (OSError, Image.DecompressionBombError) as e:
        raise PackError(f"{path}: cannot read the image: {e}") from e
    if image.size != size:
        raise PackError(
            f"{path}: the image is {image.width}x{image.height}, "
            f"but the manifest says {size[0]}x{size[1]}"
        )
    return image


def milliseconds(frames: list[dict[str, Any]]) -> list[int]:
    """Durations of `frames` in whole milliseconds.

    The end time of each frame is rounded, not its duration, so that rounding
    errors never add up over the loop.
    """
    durations = []
    time = Fraction(0)
    previous_end = 0
    for frame in frames:
        time += Fraction(frame["duration"]["num"], frame["duration"]["den"])
        end = math.floor(time * 1000 + Fraction(1, 2))
        durations.append(end - previous_end)
        previous_end = end
    return durations


def describe(sprite: Sprite, rect: Rect) -> dict[str, Any]:
    frame = {
        "frame": rect._asdict(),
        "rotated": False,
        "trimmed": False,
        "spriteSourceSize": {"x": 0, "y": 0, "w": rect.w, "h": rect.h},
        "sourceSize": {"w": rect.w, "h": rect.h},
    }
    if sprite.duration is not None:
        frame["duration"] = sprite.duration
    return frame
