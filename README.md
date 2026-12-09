# pixel-perfect

A Rust engine that renders **lossless pixel art** from a declarative worksheet.

You describe palettes, sprites, animations and compositions in a plain-text
file. pixel-perfect turns them into pixel-exact images: same input, same bytes,
every time. No antialiasing, no filtering, nearest-neighbor only.

pixel-perfect follows the "do one thing and do it well" philosophy: it
renders. Packing the images into atlases or sprite sheets and importing them
into a game engine are left to third-party tools. Every render writes a
`manifest.json` describing its output so that those tools can pick it up
reliably.

> **Status:** early stage. Worksheets can be loaded and validated; sprites and
> static panels and scenes render to PNG, and animations (flipbooks, timelines,
> sequences, and panels or scenes that contain them) render to APNG. Existing PNG pixel art
> can be imported into a worksheet. Development is planned with
> [OpenSpec](https://github.com/Fission-AI/OpenSpec) (see [`openspec/`](openspec/)).

## Usage

The commands are `validate`, `render`, `watch`, `import` and `skill`, each
described below.

```sh
cargo build --release

# Check one or more worksheets without rendering.
pixel-perfect validate hero.json scenes.yaml palettes.toml
```

Every problem is printed to standard error as `<file>: <location>: <message>`,
where the location is a JSON Pointer into the worksheet (or `line:column` for
syntax errors):

```text
hero.json: /sprites/2/overrideLines/9: row index 9 is out of range: base sprite "hero" has 6 rows
```

Exit codes: `0` all files valid, `1` at least one invalid worksheet, `2` usage
error, unreadable file or unsupported extension.

For scripts and agents, `--log-format json` prints each problem as a JSON
object with a stable code instead (see
[Machine-readable output](#machine-readable-output)).

### Render

```sh
# Write every exported resource under ./out, enlarged 4x.
pixel-perfect render hero.json --output-path out --scale 4
```

| Option | Default | Meaning |
|---|---|---|
| `-o`, `--output-path <dir>` | current directory | Root of the output tree. |
| `--format <format>` | `png` | Output format: `png` or `webp` (see [WebP](#webp)). |
| `--scale <N>` | `1` | Integer upscale, 1–64: every pixel becomes an N×N block. |
| `--safe-build` | off | Name files by a hash of their id (see below). |
| `--single-frames` | off | Write animations as one still image per frame (see [Single frames](#single-frames)). |
| `--max-image-size <SIZE>` | `1GiB` | Largest image the engine may build (see below). |
| `--threads <N>` | physical cores | Worker threads for rendering and encoding (see below). |
| `--log-format <format>` | `human` | Messages as text, or `json` (see [Machine-readable output](#machine-readable-output)). |

Files are written to `<output-path>/<collection>/<id>.<format>`, for example
`out/sprites/hero.png`. Ids that are not portable file names (containing `/`,
`:` and the like, or differing from another id only by letter case) are
rejected. With `--safe-build`, files are named
`<output-path>/<collection>/<hash>.<format>` instead, where `<hash>` is the
BLAKE2b-64 of the id (`printf '%s' hero | b2sum -l 64` → `8737b11b474b218b`).
Any id then works, and a file keeps its name as long as its id is unchanged.

Every render also writes `<output-path>/manifest.json`, so tools that package
the output, for example into a game engine, never have to guess file names.
It records the `options` of the render and lists every exported resource in
`files`, sorted by `id` (its export pointer). The `kind` of each entry says how
to read it. A `static` entry is one still image. An `animation` entry is one
animated image, with the number of frames written (`frameCount`) and the `loop`
length in seconds as an exact fraction:

```json
{
  "options": { "format": "png", "scale": 4, "safeBuild": false, "singleFrames": false },
  "files": [
    {
      "id": "/flipbooks/beat", "kind": "animation", "path": "flipbooks/beat.png",
      "width": 28, "height": 24, "frameCount": 2, "loop": { "num": 1, "den": 1 }
    },
    { "id": "/sprites/hero", "kind": "static", "path": "sprites/hero.png", "width": 28, "height": 24 }
  ]
}
```

`width` and `height` are measured after scaling. The source size in pixels is
`width / scale`, which is what you need to set pixels-per-unit on import.

The format is defined by [`schema/manifest.schema.json`](schema/manifest.schema.json)
(JSON Schema draft 2020-12), and every manifest the engine writes validates
against it. To stay compatible with later versions, a consumer must:

- ignore fields it does not know;
- treat a missing optional field as its default.

New command-line options are added under `options`, and new output formats
appear as new `format` values. Neither change needs a new schema version.

#### Single frames

Many engines and packing tools cannot read APNG or animated WebP. With
`--single-frames`, every animation is written instead as one still image per
frame, in the chosen `--format`:

```text
out/flipbooks/beat/0000.png
out/flipbooks/beat/0001.png
```

Each file is a full frame of the animation's canvas, not a difference from the
previous frame. Consecutive identical frames are merged into one. All the
frames of an animation share one color space, so that they can be imported
together. As PNG, they are either all indexed, with the same palette, or all
RGBA when the frames together have more than 256 colors. Names are the
frame index, zero-padded to 4 digits, or to the width of the last index when an
animation has more than 10000 frames, so that sorting the names gives playback
order. With `--safe-build`, the directory is named by the hash of the id. Static
resources are written as usual.

In the manifest these entries have `kind` `frameCollection`. They list their
`frames` in playback order, each with its exact `duration` in seconds, and the
durations add up to `loop`:

```json
{
  "id": "/flipbooks/beat", "kind": "frameCollection", "width": 28, "height": 24,
  "frames": [
    { "index": 0, "path": "flipbooks/beat/0000.png", "duration": { "num": 1, "den": 2 } },
    { "index": 1, "path": "flipbooks/beat/0001.png", "duration": { "num": 1, "den": 2 } }
  ],
  "loop": { "num": 1, "den": 1 }
}
```

Take the frames from the manifest, not from the directory listing. Files from
earlier renders are never deleted, so if an animation is rendered again with
fewer frames, the old extra frames stay on disk.

Each image is stored as an **indexed PNG** (1, 2, 4 or 8 bits per pixel) when
it has at most 256 distinct colors, and as **RGBA** otherwise. The count is
made on the final pixels, so the choice is always the smallest lossless one.
Output is deterministic: the same compiled engine with the same worksheet
and options gives byte-identical files. Nothing is written if the worksheet
or the export request is invalid, and files from earlier renders are never
deleted. A file that already has exactly the new content is not rewritten and
keeps its modification time, so tools that reload changed files reload only
the images that really changed.

Rendering and encoding run on several threads; the output is the same for
any number of them. By default there is one thread per physical CPU core: on
CPUs with two hardware threads per core, using all of them was measured to
give no faster PNG output, and to cost more CPU time and memory. `--threads`
overrides the default, and so does the `RAYON_NUM_THREADS` environment
variable when `--threads` is not given.

Flipbooks, timelines, and panels or scenes that play a flipbook or a timeline
are written as **APNG** (still with the `.png` extension, at the same paths).
They loop forever, all frames share one palette chosen by the same color
count, and the first frame is the default image, so viewers without APNG
support show it. After the first frame, each frame stores only the rectangle
that changed since the previous one, either overwriting it or, when that is
smaller and every changed pixel is opaque, blending it over the previous frame
with the unchanged pixels left transparent. Decoders see exactly the rendered
frames; on the examples this makes animations about 7× smaller than full
frames. See [Animation](#animation).

Panels and scenes are composed with **source-over** on non-premultiplied alpha,
computed in integer arithmetic with a fixed rounding rule, so semi-transparent
pixels blend to the same bytes on every platform. Elements are drawn by
`zIndex` (ties in array order), after their own `transforms`, and clipped to
the canvas. In a scene, each panel is first flattened on its own canvas and
then composited as one layer.

`--max-image-size` guards against worksheets that would need huge amounts of
memory, for example a panel declared 100000×100000 or a `scale` transform to a
giant size. Every image the engine builds (sprites, transform results,
including transforms added by `appendTransforms`, canvases, the final image
after `--scale`) is measured as RGBA8 bytes before anything is rendered; if one
is over the limit, the render fails and names the resource. For an animation
the limit applies to all its frames together, since they are kept in memory
until the shared palette is known. SIZE is a number of bytes with an optional `KiB`, `MiB`, `GiB` or
`TiB` suffix, or `none` for no limit. It is a guard against mistakes, not a
memory budget: the peak memory use is a few times the largest image.

### WebP

With `--format webp` the same resources are written as lossless **WebP**
(`.webp`, same paths): static resources as simple WebP, animated ones as
animated WebP that loops forever, each frame after the first overwriting only
the rectangle that changed (extended to even coordinates, as WebP requires). It is
pure Rust (the `image-webp` encoder, with the container written by the engine),
deterministic like PNG, and accepted by libwebp.

WebP stores frame durations in whole milliseconds, so each frame's end time is
rounded to the nearest millisecond (halves up) and durations are the
differences: errors never add up, and a loop that lasts a whole number of
milliseconds keeps its exact length (`loop` in the manifest stays exact).
Frames shorter than half a millisecond are dropped. Combinations of `fps` that
APNG cannot store exactly are fine in WebP. Each side of a WebP image is at
most 16384 pixels, checked before anything is written.

**PNG is the better choice for now.** The current encoder does not use
WebP's palette transform, so on the examples every WebP file is larger than
its PNG: about 3.5× for stills and 2.5× for animations. WebP frames are never
blended over the previous one, because `image-webp` does not composite opaque
pixels exactly. WebP is there for pipelines that require it.

### Animation

Time is exact. Each animated resource runs on a clock whose rate is the least
common multiple of the `fps` values it involves (a 12 fps timeline with an
8 fps flipbook runs at 24 ticks per second), and every frame boundary is a whole
number of ticks. Each APNG frame delay is that duration as a reduced fraction
of a second, never rounded; frames too long for APNG's 16-bit delay are split
into identical frames. Consecutive identical frames are merged. A flipbook,
timeline, panel or scene layer loops on its own length, and the file loops on
the least common multiple of them all. In the rare case of `fps` values whose
combination needs a delay denominator above 65535, the render fails before
writing anything and lists the rates.

A timeline starts every loop from its panel's state. Instant transitions
(`setVisible`, `moveToZ`, `appendTransforms`, `resetTransforms`,
`seekFlipbook`) apply at frame-unit `at`, ties in array order. `moveTo` moves
linearly from where the element is at `start` to `coordinates` at
`start + duration`; the offset at frame-unit `t` is
`(p1 − p0) · (t − start) / duration` rounded to the nearest integer with halves
away from zero, so a movement to the left mirrors the same movement to the
right. Flipbook elements play at their own `fps`, restart at every timeline
loop, and `seekFlipbook` jumps them to the start of `frames[frameIndex]`.

### Sequences

A sequence animates the layers of a scene the way a timeline animates the
elements of a panel. It has its own `fps` and `duration`, and its `actions`
target layers by `id` (`_layer`):

- `moveTo` moves a layer linearly, with the same rounding as timelines. Use
  it for parallax: planes wider than the canvas, made with `tile`, moved by
  exactly one tile width per loop, loop seamlessly.
- `setVisible` shows or hides a layer at `at`, starting from its `visible`
  in the scene.
- `moveToZ` changes a layer's `zIndex` at `at`, for example to bring a light
  in front of a plane.

Time is global: animated layers (timelines, panels with flipbooks) keep
their own rhythm while the sequence moves them, exactly as in a scene. The
file therefore loops on the least common multiple of the sequence's duration
and the loops of its animated layers. When that is longer than the sequence
itself, `render` prints a note:

```text
night.yaml: note: /sequences/night loops every 12 s (its own duration is 4 s) because of its animated layers
```

Sequences are written to `sequences/<id>.png`, as APNG, or as animated WebP
with `--format webp`. A layer with `visible: false` is not drawn, in static
scenes too. Before sequences existed, `visible` on a layer passed validation
but was ignored. A hidden animated layer does not lengthen a scene's loop.
In a sequence it counts only if some `setVisible` can show it.

### Watch

```sh
# Render, then render again every time hero.json is saved. Ctrl+C stops.
pixel-perfect watch hero.json -o out --scale 4
```

`watch` takes the same options as `render` and writes exactly what `render`
would. It renders once at start, then again after each save. It works both
with editors that write the file in place and with editors that save by
renaming a temporary file over it. After each render it prints one line to
standard error:

```text
[1] rendered: 7 written, 0 unchanged, 35 ms
hero.json: 4:18: invalid JSON: expected `,` or `]` at line 4 column 18
[2] failed: 1 diagnostic
[3] rendered: 1 written, 6 unchanged, 12 ms
```

A worksheet that does not parse or validate prints its diagnostics, as
`render` does, and leaves the previous output untouched. `watch` keeps running
until the error is fixed. If the file is deleted, `watch` waits for it to come
back. Since unchanged files are not rewritten, `watch` pairs well with a game
engine or image viewer that reloads files when they change. Together they act
as a live preview.

On file systems without change notifications, such as some network mounts,
changes may go unnoticed.

Exit codes: `0` when stopped with Ctrl+C, `130` when a second Ctrl+C stops it
during a render, and `2` if the worksheet cannot be read or watched at start.
After a second Ctrl+C the output can be incomplete: run `render` or `watch`
again to the same output path.

### Import

```sh
# Add coin.png to art.yaml as palette "coin" and sprite "coin".
pixel-perfect import art.yaml coin.png --id coin
```

`import` appends a palette and a sprite that reproduce the PNG exactly. Every
distinct color gets its own character and fully transparent pixels become `.`.
The worksheet is edited **in place by insertion only**: comments, blank
lines, key order and quoting are kept, and the new entries go at the end of
`palettes` and `sprites`, using the indentation and line endings already in
the file.

| Option | Default | Meaning |
|---|---|---|
| `--id <ID>` | required | Id of the new sprite, and of the new palette. |
| `--palette <ID>` | | Reuse this palette of the worksheet instead of creating one. Every color of the PNG must be in it. |
| `--palette-id <ID>` | the sprite id | Id of the new palette. |
| `--scale <N>` | `1` | The PNG is an N× enlargement. Each N×N block must be one color and becomes one pixel. |
| `--description <TEXT>` | | `description` of the new sprite. |
| `--export` | off | Also append `/sprites/<id>` to `exports`, if the worksheet has that list. |
| `--max-colors <N>` | `256` | Most colors to accept. |
| `--dry-run` | off | Print the resulting worksheet instead of writing it. |
| `--log-format <format>` | `human` | Messages as text, or `json` (see [Machine-readable output](#machine-readable-output)). |

**Lossless only.** The importer never reduces colors. An image with more
colors than `--max-colors` is rejected; the limit protects against importing a
photo or a JPEG by mistake. Every PNG color type is accepted; 16-bit images
only when each sample has an exact 8-bit value. Animated PNGs and other
formats are rejected. Alpha is written as the shortest decimal that converts
back to the same 8-bit value (128 → `0.5`).

**Characters** come from an alphabet holding every character the schema
allows for `char` (1,109,307 of them). Single-column visible characters come
first: `a`–`z`, `A`–`Z`, `0`–`9`, ASCII punctuation, then about 27,000 more,
such as accented letters, Greek, Cyrillic and box drawing. Wide, right-to-left,
private-use and unassigned characters are only used after those run out.
Colors take characters in the order they first appear, reading the image row
by row.

**Nothing is written unless everything checks out.** The original worksheet
must be valid. Before the file is replaced, the result must be valid, must
equal the original plus the new entries, must render the new sprite exactly
as the PNG, and must contain the original text unchanged. The file is then
replaced atomically: a temporary file is written and renamed over it. Ids that
already exist are never overwritten. The worksheet is read once, so changes
saved by an editor while the import runs are lost.

In YAML, the importer understands the layout worksheets use: one block-style
document with top-level keys at column 0. A collection written in flow style
(`sprites: [...]`) or carrying an anchor or a tag is refused rather than
rewritten. A one-line flow list of pointers such as `exports: [/sprites/a]` is
extended in place. JSON may use any layout. TOML is edited with `toml_edit`.

Exit codes: `0` imported, `1` worksheet invalid or import rejected, `2` usage
error or unreadable file.

### Machine-readable output

```sh
pixel-perfect validate hero.json --log-format json
```

With `--log-format json`, accepted by every command before or after its
name, everything the CLI writes to standard error becomes one JSON object per
line (NDJSON), defined by
[`schema/logging.schema.json`](schema/logging.schema.json). Standard output
and exit codes do not change, with one exception: a successful `import`
reports its summary on standard error instead of standard output, so that
`import --dry-run` prints only the worksheet. The default,
`--log-format human`, is the text shown in the rest of this document.

```json
{"phase":"start","$schema":"urn:pixelPerfect:logging:v1","level":"info","code":"PP-000001","domain":"run","title":"start","message":"pixel-perfect 0.1.0 validate","extendedData":{"version":"0.1.0","command":"validate"}}
{"level":"error","code":"PP-000012","domain":"sprite","title":"override-row","message":"row index 9 is out of range: base sprite \"hero\" has 6 rows","position":{"file":"hero.json","pointer":"/sprites/2/overrideLines/9"}}
{"phase":"end","level":"error","code":"PP-000002","domain":"run","title":"end","message":"exit code 1: 1 error, 0 warnings","extendedData":{"exitCode":1,"errors":1,"warnings":0}}
```

Each message has:

- `code`: what kind of message it is. **Only `code` is stable**: once
  released, a code is never renamed, given another meaning or reused. Codes
  are `PP-` and six hexadecimal digits, assigned in sequence; `PP-FFFFFF` is
  reserved for panics.
- `domain` and `title`: a readable group and name, such as `sprite` and
  `row-width`. They describe the code, but may change between versions:
  match on `code`, never on these.
- `level`: `error`, `warn` or `info`.
- `message`: the same text as in `human` mode, without the file and
  location. It may be reworded at any time.
- `position`, when the message is about a file: `file`, and either `pointer`
  (a JSON Pointer into the worksheet, `""` for the root) or `line` and
  `column`.
- `extendedData`, when the code has structured data, listed below.

The first line has `phase: "start"` and `$schema`; the last has
`phase: "end"` and the outcome, `{ "exitCode", "errors", "warnings" }`.
Other lines have no `phase`. The last line is missing only if the process
was killed, or `watch` was stopped by a second Ctrl+C; the outcome is then
the exit code. Each line is flushed as soon as it is written, so `watch` can
be followed through a pipe. A reader that goes away does not stop a render:
write errors on standard error are ignored. A panic, which is always a bug,
is reported as `PP-FFFFFF` with its source `location`, followed by the last
line with exit code 101.

| Code | `extendedData` |
|---|---|
| `PP-000001` | `version` of the engine, and `command`. |
| `PP-000002` | `exitCode`, and the number of `errors` and `warnings` written before it. |
| `PP-00000A` | `keyword`: the JSON Schema keyword that failed (`required`, `type`, …). |
| `PP-000020` | `written`, `unchanged` (files), `manifest` (its path), `durationMs`, and `index` for `watch`. |
| `PP-000021` | `problems` reported by the render, and `index` for `watch`. It summarizes errors already counted, so `run/end` does not count it. |
| `PP-000025` | `loop` and `duration`, as fractions `{ "num", "den" }`. |
| `PP-00002E` | `added` (pointers), `width`, `height`, `colors`, `dryRun`. |
| `PP-000039` | `written`, `unchanged` (files). |
| `PP-FFFFFF` | `location` of the panic in the source, as `file:line:column`. |

To stay compatible with later versions, a consumer must identify messages by
`code` only, treat a code it does not know by its `level`, and ignore fields
of `extendedData` it does not know. New codes and new data fields keep the
schema at `urn:pixelPerfect:logging:v1`.

The codes:

| Code | Domain | Title | Level | Meaning |
|---|---|---|---|---|
| `PP-000001` | `run` | `start` | info | Start of the command (see "Phases"). |
| `PP-000002` | `run` | `end` | info / error | End of the command (see "Phases"). |
| `PP-000003` | `syntax` | `json` | error | The file does not parse as JSON. |
| `PP-000004` | `syntax` | `yaml` | error | The file does not parse as YAML. |
| `PP-000005` | `syntax` | `toml` | error | The file does not parse as TOML. |
| `PP-000006` | `conversion` | `key` | error | A YAML mapping key that is not a string or an integer. |
| `PP-000007` | `conversion` | `tag` | error | A YAML tag with no JSON equivalent. |
| `PP-000008` | `conversion` | `date-time` | error | A TOML date-time. |
| `PP-000009` | `conversion` | `number` | error | A number with no JSON equivalent (infinite or NaN). |
| `PP-00000A` | `schema` | `violation` | error | A schema violation. `extendedData`: `keyword`, the JSON Schema keyword that failed (`required`, `additionalProperties`, `pattern`, …). |
| `PP-00000B` | `model` | `mismatch` | error | A schema-valid worksheet the engine cannot load (an engine bug). |
| `PP-00000C` | `id` | `duplicate` | error | Two resources of one collection, two layers of a scene, or two elements of a panel share an `id`. |
| `PP-00000D` | `reference` | `unknown` | error | A reference (`_palette`, `_sprite`, `_flipbook`, `_panel`, `_timeline`, `_scene`, `_element`, `_layer`) names nothing of the expected type. |
| `PP-00000E` | `reference` | `wrong-kind` | error | A reference names an item of the wrong kind, such as `seekFlipbook` on a sprite element. |
| `PP-00000F` | `inheritance` | `cycle` | error | A palette or sprite inherits from itself. |
| `PP-000010` | `palette` | `duplicate-char` | error | A `char` defined twice in one palette. |
| `PP-000011` | `sprite` | `row-width` | error | A row of `lines` differs in width from row 0. |
| `PP-000012` | `sprite` | `override-row` | error | An `overrideLines` row index outside the base sprite. |
| `PP-000013` | `sprite` | `override-width` | error | An override row differs in width from the base sprite. |
| `PP-000014` | `sprite` | `declared-size` | error | `width` or `height` differs from the resolved size. |
| `PP-000015` | `sprite` | `unknown-char` | error | A character of `lines` is not in the resolved palette. |
| `PP-000016` | `timeline` | `frame-index` | error | A `frameIndex` outside the flipbook's frames. |
| `PP-000017` | `time` | `outside` | error | A `start` or `at` outside the timeline or sequence. |
| `PP-000018` | `time` | `overrun` | error | A `moveTo` that ends after the timeline or sequence. |
| `PP-000019` | `time` | `overlap` | error | Two `moveTo` on the same target that overlap in time. |
| `PP-00001A` | `transform` | `crop-bounds` | error | A `crop` area that does not fit in the image. |
| `PP-00001B` | `export` | `unresolved` | error | An `exports` pointer that names no resource. |
| `PP-00001C` | `render` | `image-too-large` | error | An image over `--max-image-size`. |
| `PP-00001D` | `render` | `format-size` | error | An image too large for the output format (such as a WebP side over 16384). |
| `PP-00001E` | `render` | `unsafe-id` | error | An id that is not a portable file name without `--safe-build`. |
| `PP-00001F` | `render` | `id-collision` | error | Two ids whose files would collide. |
| `PP-000020` | `render` | `completed` | info | A render succeeded (see "Render messages"). |
| `PP-000021` | `render` | `failed` | error | A render failed (see "Render messages"). |
| `PP-000022` | `animation` | `clock-overflow` | error | The clock or loop of an animation is too long to compute. |
| `PP-000023` | `animation` | `too-many-frames` | error | An animation needs more frames than the limit or the format allows. |
| `PP-000024` | `animation` | `apng-delay` | error | A frame delay APNG cannot store exactly. |
| `PP-000025` | `sequence` | `longer-loop` | info | A sequence loops longer than its own duration. `extendedData`: `loop` and `duration`, as fractions. |
| `PP-000026` | `input` | `unreadable` | error | A worksheet or PNG that cannot be read. |
| `PP-000027` | `input` | `unsupported-extension` | error | A worksheet extension that maps to no format. |
| `PP-000028` | `output` | `write` | error | A file that cannot be written. |
| `PP-000029` | `output` | `encode` | error | An encoder failure after the plan was accepted. |
| `PP-00002A` | `cli` | `usage` | error | An invalid command line or option value. |
| `PP-00002B` | `cli` | `threads` | error | The worker threads cannot start. |
| `PP-00002C` | `watch` | `failed` | error | The file watcher cannot start, watch, or deliver an event. |
| `PP-00002D` | `watch` | `missing` | info | The watched worksheet is missing; `watch` waits for it. |
| `PP-00002E` | `import` | `completed` | info | An import succeeded (see "Import messages"). |
| `PP-00002F` | `import` | `sprite-exists` | error | The id of the new sprite is taken. |
| `PP-000030` | `import` | `palette-exists` | error | The id of the new palette is taken. |
| `PP-000031` | `import` | `unexportable-id` | error | `--export` with an id containing `/`. |
| `PP-000032` | `import` | `palette-not-found` | error | `--palette` names no palette. |
| `PP-000033` | `import` | `unsupported-image` | error | An image that cannot be imported: not a PNG, an animated PNG, 16-bit samples without an exact 8-bit value, or no visible pixel. |
| `PP-000034` | `import` | `not-enlarged` | error | With `--scale N`, an N×N block that is not one color, or a size not a multiple of N. |
| `PP-000035` | `import` | `too-many-colors` | error | More colors than `--max-colors` or the alphabet allows. |
| `PP-000036` | `import` | `color-not-in-palette` | error | With `--palette`, a color of the PNG missing from it. |
| `PP-000037` | `import` | `unsupported-layout` | error | A worksheet layout the importer will not edit. |
| `PP-000038` | `import` | `verification-failed` | error | A check before writing failed. |
| `PP-000039` | `skill` | `installed` | info | The skill was installed (see [Using pixel-perfect from an agent](#using-pixel-perfect-from-an-agent)). |
| `PP-FFFFFF` | `internal` | `panic` | error | The engine panicked: a bug, not a problem of the input (see "Panics"). |

### Using pixel-perfect from an agent

```sh
# Install the skill for coding agents into a project.
pixel-perfect skill --install .claude/skills
```

pixel-perfect ships a skill for coding agents, in the Agent Skills format
read by Claude Code and other harnesses. It teaches the work loop: write or
edit a worksheet, run `validate --log-format json`, fix each error from its
`code` and `pointer`, render, and read `manifest.json` for the files
written. It also covers the resource model, the rules the schema cannot
express, and the usual fix for every error code.

`pixel-perfect skill` prints `SKILL.md`. `--install <dir>` writes
`<dir>/pixel-perfect/` with `SKILL.md`, its references and the worksheet
schema; running it again updates the files that changed and leaves other
files alone. The skill is embedded in the binary, so it always matches the
version that runs, which the installed `SKILL.md` records as
`metadata.pixel-perfect-version`. Its source is
[`skills/pixel-perfect/`](skills/pixel-perfect/); tests check that every
command line in it parses and every example worksheet validates.

Exit codes: `0` printed or installed, `2` if a file cannot be written. With
`--log-format json`, the install is reported as `PP-000039`.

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
  "$schema": "./schema/worksheet.schema.json",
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
2020-12). Point the `$schema` field of a worksheet at it to get validation and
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

Contributions follow the same path: a change to behavior starts as an
OpenSpec proposal, not as a code patch. Refactorings that keep the behavior
as the existing tests check it go straight to code.

## License

Licensed under the [Apache License, Version 2.0](LICENSE).
