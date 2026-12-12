## Context

The CLI has five subcommands (`validate`, `render`, `watch`, `import`,
`skill`). `render` and `watch` share `RenderArgs` (`src/cli/args.rs`), which
becomes `RenderOptions` for the library. In `src/lib/export.rs`, `plan`
selects the resources from `exports` (or every collection), names the files
and checks limits without writing anything; `write_counted` then writes the
images and, last, `manifest.json`; `render_report` wraps both and returns
counts for the CLI. `watch` calls the same path for every render, so any
behavior added there reaches both commands.

Only the worksheet schema is embedded (`schema::WORKSHEET_SCHEMA`, used by
validation and by `skill --install`). `stable-manifest` listed "embedding the
manifest schema in the binary or exposing it in the library API" as a
non-goal. The original rendering design deferred cleanup "using the old
manifest", because hashed names make orphans impossible to recognize
otherwise.

## Goals / Non-Goals

**Goals:**
- Print any of the three schemas from the binary.
- `--clean`: delete stale outputs on request, never touching a file
  pixel-perfect did not list in a manifest.
- `prune`: a blunt, explicit tool that makes a directory match its manifest,
  for the cases `--clean` cannot handle.
- Render a subset of a worksheet without editing it.
- `render` and `watch` keep accepting the same options and producing the same
  results.

**Non-Goals:**
- Merging the previous manifest into a partial one (option B of the
  discussion), whether as the default of `--id` or as an opt-in `--merge`
  flag. With `--id` the manifest lists only the selection. A full render is
  cheap enough that a merge saves little time, and the gaps it would fill
  are already covered: a full render, optionally with `--clean`, or `prune`
  after a render with `--id`. A merge would also make the manifest stop
  describing a single render. That brings stale entries for resources
  renamed or removed, a consistency rule for `options` across renders, and
  another policy for an invalid previous manifest, all in the code that
  decides what gets deleted. An opt-in flag can be added later without
  changing current behavior, if a concrete need appears (many worksheets
  sharing one output directory, or renders that are really slow).
- Cleanup in `render` without a previous manifest, for example by scanning
  directories. Scanning is what `prune` does, as a separate command.
- Protecting `prune` users from their own manifest: no restriction to the
  collection directories, no refusal of a partial manifest written by `--id`.
  `prune` deletes what the manifest does not list, as documented.
- Glob or collection-wide selection (`--id '/sprites/*'`), or selecting by
  plain id without the collection.
- A `--dry-run` for `--clean`. It can be added later.
- Trash or recycle-bin integration: deleted means deleted.

## Decisions

### Schemas: library constants, positional value enum
`src/lib/schema.rs` gains `MANIFEST_SCHEMA` and `LOGGING_SCHEMA` next to
`WORKSHEET_SCHEMA`, all `include_str!`. The library needs the manifest schema
anyway, to validate the previous manifest, so the CLI reads the constants
from there instead of embedding the files a second time. This lifts the
`stable-manifest` non-goal. The library also exposes `manifest::read`, but
it returns only the listed paths: there is still no API that parses a manifest
back into its entries.

The CLI takes `schema [NAME]` as a clap `ValueEnum` (`worksheet`, `manifest`,
`logging`) with `worksheet` as the default, so typos are usage errors and
`--help` lists the names. A flag (`--manifest`) was rejected: three mutually
exclusive flags say less than one argument. The bytes are written as they
are, without an added newline, because the files already end with one and the
spec asks for identical output. A closed pipe is ignored, where `print!`
would panic.

### `manifest.rs`: one owner for `manifest.json`
Today the manifest types, their construction and their serialization live in
`export.rs`, and nothing reads a manifest back. This change adds two readers
(`--clean` and `prune`). If each read the file its own way, they could
disagree on what a valid manifest is, so a manifest accepted by one would be
refused by the other. A new module `src/lib/manifest.rs` becomes the only
code that touches the format:

- the types (`Manifest`, `ManifestOptions`, `EntryKind`, `ManifestEntry`,
  `ManifestFrame`), moved from `export.rs` and re-exported there, so
  `pixel_perfect::export::Manifest` and the existing tests keep working;
- serialization to the exact bytes written (pretty JSON, trailing newline);
  `export.rs` still writes them through its "unchanged files are not
  rewritten" path;
- `read(dir) -> Result<Option<Paths>, Problem>`: `None` when the file does
  not exist; `Problem::Unreadable` for an I/O error; `Problem::Invalid` with
  a message and an optional JSON pointer for invalid JSON, a schema violation
  (`MANIFEST_SCHEMA`) or a path that fails the lexical rules (relative, `/`
  separators, no empty, `.` or `..` segment; a path starting with a Windows
  drive, such as `C:`, is absolute on every system). Validation always applies every
  rule, whoever the caller is;
- `Paths`: the paths of `files[*].path` and `files[*].frames[*].path`, the
  same list taken from a freshly built `Manifest`, and a case-insensitive
  membership test (`to_lowercase` on both sides).

Callers keep only their policy. `--clean` turns `Problem` into the
`clean/invalid-manifest` warning and goes on without cleanup. `prune` turns
it into `input/unreadable` or `prune/invalid-manifest` and stops. Deleting
files is not a manifest concern and goes to `src/lib/cleanup.rs`: safe
deletion with the symlink checks, empty-directory pruning, and the directory
scan of `prune`. The new manifest's `Paths` and the previous one are both
built by `manifest.rs`, so both sides of every comparison are normalized the
same way.

Rejected alternative: deserializing the previous manifest into the
`Manifest` types with serde. That would tie reading to the current struct
layout, and it would still need the schema for the rules serde cannot express.
Validating the `Value` against the schema, then extracting the paths, works
for any manifest the schema accepts.

### `--id` replaces `exports` inside `plan`
`RenderOptions` gains `ids: Option<Vec<String>>`. `plan` already turns
`exports` into a list of `(collection, id)`, so `--id` is a third source for
that list: if `ids` is set it is used instead of `exports`, and the rest of
`plan` (naming, safe-build, limits, manifest) does not change. That is what
"as if the worksheet's `exports` listed those pointers" means in code.

The form of a pointer is checked by clap's `value_parser`, with the same
pattern as the schema's `exports` items, so `--id sprites/hero` fails as a
usage error before the worksheet is read. Whether the pointer names a
resource can only be checked after loading, so `plan` reports it as a
diagnostic with the new code `PP-00003E` (`export/unknown-id`). Every
unknown pointer is reported, not just the first. A new code rather than
`PP-00001B` (`export/unresolved`): that code points into the worksheet's
`exports`, while the fix for this one is on the command line, and agents
match on codes. Duplicates are removed while keeping first-seen order, which
does not matter anyway since the manifest is sorted.

### `--clean`: diff of two manifests, previous read before writing
`RenderOptions` gains `clean: bool`. In `render_report`, when `clean` is set:

1. Before `write_counted`, `manifest::read` the output path. `None` gives the
   `clean/no-manifest` notice. A `Problem` gives the `clean/invalid-manifest`
   warning, with the JSON pointer of the offending node when there is one,
   and cleanup is off for this render. The manifest must be read before
   writing, because the new one overwrites it.
2. `write_counted` runs unchanged and writes the new manifest.
3. The paths to delete are the previous paths minus the new ones, with the
   case-insensitive comparison of `manifest::Paths`. This avoids
   deleting the file just written on case-insensitive file systems, such as
   the macOS and Windows defaults, when an id changes only in case. The cost
   is an orphan on case-sensitive systems in that one case.
4. Deletion (`cleanup.rs`), in sorted path order. For each path, every directory component
   below the output path is checked with `symlink_metadata`. A symlinked
   directory stops the deletion with `clean/remove-failed`, so a crafted
   manifest plus a symlink cannot reach outside the output. The file itself
   is removed with `remove_file`, which removes a link without following it.
   A missing file or a directory at that path is skipped.
5. Empty directories are pruned bottom-up from the parents of deleted files,
   with `remove_dir`, which fails on a non-empty directory: that failure is
   the "stop at the first non-empty directory" rule, not an error to report.
   The output path itself is never removed.

`RenderReport` gains `removed: Vec<PathBuf>` (files, then directories, in
reporting order), `remove_failures: Vec<RemoveFailure>` (the path and the
reason as text, so that the report stays `Clone` and `PartialEq`) and
`clean_skipped: Option<CleanSkipped>` (no manifest, or the `Problem`). The CLI
turns them into `clean/removed` and `clean/remove-failed` messages. Keeping
filesystem effects in the library and messages in the CLI follows how
`render_report` already reports written and unchanged counts.

Alternative rejected: deleting everything in the collection directories that
the new manifest does not list. It needs no previous manifest, but with the
default output path `.` it would delete user files that live there.

An unusable previous manifest disables the whole cleanup, never part of it.
A manifest with one bad path is not trusted for its other paths either: it
was not written by this engine as it is. The render goes on because the
problem is in an output file, not in the request: refusing to render would
make `watch` fail at every save until the file is removed by hand. The new
manifest replaces the bad one, so cleanup works again from the next render.
The cost is that the files the bad manifest listed are never cleaned
automatically. Rejected alternative: failing the render before writing. It
is safer against a tampered manifest, but it blocks the main task for a
side task.

Alternative rejected: making a removal failure an error. The images and the
manifest are complete and consistent when cleanup runs. Failing the render,
and in `watch` reporting the last good output as broken, would overstate the
problem. This and `clean/invalid-manifest` are the first uses of the `warn` level, which the logging schema
already reserves for "a problem that does not change the exit code".

### `--clean` conflicts with `--id`
`#[arg(long, conflicts_with = "ids")]`. A partial manifest diffed against a
full one would delete every resource not selected. Making the combination a
usage error is simpler than defining a merge, and option A was chosen
explicitly over the merge.

### `prune`: scan against the manifest, shared deletion code
`prune <dir>` reads `<dir>/manifest.json` with `manifest::read`, like
`--clean`, and so applies the same rules, path rules included. For `prune`
the paths are only a keep-list, so a bad path could not cause a deletion.
It is still rejected, because a manifest that one command refuses must not
be accepted by the other. The difference is the policy: here an unusable
manifest is an error (`prune/no-manifest`, `prune/invalid-manifest`, exit 1),
because cleaning is the whole purpose of the command, so it must not report
success after doing nothing.

The scan walks `<dir>` recursively, in sorted order, with `symlink_metadata`,
and never descends into a symbolic link. It collects every file whose name
ends in `.png` or `.webp` (ASCII case-insensitive) and whose path relative to
`<dir>`, with `/` separators, is not in the lowercased keep-list. Deletion,
empty-directory pruning, ordering and the `clean/removed` and
`clean/remove-failed` messages are the same code as for `--clean`, in
`src/lib/cleanup.rs`. The scan compares through `manifest::Paths`. The list
of files is complete before any prompt or deletion. The directories left empty
are found while deleting, since a file that cannot be deleted keeps its
directory.

### `prune` confirmation instead of a dry run
Like `rm` and `rm -f`: without `--force`, `prune` lists the files and asks
once, `[y/N]`, defaulting to no. A single question for the whole list, not
one per file: a frame collection can hold hundreds of files, and `rm -i`
style per-file prompts would make the safe path unusable. The listing is the
preview a `--dry-run` would have given, so a separate flag is not needed.

The prompt needs a person. It is shown only when standard input and standard
error are terminals (`std::io::IsTerminal`, no new dependency) and the log
format is `human`. JSON mode keeps standard error machine-readable and is used
by agents, which cannot answer anyway. Elsewhere `prune` fails with
`prune/confirmation-required` (exit 2, like other invocation problems) and
suggests `--force`. Failing is safer than either default: deleting silently
would make `--force` meaningless in scripts, and doing nothing with exit 0
would hide that nothing happened. A declined prompt is a normal outcome
(exit 0, `prune/declined`), as when `rm -i` is answered `n`.

The confirmation is a function generic over its input (`BufRead`) and output
(`Write`), so unit tests drive it with scripted answers. If the question cannot
be shown or the answer cannot be read, the answer is no. For end-to-end tests
without a pseudo-terminal, debug builds read `PIXEL_PERFECT_TEST_TERMINAL`,
which makes `prune` ask through a pipe, like the existing
`PIXEL_PERFECT_TEST_PANIC`. Release builds ignore both.

Only `.png` and `.webp` are image files because they are the only formats
the engine writes. A file named `*.png` that pixel-perfect never wrote is
still deleted: that is the documented contract.

Rejected alternative: restricting the scan to the collection directories
(`sprites/`, …). It is safer when `<dir>` is a working directory, but the user
prefers a simple rule ("every image the manifest does not list"), and the
confirmation shows the list before anything is deleted.

### Human output
- `clean/removed`: `removed <path>`, one line per file or directory.
- `clean/no-manifest`: `no previous manifest at <path>; nothing to clean`.
- `clean/invalid-manifest`: `warning: <manifest>: <pointer>: cannot use the
  previous manifest, nothing cleaned: <problem>`, without the pointer when
  there is none.
- `clean/remove-failed`: `warning: cannot remove <path>: <io error>`.
- `watch` summary: `, N removed` is inserted before the duration when
  `--clean` is set.
- `prune`: the prompt (listing and question), then the same `removed …` and
  warning lines, then `pruned N files and directories`, which is
  `prune/completed` in JSON. Declined: `nothing deleted`. Without a
  terminal: `error: prune needs confirmation, but standard input is not a
  terminal; use --force to delete without asking`; in JSON mode the message
  says `--log-format json` instead of the terminal.

`render` stays silent on success except for these lines, which appear only
with `--clean`.

### New codes
`PP-00003A` to `PP-000043`, after `PP-000039`. `clean` and `prune` are new
domains; `unknown-id` goes in `export`, next to `unresolved`. `prune` reuses
`clean/removed` and `clean/remove-failed`, so a consumer reads removals the
same way from both commands. `docs/automation.md`
gets the rows, and `tests/codes.rs` checks that table against
`src/lib/error.rs`. The `json-logging` spec table also gains the missing
`PP-000039`.

## Risks / Trade-offs

- [After a render with `--id`, the manifest forgets the other files, so a
  later `--clean` cannot remove their stale copies] → Documented in
  `docs/usage.md` next to both options. Running one full render, without
  `--id` and without `--clean`, restores a complete manifest.
- [A rename that changes only letter case leaves an orphan on case-sensitive
  file systems] → Rare, and cleaning it means deleting the old file by hand.
  Deleting the new file on macOS or Windows would be much worse.
- [Unicode normalization: macOS may store NFD names, so a previous path and a
  new one can differ in bytes but name the same file] → Paths come from ids
  the engine wrote, unchanged. `--clean` compares two manifests, not directory
  listings, so only an id re-typed in another normalization is affected, and
  it falls under the same skip-or-orphan trade-off. `prune` does compare with
  a directory listing: on a file system that rewrites names as NFD (HFS+;
  APFS keeps them), a listed image with accented letters in its id looks
  stale and is deleted. The confirmation shows it, and a render writes it
  again. Not handled further: normalizing needs a new dependency.
- [`prune` on a partial manifest, or on a working directory that holds other
  PNG files, deletes them] → By design, as the user asked. Documented in
  `docs/usage.md` with a warning; without `--force` the list is shown and
  confirmed first.
- [A symlinked output subdirectory makes `--clean` refuse to delete there] →
  Reported as a warning naming the file, so the user sees why. Safety over
  convenience for a deleting option.
- [A race with another process writing the output directory between reading
  the previous manifest and deleting] → Out of scope, as concurrent renders
  into one directory already are.
- [`schema` output and `skill --install` could diverge] → Both read the same
  constant, and a test compares them.

## Migration Plan

Additive. Renders without the new options behave and write exactly as
before, and golden files do not change. No rollback concerns beyond reverting
the change.

## Open Questions

- Should `--clean` accept a manifest written by a newer pixel-perfect, valid
  against a newer schema? Today any schema violation disables the cleanup
  with a warning, which is safe but leaves stale files to remove by hand
  once after an upgrade that changes the manifest.
