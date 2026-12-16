## Context

A worksheet is loaded today by `worksheet::load_file` / `load_str` /
`load_value`: text → JSON value (`input`) → schema → `model::Worksheet` →
`semantic::check`, which builds per-collection indexes by plain id, checks
the engine rules and resolves palette and sprite inheritance (`resolve`) into
a `ResolvedWorksheet { model, palettes, sprites }`. Everything after loading
(planning in `output`, `render`, `animate`) looks resources up by plain id in
that one model. `ResolvedSprite.palette` is a palette id.

Diagnostics carry a `Location` (pointer or line/column) but no file: the CLI
prefixes the path it was given. `watch` watches the parent directory of the
worksheet, non-recursively, and filters events by file name. The PNG
`import` command loads with `load_str` (no path) and compares data models
before writing.

The specs of this change fix the behavior: scoping, transitive imports,
collisions, cycles, diagnostics with the imported file's path, implicit
exports of imported resources, `watch` over the import graph.

## Goals / Non-Goals

**Goals:**
- Load a graph of worksheets and give every consumer after loading the same
  `ResolvedWorksheet` shape it uses today, so that planning, rendering and
  output need no change beyond the export selection.
- Keep every existing per-file check as it is, run on each file.
- Report every diagnostic in the file it belongs to.
- Deterministic results: the same files give the same model, diagnostics and
  output, whatever the order of filesystem events or hash maps.

**Non-Goals:**
- Aliases or renaming on import (`allowed` stays a list of pointers).
- Importing from URLs or anything but local files.
- Caching loaded files across renders in `watch`: each render reloads the
  whole graph.
- Editing imported files from the PNG `import` command.

## Decisions

### 1. Flatten each file into a self-contained worksheet

For each file F, in post-order of the import graph, build its *composed*
worksheet: F's own resources, in their original order and indices, followed
by the resources F imports and every resource they depend on, transitively,
taken from the composed worksheets of the imported files. Resources that F
can see (its own and those named in `allowed`) keep their ids. Resources
appended only as dependencies get an internal id. References inside the
appended resources are rewritten to the new ids.

`semantic::check` then runs on the composed worksheet unchanged, and its
result is the `ResolvedWorksheet` of F. The root's result is what `render`
receives.

*Why:* the engine already knows how to validate, resolve and render one
self-contained worksheet. Flattening keeps that code as it is, keeps the
original indices of F's own resources (so their pointers stay correct), and
gives derived sprites the raw lines and palette ids of imported bases, which
`overrideLines` and `=` need.

*Alternative:* qualify every id in the engine with a file (`(FileId, id)`
keys in indexes, `ResolvedSprite.palette`, planning and rendering). This is
cleaner in theory but touches every module that looks up a resource, for no
behavioral gain. Rejected for this change. If aliases arrive later, they are
one more rename in the same flattening step.

### 2. Internal ids for dependencies

An appended dependency gets the id `<id>#<n>`, with `<n>` the smallest
positive integer for which the string occurs nowhere in any file of the
graph, as an id or as any other string. The search runs in a fixed order:
post-order of files, then collection order, then array order. Since no file
contains the internal id, no reference, `exports` entry or `--id` written by
a user can name it. Exposed ids are never renamed, so output paths and
manifest keys are unaffected.

`ResolvedWorksheet` gains the set of internal (non-exposed) resources.
Implicit export selection skips them. Explicit `exports` and `--id` cannot
name them, because no text contains their ids.

### 3. Validation order and diagnostics

Loading walks the graph depth-first from the root, in `imports` array order.
Files are keyed by canonical path, and each file is read, parsed and
schema-validated once. In the same walk, an import whose canonical path is
already on the stack is a `PP-000045` cycle.

For each file, once all its imports succeeded:
1. check each `allowed` pointer against the imported file's scope
   (`PP-000046`);
2. check collisions between F's own ids and imported ids, and between
   imports, by identity (canonical path, collection, id) (`PP-000047`);
3. compose, then run `semantic::check`.

Steps 1 and 2 need only ids and are reported before semantic checks. A file
whose imports failed is not composed (spec: no semantic errors of its own).
`check_unique_ids` keeps running on the composed worksheet. Since collisions
were already rejected, the only duplicates it can find are among F's own
resources, at their original indices.

`Diagnostic` gains an optional `file: Option<PathBuf>` holding the display
path (the importing file's displayed directory joined with `fromPath` as
written), set for diagnostics of non-root files. `None` means the root, as
today. The CLI uses it in place of the command-line path, in human and JSON
modes alike. The display path of a file is fixed the first time the
depth-first walk reaches it.

Render-time diagnostics on a resource of the root are unchanged. An exported
imported resource sits at an appended index in the composed root, so its
pointer would not exist in any file. The composed worksheet therefore keeps
an origin table: for each appended resource, its file and pointer in that
file. Planning and render diagnostics map pointers through it.

### 4. Loader API and file access

Loading becomes `load_file(path)` → graph-aware. `load_str` and
`load_value`, which have no path, keep working for worksheets without
`imports`. A worksheet with `imports` loaded through them fails with a
diagnostic at `/imports`, so a caller cannot get a silently partial model.
A new `load_str_at(text, format, path)` loads text that stands for the file
at `path`. The PNG `import` command uses it, so that both the original and
the edited text resolve their imports. Its model-equality check compares
the root files' own models, not the composed ones.

File reading goes through a small trait (read file, canonicalize). The
production version uses `std::fs`; tests use an in-memory map, so that graph
tests need no temporary directories.

Loading also returns the list of paths it tried to read, including those
that failed, whatever the outcome. `watch` uses this list.

### 5. `watch` over a set of files

`watch` keeps a set of watched files. Their parent directories are watched
non-recursively (as today for the single file), and events are filtered by
full path instead of file name. After every render attempt, the set is
replaced by the paths reported by the loader, and directories no longer
needed are unwatched. Debouncing is unchanged: events from any watched file
feed the same quiet-interval and maximum-wait logic. The "missing worksheet"
wait (`PP-00002D`) stays specific to the root. A missing import is an
ordinary load failure.

### 6. Schema and model

- `schema/worksheet.schema.json`: add `imports` and `$defs/import` as
  specified (with the `palettes` pointer pattern and `uniqueItems` on
  `allowed`). Remove the root `required`. The `$id` stays `v1`: the change
  only widens what is accepted.
- `model::Worksheet`: `palettes` becomes `#[serde(default)]` like the other
  collections. Add `imports: Vec<Import>`.
- `Collection` stays the list of exportable collections. Pointers in
  `allowed` are parsed into a separate type that includes palettes.

### 7. Module placement

Graph walking, composition and renaming live in a new
`src/lib/worksheet/graph.rs` (and `compose.rs` if it grows). `semantic` and
`resolve` are untouched apart from the duplicate check. The file-access
trait sits in `worksheet`, not `common`, which keeps depending only on
`common`.

## Risks / Trade-offs

- [Internal ids appear in messages about hidden resources at render time,
  e.g. an image-too-large on a hidden panel] → the origin table maps them
  back to the original file and pointer; the messages name the original id.
- [A large library imported for one sprite is parsed and fully validated on
  every render] → accepted, because the spec requires full validation of
  imported files. `watch` reloads the graph only after a change.
- [Composition copies resources] → worksheets are small compared to the
  images they produce; copying is negligible next to rendering.
- [Canonicalization differs across platforms (case-insensitive file
  systems, symlinks)] → identity uses `std::fs::canonicalize`; display paths
  never use it, so messages show what the user wrote.
- [Moving the file prefix into `Diagnostic` touches every place that prints
  diagnostics] → the field defaults to `None` and the CLI changes in one
  place (the printer).

## Migration Plan

No migration: every existing worksheet stays valid and renders identically.
`load_str` / `load_value` keep their behavior for worksheets without
`imports`. The new codes `PP-000045` to `PP-000047` are added to
`docs/automation.md`. The logging schema has no list of codes, so it does not
change.

## Open Questions

- Domain name `imports` for the new codes, next to the existing `import`
  domain of the PNG importer: keep, or use something like `include`? Only
  the code is stable, so this can change later.
- Should `fromPath` reject absolute paths, so that a worksheet tree can be
  moved as a whole? The current spec accepts them.
- Should implicit exports list imported resources in a specific order in the
  manifest, or does the manifest's own ordering (by pointer) already settle
  it? To check against the manifest spec during implementation.
