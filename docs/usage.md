# Usage

The reference of every command: options, exit codes, the files `render`
writes and how animations are timed. For an overview, see the
[README](../README.md); for scripts, CI and agents, see
[Automation](automation.md).

## Validate

```sh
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
[Machine-readable output](automation.md#machine-readable-output)).

## Render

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
| `--id <POINTER>` | | Render only this resource, such as `/sprites/hero`. Can be repeated (see [Choosing resources](#choosing-resources)). |
| `--clean` | off | Delete the files of the previous render that this one no longer writes (see [Cleanup](#cleanup)). |
| `--max-image-size <SIZE>` | `1GiB` | Largest image the engine may build (see below). |
| `--threads <N>` | physical cores | Worker threads for rendering and encoding (see below). |
| `--log-format <format>` | `human` | Messages as text, or `json` (see [Machine-readable output](automation.md#machine-readable-output)). |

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

The format is defined by [`schema/manifest.schema.json`](../schema/manifest.schema.json)
(JSON Schema draft 2020-12), and every manifest the engine writes validates
against it. To stay compatible with later versions, a consumer must:

- ignore fields it does not know;
- treat a missing optional field as its default.

New command-line options are added under `options`, and new output formats
appear as new `format` values. Neither change needs a new schema version.

### Single frames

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

Take the frames from the manifest, not from the directory listing. Without
[`--clean`](#cleanup), files from earlier renders are not deleted, so if an
animation is rendered again with fewer frames, the old extra frames stay on
disk.

Each image is stored as an **indexed PNG** (1, 2, 4 or 8 bits per pixel) when
it has at most 256 distinct colors, and as **RGBA** otherwise. The count is
made on the final pixels, so the choice is always the smallest lossless one.
Output is deterministic: the same compiled engine with the same worksheet
and options gives byte-identical files. Nothing is written if the worksheet
or the export request is invalid, and files from earlier renders are deleted
only with [`--clean`](#cleanup). A file that already has exactly the new content is not rewritten and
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

### Choosing resources

```sh
# Render two resources only, whatever the worksheet exports.
pixel-perfect render hero.json -o out --id /sprites/hero --id /flipbooks/beat
```

`--id` takes the pointer of a resource, written as in `exports`:
`/<collection>/<id>`. The render is the same as if `exports` listed exactly
those pointers: `exports` itself is ignored, and a repeated pointer counts
once. A pointer that names no resource is an error, and nothing is written.

The manifest then lists **only the selected resources**. The files of the
others stay on disk, but no manifest mentions them any more. To get a complete
manifest back, render once without `--id`.

### Cleanup

```sh
# Render, then delete what the previous render wrote and this one did not.
pixel-perfect render hero.json -o out --clean
```

Rename or remove a resource, or change `--format`, `--safe-build` or
`--single-frames`, and the files of the previous render stay on disk.
`--clean` deletes them: it reads the `manifest.json` already in the output
path, renders, then deletes the files that manifest lists and the new one does
not. Directories left empty are removed too, but never the output path. Each
deletion is printed:

```text
removed out/sprites/hero.png
```

Only files listed in the previous manifest are ever deleted:

- Without a previous manifest, nothing is deleted.
- If the previous manifest is not valid, or lists a path that could lead
  outside the output path, a warning is printed and nothing is deleted. The
  render goes on and writes a new manifest, so the next `--clean` works
  again. Files only the invalid manifest listed are left for you to delete.
- Symbolic links to directories are not followed: a file behind one is kept,
  with a warning.
- A render that fails deletes nothing.

A file that cannot be deleted gives a warning and does not change the exit
code. If an id changes only by letter case, the old file is kept, because on
some file systems it is the new file.

`--clean` cannot be used with `--id`: every resource not selected would look
stale. For the same reason, the first `--clean` after a render with `--id`
knows only the files of that render. To delete everything the manifest does
not list, use [`prune`](#prune).

## WebP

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

## Animation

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

## Sequences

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

## Watch

```sh
# Render, then render again every time hero.json is saved. Ctrl+C stops.
pixel-perfect watch hero.json -o out --scale 4
```

`watch` takes the same options as `render`, `--id` and `--clean` included, and
writes exactly what `render` would. It renders once at start, then again after each save. It works both
with editors that write the file in place and with editors that save by
renaming a temporary file over it. After each render it prints one line to
standard error:

```text
[1] rendered: 7 written, 0 unchanged, 35 ms
hero.json: 4:18: invalid JSON: expected `,` or `]` at line 4 column 18
[2] failed: 1 diagnostic
[3] rendered: 1 written, 6 unchanged, 12 ms
```

With `--clean`, every render cleans up after the one before, and the line also
says how many files and directories were removed:
`[2] rendered: 2 written, 6 unchanged, 1 removed, 14 ms`.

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

## Prune

```sh
# Delete every image under out that out/manifest.json does not list.
pixel-perfect prune out
```

**`prune` deletes every `.png` and `.webp` file under the directory, at any
depth, that its `manifest.json` does not list**, including images
pixel-perfect did not write. After a render with `--id`, the manifest lists
only the selected resources, so `prune` deletes the images of all the others.
Do not run it on a directory that also holds images of your own.

The directory is required: there is no default, not even the current
directory. `prune` lists the files and asks before deleting anything:

```text
out/sprites/hero.png
out/sprites/old.png
delete 2 files (and the directories left empty)? [y/N] y
removed out/sprites/hero.png
removed out/sprites/old.png
pruned 2 files and directories
```

Only `y` or `yes` deletes; any other answer deletes nothing and ends with
exit code 0. `--force` deletes without listing or asking. It is required when
there is nobody to ask: when standard input or standard error is not a
terminal, as in scripts and CI, and with `--log-format json`.

`manifest.json` and files with other extensions are never deleted. Names are
compared without regard to letter case, symbolic links to directories are not
followed, and directories left empty are removed, except the one given.

| | `render --clean` | `prune` |
|---|---|---|
| Deletes | files of the previous render | every image not in the manifest |
| Files pixel-perfect did not write | kept | deleted, if `.png` or `.webp` |
| Without a manifest | renders, deletes nothing | error |
| With an invalid manifest | renders, deletes nothing, warns | error |

Exit codes: `0` pruned, nothing to delete, or not confirmed; `1` no
`manifest.json` in the directory, or not a valid one; `2` usage error,
unreadable directory, or `--force` needed. A file that cannot be deleted gives
a warning and does not change the exit code.

## Import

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
| `--log-format <format>` | `human` | Messages as text, or `json` (see [Machine-readable output](automation.md#machine-readable-output)). |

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

## Schema

```sh
# Print the JSON Schema of worksheets, for an editor or a validator.
pixel-perfect schema > worksheet.schema.json
```

`schema` prints a JSON Schema (draft 2020-12) embedded in the binary, so it
always matches the version that runs:

| Command | Schema of |
|---|---|
| `schema` or `schema worksheet` | worksheets |
| `schema manifest` | the `manifest.json` every render writes |
| `schema logging` | the messages of `--log-format json` |

Exit codes: `0` printed, `2` unknown name.
