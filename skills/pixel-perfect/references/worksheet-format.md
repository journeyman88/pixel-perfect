# Worksheet format

A worksheet is one YAML, JSON or TOML file; the three map to the same data.
The full definition is the JSON Schema `worksheet.schema.json`: next to this
file when the skill was installed with `pixel-perfect skill --install`, and
in `schema/` of the pixel-perfect repository. `pixel-perfect validate` checks
both the schema and the rules it cannot express.

Every example below is a complete worksheet that validates, unless it is
marked as a fragment. Copy the smallest one that does what you need.

## Conventions

- The top level has up to eight lists, each optional except `palettes`:
  `palettes`, `sprites`, `flipbooks`, `panels`, `timelines`, `scenes`,
  `sequences`, and `exports`. A list, when present, is not empty.
- Every resource has an `id`, unique in its list. Fields starting with `_`
  hold the plain `id` of another resource of the kind they name.
- Sizes and coordinates are in pixels. `coordinates` is `[x, y]` of the
  top-left corner, x to the right, y down; negative values and values past
  the canvas are fine, the canvas clips.
- `zIndex` (default 0) orders drawing: higher on top, ties in list order,
  later on top.
- Animations count time in frame-units: `fps` frame-units per second, 1 to
  100. Durations, `start` and `at` are whole frame-units.
- A rendered animation can change at every frame-unit of every animation it
  contains: an 8 fps flipbook inside a 12 fps timeline runs on a 24 ticks
  per second clock. Consecutive identical frames are merged into one longer
  frame, so the `frameCount` of the manifest is often less than the number
  of frame-units, and frames can last different times. Timing is exact: a
  frame's duration is a fraction of a second, never rounded in APNG.
- `description` is accepted on almost everything and ignored when rendering.
- `$schema` (optional) points editors at the schema:

<!-- fragment -->
```yaml
$schema: ./worksheet.schema.json
description: Optional text about the worksheet.
```

## Palettes

```yaml
palettes:
  - id: warm
    colors:
      - { char: r, rgba: [220, 40, 60] }        # opaque: alpha defaults to 1
      - { char: h, rgba: [255, 255, 255, 0.6] } # alpha is 0.0 to 1.0
  - id: cold
    _palette: warm                              # inherits r and h
    colors:
      - { char: r, rgba: [40, 60, 220] }        # replaces r
      - { char: k, rgba: [0, 0, 0] }            # adds k
```

`char` is one visible character, never `.` (transparent) or `=` (reserved).
`colors` is required unless the palette has `_palette`.

## Sprites

```yaml
palettes:
  - id: warm
    colors:
      - { char: r, rgba: [220, 40, 60] }
      - { char: w, rgba: [255, 255, 255] }
  - id: cold
    _palette: warm
    colors:
      - { char: r, rgba: [40, 60, 220] }
sprites:
  - id: gem
    _palette: warm
    width: 4            # optional; when present, must match the rows
    height: 4
    lines:
      - ".rr."
      - "rwrr"
      - "rrrr"
      - ".rr."
  - id: gem-cold        # palette swap: same rows, other palette
    _sprite: gem
    _palette: cold
  - id: gem-cracked     # changed rows: row 2 replaced, `=` keeps the base pixel
    _sprite: gem
    overrideLines:
      "2": "r.=="
```

A sprite has either `_palette` and `lines`, or `_sprite` plus `_palette`
and/or `overrideLines`. All rows have the same width; every character is
in the resolved palette.

## Transforms

`transforms` is a list applied in order to a panel element, a flipbook frame,
or by a timeline's `appendTransforms`. After transforming, `coordinates` is
the top-left corner of the result.

```yaml
palettes:
  - id: p
    colors:
      - { char: r, rgba: [220, 40, 60] }
sprites:
  - id: arrow           # 3x2
    _palette: p
    lines:
      - "r.."
      - "rrr"
panels:
  - id: transforms
    width: 40
    height: 6
    elements:
      - _sprite: arrow  # mirror left-right; axis y mirrors top-bottom
        coordinates: [0, 0]
        transforms: [{ kind: flip, axis: x }]
      - _sprite: arrow  # clockwise, 90, 180 or 270; 90 and 270 swap width and height
        coordinates: [4, 0]
        transforms: [{ kind: rotate, degrees: 90 }]
      - _sprite: arrow  # nearest-neighbor resize to exactly 6x4
        coordinates: [8, 0]
        transforms: [{ kind: scale, width: 6, height: 4 }]
      - _sprite: arrow  # keep [x, y, width, height]; the area must fit the image
        coordinates: [16, 0]
        transforms: [{ kind: crop, area: [0, 1, 3, 1] }]
      - _sprite: arrow  # repeat from the top-left to exactly 9x4, cutting at the edges
        coordinates: [20, 0]
        transforms: [{ kind: tile, width: 9, height: 4 }]
      - _sprite: arrow  # chains apply in order
        coordinates: [32, 0]
        transforms:
          - { kind: rotate, degrees: 180 }
          - { kind: scale, width: 6, height: 4 }
```

Use `tile` for floors, walls and skies made of one small tile, instead of
writing long rows.

## Flipbooks

```yaml
palettes:
  - id: p
    colors:
      - { char: k, rgba: [20, 20, 30] }
      - { char: w, rgba: [255, 255, 255] }
sprites:
  - id: eye-open
    _palette: p
    lines:
      - "kkk"
      - "kwk"
  - id: eye-closed
    _palette: p
    lines:
      - "..."
      - "kkk"
flipbooks:
  - id: blink
    width: 3            # canvas; frames are clipped to it
    height: 2
    fps: 4              # frame-units per second
    frames:             # shown in order, then the flipbook loops
      - { _sprite: eye-open, coordinates: [0, 0], duration: 7 }   # 7/4 s
      - { _sprite: eye-closed, coordinates: [0, 0], duration: 1 } # 1/4 s
```

Frames also take `transforms`. The flipbook renders as an APNG that loops on
the sum of its durations (2 s here).

## Panels

```yaml
palettes:
  - id: p
    colors:
      - { char: g, rgba: [40, 140, 60] }
      - { char: y, rgba: [250, 220, 60] }
sprites:
  - id: grass
    _palette: p
    lines: ["g"]
  - id: star
    _palette: p
    lines:
      - ".y."
      - "yyy"
      - ".y."
flipbooks:
  - id: twinkle
    width: 3
    height: 3
    fps: 2
    frames:
      - { _sprite: star, coordinates: [0, 0], duration: 1 }
      - { _sprite: star, coordinates: [0, 1], duration: 1 }
panels:
  - id: field
    width: 16
    height: 8
    elements:
      - _sprite: grass
        coordinates: [0, 6]
        transforms: [{ kind: tile, width: 16, height: 2 }]
      - { id: star, _sprite: star, coordinates: [2, 1], zIndex: 1 }
      - { _flipbook: twinkle, coordinates: [10, 1] }       # animates the panel
      - { _sprite: star, coordinates: [-1, 5] }            # partly outside: clipped
      - { _sprite: star, coordinates: [6, 2], visible: false }
```

An element has exactly one of `_sprite` and `_flipbook`. An `id` is needed
only when a timeline targets the element. A panel with a flipbook renders as
an animation.

## Timelines

A timeline animates the elements of one panel. Every loop starts from the
panel as written.

```yaml
palettes:
  - id: p
    colors:
      - { char: r, rgba: [220, 40, 60] }
      - { char: y, rgba: [250, 220, 60] }
sprites:
  - id: ball
    _palette: p
    lines: ["rr", "rr"]
  - id: lamp-off
    _palette: p
    lines: ["r"]
  - id: lamp-on
    _palette: p
    lines: ["y"]
flipbooks:
  - id: lamp
    width: 1
    height: 1
    fps: 4
    frames:
      - { _sprite: lamp-off, coordinates: [0, 0], duration: 2 }
      - { _sprite: lamp-on, coordinates: [0, 0], duration: 2 }
panels:
  - id: stage
    width: 16
    height: 4
    elements:
      - { id: ball, _sprite: ball, coordinates: [0, 2] }
      - { id: lamp, _flipbook: lamp, coordinates: [15, 0] }
timelines:
  - id: roll
    _panel: stage
    fps: 4
    duration: 16        # frame-units: 4 s
    transitions:
      # Gradual: from where the element is at `start` to `coordinates`
      # at `start + duration`, which must not pass the timeline's duration.
      - { kind: moveTo, _element: ball, start: 0, duration: 8, coordinates: [14, 2] }
      - { kind: moveTo, _element: ball, start: 8, duration: 8, coordinates: [0, 2] }
      # Instant, at frame-unit `at`, which must be less than the duration.
      - { kind: setVisible, _element: lamp, at: 12, value: false }
      - { kind: moveToZ, _element: ball, at: 4, value: 2 }
      - { kind: appendTransforms, _element: ball, at: 8, transforms: [{ kind: flip, axis: x }] }
      - { kind: resetTransforms, _element: ball, at: 15 }   # drops appended transforms only
      - { kind: seekFlipbook, _element: lamp, at: 6, frameIndex: 1 } # index into `frames`
```

`seekFlipbook` targets a flipbook element. Two `moveTo` on one element must
not overlap in time.

How `moveTo` moves: linearly, from the position the element has at `start`
(as written in the panel, or where an earlier `moveTo` left it) to
`coordinates`, which are whole pixels. At frame-unit `t` the offset from the
start position is `(end − start position) · (t − start) / duration`, rounded
to the nearest pixel, halves away from zero, so a movement to the left
mirrors the same movement to the right. At `start + duration` the element is
exactly at `coordinates`, and it stays there until another `moveTo` or the
end of the loop. A speed of a whole number of pixels per frame-unit never
rounds.

## Scenes

A scene stacks panels and timelines as layers. Each layer is flattened on its
own canvas first, then drawn.

```yaml
palettes:
  - id: p
    colors:
      - { char: b, rgba: [40, 60, 120] }
      - { char: g, rgba: [40, 140, 60] }
      - { char: y, rgba: [250, 220, 60, 0.5] }
sprites:
  - id: sky
    _palette: p
    lines: ["b"]
  - id: ground
    _palette: p
    lines: ["g"]
  - id: glow
    _palette: p
    lines: ["y"]
panels:
  - id: back
    width: 8
    height: 8
    elements:
      - _sprite: sky
        coordinates: [0, 0]
        transforms: [{ kind: scale, width: 8, height: 8 }]
  - id: front
    width: 8
    height: 2
    elements:
      - _sprite: ground
        coordinates: [0, 0]
        transforms: [{ kind: tile, width: 8, height: 2 }]
  - id: light
    width: 4
    height: 4
    elements:
      - _sprite: glow
        coordinates: [0, 0]
        transforms: [{ kind: scale, width: 4, height: 4 }]
scenes:
  - id: night
    width: 8
    height: 8
    layers:
      - { _panel: back, coordinates: [0, 0] }
      - { _panel: front, coordinates: [0, 6], zIndex: 1 }
      - { id: light, _panel: light, coordinates: [2, 2], zIndex: 2, visible: false }
```

A layer has exactly one of `_panel` and `_timeline`; a layer with
`_timeline` animates the scene. An `id` is needed only when a sequence
targets the layer.

## Sequences

A sequence animates the layers of one scene, as a timeline animates the
elements of a panel. Moving a plane wider than the canvas by exactly one tile
per loop gives a seamless parallax.

```yaml
palettes:
  - id: p
    colors:
      - { char: b, rgba: [40, 60, 120] }
      - { char: h, rgba: [60, 90, 80] }
      - { char: y, rgba: [250, 220, 60, 0.5] }
sprites:
  - id: sky
    _palette: p
    lines: ["b"]
  - id: hill            # one 8-pixel tile
    _palette: p
    lines:
      - "...hh..."
      - ".hhhhhh."
      - "hhhhhhhh"
  - id: glow
    _palette: p
    lines: ["y"]
panels:
  - id: sky
    width: 16
    height: 8
    elements:
      - _sprite: sky
        coordinates: [0, 0]
        transforms: [{ kind: scale, width: 16, height: 8 }]
  - id: hills           # one tile wider than the scene
    width: 24
    height: 3
    elements:
      - _sprite: hill
        coordinates: [0, 0]
        transforms: [{ kind: tile, width: 24, height: 3 }]
  - id: light
    width: 16
    height: 8
    elements:
      - _sprite: glow
        coordinates: [0, 0]
        transforms: [{ kind: scale, width: 16, height: 8 }]
scenes:
  - id: valley
    width: 16
    height: 8
    layers:
      - { _panel: sky, coordinates: [0, 0] }
      - { id: hills, _panel: hills, coordinates: [0, 5], zIndex: 1 }
      - { id: light, _panel: light, coordinates: [0, 0], zIndex: 2, visible: false }
sequences:
  - id: valley-scroll
    _scene: valley
    fps: 8
    duration: 16        # frame-units: 2 s
    actions:
      - { kind: moveTo, _layer: hills, start: 0, duration: 16, coordinates: [-8, 5] }
      - { kind: setVisible, _layer: light, at: 8, value: true }
      - { kind: moveToZ, _layer: light, at: 12, value: 0 }
```

Actions are `moveTo`, `setVisible` and `moveToZ`, with the same timing and
movement rules as timeline transitions; `_layer` names a layer `id` of the
scene. A
sequence renders to `sequences/<id>.png`.

## Exports

<!-- fragment -->
```yaml
exports:
  - /sprites/gem
  - /flipbooks/blink
  - /scenes/night
```

Pointers are `/<list>/<id>` for `sprites`, `flipbooks`, `panels`,
`timelines`, `scenes` and `sequences`; palettes are not rendered. Without
`exports`, every resource of those lists is rendered. Each renders to
`<output-path>/<list>/<id>.png`.

## JSON and TOML

The same data in the other formats. JSON:

```json
{
  "palettes": [{ "id": "p", "colors": [{ "char": "r", "rgba": [220, 40, 60] }] }],
  "sprites": [{ "id": "dot", "_palette": "p", "lines": ["r.", ".r"] }]
}
```

TOML, with an array of tables per list:

```toml
[[palettes]]
id = "p"
colors = [{ char = "r", rgba = [220, 40, 60] }]

[[sprites]]
id = "dot"
_palette = "p"
lines = ["r.", ".r"]
```

## Complete example

A palette, two sprites, a flipbook built from them, and a panel that plays
the flipbook over a background.

```yaml
palettes:
  - id: heart
    colors:
      - { char: r, rgba: [220, 40, 60] }
      - { char: d, rgba: [120, 10, 30] }
      - { char: h, rgba: [255, 255, 255, 0.6] }
      - { char: b, rgba: [30, 30, 50] }
sprites:
  - id: heart
    _palette: heart
    lines:
      - ".rr.rr."
      - "rhrrrrr"
      - "rrrrrrr"
      - ".rrrrr."
      - "..rrr.."
      - "...r..."
  - id: heart-dark
    _sprite: heart
    overrideLines:
      "1": "dhddddd"
      "2": "ddddddd"
      "3": ".ddddd."
      "4": "..ddd.."
      "5": "...d..."
  - id: backdrop
    _palette: heart
    lines: ["b"]
flipbooks:
  - id: beat
    width: 7
    height: 6
    fps: 4
    frames:
      - { _sprite: heart, coordinates: [0, 0], duration: 3 }
      - { _sprite: heart-dark, coordinates: [0, 0], duration: 1 }
panels:
  - id: card
    width: 11
    height: 10
    elements:
      - _sprite: backdrop
        coordinates: [0, 0]
        transforms: [{ kind: scale, width: 11, height: 10 }]
      - { _flipbook: beat, coordinates: [2, 2], zIndex: 1 }
exports:
  - /sprites/heart
  - /flipbooks/beat
  - /panels/card
```

The first row of `heart-dark` is inherited unchanged. Rendered with:

```sh
pixel-perfect render heart.yaml --output-path out --scale 8 --log-format json
```

it writes `out/sprites/heart.png` (56×48), `out/flipbooks/beat.png` and
`out/panels/card.png` (APNGs looping every second) and `out/manifest.json`.
