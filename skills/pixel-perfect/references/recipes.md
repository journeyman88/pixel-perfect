# Recipes

Which primitive to reach for, by what you want to show. These are
suggestions, not limits: every primitive combines with every other, and an
effect missing here may still be one combination away. Start from the goal,
not from the primitive you used last.

## By goal

| You want | Reach for | See |
|---|---|---|
| A large flat or graded area: sky, water, a wall | A 1-pixel or 1xN sprite enlarged with `scale` | [Areas](#areas-and-textures) |
| A repeated texture: grass, bricks, stars, ripples | A small sprite repeated with `tile` | [Areas](#areas-and-textures) |
| The same thing in other colors | A derived sprite with `_palette` | [Variants](#variants-and-symmetry) |
| The same thing slightly changed: a pose, a step | A derived sprite with `overrideLines`, `=` keeps a pixel | [Variants](#variants-and-symmetry) |
| Mirrored or rotated shapes: corners, banks, frames | One piece drawn again with `flip` and `rotate` | [Variants](#variants-and-symmetry) |
| A color that changes over time: sky, fading light, cooling metal | A flipbook of derived sprites, one palette per step | [Colors over time](#colors-over-time) |
| A whole area darker, warmer or foggier | One translucent pixel enlarged with `scale` over it | [Light and shade](#light-and-shade) |
| Light that changes gradually over an area | That pixel in a flipbook of palettes, alpha and color interpolated | [Light and shade](#light-and-shade) |
| Something that appears or vanishes at once | `setVisible` | [Worksheet format](worksheet-format.md#timelines) |
| Something that moves | `moveTo` in a timeline (an element) or a sequence (a layer) | [Worksheet format](worksheet-format.md#timelines) |
| Something that turns around | `appendTransforms` with `flip` | [Worksheet format](worksheet-format.md#timelines) |
| Several animations that stay in step | Loop lengths equal, or dividing each other | [Timing](#keeping-animations-in-step) |

Where the animation lives:

- **Flipbook**: the frames of one thing, a walk cycle or the steps of a
  color change, at a fixed position.
- **Timeline**: elements of one panel that move, show, hide or flip.
- **Sequence**: whole planes of a scene that move, show or hide, such as
  parallax layers, the sun and the moon.

## Areas and textures

Draw an area at its smallest and let a transform cover the canvas. A
gradient of N bands is a 1xN sprite: `scale` stretches each pixel into a
band. A texture is a small tile: `tile` repeats it and cuts it at the edges.
Transparent pixels in a tile let what is below show through, so a sparse tile
of grass blades over a one-pixel grass fill makes a whole meadow.

```yaml
palettes:
  - id: p
    colors:
      - { char: a, rgba: [58, 112, 196] }
      - { char: b, rgba: [127, 170, 221] }
      - { char: c, rgba: [196, 228, 246] }
      - { char: g, rgba: [92, 154, 64] }
      - { char: d, rgba: [66, 124, 50] }
sprites:
  - id: sky             # three bands
    _palette: p
    lines: ["a", "b", "c"]
  - id: grass           # one pixel
    _palette: p
    lines: ["g"]
  - id: blades          # sparse tile: the grass shows between the blades
    _palette: p
    lines:
      - "...."
      - ".d.."
      - "d.d."
      - "...."
panels:
  - id: field
    width: 64
    height: 48
    elements:
      - _sprite: sky
        coordinates: [0, 0]
        transforms: [{ kind: scale, width: 64, height: 24 }]
      - _sprite: grass
        coordinates: [0, 24]
        transforms: [{ kind: scale, width: 64, height: 24 }]
      - _sprite: blades
        coordinates: [0, 24]
        transforms: [{ kind: tile, width: 64, height: 24 }]
```

## Variants and symmetry

Before drawing a second sprite, check whether it is a variant of one you
have:

- other colors only: `_sprite` and `_palette`, no rows at all;
- a few rows differ: `_sprite` and `overrideLines`, with `=` for every pixel
  that stays;
- both: a derived sprite can derive from another derived sprite, so a
  recolored second frame is `_sprite: <second frame>` with the new
  `_palette`.

For shapes with symmetry, draw one part and place it again with `flip` and
`rotate`: the four corners of a rounded pond are one corner sprite, the two
halves of a curtain one half.

## Colors over time

A palette does not change over time, but a flipbook can show the same rows
with a different palette in every frame. Each step is a derived sprite of one
line; the flipbook shows them in order. More steps, each shorter, give a
smoother change; between changes, a single long frame holds the color.

```yaml
palettes:
  - id: day
    colors:
      - { char: a, rgba: [58, 112, 196] }
      - { char: b, rgba: [196, 228, 246] }
  - id: dusk-1
    _palette: day
    colors:
      - { char: a, rgba: [55, 80, 158] }
      - { char: b, rgba: [226, 167, 128] }
  - id: dusk-2
    _palette: day
    colors:
      - { char: a, rgba: [52, 48, 120] }
      - { char: b, rgba: [255, 140, 70] }
  - id: night
    _palette: day
    colors:
      - { char: a, rgba: [4, 6, 20] }
      - { char: b, rgba: [24, 34, 72] }
sprites:
  - id: sky
    _palette: day
    lines: ["a", "b"]
  - { id: sky-dusk-1, _sprite: sky, _palette: dusk-1 }
  - { id: sky-dusk-2, _sprite: sky, _palette: dusk-2 }
  - { id: sky-night, _sprite: sky, _palette: night }
flipbooks:
  - id: sky
    width: 32
    height: 16
    fps: 4
    frames:             # 6 s of day, a 1.5 s change, 4 s of night
      - { _sprite: sky, coordinates: [0, 0], duration: 24, transforms: [{ kind: scale, width: 32, height: 16 }] }
      - { _sprite: sky-dusk-1, coordinates: [0, 0], duration: 2, transforms: [{ kind: scale, width: 32, height: 16 }] }
      - { _sprite: sky-dusk-2, coordinates: [0, 0], duration: 2, transforms: [{ kind: scale, width: 32, height: 16 }] }
      - { _sprite: sky-night, coordinates: [0, 0], duration: 16, transforms: [{ kind: scale, width: 32, height: 16 }] }
```

For many steps, compute the intermediate colors (linear interpolation of each
channel is enough) with a script and paste the palettes, rather than writing
them by hand. Prefer this to stacking layers and switching them with
`setVisible`, which can only jump from one color to the next.

## Light and shade

To darken, warm or fog a whole area, put one translucent pixel over it,
enlarged with `scale`: everything below blends with it, including colors
that are in no palette. To change the light over time, make that pixel the
sprite of a flipbook of palettes, as in
[Colors over time](#colors-over-time), and interpolate alpha as well as
color; alpha `0` gives a step with no light at all.

```yaml
palettes:
  - id: light
    colors:
      - { char: s, rgba: [255, 110, 40, 0] }
  - id: warm
    _palette: light
    colors:
      - { char: s, rgba: [255, 110, 40, 0.18] }
  - id: dark
    _palette: light
    colors:
      - { char: s, rgba: [10, 14, 52, 0.6] }
  - id: land
    colors:
      - { char: g, rgba: [92, 154, 64] }
sprites:
  - id: grass
    _palette: land
    lines: ["g"]
  - id: light
    _palette: light
    lines: ["s"]
  - { id: light-warm, _sprite: light, _palette: warm }
  - { id: light-dark, _sprite: light, _palette: dark }
flipbooks:
  - id: light
    width: 32
    height: 16
    fps: 4
    frames:
      - { _sprite: light, coordinates: [0, 0], duration: 24, transforms: [{ kind: scale, width: 32, height: 16 }] }
      - { _sprite: light-warm, coordinates: [0, 0], duration: 4, transforms: [{ kind: scale, width: 32, height: 16 }] }
      - { _sprite: light-dark, coordinates: [0, 0], duration: 16, transforms: [{ kind: scale, width: 32, height: 16 }] }
panels:
  - id: meadow
    width: 32
    height: 16
    elements:
      - _sprite: grass
        coordinates: [0, 0]
        transforms: [{ kind: scale, width: 32, height: 16 }]
      - { _flipbook: light, coordinates: [0, 0], zIndex: 1 }
```

Whatever must stay bright, such as a moon's reflection, a lit window or
fireflies, goes above the shade (a higher `zIndex` or a later layer).

## Keeping animations in step

Every flipbook, timeline and sequence loops on its own length, and an
animation that contains others loops when all of them are back at their
start. Lengths that are equal, or that divide each other, keep the whole in
step: a sky flipbook of 32 s, a timeline of 32 s and a sequence of 32 s
stay together, as do a 1 s walk cycle and a 4 s timeline. Lengths such as
3 s and 5 s still render, but the result loops only every 15 s.

Count lengths in seconds, not in frame-units: a flipbook at 8 fps whose
durations add up to 256, and a sequence at 4 fps with `duration` 128, both
last 32 s.

Long holds cost little: consecutive identical frames are merged into one,
so a frame that lasts 50 frame-units adds no more to the file than one that
lasts 1. What adds to the file is change: every frame-unit where something
moves or changes color is a new frame.
