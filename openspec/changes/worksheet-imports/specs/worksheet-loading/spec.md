## MODIFIED Requirements

### Requirement: Schema validation
The engine SHALL validate the data model against the embedded
`schema/worksheet.schema.json` (JSON Schema draft 2020-12) and SHALL report every
violation, each with the JSON Pointer of the offending node and a message.
Semantic validation SHALL NOT run when schema validation fails.

No top-level property is required: a worksheet without `palettes`, and the
empty worksheet `{}`, SHALL pass schema validation.

#### Scenario: Empty worksheet
- **WHEN** a worksheet is `{}`
- **THEN** it passes schema and semantic validation, and rendering it writes only a `manifest.json` with no resources

#### Scenario: Worksheet without palettes
- **WHEN** a worksheet has no `palettes` and its sprites use a palette it imports
- **THEN** it passes schema validation

#### Scenario: Missing required field
- **WHEN** a sprite has no `id`
- **THEN** validation fails with an error whose pointer is that sprite (e.g. `/sprites/0`)

#### Scenario: Reserved character in palette
- **WHEN** a palette color has `char` set to `.`
- **THEN** validation fails with an error pointing to that `char`

#### Scenario: Several violations
- **WHEN** a worksheet has three independent schema violations
- **THEN** all three are reported, not only the first

### Requirement: References resolve to the expected type
References SHALL resolve: every `_palette`, `_sprite`, `_flipbook`, `_panel`,
`_timeline` and `_scene` field SHALL name an existing resource of that type
in the scope of the file that contains it: one of the file's own resources or
one that it imports (see the worksheet-imports capability). Every transition `_element`
SHALL name an element `id` of the timeline's `_panel`. Every action `_layer`
SHALL name a layer `id` of the sequence's `_scene`.

#### Scenario: Missing palette
- **WHEN** a sprite has `_palette` set to `night` and no palette `night` exists
- **THEN** validation fails pointing to that `_palette`

#### Scenario: Unknown element in a transition
- **WHEN** a timeline transition has `_element` set to `door` and its panel has no element with `id` `door`
- **THEN** validation fails pointing to that `_element`

#### Scenario: Unknown scene
- **WHEN** a sequence has `_scene` set to `night` and no scene `night` exists
- **THEN** validation fails pointing to that `_scene`

#### Scenario: Unknown layer in an action
- **WHEN** a sequence action has `_layer` set to `lamp` and its scene has no layer with `id` `lamp`
- **THEN** validation fails pointing to that `_layer`

#### Scenario: Reference to an imported resource
- **WHEN** a sprite has `_palette` set to `night` and the worksheet imports `/palettes/night`
- **THEN** the reference resolves to the imported palette

### Requirement: Export pointers resolve
Each entry of `exports` SHALL resolve to an existing resource of the named
collection in the scope of the worksheet, imported resources included.

#### Scenario: Unknown export
- **WHEN** `exports` contains `/scenes/night` and no scene `night` exists
- **THEN** validation fails pointing to that entry

#### Scenario: Imported export
- **WHEN** `exports` contains `/scenes/night` and the worksheet imports `/scenes/night`
- **THEN** the pointer resolves

#### Scenario: Non-exposed resource
- **WHEN** `exports` contains `/sprites/shadow`, and sprite `shadow` exists only in an imported file whose import does not list it in `allowed`
- **THEN** validation fails with `PP-00001B` pointing to that entry

### Requirement: Validate command
The CLI SHALL provide `pixel-perfect validate <file>...`. It SHALL validate each
file independently, print every error to standard error as
`<file>: <pointer or line:column>: <message>`, and exit with code 0 when all files
are valid, 1 when at least one file is invalid, and 2 on usage errors,
unreadable files or unsupported extensions.

Validating a file SHALL validate its whole import graph (see the
worksheet-imports capability). An error in an imported file SHALL be printed
with that file's path as `<file>` (see "Message fields" in the json-logging
capability) and SHALL make the file given on the command line invalid, with
exit code 1. An imported file that cannot be read, or whose extension is not
supported, SHALL also give exit code 1: it is a problem of the importing
worksheet, not of the command line. Two files given on the command line SHALL
still be validated independently, even when they import the same file.

#### Scenario: Error in an imported file
- **WHEN** `pixel-perfect validate scene.json` runs, `scene.json` imports `lib/hero.json`, and row 3 of sprite `hero` there is too wide
- **THEN** the error is printed as `lib/hero.json: /sprites/0/lines/3: …` and the exit code is 1

#### Scenario: Imported file missing
- **WHEN** `pixel-perfect validate scene.json` runs and the file named by its first import does not exist
- **THEN** a `PP-000026` error is printed as `scene.json: /imports/0/fromPath: …` and the exit code is 1

#### Scenario: All files valid
- **WHEN** `pixel-perfect validate a.json b.yaml` runs and both are valid
- **THEN** the exit code is 0 and nothing is printed to standard error

#### Scenario: One invalid file
- **WHEN** `pixel-perfect validate a.json bad.toml` runs and only `bad.toml` is invalid
- **THEN** the errors of `bad.toml` are printed and the exit code is 1

#### Scenario: Missing file
- **WHEN** `pixel-perfect validate missing.json` runs and the file does not exist
- **THEN** an error is printed and the exit code is 2
