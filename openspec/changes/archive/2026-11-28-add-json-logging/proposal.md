## Why

pixel-perfect is meant to be driven by scripts and language-model agents
("Generatable" in the README), but everything it reports (diagnostics,
notices, `watch` summaries, `import` results, I/O errors) is free text on
standard error. A program has to parse `<file>: <location>: <message>` with
regular expressions, guess the kind of problem from English wording that may
change, and cannot tell a pointer from a `line:column` without heuristics. An
agent that generates worksheets needs to read the engine's answer reliably to
fix its own output in a loop.

## What Changes

- New global option `--log-format <human|json>`, default `human`, accepted by
  every subcommand (`validate`, `render`, `watch`, `import`).
- With `json`, every message the CLI writes to standard error is one JSON
  object per line (NDJSON) following `schema/logging.schema.json`: `level`,
  `code`, `domain`, `title`, `message`, an optional `position` (`file`, and `pointer`
  or `line`/`column`), and an optional `extendedData` object.
- Every run is framed by `phase`: one `run/start` first line (with `$schema`,
  the version and the subcommand) and one `run/end` last line (with the exit
  code and the counts of errors and warnings). Other lines omit `phase`.
- Every message carries a **stable, meaningless `code`** (`PP-` and six hex
  digits, assigned in sequence, never reused), plus a `domain` for grouping
  and a `title` shorthand such as `row-width` that may change between
  versions. The codes are catalogued in the spec.
- Render and import outcomes become messages with structured
  `extendedData` (`render/completed`, `render/failed`, `import/completed`),
  as does the longer-loop notice of sequences.
- In `json` mode, `import` reports success on standard error instead of the
  summary line on standard output.
- Command-line usage errors detected by the argument parser are also reported
  in JSON when `--log-format json` appears on the command line.
- The `human` format stays byte-for-byte as it is today. Exit codes do not
  change in either format.

## Capabilities

### New Capabilities
- `json-logging`: the `--log-format` option, the NDJSON stream, phases, the
  use of each field, the stable code catalogue with its
  `extendedData`, and the compatibility rules of
  `schema/logging.schema.json`.

### Modified Capabilities
None. The text formats required by `worksheet-loading` (Validate command),
`png-export`, `sequences` (Longer loop notice), `watch-command` (Render
summary) and `png-import` (Import command) remain the behavior of the default
`human` format; `json-logging` states that `--log-format json` replaces
them, without changing their requirements.

## Impact

- `schema/logging.schema.json` (already drafted) becomes part of the
  contract and is validated against in tests.
- `src/error.rs`: `Diagnostic` gains a code (with its domain, title and level); `Location`
  keeps its current `Display`.
- Every place that builds a `Diagnostic` (`input.rs`, `lib.rs`, `schema.rs`,
  `semantic.rs`, `resolve.rs`, `export.rs`) passes a code. Notices in
  `export.rs` become structured instead of preformatted strings.
- `src/import`: `ImportError::Rejected` and `ImportError::Usage` keep the file,
  pointer and code separate from the message; the success summary becomes
  structured data.
- `src/main.rs`: a log sink (human or JSON) replaces direct `eprintln!`
  calls; the global option and the pre-scan for usage errors are added.
- README section on machine-readable output. No new dependencies
  (`serde_json` and `jsonschema` are already used).
