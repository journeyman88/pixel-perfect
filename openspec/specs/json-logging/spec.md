# json-logging Specification

## Purpose

Make everything the CLI reports on standard error machine-readable: with
`--log-format json`, every message is one JSON object per line following
`schema/logging.schema.json`, framed by a start and an end message, and
identified by a stable code (`PP-` and six hexadecimal digits) whose meaning
never changes. The default `human` format stays the text described by the
other capabilities.

## Requirements

### Requirement: Log format option
The CLI SHALL accept a global option `--log-format <human|json>`, with default
`human`, before or after the subcommand name, for every subcommand
(`validate`, `render`, `watch`, `import`, `skill`, `schema`, `prune`).

With `human`, every message SHALL be printed exactly as the requirements of
`worksheet-loading`, `png-export`, `sequences`, `watch-command`,
`png-import`, `schema-command` and `prune-command` describe, byte for byte as without the option.

With `json`, every message the CLI writes to standard error SHALL be written
instead as one JSON object on its own line, terminated by `\n`, with no other
text on standard error. Each line SHALL validate against
`schema/logging.schema.json`. Standard output SHALL carry the same data as in
`human` mode, except where this specification says otherwise. Exit codes
SHALL be the same in both formats.

Every message that `human` mode prints SHALL become exactly one JSON message,
in the same order; `json` mode adds the messages that have no `human`
counterpart (`run/start`, `run/end`, `render/completed` from `render`) and
never merges, splits or reorders the others. Each line SHALL be written and
flushed as soon as its message is produced, so that a reader of the stream,
such as an agent following `watch`, receives it without waiting for later
messages.

In both formats, a failure to write a message to standard error (for example
a closed descriptor or a broken pipe because the reader has exited) SHALL be
ignored: it SHALL NOT panic, stop the command or change its exit code, and
the command SHALL go on writing its output files.

All text in the JSON lines SHALL be UTF-8. A path that is not valid UTF-8
SHALL be written with each invalid sequence replaced by U+FFFD, as `human`
mode displays it.

#### Scenario: Same messages as human
- **WHEN** `pixel-perfect validate bad.json` runs in both formats and `human` mode prints 3 diagnostics
- **THEN** `json` mode writes `run/start`, 3 messages whose `message` fields equal the 3 `human` messages in the same order, and `run/end`

#### Scenario: Streaming
- **WHEN** `watch` renders after an edit
- **THEN** its `render/completed` line can be read from the pipe before the next edit, while `watch` keeps running

#### Scenario: Reader gone
- **WHEN** `pixel-perfect render hero.json -o out --log-format json 2>&1 | head -c 0` runs, so that writes to standard error fail
- **THEN** the render writes the same files as with a working standard error and exits with code 0

#### Scenario: Non-UTF-8 path
- **WHEN** `validate` runs on a file whose name contains the byte `0xFF`
- **THEN** `position.file` contains U+FFFD in place of that byte and the line is valid JSON

#### Scenario: Default format unchanged
- **WHEN** `pixel-perfect validate bad.json` runs with and without `--log-format human`
- **THEN** both runs write identical bytes to standard error and exit with the same code

#### Scenario: Option position
- **WHEN** `pixel-perfect --log-format json validate bad.json` and `pixel-perfect validate bad.json --log-format json` run
- **THEN** both write the same JSON lines

#### Scenario: Only JSON on standard error
- **WHEN** any command runs with `--log-format json`
- **THEN** every line of standard error parses as a JSON object and validates against `schema/logging.schema.json`

#### Scenario: Same exit codes
- **WHEN** `validate`, `render` and `import` run with `--log-format json` on a valid input, an invalid worksheet and a missing file
- **THEN** each exits with the code it has in `human` mode (0, 1 and 2)

#### Scenario: Schema command in JSON
- **WHEN** `pixel-perfect schema --log-format json` runs
- **THEN** standard output is the worksheet schema, unchanged, and standard error has only `run/start` and `run/end`

### Requirement: Message fields
Every JSON message SHALL have the fields required by the schema, used as
follows:

- `level`: `error` for a problem that makes the command fail or that a
  worksheet must fix, `warn` for a problem that does not change the exit
  code, `info` for everything else.
- `code`: the kind of message, the only identifier that is stable across
  versions (see "Stable codes").
- `domain`: the group the kind belongs to (`sprite`, `render`, `import`, …).
- `title`: a short name of the kind, unique within its `domain`, such as
  `row-width` in `sprite`. The CLI SHALL always write it.
- `message`: the same text that `human` mode prints for the same message,
  without the file and location prefix. Messages that have no `human`
  counterpart (`run/start`, `render/completed` from `render`, `run/end`)
  SHALL have a short English text.
- `position`, present when the message concerns a file: `file` is the path as
  given on the command line; `pointer` is a JSON Pointer, `""` for the root,
  when the location is a node: into the worksheet data model for a
  worksheet, into the JSON document for another file such as a manifest; `line` and
  `column` (1-based) when the location is a position in the source text.
  When only the file is known, `position` has `file` alone. Messages that
  concern no file SHALL NOT have `position`.
- `extendedData`, present when a code defines it: the structured data of the
  message, listed with each code. Fractions of a second SHALL be objects
  `{ "num": n, "den": d }` in lowest terms, as in the manifest.

`domain` and `title` are descriptive. They are not expected to change, but
they carry no stability guarantee: a later version MAY rename a domain or a
title, or move a code to another domain. Only `code` is fixed.

In this specification a kind is also named `domain/title`, for example
`sprite/row-width`. That shorthand is valid for the version this
specification describes; tools and tests SHALL match on `code`.

#### Scenario: Diagnostic with a pointer
- **WHEN** `pixel-perfect validate hero.json --log-format json` runs and override row 9 of sprite 2 is out of range
- **THEN** standard error has the line `{"level":"error","code":"PP-000012","domain":"sprite","title":"override-row","message":"row index 9 is out of range: base sprite \"hero\" has 6 rows","position":{"file":"hero.json","pointer":"/sprites/2/overrideLines/9"}}` (field order aside)

#### Scenario: Syntax error position
- **WHEN** a `.json` worksheet has a syntax error at line 4, column 18
- **THEN** its message has `code` `PP-000003` (`syntax/json`) and `position` `{"file":…,"line":4,"column":18}`

#### Scenario: Root pointer
- **WHEN** the schema reports a violation on the root of the worksheet
- **THEN** the message has `pointer` `""`, not `"(root)"`

#### Scenario: File only
- **WHEN** `pixel-perfect validate missing.json --log-format json` runs
- **THEN** a message has `code` `PP-000026` (`input/unreadable`), `level` `error`, and `position` `{"file":"missing.json"}`, and the exit code is 2

#### Scenario: No file
- **WHEN** `pixel-perfect import art.yaml coin.png --id "" --log-format json` runs
- **THEN** the message with `code` `PP-00002A` (`cli/usage`) has no `position`

### Requirement: Phases
Every message SHALL belong to one phase: `start`, `process` or `end`. The
CLI SHALL write `phase` on `start` and `end` messages and SHALL omit it on
`process` messages; a consumer SHALL read a message without `phase` as
`process`.

A command SHALL write exactly one `start` message, as its first line, and,
when it ends by returning an exit code, exactly one `end` message, as its
last line. All other messages are `process`. A process that is killed, or
`watch` ended by a second interrupt (exit code 130), MAY end without an `end`
message; a consumer SHALL then take the outcome from the exit code of the
process.

The `start` message SHALL have `code` `PP-000001` (`run/start`), `level`
`info`, the top-level field `$schema` set to `urn:pixelPerfect:logging:v1`,
and `extendedData` `{ "version": <the version printed by --version>,
"command": <the subcommand name> }`. `command` SHALL be absent when the
command line cannot be parsed far enough to know it.

The `end` message SHALL have `code` `PP-000002` (`run/end`), `level` `info`
when the exit code is 0 and `error` otherwise, and `extendedData`
`{ "exitCode": n, "errors": n, "warnings": n }`, the counts of the messages
of level `error` and `warn` written before it, not counting `render/failed`
(`PP-000021`), which summarizes errors already counted.

#### Scenario: Valid worksheets
- **WHEN** `pixel-perfect validate a.json b.yaml --log-format json` runs and both are valid
- **THEN** standard error has exactly two lines: the `start` message with `command` `validate`, and an `end` message with `level` `info` and `extendedData` `{"exitCode":0,"errors":0,"warnings":0}`

#### Scenario: Several files
- **WHEN** `validate` runs on three files, one with 2 diagnostics and one unreadable
- **THEN** the `end` message has `level` `error`, `exitCode` 2 and `errors` 3

#### Scenario: Schema identifier
- **WHEN** any command runs with `--log-format json`
- **THEN** the first line has `phase` `start` and `$schema` `urn:pixelPerfect:logging:v1`, and no other line has `$schema`

#### Scenario: Process messages
- **WHEN** a diagnostic is written
- **THEN** it has no `phase` field

### Requirement: Stable codes
`code` SHALL identify the kind of message, independently of its wording, its
`domain` and its `title`. A code SHALL be `PP-` followed by six uppercase
hexadecimal digits, and carries no meaning: codes are assigned in sequence,
in the order kinds are added. Once released, a code SHALL NOT be renamed,
given another meaning, or reused, even after the kind is retired; a retired
code stays in the table, marked as retired. New codes MAY be added in any
version, after the highest code assigned in the sequence. `PP-FFFFFF` is
reserved for panics (see "Panics") and is outside the sequence: it is never
assigned to another kind and does not count as the highest code. Each code
has a fixed `level`, except `PP-000002`, whose level follows the exit code.

The codes SHALL be:

| Code | Domain | Title | Level | Message |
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
| `PP-000039` | `skill` | `installed` | info | The skill was installed (see the agent-skill capability). |
| `PP-00003A` | `clean` | `removed` | info | `--clean` or `prune` deleted a file or removed an empty directory. `position`: the path. |
| `PP-00003B` | `clean` | `no-manifest` | info | `--clean` found no previous manifest; nothing is deleted. `position`: the manifest path. |
| `PP-00003C` | `clean` | `invalid-manifest` | warn | `--clean` cannot use the previous manifest (unreadable, not JSON, not valid against the manifest schema, or a path that leaves the output path), so nothing is deleted; the render still succeeds. |
| `PP-00003D` | `clean` | `remove-failed` | warn | `--clean` or `prune` cannot delete a file or directory; the command still succeeds. `position`: the path. |
| `PP-00003E` | `export` | `unknown-id` | error | An `--id` pointer that names no resource. `extendedData`: `id`, the pointer. |
| `PP-00003F` | `prune` | `no-manifest` | error | The directory given to `prune` has no `manifest.json`. `position`: the manifest path. |
| `PP-000040` | `prune` | `invalid-manifest` | error | The manifest given to `prune` is not JSON, not valid against the manifest schema, or has a path that leaves the directory. |
| `PP-000041` | `prune` | `declined` | info | The user did not confirm `prune`; nothing is deleted. |
| `PP-000042` | `prune` | `completed` | info | `prune` finished (see the prune-command capability). `extendedData`: `removed`, `failed`. |
| `PP-000043` | `prune` | `confirmation-required` | error | `prune` has files to delete but cannot ask (no terminal, or `--log-format json`) and `--force` is not given. |
| `PP-000044` | `conversion` | `duplicate-key` | error | A key defined more than once in one JSON object, or two keys of a YAML mapping that become the same string. |
| `PP-FFFFFF` | `internal` | `panic` | error | The engine panicked: a bug, not a problem of the input (see "Panics"). |

Every message the CLI writes SHALL have exactly one code from this table, or
a code added to it by a later change, with the `domain`, `title` and level
the table gives.

#### Scenario: Code independent of wording
- **WHEN** the English message of `PP-000011` is reworded in a later version
- **THEN** the message still has `code` `PP-000011`

#### Scenario: Code independent of title
- **WHEN** a later version renames the `title` of `PP-000011`
- **THEN** the message still has `code` `PP-000011`, and a consumer matching on `code` is unaffected

#### Scenario: Schema violation
- **WHEN** a sprite has no `id`
- **THEN** the message has `code` `PP-00000A`, `pointer` `/sprites/0`, and `extendedData` `{"keyword":"required"}`

#### Scenario: Longer loop
- **WHEN** sequence `night`, the first sequence of the worksheet, lasts 4 s and loops every 12 s because of its animated layers
- **THEN** a message has `level` `info`, `code` `PP-000025`, `pointer` `/sequences/0`, and `extendedData` `{"loop":{"num":12,"den":1},"duration":{"num":4,"den":1}}`

#### Scenario: Every code covered
- **WHEN** the test suite runs
- **THEN** every code of the table except `PP-00000B`, `PP-000029`, `PP-00002B`, `PP-00002C` and `PP-FFFFFF` is produced by at least one test

#### Scenario: Cleanup messages
- **WHEN** `pixel-perfect render hero.json -o out --clean --log-format json` runs after sprite `hero` was renamed
- **THEN** a message has `level` `info`, `code` `PP-00003A` and `position` `{"file":"out/sprites/hero.png"}`, before `render/completed`

#### Scenario: Removal failure is a warning
- **WHEN** `--clean` cannot delete one file
- **THEN** its `PP-00003D` message has `level` `warn`, `run/end` counts it in `warnings`, and the exit code is 0

#### Scenario: Repeated key
- **WHEN** `pixel-perfect validate hero.json --log-format json` runs on a worksheet with two `sprites` lists
- **THEN** a message has `level` `error`, `code` `PP-000044` and `position` `{"file":"hero.json","pointer":"/sprites"}`

### Requirement: Panics
With `--log-format json`, a panic SHALL be reported as one message with
`code` `PP-FFFFFF` (`internal/panic`), level `error`, written instead of
Rust's default panic text, on whatever thread it happens. Its `message`
SHALL be the panic payload when it is a string, and `"panic"` otherwise; its
`extendedData` SHALL have `location`, the source file, line and column of the
panic as `"src/file.rs:12:5"`, when Rust provides it. It SHALL have no
`position`: the panic is about the engine, not about an input file.

When the panic unwinds to the command, the CLI SHALL then write `run/end`
with `exitCode` 101, the exit code Rust uses for a panic, and exit with it. A
panic that does not reach the command, such as one on the file watcher's
thread, SHALL still be reported, and the command continues as it would
without the log format.

With `human`, panics SHALL print as they do today.

#### Scenario: Panic during a render
- **WHEN** the engine panics with `"index out of bounds"` while rendering, in `json` mode
- **THEN** standard error has a `PP-FFFFFF` message with that `message` and a `location`, followed by `run/end` with `exitCode` 101, no other text, and the process exits with 101

#### Scenario: Panic in human mode
- **WHEN** the same panic happens without `--log-format json`
- **THEN** standard error shows Rust's usual panic message

### Requirement: Render messages
Each render attempt SHALL write one `render/completed` (`PP-000020`) or
`render/failed` (`PP-000021`) message, after the other messages of that render, when `--log-format json`
is used: once for `render`, and once per render for `watch`. Their
`extendedData` SHALL be:

- `render/completed`: `written` and `unchanged` (file counts, as in the
  `watch` summary), `manifest` (the path of `manifest.json`, joined to
  `--output-path` as given), `durationMs` (an integer), and, with `--clean`
  only, `removed` (the number of `clean/removed` messages of that render);
- `render/failed`: `problems`, the number of error messages of that render;
- for `watch` only, both also have `index`, the render number (1 for the
  render at start).

`render/failed` is the summary of a failure, not a new problem: it SHALL NOT
be counted in the `errors` of `run/end`. In `human` mode `render` prints
nothing on success, as before.

#### Scenario: Successful render
- **WHEN** `pixel-perfect render hero.json -o out --log-format json` writes 3 images and the manifest
- **THEN** the line before `run/end` is `render/completed` with `extendedData` `written` 4, `unchanged` 0 and `manifest` `out/manifest.json`

#### Scenario: Watch summaries
- **WHEN** `watch` renders at start and then fails after an edit with 1 diagnostic
- **THEN** it writes `render/completed` with `index` 1, then the diagnostic, then `render/failed` with `index` 2 and `problems` 1

#### Scenario: Missing worksheet while watching
- **WHEN** the watched worksheet is deleted
- **THEN** `watch` writes a `PP-00002D` (`watch/missing`) message with `position` `{"file":"hero.json"}`

#### Scenario: Removed count
- **WHEN** `pixel-perfect render hero.json -o out --clean --log-format json` deletes 2 files and 1 directory
- **THEN** `render/completed` has `extendedData.removed` 3, and without `--clean` it has no `removed` field

### Requirement: Import messages
A successful `import` SHALL write, with `--log-format json`, one
`import/completed` (`PP-00002E`) message to standard error instead of the summary line on
standard output: with `--dry-run`, standard output SHALL carry the resulting
worksheet; without it, standard output SHALL be empty. Its `position` is the
worksheet, and its `extendedData` SHALL be `added` (the pointers added, in
the order of the summary line), `width`, `height` (the sprite size in
pixels), `colors` (the number of colors), and `dryRun` (a boolean).

A rejected import SHALL be reported with the `position` of the file the
problem is about (the worksheet or the PNG), with `pointer` when it concerns
an existing node of the worksheet. An invalid original worksheet SHALL be
reported as its diagnostics.

#### Scenario: Import success
- **WHEN** `pixel-perfect import art.yaml coin.png --id coin --log-format json` succeeds on an 8×8 image with 2 colors
- **THEN** standard output is empty and standard error has `import/completed` with `extendedData` `{"added":["/palettes/coin","/sprites/coin"],"width":8,"height":8,"colors":2,"dryRun":false}`

#### Scenario: Existing sprite
- **WHEN** the worksheet already has sprite `coin` at index 3
- **THEN** a `PP-00002F` (`import/sprite-exists`) message has `position` `{"file":"art.yaml","pointer":"/sprites/3"}`, and the exit code is 1

### Requirement: Usage errors in JSON
The CLI SHALL report a command line that cannot be parsed in JSON when one of
its arguments is `--log-format=json`, or `--log-format` followed by `json`:
`run/start`, a `cli/usage` (`PP-00002A`) message whose `message` is the parser's
explanation without terminal styling, and `run/end`, with exit code 2.
`--help` and `--version` SHALL keep printing text to standard output, with
nothing on standard error.

#### Scenario: Unknown option
- **WHEN** `pixel-perfect render hero.json --scael 4 --log-format json` runs
- **THEN** standard error has `run/start`, `cli/usage` and `run/end` with `exitCode` 2

#### Scenario: Invalid option value
- **WHEN** `pixel-perfect render hero.json --scale 0 --log-format json` runs
- **THEN** standard error has a `cli/usage` message, and the exit code is 2

#### Scenario: Unknown log format
- **WHEN** `pixel-perfect validate hero.json --log-format xml` runs
- **THEN** the parser's error is printed as text, as in `human` mode, naming the accepted values `human` and `json`, and the exit code is 2

### Requirement: Schema compatibility
`schema/logging.schema.json` SHALL describe one message line: the envelope
only. The content of `extendedData` for each code is defined by this
specification and checked by the tests, not by the schema. Its top level
and `position` are closed: a new field there SHALL change the `$id` to a new
version. Every other addition (new codes, new or renamed domains, renamed
titles, new fields inside `extendedData`) SHALL keep `urn:pixelPerfect:logging:v1`. To
stay compatible, a consumer SHALL identify messages by `code` only, SHALL
treat a code it does not know by its `level`, and SHALL ignore fields of
`extendedData` it does not know.

#### Scenario: New data field
- **WHEN** a later version adds a field to the `extendedData` of `render/completed`
- **THEN** `$schema` in `run/start` is still `urn:pixelPerfect:logging:v1`

#### Scenario: Output validates
- **WHEN** the CLI tests run every command in `json` mode on the test fixtures
- **THEN** every line validates against `schema/logging.schema.json`
