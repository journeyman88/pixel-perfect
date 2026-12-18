# pixel-perfect

A Rust engine that renders **lossless pixel art** from a declarative worksheet.

You describe palettes, sprites, animations and compositions in a plain-text
file. pixel-perfect turns them into pixel-exact images: same input, same bytes,
every time. No antialiasing, no filtering, nearest-neighbor only.

pixel-perfect follows the "do one thing and do it well" philosophy: it
renders. Packing the images into atlases or sprite sheets and importing them
into a game engine are left to third-party tools. Every render writes a
`manifest.json` describing its output so that those tools can pick it up
reliably. (see [`tools/`](tools/) for examples).

> **Status:** early stage. Worksheets can be loaded and validated; sprites and
> static panels and scenes render to PNG or lossless WebP, and animations
> (flipbooks, timelines, sequences, and panels or scenes that contain them) to
> APNG or animated WebP. Existing PNG pixel art can be imported into a
> worksheet. Development is planned with
> [OpenSpec](https://github.com/Fission-AI/OpenSpec) (see [`openspec/`](openspec/)).

## Install

With Rust 1.88 or later:

```sh
cargo install pixel-perfect --locked
```

`--locked` builds with the dependency versions the release was tested with.
Without it Cargo picks the newest compatible ones, and a different encoder
version may write different bytes for the same pixels.

To build from a clone of the repository instead, run
`cargo build --release --locked`: the binary is `target/release/pixel-perfect`.

The package also contains a Rust library, which is internal to the command
line and not a public API.

## Usage

`validate` checks worksheets without writing anything. Every problem is
printed as `<file>: <location>: <message>`, the location being a JSON Pointer
into the worksheet:

```sh
pixel-perfect validate hero.json scenes.yaml palettes.toml
```

`render` writes every exported resource as PNG (APNG when animated) or WebP,
under `<output-path>/<collection>/<id>.png`, plus a `manifest.json` that
lists the files written:

```sh
pixel-perfect render hero.json --output-path out --scale 4
```

`watch` renders again every time the worksheet is saved, for a live preview:

```sh
pixel-perfect watch hero.json -o out --scale 4
```

`prune` deletes every image of an output directory that its `manifest.json`
does not list, after asking (`render --clean` deletes only the stale files of
the previous render):

```sh
pixel-perfect prune out
```

`import` adds an existing PNG to a worksheet as a new palette and sprite,
exactly, editing the file by insertion only:

```sh
pixel-perfect import art.yaml coin.png --id coin
```

`schema` prints the JSON Schema of worksheets, of the manifest or of the log
messages:

```sh
pixel-perfect schema manifest
```

`skill` prints, or installs, a skill that teaches coding agents to use
pixel-perfect:

```sh
pixel-perfect skill --install .claude/skills
```

Exit codes: `0` success, `1` an invalid worksheet or request, `2` a usage
error or a file that cannot be read or written (details for each command,
including `watch`, in Usage).

- [Usage](docs/usage.md): every option of every command, the manifest,
  single frames, cleanup, WebP, animation timing, sequences, watch, prune,
  import and schema.
- [Automation](docs/automation.md): `--log-format json` and its stable
  message codes, reading the manifest from a tool, and the agent skill.

## Why

- **Assets as code.** Worksheets are text: they diff, review and version cleanly,
  and they build reproducibly in CI.
- **Cheap variants.** Palette inheritance and per-line overrides make palette
  swaps, damage states and skins a few lines each.
- **Generatable.** Worksheets are easy to produce from scripts or language models,
  and the schema validates whatever they produce.
- **Composition and animation.** Not just single images: layered scenes and
  timelines are part of the format.

## Formats

| Input (worksheet) | Status |
|---|---|
| JSON | supported |
| YAML | supported |
| TOML | supported |

JSON, YAML and TOML all map onto the same data model and are validated against
the same JSON Schema.

| Output | Status |
|---|---|
| PNG | supported |
| APNG (animated PNG) | supported |
| WebP (lossless) | supported, larger than PNG for now |
| Animated WebP (lossless) | supported, larger than APNG for now |

The output format and the integer upscale factor are chosen on the command line,
not in the worksheet.

## Concepts

| Resource | What it is |
|---|---|
| **palette** | Maps single characters to RGBA colors. Can derive from another palette and override or add colors. |
| **sprite** | A static image drawn as a grid of characters resolved through a palette. `.` is transparent. Can derive from another sprite, swapping the palette and/or overriding lines. |
| **flipbook** | A sprite-level animation: sprites shown in sequence on a fixed canvas. |
| **panel** | A single-plane composition of sprites and flipbooks. |
| **timeline** | A panel-level animation: transitions (move, show/hide, z-order, transforms) applied over time. |
| **scene** | A multi-plane composition stacking panels and timelines as layers. A layer can be hidden (`visible: false`) and given an `id`. |
| **sequence** | A scene-level animation: actions (move, show/hide, z-order) applied over time to the scene's layers, for parallax and effect layers such as lights. |
| **exports** | The resources to render, as pointers like `/sprites/hero`. If omitted, everything renderable is exported. |

Sprites and flipbook frames support `flip`, `rotate` (90/180/270), `scale`
(nearest-neighbor), `crop` and `tile` transforms. `tile` repeats the image from
its top-left corner to an exact `width` x `height`, cutting the tiles that do
not fit, so a floor or wall made of one small tile is a single element.

## Example

A heart, a darker variant, and a two-frame beating animation built from them:

```json
{
  "$schema": "./worksheet.schema.json",
  "palettes": [
    {
      "id": "warm",
      "colors": [
        { "char": "r", "rgba": [220, 40, 60] },
        { "char": "h", "rgba": [255, 255, 255, 0.6] }
      ]
    },
    {
      "id": "dark",
      "_palette": "warm",
      "colors": [{ "char": "r", "rgba": [120, 10, 30] }]
    }
  ],
  "sprites": [
    {
      "id": "heart",
      "_palette": "warm",
      "lines": [
        ".rr.rr.",
        "rhrrrrr",
        "rrrrrrr",
        ".rrrrr.",
        "..rrr..",
        "...r..."
      ]
    },
    { "id": "heart-dark", "_sprite": "heart", "_palette": "dark" }
  ],
  "flipbooks": [
    {
      "id": "beat",
      "width": 7,
      "height": 6,
      "fps": 4,
      "frames": [
        { "_sprite": "heart", "coordinates": [0, 0], "duration": 3 },
        { "_sprite": "heart-dark", "coordinates": [0, 0], "duration": 1 }
      ]
    }
  ],
  "exports": ["/sprites/heart", "/sprites/heart-dark"]
}
```

`pixel-perfect render heart.json -o out --scale 8` writes
`out/sprites/heart.png` and `out/sprites/heart-dark.png` (56×48 each). Add
`"/flipbooks/beat"` to `exports` to also get `out/flipbooks/beat.png`, an APNG
that loops every second (3/4 s bright, 1/4 s dark).

More worksheets are in [`examples/`](examples/).

## Schema

The worksheet format is defined by
[`schema/worksheet.schema.json`](schema/worksheet.schema.json) (JSON Schema draft
2020-12). The command line has it built in; save a copy next to your worksheets
with:

```sh
pixel-perfect schema worksheet > worksheet.schema.json
```

Point the `$schema` field of a worksheet at it to get validation and
autocompletion in editors that support JSON Schema (VS Code, JetBrains IDEs, and
YAML/TOML language servers).

Rules the schema cannot express (references that resolve, no inheritance cycles,
rows of equal width, characters present in the palette, ...) are documented in
the schema as `$comment: "Engine: ..."` and enforced by the engine.

A palette `char` is any single character except `.`, `=`, whitespace, control
characters, invisible format characters (such as U+200B ZERO WIDTH SPACE) and
combining marks, so that every row of `lines` shows exactly one visible
character per pixel. Format characters and combining marks were accepted
before the `import` command was added.

## How it's built

The worksheet format and its JSON Schema are designed and written by hand,
including later extensions such as sequences; only minor schema edits have
gone through the AI-assisted workflow.

Each change in [`openspec/`](openspec/) is drafted by an AI coding assistant,
according to design goals for the sprint, and then reviewed and corrected by
hand before it is implemented: the specs are where the design decisions are 
made, and they are the source of truth.

The Rust code, the tests and the golden files are generated by the assistant
from those specs. The code is reviewed, but not hand-written.

See [CONTRIBUTING.md](CONTRIBUTING.md) for how to contribute.

## License

Licensed under the [Apache License, Version 2.0](LICENSE).
