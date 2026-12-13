# SPDX-License-Identifier: Apache-2.0
# Copyright 2026 The pixel-perfect Authors

"""Places rectangles in rows, without overlaps."""

import math
from typing import NamedTuple


class Rect(NamedTuple):
    x: int
    y: int
    w: int
    h: int


def pack(sizes: list[tuple[int, int]], padding: int) -> tuple[list[Rect], int, int]:
    """Places each size at least `padding` pixels away from the others.

    Returns the rectangles, in the order of `sizes`, and the size of the atlas.
    This is shelf packing: from the tallest to the shortest, left to right, with
    a new row when one is full. It is simple and deterministic, not optimal.
    """
    # Aim for a square, but always fit the widest image.
    area = sum((w + padding) * (h + padding) for w, h in sizes)
    max_width = max([math.isqrt(area), *(w for w, _ in sizes)])

    rects: dict[int, Rect] = {}
    x = y = row_height = 0
    for i in sorted(range(len(sizes)), key=lambda i: (-sizes[i][1], -sizes[i][0], i)):
        w, h = sizes[i]
        if x > 0 and x + w > max_width:
            x = 0
            y += row_height + padding
            row_height = 0
        rects[i] = Rect(x, y, w, h)
        x += w + padding
        row_height = max(row_height, h)

    width = max((r.x + r.w for r in rects.values()), default=0)
    height = max((r.y + r.h for r in rects.values()), default=0)
    return [rects[i] for i in range(len(sizes))], width, height
