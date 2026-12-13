# Diagnostics

With `--log-format json`, every problem is one JSON line on standard error:

```text
{"level":"error","code":"PP-000011","domain":"sprite","title":"row-width","message":"row 2 is 5 pixels wide, but row 0 is 4","position":{"file":"art.yaml","pointer":"/sprites/0/lines/2"}}
```

Identify a problem by `code` only. `domain` and `title` name it for people
and may change between versions; `message` may be reworded at any time.

## Reading the position

- `pointer` is a JSON Pointer into the worksheet data, the same in YAML, JSON
  and TOML: `/sprites/0/lines/2` is row 2 (0-based) of the first sprite in
  `sprites`. List positions are indices, not ids: count the entries of the
  list to find the one meant. Keys of `overrideLines` appear as they are
  written: `/sprites/3/overrideLines/9`.
- `""` is the whole worksheet.
- Syntax errors give `line` and `column` (1-based) in the file instead.
- The pointer names the field to fix in most cases, but not always: for a
  missing field it names the object that lacks it; for a duplicate it names
  the second occurrence. For a repeated key (`PP-000044`) it names the key,
  which the object contains more than once.

## Stages

`validate` and `render` check a worksheet in stages: syntax, then schema,
then engine rules. A stage runs only if the previous one passed, so after a
fix new errors can appear: validate again until the exit code is `0`.
`render` then checks the render request (file names, sizes, timing), with the
codes of the `render` and `animation` domains. Fix every error of one run
before running again: all the errors of a stage are reported together.

## Codes

| Code | Name | Usual cause | Fix |
|---|---|---|---|
| `PP-000003` | `syntax/json` | Trailing comma, missing comma or quote, a comment. | Fix the JSON at `line`:`column`. JSON allows no comments and no trailing commas. |
| `PP-000004` | `syntax/yaml` | Bad indentation, a tab, a key defined twice, an unquoted value with `: ` or ` #`. | Fix the YAML at `line`:`column`. Indent with spaces; quote rows of `lines`. |
| `PP-000005` | `syntax/toml` | An unquoted string, a key defined twice, a wrong table header. | Fix the TOML at `line`:`column`. Lists are arrays of tables, `[[sprites]]`. |
| `PP-000006` | `conversion/key` | A YAML mapping key that is a list, a map, a float or a boolean. | Use string keys. `overrideLines` keys are row indices such as `"3"`. |
| `PP-000007` | `conversion/tag` | A YAML tag such as `!foo`. | Remove the tag. |
| `PP-000008` | `conversion/date-time` | A TOML date or time value, such as an unquoted `1979-05-27`. | Quote it, or remove it: worksheets have no dates. |
| `PP-000009` | `conversion/number` | An infinite or NaN number (`.inf`, `.nan`, `inf`, `nan`). | Use a finite number. |
| `PP-000044` | `conversion/duplicate-key` | A key defined more than once in one JSON object, such as two `sprites` lists; or, in YAML, both `0` and `"0"` in `overrideLines`. | Merge the values under one key, or remove the one not meant. Search the object at `pointer` for every occurrence. |
| `PP-00000A` | `schema/violation` | The data does not match the schema; `extendedData.keyword` says how. `required`: a field is missing. `unevaluatedProperties`: an unknown or misplaced field, often a typo (`palette` for `_palette`) or `lines` in a derived sprite. `type`, `enum`, `pattern`, `minimum`, `maximum`: a wrong value (`fps` over 100, alpha over 1, a `char` of two characters, `.` or `=` as `char`, an `exports` pointer to an unknown list). `oneOf`: an element or layer with both or neither of its two references. | Compare the object at `pointer` with [worksheet format](worksheet-format.md) and the `message`. |
| `PP-00000B` | `model/mismatch` | A bug in pixel-perfect: the worksheet passed the schema but cannot be loaded. | Not fixable in the worksheet. Report it with the worksheet. |
| `PP-00000C` | `id/duplicate` | Two resources of one list, two elements of a panel, or two layers of a scene share an `id`. | Rename one, and update the references to it. |
| `PP-00000D` | `reference/unknown` | A `_palette`, `_sprite`, `_flipbook`, `_panel`, `_timeline` or `_scene` names no resource of that kind; or `_element` or `_layer` names no element of the timeline's panel or no layer of the sequence's scene. A typo, a pointer instead of an id, or a target without `id`. | Write the plain `id` of an existing resource; give the targeted element or layer an `id`. |
| `PP-00000E` | `reference/wrong-kind` | `seekFlipbook` targets an element that shows a sprite. | Target an element with `_flipbook`. |
| `PP-00000F` | `inheritance/cycle` | Palettes (`_palette`) or sprites (`_sprite`) that derive from each other in a loop. | Make one of them a base: give it its own `colors`, or `_palette` and `lines`. |
| `PP-000010` | `palette/duplicate-char` | The same `char` twice in the `colors` of one palette. | Pick another character for one of the colors. To change an inherited color, list its `char` once. |
| `PP-000011` | `sprite/row-width` | A row of `lines` has more or fewer characters than row 0. | Make every row as wide as the sprite. Count characters; `.` counts as one pixel. |
| `PP-000012` | `sprite/override-row` | An `overrideLines` key is not a row of the base sprite. | Use 0-based row indices below the base sprite's height. |
| `PP-000013` | `sprite/override-width` | An `overrideLines` row is not as wide as the base sprite. | Write the full row; use `=` for pixels that stay as in the base. |
| `PP-000014` | `sprite/declared-size` | `width` or `height` of a sprite does not match its rows. | Fix the rows, or the declared size, or remove `width` and `height`. |
| `PP-000015` | `sprite/unknown-char` | A character of `lines` or `overrideLines` is not in the sprite's palette. | Add the color to the palette, or use a character the palette has. Use `.` for transparent pixels. |
| `PP-000016` | `timeline/frame-index` | A `seekFlipbook` `frameIndex` past the flipbook's frames. | `frameIndex` is a 0-based index into `frames`, not a frame-unit. |
| `PP-000017` | `time/outside` | A `start` or `at` not less than the `duration` of its timeline or sequence. | Use frame-units from 0 to `duration - 1`, or lengthen the `duration`. |
| `PP-000018` | `time/overrun` | A `moveTo` whose `start + duration` passes the end of its timeline or sequence. | Shorten the movement or start it earlier. |
| `PP-000019` | `time/overlap` | Two `moveTo` on the same element or layer overlap in time. | Make the second start at or after the end of the first. |
| `PP-00001A` | `transform/crop-bounds` | A `crop` `area` that does not fit in the image as it is at that point of the transform chain. | Fit `[x, y, width, height]` inside the image; earlier transforms change its size. |
| `PP-00001B` | `export/unresolved` | An `exports` pointer names no resource. | Write `/<list>/<id>` with an existing `id`. |
| `PP-00003E` | `export/unknown-id` | An `--id` option names no resource; `extendedData.id` is the pointer given. | Correct the command line, not the worksheet: `--id /<list>/<id>` with an existing `id`. |
| `PP-00001C` | `render/image-too-large` | An image over `--max-image-size` (default 1 GiB), usually from a size typo or a huge `scale` or `tile`. | Check the sizes named in `message`; raise `--max-image-size` only if the size is intended. |
| `PP-00001D` | `render/format-size` | An image too large for the output format, such as a WebP side over 16384 after `--scale`. | Lower `--scale`, or render as PNG. |
| `PP-00001E` | `render/unsafe-id` | An id that is not a portable file name: it contains `/ \ : * ? " < > |` or a control character, ends with a dot or a space, or is `.` or `..`. | Rename it with letters, digits, `-` and `_`, or render with `--safe-build`. |
| `PP-00001F` | `render/id-collision` | Two rendered ids whose files would collide, such as `Hero` and `hero`. | Rename one, or render with `--safe-build`. |
| `PP-000021` | `render/failed` | Summary after the errors of a failed render; `extendedData.problems` counts them. | Fix the errors reported before it. |
| `PP-000022` | `animation/clock-overflow` | The animation's clock or loop is too long to compute: many different `fps` values and durations that share no factors. | Use fewer different `fps` values, and durations that divide each other. |
| `PP-000023` | `animation/too-many-frames` | An animation needs more frames than `--max-image-size` or the format allows, usually from a very long loop. | Shorten the loop (see `PP-000022`), or raise `--max-image-size` if the message names it. |
| `PP-000024` | `animation/apng-delay` | A frame delay APNG cannot store exactly, from `fps` values that combine badly (such as 97 and 89). | Use rates that divide each other (such as 8 and 24), or render with `--format webp` or `--single-frames`. |

Messages of level `info` need no fix:

| Code | Name | Meaning |
|---|---|---|
| `PP-000025` | `sequence/longer-loop` | A sequence loops longer than its `duration` because of its animated layers; `extendedData` has `loop` and `duration`. Make the layers' loops divide the sequence's `duration` if that is not intended. |
| `PP-000020` | `render/completed` | The render succeeded; `extendedData.manifest` is the path of `manifest.json`. |

With `--clean`, messages of level `warn` do not fail the render: `PP-00003C`
(`clean/invalid-manifest`) means that the previous manifest cannot be used, so
stale files were kept this time; `PP-00003D` (`clean/remove-failed`) names a
stale file that could not be deleted.

Errors outside the worksheet: `PP-000026` (`input/unreadable`) and
`PP-000027` (`input/unsupported-extension`) for a missing file or an
extension other than `.yaml`, `.yml`, `.json` or `.toml`; `PP-000028`
(`output/write`) for an output that cannot be written; `PP-00002A`
(`cli/usage`) for a command line that does not parse.

## Common mistakes

Rows of different widths. The third row has five characters:

<!-- invalid: PP-000011 -->
```yaml
palettes:
  - id: p
    colors:
      - { char: r, rgba: [220, 40, 60] }
sprites:
  - id: gem
    _palette: p
    lines:
      - ".rr."
      - "rrrr"
      - "rrrrr"
      - ".rr."
```

A character missing from the palette. `w` is used but not defined:

<!-- invalid: PP-000015 -->
```yaml
palettes:
  - id: p
    colors:
      - { char: r, rgba: [220, 40, 60] }
sprites:
  - id: gem
    _palette: p
    lines:
      - ".rr."
      - "rwrr"
      - "rrrr"
      - ".rr."
```

A reference written as a pointer instead of an id:

<!-- invalid: PP-00000D -->
```yaml
palettes:
  - id: p
    colors:
      - { char: r, rgba: [220, 40, 60] }
sprites:
  - id: gem
    _palette: /palettes/p
    lines: ["r"]
```

An override row index past the base sprite (rows are 0 to 1):

<!-- invalid: PP-000012 -->
```yaml
palettes:
  - id: p
    colors:
      - { char: r, rgba: [220, 40, 60] }
sprites:
  - id: bar
    _palette: p
    lines: ["rr", "rr"]
  - id: bar-cut
    _sprite: bar
    overrideLines:
      "2": "r."
```

A transition at the end of its timeline: `at` must be less than `duration`.

<!-- invalid: PP-000017 -->
```yaml
palettes:
  - id: p
    colors:
      - { char: r, rgba: [220, 40, 60] }
sprites:
  - id: dot
    _palette: p
    lines: ["r"]
panels:
  - id: stage
    width: 4
    height: 1
    elements:
      - { id: dot, _sprite: dot, coordinates: [0, 0] }
timelines:
  - id: blink
    _panel: stage
    fps: 2
    duration: 4
    transitions:
      - { kind: setVisible, _element: dot, at: 4, value: false }
```
