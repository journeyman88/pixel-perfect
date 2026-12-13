# atlas-packer

An example of how to use the `manifest.json` of a pixel-perfect render: it packs
the images into one texture atlas, described in TexturePacker's "JSON (Hash)"
format, which many game engines and libraries can read.

Like every tool in this directory, it is provided as is: see the
[README](../README.md).

## Usage

It needs [uv](https://docs.astral.sh/uv/). Render with `--single-frames`, so
that each frame of an animation is an image of its own, then pack. From this
directory:

```sh
pixel-perfect render ../../examples/animation.yaml -o out --single-frames
uv run atlas-packer out/manifest.json -o atlas
```

This writes `atlas/atlas.png` and `atlas/atlas.json`. `--padding <PIXELS>` sets
the transparent space between images, 2 pixels by default. There is none around
the border.

The manifest is checked against its [schema](../../schema/manifest.schema.json)
first: the one `pixel-perfect schema manifest` prints, if `pixel-perfect` is in
the `PATH`, otherwise the copy in this package. An animation written as a single file (`kind` `animation`) is an error:
render again with `--single-frames`.

## Output

```json
{
  "frames": {
    "/flipbooks/walk/0": {
      "frame": { "x": 0, "y": 0, "w": 16, "h": 16 },
      "rotated": false,
      "trimmed": false,
      "spriteSourceSize": { "x": 0, "y": 0, "w": 16, "h": 16 },
      "sourceSize": { "w": 16, "h": 16 },
      "duration": 125
    }
  },
  "animations": { "/flipbooks/walk": ["/flipbooks/walk/0"] },
  "meta": { "image": "atlas.png", "size": { "w": 16, "h": 16 }, "scale": "1" }
}
```

- Names come from the `id`s of the manifest, not from the paths, so they stay
  the same with `--safe-build`. Frames of an animation add `/<index>`.
- `animations` lists the frames of each animation in playback order.
- `duration`, in milliseconds, is not a TexturePacker field: it is the one
  Aseprite adds to the same format. The manifest has exact fractions; here the
  end time of each frame is rounded, so errors never add up.
- Sizes are in pixels of the atlas. `scale` is always `"1"`, even if the render
  used `--scale`.

## Limits

It is kept simple on purpose: images are placed in rows, from the tallest to the
shortest. It does not rotate or trim them, merge identical ones, extrude their
edges or limit the size of the atlas.

## Tests

```sh
uv run pytest
```

They use the golden renders in [`tests/golden/`](../../tests/golden/), and are
not part of the project's CI. If one says that the package's copy of the schema
is out of date, copy it again from `schema/`.
