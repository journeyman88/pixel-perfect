# Automation

How scripts, CI jobs and coding agents drive pixel-perfect: messages as JSON
lines with stable codes, the manifest every render writes, and the skill
that teaches an agent the work loop. The commands themselves are described
in [Usage](usage.md).

## Machine-readable output

```sh
pixel-perfect validate hero.json --log-format json
```

With `--log-format json`, accepted by every command before or after its
name, everything the CLI writes to standard error becomes one JSON object per
line (NDJSON), defined by
[`schema/logging.schema.json`](../schema/logging.schema.json). Standard output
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
- `level`: `error`, `warn` or `info`. A `warn` message is a problem that does
  not change the exit code, such as a stale file that cannot be deleted.
- `message`: the same text as in `human` mode, without the file and
  location. It may be reworded at any time.
- `position`, when the message is about a file: `file`, and either `pointer`
  (a JSON Pointer into that file, `""` for the root) or `line` and
  `column`. The file is usually the worksheet, but not always: the messages
  about an invalid manifest point into `manifest.json`.
- `extendedData`, when the code has structured data, listed below.

The first line starts the command and the last one ends it (see
[Phases](#phases)). Each line is flushed as soon as it is written, so `watch`
can be followed through a pipe. A reader that goes away does not stop a
render: write errors on standard error are ignored.

| Code | `extendedData` |
|---|---|
| `PP-000001` | `version` of the engine, and `command`. |
| `PP-000002` | `exitCode`, and the number of `errors` and `warnings` written before it. |
| `PP-00000A` | `keyword`: the JSON Schema keyword that failed (`required`, `type`, …). |
| `PP-000020` | `written`, `unchanged` (files, `manifest.json` included), `manifest` (its path), `durationMs`, `removed` with `--clean`, and `index` for `watch`. |
| `PP-000021` | `problems` reported by the render, and `index` for `watch`. It summarizes errors already counted, so `run/end` does not count it. |
| `PP-000025` | `loop` and `duration`, as fractions `{ "num", "den" }`. |
| `PP-00002E` | `added` (pointers), `width`, `height`, `colors`, `dryRun`. |
| `PP-000039` | `written`, `unchanged` (files). |
| `PP-00003E` | `id`: the `--id` pointer that names no resource. |
| `PP-000042` | `removed`, `failed` (files and directories). |
| `PP-FFFFFF` | `location` of the panic in the source, as `file:line:column`. |

To stay compatible with later versions, a consumer must identify messages by
`code` only, treat a code it does not know by its `level`, and ignore fields
of `extendedData` it does not know. New codes and new data fields keep the
schema at `urn:pixelPerfect:logging:v1`.

### Phases

Every line belongs to a phase: `start`, `process` or `end`. Only the first
and the last line carry `phase`; read a line without it as `process`.

- The first line is `run/start` (`PP-000001`), level `info`, with `$schema`
  set to `urn:pixelPerfect:logging:v1` and `extendedData`
  `{ "version", "command" }`: the version printed by `--version` and the
  subcommand. `command` is absent when the command line cannot be parsed far
  enough to know it.
- The last line is `run/end` (`PP-000002`), with `extendedData`
  `{ "exitCode", "errors", "warnings" }`: the exit code, and the number of
  messages of level `error` and `warn` written before it. Its level is
  `info` when the exit code is `0`, `error` otherwise. `render/failed` is not
  counted in `errors`: it summarizes errors already counted.

There is no `run/end` only when the process was killed, or when `watch` was
stopped by a second Ctrl+C (exit code 130). Take the outcome from the exit
code of the process then.

### Render messages

Each render ends with one `render/completed` (`PP-000020`) or
`render/failed` (`PP-000021`) line, after the other messages of that render:
once for `render`, once per render for `watch`.

- `render/completed` has `written` and `unchanged` (file counts, including
  `manifest.json`),
  `manifest` (the path of `manifest.json`, under `--output-path` as given)
  and `durationMs`. With `--clean` it also has `removed`, the number of files
  and directories deleted.
- `render/failed` has `problems`, the number of error messages of that
  render. It is a summary, not a new problem.
- With `watch`, both also have `index`, the render number, 1 for the render
  at start.

In `human` mode `render` prints nothing on success; `render/completed` exists
only in JSON.

### Cleanup messages

`render --clean`, `watch --clean` and `prune` report what they delete the same
way: one `clean/removed` (`PP-00003A`) per file, sorted by path, then one per
directory left empty, with the path in `position.file`. Anything that cannot
be deleted gives `clean/remove-failed` (`PP-00003D`), a warning: the others
are still deleted and the exit code does not change.

With `--clean`, these lines come before the `render/completed` of that render.
When there is no usable list of the previous files, one of these comes first,
nothing is deleted, and the render succeeds:

- `clean/no-manifest` (`PP-00003B`): the output path has no manifest yet;
- `clean/invalid-manifest` (`PP-00003C`), a warning: the manifest cannot be
  read or is not valid. `position` is the manifest, with the `pointer` of the
  node at fault when there is one.

`prune` ends with `prune/completed` (`PP-000042`), whose `position.file` is
the directory and `extendedData` is `{ "removed", "failed" }`. It cannot ask
for confirmation with `--log-format json`: when there is something to delete,
it needs `--force`, and without it deletes nothing and fails with
`prune/confirmation-required` (`PP-000043`) and exit code 2. A directory with
no manifest (`PP-00003F`) or an invalid one (`PP-000040`) is an error with
exit code 1. `prune/declined` (`PP-000041`) is the answer "no" to the question
`prune` asks in a terminal, so it never appears in JSON.

### Import messages

A successful `import` reports `import/completed` (`PP-00002E`) on standard
error, with `position` the worksheet and `extendedData` `added` (the pointers
added), `width` and `height` (the sprite size in pixels), `colors` and
`dryRun`. In `human` mode the same summary is a line on standard output
(standard error with `--dry-run`); with `--log-format json`, standard output
carries only the worksheet with `--dry-run`, and nothing without it.

A rejected import names the file the problem is about, the worksheet or the
PNG, with a `pointer` when it concerns an existing part of the worksheet. An
invalid original worksheet is reported with its diagnostics, as `validate`
would.

### Usage errors

A command line that cannot be parsed is reported in JSON when its arguments
include `--log-format json` (or `--log-format=json`): `run/start`, then
`cli/usage` (`PP-00002A`) with the parser's explanation as `message`, then
`run/end` with exit code 2. This covers misspelled options and invalid
values, such as `--scale 0`. A `--log-format` value other than `human` or
`json` cannot be honored, so that error is printed as text. `--help` and
`--version` always print text on standard output.

### Panics

A panic is a bug in pixel-perfect, never a problem of the input. With
`--log-format json` it is reported as `internal/panic` (`PP-FFFFFF`), on
whatever thread it happens, instead of Rust's panic text: `message` is the
panic message (or `"panic"`), `extendedData.location` the place in the
source (`file:line:column`), and there is no `position`. When the panic
stops the command, `run/end` follows with exit code 101. A panic that does
not reach the command, such as one on the file watcher's thread of `watch`,
is still reported, and the command carries on as it would without
`--log-format json`.

### Codes


| Code | Domain | Title | Level | Meaning |
|---|---|---|---|---|
| `PP-000001` | `run` | `start` | info | Start of the command (see [Phases](#phases)). |
| `PP-000002` | `run` | `end` | info / error | End of the command (see [Phases](#phases)). |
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
| `PP-000020` | `render` | `completed` | info | A render succeeded (see [Render messages](#render-messages)). |
| `PP-000021` | `render` | `failed` | error | A render failed (see [Render messages](#render-messages)). |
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
| `PP-00002E` | `import` | `completed` | info | An import succeeded (see [Import messages](#import-messages)). |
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
| `PP-00003A` | `clean` | `removed` | info | `--clean` or `prune` deleted a file or removed an empty directory (see [Cleanup messages](#cleanup-messages)). |
| `PP-00003B` | `clean` | `no-manifest` | info | `--clean` found no previous manifest, so nothing is deleted. |
| `PP-00003C` | `clean` | `invalid-manifest` | warn | `--clean` cannot use the previous manifest, so nothing is deleted. The render still succeeds. |
| `PP-00003D` | `clean` | `remove-failed` | warn | `--clean` or `prune` cannot delete a file or directory. The command still succeeds. |
| `PP-00003E` | `export` | `unknown-id` | error | An `--id` pointer that names no resource. |
| `PP-00003F` | `prune` | `no-manifest` | error | The directory given to `prune` has no `manifest.json`. |
| `PP-000040` | `prune` | `invalid-manifest` | error | The manifest of the directory given to `prune` is not valid. |
| `PP-000041` | `prune` | `declined` | info | `prune` was not confirmed, so nothing is deleted. |
| `PP-000042` | `prune` | `completed` | info | `prune` finished (see [Cleanup messages](#cleanup-messages)). |
| `PP-000043` | `prune` | `confirmation-required` | error | `prune` has files to delete but cannot ask, and `--force` is not given. |
| `PP-000044` | `conversion` | `duplicate-key` | error | A key defined more than once in one JSON object, or two keys of a YAML mapping that become the same string. |
| `PP-FFFFFF` | `internal` | `panic` | error | The engine panicked: a bug, not a problem of the input (see [Panics](#panics)). |

## Reading the manifest

Every render writes `<output-path>/manifest.json`, the list of the files it
wrote with their sizes, frames and loop lengths, defined by
[`schema/manifest.schema.json`](../schema/manifest.schema.json). A tool
should find its files there rather than in the directory listing, since
files from earlier renders are deleted only with
[`--clean`](usage.md#cleanup). With `--id`, it lists only the selected
resources. Its format and compatibility
rules are described in [Usage](usage.md#render), and its path is in the
`extendedData.manifest` of the `PP-000020` message. `pixel-perfect schema
manifest` prints the schema, for a tool that validates what it reads.

## Using pixel-perfect from an agent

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
[`skills/pixel-perfect/`](../skills/pixel-perfect/); tests check that every
command line in it parses and every example worksheet validates.

Exit codes: `0` printed or installed, `2` if a file cannot be written. With
`--log-format json`, the install is reported as `PP-000039`.
