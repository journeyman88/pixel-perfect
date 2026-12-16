## Why

A worksheet is a single file today, so shared material (a common palette, a
character's sprites, a reusable panel) has to be copied into every worksheet
that uses it, and the copies drift apart. Worksheets need a way to reuse
resources defined in other worksheets without copying them and without
exposing everything those files contain.

## What Changes

- New top-level `imports` array in the worksheet schema. Each entry is an
  `import` object with `fromPath` (relative path of another worksheet, from
  the importing file's directory), `allowed`
  (explicit pointers `/<collection>/<id>` of the resources to import, any
  collection including `palettes`) and an optional `description`.
- `palettes` is no longer required at the root: a worksheet may rely only on
  imported palettes, and an empty worksheet `{}` becomes valid.
- An imported resource is a resource of the importing worksheet in every
  respect: local resources may reference it and derive from it, `exports` may
  point to it, and it is exported when `exports` is absent.
- Resources of the imported file that are not listed in `allowed` are resolved
  inside that file, to build the listed ones, and are never visible to the
  importing worksheet.
- Imports are transitive: a resource that file B imports is a resource of B,
  and A may import it from B.
- New errors: a `fromPath` that is not relative, an import cycle between
  files, an `allowed` pointer that names
  nothing in the imported file, and an imported id that collides with a local
  id or with an id imported from another file. The same resource reached
  through two import paths is not a collision. There are no aliases in this
  version.
- `watch` re-renders when any file of the import graph changes, not only the
  root worksheet.
- Diagnostics inside an imported file carry that file's path.
- The PNG `import` command treats imported resources as resources of the
  worksheet (id conflicts, `--palette`) and never modifies imported files.

No existing worksheet changes meaning: both schema changes only widen what is
accepted.

## Capabilities

### New Capabilities
- `worksheet-imports`: the `imports` format, how imported files are located,
  loaded and validated, which resources an import exposes, scoping of
  non-exposed dependencies, transitive imports, import cycles and id
  collisions.

### Modified Capabilities
- `worksheet-loading`: `palettes` no longer required (empty worksheet valid);
  validation, unique ids, references and `validate` cover the whole import
  graph.
- `png-export`: implicit export selection includes imported resources;
  `exports` and `--id` may name them.
- `watch-command`: watches every file of the import graph.
- `json-logging`: `position.file` for files reached through imports; new
  stable codes for import errors.
- `png-import`: id conflicts and `--palette` take imported resources into
  account; imported files are never edited.
- `agent-skill`: the skill's description of the resource model mentions
  `imports`.

## Impact

- `schema/worksheet.schema.json`: new `imports` property and `import`
  definition; `required` removed from the root.
- `src/lib/worksheet`: loading becomes a graph of files (input, model,
  semantic, resolve); resolution is scoped per file.
- `src/lib/output`: implicit export selection; no change to output paths or
  manifest format.
- `src/cli/watch.rs`: the set of watched paths follows the import graph.
- `src/lib/import`: conflict checks and verification against the loaded
  graph.
- `docs/automation.md` (code table), README/docs on the format, examples,
  skill content, tests.
