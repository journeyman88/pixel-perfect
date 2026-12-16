## ADDED Requirements

### Requirement: Import declaration
The schema SHALL accept an optional top-level `imports` array of at least one
`import` object. An `import` SHALL have:
- `fromPath`, required: a non-empty string, the relative path of the
  worksheet to import from (see "Locating imported files");
- `allowed`, required: a non-empty array of unique strings, each a pointer
  `/<collection>/<id>` with `<collection>` one of `palettes`, `sprites`,
  `flipbooks`, `panels`, `timelines`, `scenes` and `sequences` and a
  non-empty `<id>` (everything after the second `/`, as in `exports`);
- `description`, optional, as on every other annotatable object.

Any other property SHALL be a schema violation. `description` on an import
SHALL NOT influence validation or output.

In this specification:
- the *root worksheet* is the file given on the command line;
- the *import graph* is the root worksheet and every file reached from it
  through `imports`, transitively;
- the *scope* of a file is its own resources plus the resources its imports
  make visible to it (see "Imported resources");
- a resource's *identity* is the real path (absolute, with symbolic links
  resolved) of the file that defines it, its collection and its `id`.

#### Scenario: Valid import
- **WHEN** a worksheet has `imports: [{ fromPath: "lib/colors.yaml", allowed: ["/palettes/night", "/sprites/moon"] }]`
- **THEN** it passes schema validation

#### Scenario: Missing allowed
- **WHEN** an import has `fromPath` and no `allowed`
- **THEN** validation fails with a schema violation pointing to `/imports/0`

#### Scenario: Empty allowed
- **WHEN** an import has `allowed: []`
- **THEN** validation fails with a schema violation pointing to `/imports/0/allowed`

#### Scenario: Repeated pointer
- **WHEN** an import has `allowed: ["/sprites/moon", "/sprites/moon"]`
- **THEN** validation fails with a schema violation pointing to `/imports/0/allowed`

#### Scenario: Malformed pointer
- **WHEN** an import has `allowed: ["sprites/moon"]` or `allowed: ["/fonts/moon"]`
- **THEN** validation fails with a schema violation pointing to that entry

### Requirement: Locating imported files
`fromPath` SHALL be resolved against the directory of the file that contains
the import, not against the working directory. `fromPath` SHALL be a
relative path on every platform: it SHALL NOT start with `/` or `\`, and SHALL
NOT start with a drive or device prefix (such as `C:`, `C:\` or `\\server\`).
The schema SHALL reject the common cases with a `pattern`; the engine SHALL
check the rule fully and report a violation as `PP-000048`
(`imports/absolute-path`) at that `fromPath`. Segments `..` SHALL be allowed,
so a file may import from a sibling directory. The imported file's format SHALL follow its extension as for any
worksheet (see the worksheet-loading capability), independently of the
importing file's format.

Files SHALL be identified by their real path. Two imports SHALL name the same
file when their resolved paths have the same real path.

An imported file that does not exist or cannot be read SHALL be reported as
`PP-000026` (`input/unreadable`), and one whose extension maps to no format as
`PP-000027` (`input/unsupported-extension`), both in the importing file at the
pointer of that `fromPath`.

#### Scenario: Relative to the importing file
- **WHEN** `art/scene.json` imports `fromPath: "lib/colors.yaml"` and `pixel-perfect render art/scene.json` runs from the parent of `art/`
- **THEN** `art/lib/colors.yaml` is loaded

#### Scenario: Sibling directory
- **WHEN** `art/scene.json` imports `fromPath: "../shared/colors.yaml"`
- **THEN** `shared/colors.yaml` is loaded

#### Scenario: Absolute path
- **WHEN** an import has `fromPath` `"/home/user/lib.json"` or `"C:\\lib.json"`
- **THEN** validation fails, with a schema violation or `PP-000048`, pointing to that `fromPath`

#### Scenario: Mixed formats
- **WHEN** a TOML worksheet imports from a YAML worksheet
- **THEN** both are loaded, each with its own format

#### Scenario: Missing imported file
- **WHEN** `scene.json` has `imports[1].fromPath` `"lib/missing.json"` and that file does not exist
- **THEN** validation fails with `PP-000026` in `scene.json` at `/imports/1/fromPath`

#### Scenario: Same file by two spellings
- **WHEN** `scene.json` imports `lib/colors.yaml` and `./lib/../lib/colors.yaml`
- **THEN** both name the same file and it is loaded once

### Requirement: Imported files are valid worksheets
Every file of the import graph SHALL be loaded and validated as a worksheet,
with the same syntax, schema and semantic checks as the root worksheet, its
own `imports` included. Its problems SHALL be reported in that file. A file
reached by several imports SHALL be loaded, validated and reported once.

Semantic validation SHALL run once over the whole import graph, and only
when every file of the graph passed syntax and schema validation and the
checks of this capability that concern files and imports (relative paths,
readable files, cycles, `allowed` pointers, collisions). Each resource SHALL
be validated once, and its problems reported in the file that defines it, at
its pointer there.

The `exports` of a file other than the root worksheet SHALL be validated and
then ignored.

#### Scenario: Error in an imported file
- **WHEN** `scene.json` imports `lib/hero.json`, whose sprite `hero` has a row of a different width
- **THEN** validation fails with `PP-000011` in `lib/hero.json` at that row

#### Scenario: Import problem blocks semantic checks
- **WHEN** `scene.json` has an `allowed` pointer that names nothing, and one of its sprites has a row of a different width
- **THEN** `PP-000046` is reported and `PP-000011` is not

#### Scenario: Unused resource still validated
- **WHEN** an imported file has a sprite with an unknown `_palette` that is not in `allowed` and not used by any allowed resource
- **THEN** validation fails with `PP-00000D` in the imported file

#### Scenario: Shared file reported once
- **WHEN** `a.json` imports `b.json` and `c.json`, both of which import an invalid `d.json`
- **THEN** each problem of `d.json` is reported once

#### Scenario: Exports of an imported file
- **WHEN** an imported file has `exports: ["/sprites/hero"]` and the root worksheet has no `exports`
- **THEN** the `exports` of the imported file has no effect on what is rendered

### Requirement: No import cycles
The import graph SHALL have no cycles: a file SHALL NOT import itself, directly
or through other files. A cycle SHALL be reported as `PP-000045`
(`imports/cycle`) at the `fromPath` that closes it, with a message listing the
files of the cycle in order.

#### Scenario: Two files importing each other
- **WHEN** `a.json` imports from `b.json` and `b.json` imports from `a.json`
- **THEN** validation fails with `PP-000045` naming `a.json -> b.json -> a.json`

#### Scenario: Self import
- **WHEN** `a.json` has an import whose `fromPath` resolves to `a.json`
- **THEN** validation fails with `PP-000045` at that `fromPath`

#### Scenario: Diamond is not a cycle
- **WHEN** `a.json` imports `b.json` and `c.json`, and both import `d.json`
- **THEN** no cycle is reported

### Requirement: Imported resources
Each pointer of `allowed` SHALL name a resource of that collection in the scope
of the imported file: one of its own resources or one that it imports itself.
A pointer that names nothing there SHALL be reported as `PP-000046`
(`imports/unknown-resource`) at that pointer, even when a file further down
the graph defines a resource with that id that the imported file does not
import.

The resources named by `allowed` SHALL become resources of the importing file,
keeping their identity. They SHALL be usable as any local resource of the same
collection: by `_palette`, `_sprite`, `_flipbook`, `_panel`, `_timeline` and
`_scene` references, as the base of a derived palette or sprite, by `_element`
and `_layer` through their panel or scene, by `exports` (see the png-export
capability) and by the importing file's own importers.

#### Scenario: Unknown pointer
- **WHEN** `scene.json` imports `allowed: ["/sprites/sun"]` from `lib.json`, which has no sprite `sun`
- **THEN** validation fails with `PP-000046` at `/imports/0/allowed/0`

#### Scenario: Imported palette used locally
- **WHEN** `scene.json` imports palette `night` and its own sprite `owl` has `_palette: night`
- **THEN** `owl` is rendered with the colors of `night`

#### Scenario: Local derivation of an imported sprite
- **WHEN** `scene.json` imports sprite `hero` and defines sprite `hero-red` with `_sprite: hero`, `_palette: red` and an `overrideLines` row containing `=`
- **THEN** `hero-red` has the lines of `hero` with that row replaced, and the `=` characters copy `hero`'s characters, resolved with `red`

#### Scenario: Transitive import
- **WHEN** `b.json` imports sprite `moon` from `c.json`, and `a.json` imports `allowed: ["/sprites/moon"]` from `b.json`
- **THEN** `moon` is a resource of `a.json`, rendered as `c.json` defines it

#### Scenario: Imported panel in a timeline
- **WHEN** `scene.json` imports panel `stage` and defines a timeline with `_panel: stage` and a transition on `_element: door`, an element of `stage`
- **THEN** validation succeeds and the timeline animates `door`

### Requirement: Non-exposed resources stay in their file
References inside a file SHALL resolve only in that file's scope. A resource
of an imported file that `allowed` does not name SHALL NOT be visible to the
importing file: a reference to it SHALL be `PP-00000D` (`reference/unknown`),
and it SHALL NOT collide with any id of the importing file. It SHALL still be
used, in its own file, to build the resources that file exposes, including
their palettes and the bases of derived sprites and palettes.

#### Scenario: Dependency not exposed
- **WHEN** `lib.json` defines palette `base` and sprite `hero` with `_palette: base`, and `scene.json` imports only `/sprites/hero`
- **THEN** `hero` renders with `base`, and a sprite of `scene.json` with `_palette: base` fails with `PP-00000D`

#### Scenario: Same hidden id in both files
- **WHEN** `lib.json` and `scene.json` both define palette `base`, and `scene.json` imports only `/sprites/hero` from `lib.json`
- **THEN** validation succeeds, `hero` uses `lib.json`'s `base`, and the sprites of `scene.json` use their own `base`

#### Scenario: Derived sprite keeps the hidden palette
- **WHEN** `scene.json` imports sprite `hero` (whose palette `base` is not exposed) and defines `hero-big` with `_sprite: hero` and `overrideLines` only
- **THEN** `hero-big` resolves its characters with `lib.json`'s `base`

### Requirement: No id collisions
Two resources of the same collection with the same `id` SHALL have the same
identity in the scope of a file. An imported resource whose `id` equals the
`id` of a local resource of the same collection, or of a resource of the same
collection imported with a different identity, SHALL be reported as
`PP-000047` (`imports/collision`) at the `allowed` entry that brings it in;
between two imports, at the entry of the later one in array order. The message
SHALL name both files. The same resource reached through several imports SHALL
NOT be a collision. Ids SHALL NOT be renamed on import.

#### Scenario: Local and imported sprite
- **WHEN** `scene.json` defines sprite `hero` and imports `/sprites/hero` from `lib.json`
- **THEN** validation fails with `PP-000047` at that `allowed` entry

#### Scenario: Two files, same id
- **WHEN** `scene.json` imports `/palettes/night` from `a.json` and then from `b.json`, and each file defines its own `night`
- **THEN** validation fails with `PP-000047` at the entry of the import from `b.json`

#### Scenario: Same resource through two paths
- **WHEN** `scene.json` imports `/palettes/night` from `b.json` and from `c.json`, and both import it from `d.json`
- **THEN** validation succeeds and `night` is one resource

#### Scenario: Different collections
- **WHEN** `scene.json` defines palette `hero` and imports `/sprites/hero`
- **THEN** validation succeeds
