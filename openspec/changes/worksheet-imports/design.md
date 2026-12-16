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

The specs of this change fix the behavior: relative `fromPath`, scoping,
transitive imports, collisions, cycles, diagnostics in the file they belong
to, implicit exports of imported resources, `watch` over the import graph.

## Goals / Non-Goals

**Goals:**
- Load a graph of worksheets into one model in which every resource has an
  internal id that cannot collide, so that semantic checks, resolution,
  planning and rendering work on it as they work on one worksheet today.
- Same file → same resources: a diamond resolves to one resource by
  construction.
- Every name the user sees (output paths, manifest keys, `--safe-build`
  hashes, messages) is a name written in the files, never an internal id.
- Deterministic results whatever the order of filesystem events or hash maps.

**Non-Goals:**
- Aliases or renaming on import (`allowed` stays a list of pointers).
- Absolute paths, URLs, anything but relative local files.
- Caching loaded files across renders in `watch`: each render reloads the
  whole graph.
- Editing imported files from the PNG `import` command.

## Decisions

### 1. Files keyed by real path

`fromPath` is joined to the directory of the importing file, then turned into
a real path (absolute, symbolic links resolved). The real path is the key of
the file map:

```
fileMap: Map<RealPath, LoadedFile>      // LoadedFile: FileId, model, display path
```

Each file is read, parsed and schema-validated once, however many imports
reach it. `FileId` is a `u32` given in the order the walk first reaches the
file (depth-first from the root, `imports` in array order). The display path
(the importing file's display directory joined with `fromPath` as written)
is fixed at the same moment and is what messages show. Real paths never
appear in messages.

`fromPath` must be relative. The schema's `pattern` (written by hand, task
0.1) rejects the common cases; the engine checks the rule fully, on every
platform's syntax (`/`, `\`, drive and UNC prefixes), and reports
`PP-000048`. Cycles are found during the same walk: an import whose real path
is on the stack is `PP-000045`.

### 2. Generated ids and the mask

Every resource of every file gets a `GenId`, a `u32` counter assigned in a
fixed order: `FileId`, then collection, then array index. A counter, not a
hash, so ids cannot collide and do not depend on where the files are on
disk.

```
genIds:  Map<(FileId, Collection, LocalId), GenId>      // own resources
mask:    Map<(FileId, Pointer), (FileId, GenId)>        // imported resources
origin:  Map<GenId, (FileId, Collection, index, LocalId)>
```

Each file's scope is its own `genIds` plus its `mask`. The mask entry of an
`allowed` pointer is built in post-order and points to the file that
*defines* the resource, not to the file it was imported from:
- when the imported file defines the resource, the entry is that file's
  `GenId`;
- when the imported file imports it in turn, the entry is that file's own
  mask entry, already resolved.

This is what makes transitive diamonds resolve to one resource: if `b` and
`c` both re-export `night` from `d`, the two mask entries in `a` are both
`(d, gen(d, night))`.

Checks done on these maps, per file, before anything else:
- `PP-000046`: an `allowed` pointer not in the imported file's scope;
- `PP-000047`: two names in the same scope with different `(FileId, GenId)`
  (local vs imported, or import vs import). Equal targets are not a
  collision.

Duplicate ids inside one file are checked on that file before `GenId`s are
given (the existing `check_unique_ids`, per file). Otherwise two resources
with the same id would silently share one name. As today, the first
occurrence is the one references resolve to.

### 3. One global model

The global model has every resource of every file, with ids replaced by
`GenId`s, and every reference (`_palette`, `_sprite`, `_flipbook`, `_panel`,
`_timeline`, `_scene`) rewritten through the scope of the file it is written
in. Element and layer ids are local to their panel or scene and are not
renamed. A reference that resolves in no scope is reported as `PP-00000D` at
its pointer in its file during rewriting, and is left unresolved in the
global model so that later checks skip it, as they do today.

`semantic::check` runs once on the global model, which validates each
resource once. Its diagnostics carry global pointers (`/sprites/<global
index>/…`). The `origin` table maps them back to the file's display path and
local pointer, and messages name resources by their local id (see Risks).
The global semantic check runs only when every file passed syntax, schema and
the file and import checks of decisions 1 and 2, as the spec requires.

Only resources reachable from the root's scope are needed for rendering, but
unreachable ones are kept in the global model: imported files are fully
validated anyway.

### 4. Everything visible goes through the root's names

The root file's scope (own `genIds` + `mask`) is the list of names the
worksheet exposes. Export selection, `exports` pointers, `--id`, output paths,
manifest keys and `--safe-build` hashes all use these names, mapped to
`GenId`s only to fetch the resource. The manifest sorts `files` by `id`, so an imported
resource takes the place its visible name gives it, as a local resource with
that name would. Implicit exports are every non-palette
name in the root's scope. The `exports` of other files are checked against
their own scope and then ignored.

`ResolvedWorksheet` gains the root's name table and the `origin` table, and
its resource maps are keyed by `GenId`. Planning reads names from the table
instead of from the model.

### 5. Diagnostics carry their file

`Diagnostic` gains an optional `file: Option<PathBuf>`, the display path, set
for diagnostics of non-root files; `None` means the root, as today. The CLI
printer uses it in place of the command-line path, in human and JSON modes.

### 6. Loader API and file access

`load_file(path)` loads the graph. `load_str` and `load_value`, which have no
path, keep working for worksheets without `imports`. A worksheet with
`imports` loaded through them fails with a diagnostic at `/imports`, so a
caller cannot get a silently partial model. A new
`load_str_at(text, format, path)` loads text that stands for the file at
`path`. The PNG `import` command uses it for the original and the edited
text, and its model-equality check compares the root file's own model.

File access goes through a small trait (read file, real path). The
production version uses `std::fs`; tests use an in-memory map, so graph tests
need no temporary directories. Loading returns, whatever its outcome, the
list of paths it tried to read, including those that failed.

### 7. `watch` over a set of files

`watch` keeps a set of watched files. It watches their parent directories
non-recursively (as today for the single file) and filters events by full
path. After every render attempt, the set is replaced by the paths the loader
reported, and directories no longer needed are unwatched. Debouncing is
unchanged: events from any watched file feed the same quiet-interval and
maximum-wait logic. The "missing worksheet" wait (`PP-00002D`) stays specific
to the root. A missing import is an ordinary load failure.

### 8. Model and module placement

- `model::Worksheet`: `palettes` becomes `#[serde(default)]` like the other
  collections; add `imports: Vec<Import>`. `Collection` stays the list of
  exportable collections; `allowed` pointers use a type that includes
  palettes.
- The graph walk, maps and global model live in `src/lib/worksheet/graph.rs`
  (split into `compose.rs` if it grows). The file-access trait lives in
  `worksheet`, not `common`, which depends only on `common`.
- The schema is edited by hand (task 0.1). Task 0.2 checks it and adopts the
  names it actually uses.

## Risks / Trade-offs

- [`semantic` and `resolve` messages quote ids (`base sprite "hero"`), which
  would show `GenId`s] → those messages get ids through a naming function
  that returns the local id from `origin`. Tests on message text guard
  against regressions.
- [Global pointers are wrong in every file] → all pointers produced on the
  global model go through `origin` before leaving the loader; a test renders
  a diagnostic for a resource of the root, of an imported file and of a file
  imported transitively.
- [A large library imported for one sprite is parsed and fully validated on
  every render] → accepted: the spec requires full validation. `watch`
  reloads only after a change.
- [Real paths differ on case-insensitive file systems and with symbolic
  links] → identity uses `std::fs::canonicalize`; display paths never do, so
  messages show what the user wrote.
- [Keying resolved maps by `GenId` touches planning and rendering lookups] →
  the change is mechanical; the golden files must not change (task 8.2).

## Migration Plan

No migration: every existing worksheet stays valid and renders identically.
`load_str` / `load_value` keep their behavior for worksheets without
`imports`. The new codes `PP-000045` to `PP-000048` are added to
`docs/automation.md`. The logging schema has no list of codes, so it does not
change.

## Open Questions

None. The new codes use the domain `imports`: next to the PNG importer's
`import` it is only descriptive, since tools match on `code`.
