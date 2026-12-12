## Why

Three gaps in the CLI cost users and agents time:

- The formats are defined by three JSON Schemas (worksheet, manifest,
  logging), but the binary only hands out the worksheet schema, and only
  through `skill --install`. A tool that wants to validate a manifest or a log
  stream has to find the right copy in the repository, which may not match
  the binary it runs.
- A render never deletes anything. After renaming a sprite, switching
  `--format`, or toggling `--safe-build` or `--single-frames`, the old files
  stay in the output directory next to the new ones. The manifest is correct,
  but anything that globs the directory (or a person looking at it) sees
  stale art. The original design deferred cleanup "using the old manifest".
- The only way to render part of a worksheet is to edit its `exports` list.
  Rendering one sprite while iterating on it, or from a build step that needs
  only a few resources, means changing the file under version control.

## What Changes

- New subcommand `pixel-perfect schema [worksheet|manifest|logging]`. It
  prints the chosen schema, embedded in the binary, to standard output;
  `worksheet` is the default.
- New option `--clean` for `render` and `watch`. After a successful render,
  the files listed in the previous `manifest.json` and absent from the new
  one are deleted, together with the directories this leaves empty. Nothing
  outside the previous manifest is ever deleted. Without a previous manifest
  nothing is deleted and a notice says so. The previous manifest is
  untrusted input: it must be valid against the manifest schema and its paths
  must stay inside the output path. Otherwise a warning says so and the
  render goes on without cleanup.
- New repeatable option `--id <pointer>` for `render` and `watch`, such as
  `--id /sprites/dog --id /sprites/eagle`. The pointers replace the
  worksheet's `exports` for that run and behave as an explicit `exports`
  list. The files of other resources are left alone, and `manifest.json`
  lists only the resources rendered.
- `--clean` and `--id` cannot be used together (usage error): with `--id` the
  new manifest lists only the selection, so a cleanup would delete everything
  else. Documented limitation: after a render with `--id`, the manifest on
  disk no longer lists the other files, so a later `--clean` cannot remove
  their stale versions.
- New subcommand `pixel-perfect prune <dir> [--force]`. It reads
  `<dir>/manifest.json` and deletes every `.png` and `.webp` file under
  `<dir>` that the manifest does not list, then the directories left empty.
  It is the way to clean up after what `--clean` cannot handle: a render with
  `--id`, an invalid previous manifest, or files from before `--clean` was
  used. It trusts the manifest completely: on a partial manifest written by
  `--id` it deletes the other resources' images, as documented. Like `rm -i`
  and `rm -f`, it lists the files and asks for confirmation unless `--force`
  is given; where it cannot ask (no terminal, JSON logs), it requires
  `--force`.
- New message codes for cleanup, `prune` and an unknown `--id` pointer.
- Lifts a non-goal of `stable-manifest`: the manifest and logging schemas are
  now embedded in the binary.

## Capabilities

### New Capabilities
- `schema-command`: the `schema` subcommand, which schemas it prints and how.
- `prune-command`: the `prune` subcommand, what it deletes, its safeguards,
  the confirmation and `--force`, and its messages.

### Modified Capabilities
- `png-export`: `render` gains `--clean` and `--id`. "Output paths" no longer
  forbids every deletion, only those `--clean` does not ask for. "Export
  selection" takes `--id` into account. A new requirement describes the
  cleanup.
- `watch-command`: the option list gains `--clean` and `--id`, cleanup runs
  after each successful render, and the summary line counts removed files.
- `json-logging`: `schema` and `prune` join the subcommands that accept
  `--log-format`; in "Message fields", `pointer` can point into a manifest as
  well as a worksheet, and the first messages of level `warn` appear;
  `render/completed` gains a `removed` count; the code table gains the new
  codes (it also gains `PP-000039`, which `add-agent-skill` added to
  `docs/automation.md` but not to this spec).
- `agent-skill`: the commands section of `SKILL.md` covers `schema`, `--id`
  and `--clean`, and describes `prune` as a command an agent runs only on the
  user's explicit request, after asking the user to confirm, and then with
  `--force`.

## Impact

- `src/cli/args.rs`: `Schema` and `Prune` subcommands; `--clean` and `--id` in
  `RenderArgs`, with `conflicts_with`.
- `src/lib/schema.rs`: embeds the manifest and logging schemas next to the
  worksheet schema.
- New `src/lib/manifest.rs`: every interaction with `manifest.json` in one
  place. It holds the manifest types and their serialization (moved from
  `export.rs`, re-exported there so public paths do not change), reading and
  validating an existing manifest (schema and path rules), listing its paths,
  and the case-insensitive path comparison. `--clean` and `prune` use it, so
  they agree on what a valid manifest is.
- New `src/lib/cleanup.rs`: the safe deletion and empty-directory pruning
  shared by `--clean` and `prune`, and the directory scan of `prune`.
- `src/lib/export.rs`: selection from `--id`; `--clean` wired into
  `render_report` through the two modules above.
- `src/cli/` render and watch reporting: removal lines, summary counts.
- `docs/usage.md`, `docs/automation.md` (code table), README,
  `skills/pixel-perfect/SKILL.md` and `references/diagnostics.md`.
- Tests: new `tests/manifest.rs` and `tests/prune.rs` (fixtures under
  `tests/fixtures/manifest/` and `tests/fixtures/prune/`), `tests/cli.rs`,
  `tests/export.rs`, `tests/watch.rs`, `tests/log.rs`, `tests/codes.rs`,
  `tests/skill.rs`.
- No new dependencies.
