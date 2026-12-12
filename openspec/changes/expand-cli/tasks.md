## 1. Codes and schemas

- [x] 1.1 Add `PP-00003A` (`clean/removed`, info), `PP-00003B` (`clean/no-manifest`, info), `PP-00003C` (`clean/invalid-manifest`, warn), `PP-00003D` (`clean/remove-failed`, warn) and `PP-00003E` (`export/unknown-id`, error) to `Code` in `src/lib/error.rs`, and their rows to the table in `docs/automation.md`
- [x] 1.2 Test (`tests/codes.rs`): the table check passes with the new rows; register fixtures or test hooks so every new code is produced by at least one test
- [x] 1.3 Add `MANIFEST_SCHEMA` and `LOGGING_SCHEMA` to `src/lib/schema.rs` with `include_str!`
- [x] 1.4 Test: each constant is byte-identical to its file under `schema/` and parses as JSON

## 2. `schema` subcommand

- [x] 2.1 Add `Schema { name: SchemaName }` to `Command` in `src/cli/args.rs` (`ValueEnum`: `worksheet`, `manifest`, `logging`; default `worksheet`), to `Command::name` and to `COMMANDS`; write the constant unchanged
- [x] 2.2 Tests (`tests/cli.rs`): the default and each name print the file byte for byte from a temporary working directory, with exit code 0; `schema palette` is a usage error with exit code 2 and empty standard output; with `--log-format json` standard error has only `run/start` and `run/end`; the output equals the `references/worksheet.schema.json` written by `skill --install`

## 3. `--id` selection

- [x] 3.1 Add repeatable `--id <POINTER>` to `RenderArgs`, with a value parser for `^/(sprites|flipbooks|panels|timelines|scenes|sequences)/.+$`; add `ids: Option<Vec<String>>` to `RenderOptions` (deduplicated, first-seen order)
- [x] 3.2 In `plan`, use `ids` instead of `exports` when set; report each pointer that names no resource as `PP-00003E` with `extendedData.id`, and fail before writing
- [x] 3.3 Tests (`tests/export.rs`, fixtures under `tests/fixtures/`): only the selected files are written and the manifest lists only them; `--id` overrides `exports`; files of other resources keep content and mtime; a repeated pointer counts once; an id containing `/` with `--safe-build`; the output for `--id` equals the output for the same pointers listed in `exports`
- [x] 3.4 Tests (`tests/cli.rs`): an unknown pointer exits 1 with `PP-00003E` and writes nothing; `--id sprites/hero` and `--id /palettes/main` are usage errors with exit code 2

## 4. Manifest and cleanup modules

- [x] 4.1 Create `src/lib/manifest.rs`: move `Manifest`, `ManifestOptions`, `EntryKind`, `ManifestEntry`, `ManifestFrame` and their serialization out of `export.rs`, re-exported from `export` so public paths do not change; `export.rs` keeps building the manifest from the plan and writing it; existing tests pass unchanged
- [x] 4.2 Add `manifest::read(dir)`: `None` if absent, `Problem::Unreadable` on I/O error, `Problem::Invalid { message, pointer }` for invalid JSON, a `MANIFEST_SCHEMA` violation or a path failing the lexical rules (relative, `/` separators, no empty, `.` or `..` segment)
- [x] 4.3 Add `manifest::Paths`: built from a read manifest or from a `Manifest` value (`files[*].path` and `files[*].frames[*].path`), with a case-insensitive membership test
- [x] 4.4 Tests (`tests/manifest.rs`, fixtures under `tests/fixtures/manifest/`): absent file; unreadable file; non-JSON; schema violation with its pointer; each lexical path rule with the pointer of the `path`; a valid manifest of each `kind` gives the expected paths; the paths of a written manifest read back equal those of the `Manifest` it came from; case-insensitive membership
- [x] 4.5 Create `src/lib/cleanup.rs`: delete a list of relative paths under a root (skip missing files and directories, refuse a path with a symlinked parent directory below the root, `remove_file` without following links), then prune empty parent directories up to and excluding the root; return removed paths in reporting order (files sorted by path, then directories deepest first) and failures
- [x] 4.6 Tests (unit tests in `cleanup.rs`, Unix only where links or permissions are involved): deletion order, missing and directory paths skipped, symlinked parent refused, link deleted without its target, read-only directory reported as a failure while the others are deleted, root never removed

## 5. `--clean`

- [x] 5.1 Add `--clean` to `RenderArgs` with `conflicts_with = "ids"`, and `clean: bool` to `RenderOptions`
- [x] 5.2 In `render_report`, before writing, call `manifest::read` on the output path: `None` is a `no-manifest` notice; a `Problem` is a `PP-00003C` warning (with the pointer when there is one) that disables cleanup for this render
- [x] 5.3 After `write_counted`, delete with `cleanup.rs` the previous `Paths` missing from the new manifest's `Paths`; extend `RenderReport` with `removed` and `remove_failures`
- [x] 5.4 Tests (`tests/export.rs`): rename; PNG to WebP; single frames to animation, with the directory pruned; safe build toggled; unrelated files and a directory holding unlisted files kept; nothing to clean on a second render; no previous manifest; `manifest.json` never deleted
- [x] 5.5 Tests (`tests/export.rs`): `../secret.png`, an absolute path, a schema-invalid manifest, non-JSON content and an unreadable manifest each give a `PP-00003C` warning with the right pointer, the render writes as without `--clean`, nothing is deleted (not even valid paths of the same manifest) and the exit code is 0; the next `--clean` render cleans from the new manifest; an invalid previous manifest is ignored silently without `--clean`; a failed render deletes nothing
- [x] 5.6 Tests (`tests/export.rs`, Unix only): a rename by case only does not delete the new file; a symlinked `sprites/` directory gives `PP-00003D` and deletes nothing through the link; a read-only directory gives `PP-00003D`, the other deletions happen, and the exit code is 0
- [x] 5.7 Test (`tests/cli.rs`): `--clean --id /sprites/hero` is a usage error with exit code 2 that writes and deletes nothing

## 6. CLI reporting

- [x] 6.1 Print `clean/removed`, `clean/no-manifest`, `clean/invalid-manifest` and `clean/remove-failed` in human and JSON modes; add `removed` to `render/completed` only with `--clean`; count both warnings (`PP-00003C`, `PP-00003D`) in the `warnings` of `run/end`
- [x] 6.2 Add `, N removed` to the `watch` summary line when `--clean` is set
- [x] 6.3 Tests (`tests/log.rs`, `tests/cli.rs`): JSON lines validate against the logging schema; `clean/removed` comes before `render/completed`, which has `removed`; the human lines match the formats of the design; `run/end` counts each warning and exits 0; a `clean/invalid-manifest` message has the manifest as `position.file` and the pointer into it
- [x] 6.4 Tests (`tests/watch.rs`): a rename with `--clean` deletes the old file on the next render; a failed render deletes nothing and the render after the fix does; an invalid manifest on disk at start gives `PP-00003C` for the first render only, which succeeds, and the next render cleans from the new manifest; with `--id`, deleting the selected sprite fails the render and `watch` keeps running; the summary line reports the removed count

## 7. `prune` command

- [x] 7.1 Add `PP-00003F` (`prune/no-manifest`, error), `PP-000040` (`prune/invalid-manifest`, error), `PP-000041` (`prune/declined`, info), `PP-000042` (`prune/completed`, info) and `PP-000043` (`prune/confirmation-required`, error) to `Code` and to `docs/automation.md`
- [x] 7.2 Implement the scan in `cleanup.rs`: recursive, sorted, not following symbolic links, `.png`/`.webp` case-insensitive, compared with `manifest::Paths`; the directories left empty are found while deleting; read the manifest with `manifest::read` (absent: `PP-00003F`; unreadable: `PP-000026`; invalid: `PP-000040`)
- [x] 7.3 Add `Prune { dir, force }` to `Command` (`dir` a required positional, no default), `Command::name` and `COMMANDS`; report `clean/removed`, `clean/remove-failed`, and the final line or `prune/completed`
- [x] 7.4 Confirmation: a function generic over its input and output (`src/cli/prune.rs`); prompt only when stdin and stderr are terminals and the log format is `human`; list sorted paths, ask `[y/N]`, accept `y`/`yes` case-insensitively; decline gives `prune/declined` and exit 0; no terminal or JSON without `--force` gives `prune/confirmation-required` and exit 2; no prompt when there is nothing to delete or when the manifest check fails
- [x] 7.5 Tests (`tests/prune.rs`, fixtures under `tests/fixtures/prune/`): stale images at any depth deleted, frames listed in `frames` kept, other extensions and `manifest.json` kept, uppercase `.PNG` deleted, case-insensitive match kept, nothing to prune, empty directories removed up to but excluding `<dir>`, partial manifest deletes the other resources' images
- [x] 7.6 Tests (`tests/prune.rs`, Unix only): a symlinked directory is not followed and the link is kept; a symlink named `*.png` is deleted as a link and its target kept; a read-only directory gives `clean/remove-failed`, the other deletions happen, and the exit code is 0
- [x] 7.7 Tests (`tests/prune.rs`): the prompt logic (also unit tests in `src/cli/prune.rs`) with scripted answers (`y`, ` YES `, `n`, empty line, end of input) and the exact listing and question text
- [x] 7.8 Tests (`tests/cli.rs`): `prune` and `prune --force` without a directory are usage errors with exit code 2; without `--force` and with stdin not a terminal, `PP-000043` exits 2 and deletes nothing; with `--log-format json` the same; with nothing to delete no error and exit 0; `--force` deletes without a prompt; no manifest exits 1 with `PP-00003F`; invalid manifest, including a path with `..`, exits 1 with `PP-000040` and a pointer; missing directory exits 2 with `PP-000026`; JSON mode ends with `prune/completed` with `removed` and `failed`, then `run/end`

## 8. Documentation and skill

- [x] 8.1 `docs/usage.md`: the `schema` command; the `prune` command, with a warning that it deletes every image the manifest does not list, partial manifests included, the confirmation and `--force` (required in scripts and JSON mode); `--id` and `--clean` in the render options table; a cleanup section covering what is deleted, the safeguards and the `--id` limitation; `watch` inherits both options
- [x] 8.2 `docs/automation.md`: `clean/*`, `prune/*` and `export/unknown-id` messages, `removed` in `render/completed`, first `warn`-level message
- [x] 8.3 README: `schema` and `prune` in the command list
- [x] 8.4 `skills/pixel-perfect/SKILL.md`: `schema` in the commands section; `prune` described as run only on the user's explicit request, never planned by the agent, after asking the user to confirm (directory and what gets deleted) and then with `--force` (agents cannot answer the prompt); `--id` and `--clean` among the key options; `references/diagnostics.md`: an entry for `PP-00003E`
- [x] 8.5 Test (`tests/skill.rs`): the existing consistency checks pass, so the new command lines parse and the new codes are explained
