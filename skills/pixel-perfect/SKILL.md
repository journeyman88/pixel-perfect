---
name: pixel-perfect
description: >-
  Create, edit, validate and render pixel art with the pixel-perfect CLI.
  Pixel art is written as a worksheet (YAML, JSON or TOML) of palettes,
  character-grid sprites, flipbook animations, panels, timelines, scenes and
  sequences, and rendered to lossless PNG, APNG or WebP, the same bytes every
  time. Use when asked to draw or change pixel art, sprites, icons, tiles,
  sprite animations, frames for a sprite sheet, parallax scenes or pixel-art
  backgrounds; when a worksheet does not validate; or when importing existing
  PNG pixel art into a worksheet. Not for photos, painting, filters, or
  packing sprite sheets and atlases.
---

# pixel-perfect

## What it is

pixel-perfect renders pixel art described in a text file, the worksheet. Same
worksheet and options, same bytes: no antialiasing, no filtering,
nearest-neighbor only. It renders and nothing else: packing images into
atlases or sprite sheets and importing them into a game engine are left to
other tools, which read the `manifest.json` every render writes.

## Work loop

Follow this loop for every change to a worksheet:

1. Write or edit the worksheet. Prefer YAML (see
   [worksheet format](references/worksheet-format.md)).
2. Validate it, with JSON messages:

   ```sh
   pixel-perfect validate art.yaml --log-format json
   ```

3. Read standard error: one JSON object per line. Fix every message of
   `level` `error`:
   - `code` says what is wrong: look it up in
     [diagnostics](references/diagnostics.md). Match on `code`, never on
     `message`, `domain` or `title`.
   - `position.pointer` is a JSON Pointer into the worksheet data, with array
     indices: `/sprites/2/lines/4` is row 4 of the third sprite. Syntax errors
     give `position.line` and `position.column` instead.
4. Validate again until the exit code is `0`. Checks run in stages (syntax,
   schema, engine rules), and a stage runs only when the previous one passes,
   so fixing errors can reveal new ones.
5. Render:

   ```sh
   pixel-perfect render art.yaml --output-path out --log-format json
   ```

   `render` checks the render request too (file names, image sizes, animation
   timing): fix its errors the same way. A successful render reports
   `PP-000020` `render/completed`, with `extendedData.manifest`, the path of
   `manifest.json`, and `written` and `unchanged`, counts of files that
   include `manifest.json` itself.
6. Read `out/manifest.json` to learn which files were written. Never rely
   on the directory listing: files of earlier renders stay there, unless you
   render with `--clean`.

   ```text
   {
     "options": { "format": "png", "scale": 1, "safeBuild": false, "singleFrames": false },
     "files": [
       { "id": "/sprites/hero", "kind": "static", "path": "sprites/hero.png", "width": 16, "height": 16 },
       { "id": "/flipbooks/walk", "kind": "animation", "path": "flipbooks/walk.png",
         "width": 16, "height": 16, "frameCount": 4, "loop": { "num": 1, "den": 1 } }
     ]
   }
   ```

   `id` is the export pointer. `path` is relative to the output path.
   `width` and `height` are after `--scale`. `loop` is the loop length in
   seconds, as an exact fraction. With `--single-frames`, an animation is
   `kind` `frameCollection` instead: no `path` or `frameCount`, but a
   `frames` list of `{ "index", "path", "duration" }` in playback order,
   each `duration` a fraction of a second.

The last line of standard error is always `run/end` (`PP-000002`), with
`extendedData` `{ "exitCode", "errors", "warnings" }`.

To look at a result, render it enlarged into a scratch directory and open the
PNG; a 16×16 sprite at scale 1 is too small to judge. Many image viewers show
only the first frame of an animated PNG: to check an animation, add
`--single-frames` and look at the frames, named `0000.png`, `0001.png`, … in
playback order:

```sh
pixel-perfect render art.yaml -o preview --scale 8
pixel-perfect render art.yaml -o preview-frames --scale 8 --single-frames
```

## Resource model

A worksheet has up to eight top-level lists. Only `palettes` is required.
Resources refer to each other by `id`, through fields named after the kind:
`_palette`, `_sprite`, `_flipbook`, `_panel`, `_timeline`, `_scene`.

| Resource | What it is |
|---|---|
| `palettes` | Map single characters to RGBA colors. `_palette` derives from another palette and overrides or adds colors. |
| `sprites` | Still images drawn as rows of characters (`lines`), one character per pixel, resolved through a palette. `_sprite` derives from another sprite: a palette swap with `_palette`, changed rows with `overrideLines`. |
| `flipbooks` | Sprite animations: frames shown one after another on a fixed canvas, at `fps` frame-units per second. |
| `panels` | Compositions: sprites and flipbooks placed on one canvas as `elements`, with `zIndex`, `visible` and `transforms`. |
| `timelines` | Panel animations: `transitions` that move, show, hide, reorder or transform the panel's elements over time. |
| `scenes` | Multi-plane compositions: panels and timelines stacked as `layers`. |
| `sequences` | Scene animations: `actions` that move, show, hide or reorder the scene's layers over time, for parallax and lights. |
| `exports` | The resources to render, as pointers such as `/sprites/hero`. Without it, everything that can be rendered is. |

Elements and frames take `transforms`: `flip`, `rotate`, `scale`, `crop`,
`tile`. Every resource kind and transform, with a minimal worksheet, is in
[worksheet format](references/worksheet-format.md). Before building a
picture, read [recipes](references/recipes.md): which primitive suits which
goal, such as a color that changes over time (a flipbook of palette swaps)
or animations that must stay in step.

## Rules the schema does not catch

Editors and schema validators accept these mistakes; the engine rejects them.

- Every row of `lines` has the same width, in characters. Keep rows aligned
  in the file and count them.
- `.` is transparent and `=` is reserved: neither can be a palette `char`.
  A `char` is one visible character; prefer ASCII letters and digits, so
  rows stay aligned in any editor.
- Every character of `lines` is in the sprite's palette, after inheritance.
  A `char` appears once per palette.
- `overrideLines` keys are 0-based row indices of the base sprite, as
  strings (`"3"`), and each value is a full row of the base width. `=` in an
  override row keeps the base sprite's character in that column.
- A derived sprite (`_sprite`) has no `lines`; a sprite without `_sprite`
  needs `_palette` and `lines`.
- `start` and `at` of transitions and actions are less than the `duration`
  of their timeline or sequence, and every `moveTo` ends by that `duration`.
  Two `moveTo` on the same target do not overlap in time.
- References name an `id`, not a pointer: `_sprite: hero`, never
  `_sprite: /sprites/hero`. Transitions name an element of their panel with
  `_element`, actions a layer of their scene with `_layer`: give that
  element or layer an `id`.
- Ids are unique within their list, element ids within their panel, layer
  ids within their scene.
- An `exports` pointer names an existing resource: `/<list>/<id>`.
- Ids of rendered resources become file names. Use letters, digits, `-` and
  `_`: ids with `/ \ : * ? " < > |`, ending with a dot or a space, or
  differing from another only in letter case are rejected, unless you render
  with `--safe-build`, which names files by a hash of the id.
- `fps` is 1 to 100. Animations mixing rates that combine badly (such as 97
  and 89) cannot be stored as APNG: prefer rates that divide each other.
- In YAML, quote every row of `lines` (`- "..rr.."`): some rows, such as
  `...`, `---`, `~` or `-`, mean something else unquoted.

## Commands

`--log-format json` works with every command, before or after its name.

`validate` checks worksheets without writing anything:

```sh
pixel-perfect validate hero.yaml scenes.json --log-format json
```

`render` writes every exported resource to
`<output-path>/<list>/<id>.png`, and `<output-path>/manifest.json`:

```sh
pixel-perfect render art.yaml --output-path out --scale 4 --log-format json
pixel-perfect render art.yaml -o out --single-frames --log-format json
pixel-perfect render art.yaml -o out --format webp --safe-build --log-format json
pixel-perfect render art.yaml -o preview --id /sprites/hero --id /flipbooks/walk --log-format json
pixel-perfect render art.yaml -o out --clean --log-format json
```

- `--scale N`: every pixel becomes an N×N block (1 to 64). Keep the worksheet
  at the real pixel size and scale when rendering.
- `--single-frames`: animations as one PNG per frame, under
  `<list>/<id>/0000.png`, for tools that cannot read APNG.
- `--format webp`: lossless WebP; PNG is smaller, use WebP only when asked.
- `--safe-build`: file names from a hash of each id; any id works.
- `--id POINTER`: render only this resource instead of `exports`; repeat it
  for more. Use it to look at one resource without editing the worksheet.
  The manifest then lists only the selected resources, so prefer a scratch
  directory to the real output path.
- `--clean`: delete the files the previous render wrote and this one does
  not, such as those of a renamed sprite. It deletes only files listed in the
  previous manifest. Not with `--id`.

Every option, with its default: `pixel-perfect render --help` (and `--help`
after any other command).

An unchanged file is not rewritten. Nothing is written if the worksheet or
the render request is invalid.

`import` adds a PNG to a worksheet as a new palette and sprite, exactly,
editing the file by insertion only (comments and layout are kept):

```sh
pixel-perfect import art.yaml coin.png --id coin --log-format json
pixel-perfect import art.yaml big-coin.png --id coin --scale 4 --palette warm --log-format json
pixel-perfect import art.yaml coin.png --id coin --dry-run --log-format json
```

It never reduces colors: a PNG with more than `--max-colors` (default 256)
is rejected. `--scale N` reads an N× enlarged PNG back at its real size.
`--palette ID` reuses an existing palette, `--dry-run` prints the result
instead of writing it.

`schema` prints the JSON Schema of worksheets (the default), of
`manifest.json` or of the log messages:

```sh
pixel-perfect schema worksheet
pixel-perfect schema manifest
pixel-perfect schema logging
```

`skill` prints this skill; `skill --install DIR` writes it, with its
references and the worksheet schema, to `DIR/pixel-perfect/`:

```sh
pixel-perfect skill --install .claude/skills
```

`prune` deletes every `.png` and `.webp` file under a directory that its
`manifest.json` does not list, whoever wrote it. **Run it only when the user
explicitly asks for it.** Never plan it on your own: not to tidy an output
directory, not after a render with `--id`, not to fix stale files. To remove
the stale files of your own renders, use `render --clean`. When the user does
ask for it:

1. Ask the user to confirm. Name the directory, and say that every `.png` and
   `.webp` file under it that `manifest.json` does not list will be deleted.
2. Only after the user confirms, run it with `--force`, since you cannot
   answer its prompt:

   ```sh
   pixel-perfect prune out --force --log-format json
   ```

`watch` renders again on every save until Ctrl+C. It is a live preview for
people: it never ends on its own, so do not run it as an agent; run
`render` after each change instead.

Exit codes:

| Code | `validate` | `render` | `import` | `skill` | `schema` | `prune` |
|---|---|---|---|---|---|---|
| `0` | all valid | written | imported | done | printed | done, or nothing to delete |
| `1` | a worksheet is invalid | worksheet or render request invalid | worksheet invalid or import rejected | — | — | no `manifest.json`, or not a valid one |
| `2` | usage error, unreadable file, unknown extension | same, or a file cannot be written | usage error, unreadable file | a file cannot be written | unknown name | usage error, unreadable directory, `--force` missing |

## References

- [Worksheet format](references/worksheet-format.md): every resource kind and
  transform with a minimal worksheet, and a complete example.
- [Diagnostics](references/diagnostics.md): every error code of `validate` and
  `render`, its usual cause and the fix.
- [Recipes](references/recipes.md): which primitive to reach for, by goal
  (areas, variants, colors and light that change over time, animations in
  step). Suggestions, not limits.
