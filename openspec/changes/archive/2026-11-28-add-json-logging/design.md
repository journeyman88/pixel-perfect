## Context

The CLI reports through about twenty `eprintln!` calls in `src/main.rs`. What
it prints comes from three shapes:

- `Diagnostic { location, message }` (`src/error.rs`), built in about forty
  places across `input.rs`, `lib.rs`, `schema.rs`, `semantic.rs`,
  `resolve.rs` and `export.rs`, and printed as `<file>: <location>: <message>`;
- preformatted strings: render notices (`Plan::notices: Vec<String>`),
  `ImportError::Rejected(String)` and `ImportError::Usage(String)` (which
  already embed `<file>: `), the import summary;
- `Display` of error enums (`LoadError::Io`, `LoadError::UnsupportedExtension`,
  `RenderError::Encode`, `RenderError::Io`) and ad-hoc `watch` messages.

None of them carries a machine-stable kind. The `human` output is covered by
existing CLI tests and must not move.

The line format is fixed by `schema/logging.schema.json`
(`urn:pixelPerfect:logging:v1`): a closed envelope (`$schema`, `phase`,
`level`, `code`, `domain`, `title`, `message`, `position`, `extendedData`)
with a
closed `position` (`file` required; nothing else, `pointer`, or
`line` + `column`) and an open `extendedData`.

## Goals / Non-Goals

**Goals:**
- One switch, `--log-format json`, that makes every command's standard error
  machine-readable without changing standard output or the exit codes.
- Stable codes attached where problems are created, so the code and the
  message cannot drift apart.
- A stream a consumer can frame: `run/start` tells it the schema version,
  `run/end` the outcome, and a missing `run/end` means the process died.

**Non-Goals:**
- Changing the text of any `human` message.
- Hints or "did you mean" suggestions (a later change; `extendedData` leaves
  room for them).
- Producing `warn` messages: the level exists in the schema, but no current
  message needs it.
- Verbosity options or debug logging.
- An environment variable for the format.

## Decisions

### NDJSON on standard error, behind a global option
One object per line is what `cargo --message-format json`, `eslint` and most
agent harnesses already consume, and it streams naturally for `watch`.
Standard error, because standard output already carries data
(`import --dry-run`) and must stay pipe-safe. `--log-format` is declared with
`global = true` on `Cli`, so clap accepts it on either side of the
subcommand. A value enum (`human|json`) rather than a `--json` boolean leaves
room for other formats.

### Codes live in the library, as an enum
`Diagnostic` gains `code: Code`, where `Code` is a `#[non_exhaustive]` enum in
`src/error.rs` with `fn code(&self) -> &'static str` (`"PP-000011"`),
`fn domain(&self)`, `fn title(&self)` and `fn level(&self) -> Level`, all
generated from one table (a `macro_rules!` list of
`Variant = (code, domain, title, level)`), so the spec table, the enum and
`Code::ALL` cannot disagree. The variant names are descriptive
(`Code::SpriteRowWidth`): readable names stay in the code, and only the
number is a contract. Each constructor call site passes
its code: `Diagnostic::at(Code::SpriteRowWidth, pointer, message)`. Putting
the code at the creation site makes it impossible to add a diagnostic without
choosing one, and the compiler finds every site. The level comes from the
code, so the table in the spec has one source in the code.

*Alternative:* classify messages in `main.rs` by matching their text.
Rejected: it would make the codes depend on the wording, the exact thing they
exist to avoid.

Every schema error is `PP-00000A`; the failed keyword
(`ValidationError::kind().keyword()`, jsonschema 0.61) goes into
`extendedData.keyword` as written in the schema (`additionalProperties`).
The code no longer depends on how the worksheet schema is written.

### Codes are a counter
Codes carry no meaning: no ranges per domain, because ranges fill up or stop
matching `domain` when a domain is split, and then the code either lies or
changes. A new kind takes the next free code. A retired kind keeps its code,
marked retired in the table and in the enum (`#[deprecated]`), so it is never
handed out again. A unit test checks that codes are distinct, well formed,
and that no code is lower than the highest code of the previous release
unless it was already in it.

### Structured notices and import outcomes
`Plan::notices` becomes `Vec<Notice { code, pointer, message, data }>`, with
`data: serde_json::Map` filled for `sequence/longer-loop`. `ImportError`
becomes `Rejected(Problem)` / `Usage(Problem)` with
`Problem { code, file: Option<PathBuf>, pointer: Option<String>, message }`;
its `Display` produces today's exact text, so library users and `human` mode
see no change. The import summary becomes `Imported { added, width, height,
colors, .. }` plus the existing `summary` text built from it.

The non-diagnostic errors (`LoadError`, `RenderError`) get a `fn code(&self)`
rather than new fields: their variants already identify the kind.

### A log sink in `main.rs`
`main.rs` creates one `Sink` (an enum, `Human` or `Json`) after argument
parsing and passes it to `validate`, `render_once`, `watch` and `import`
instead of calling `eprintln!`. Methods: `start(command)`,
`diagnostic(file, &Diagnostic)`, `notice(file, &Notice)`, `problem(..)`,
`render(..)`, `missing(file)`, `imported(..)`, `end(exit_code)`.

- `Human` formats exactly as the current code does (the existing `eprintln!`
  bodies move there); `start` and `end` print nothing.
- `Json` serializes a `LogLine` struct with `serde_json`, omitting `phase` on
  process lines and writing `$schema` only on `start`. It counts lines by
  level for `run/end`; `render/failed` is skipped in the count because it
  summarizes errors already counted.

Writes go through a locked `stderr` and `writeln!`, one call per line,
followed by a flush, so lines are never interleaved and reach a pipe at once.
Watcher-thread errors already reach the main loop through the channel, so in
normal operation only one thread writes; the panic hook is the exception,
and takes the same lock. Write errors are discarded (`let _ = writeln!(..)`)
in both formats. `eprintln!` is not used anywhere, because it panics when
standard error is closed, and a panic there would recurse into the hook.
Rust already ignores `SIGPIPE`, so a broken pipe is an `EPIPE` error, not a
signal. Paths are written with `Path::to_string_lossy`, which is also what
`Display` does for `human` mode.

`end` is called from `main` with the exit code, so every path that returns a
code writes it. The `process::exit(130)` of a second Ctrl+C bypasses it, which
is what the spec allows.

### Panics: a hook plus `catch_unwind`
In `json` mode `main` installs a panic hook with `std::panic::set_hook`
that writes the `PP-FFFFFF` line (payload downcast to `&str` or `String`,
`PanicHookInfo::location()` as `file:line:column`) instead of the default
text. The command runs inside `std::panic::catch_unwind`; when a panic
reaches it, `main` writes `run/end` with 101 and returns that exit code.
Panics on rayon workers propagate to the caller of the parallel section, so
they reach `catch_unwind` like any other; the hook runs once, on the worker,
because rayon re-raises with `resume_unwind`, which does not call the hook.
A panic on the notify thread does not reach `main`: the hook reports it and
nothing else changes, as without the option.

This relies on `panic = unwind`, the default. With `panic = abort` the hook
would still write the line, but `run/end` would be missing; the spec allows
a missing `end`, so that profile stays possible.

*Alternative:* leave panics as text and document the exception. Rejected:
one non-JSON line breaks every consumer that parses the stream strictly,
and the panic is exactly the case where an agent most needs to know that
the problem is not in its worksheet.

### Usage errors: pre-scan the arguments
clap fails before the `Cli` struct, and therefore the format, exists. `main`
scans `std::env::args_os()` for `--log-format=json` or `--log-format json`
before `try_parse`; on a parse error with that flag present it writes
`run/start` (with `command` when the first non-option argument is a known
subcommand), `cli/usage` with `e.render().to_string()` (clap's unstyled
rendering) and `run/end`. `DisplayHelp` and `DisplayVersion` are printed as
text to standard output in both modes, as today.

Option-value checks done after parsing (`import`'s `--max-colors`, empty
`--id`) are `ImportError::Usage` and get `cli/usage` the same way.

### Tests against the schema
The CLI tests in `tests/cli.rs` get a helper in `tests/common/` that runs a
command in `json` mode, splits standard error into lines, validates each
against `schema/logging.schema.json` (with the `jsonschema` crate), checks
the framing (first line `run/start` with `$schema`, last line `run/end`, no
`phase` elsewhere) and returns the parsed values.

A test keeps the code table honest: `Code::ALL` is checked against the set of
codes produced across the fixture runs, minus the documented exceptions, and
each produced line's `level` against `Code::level`.

## Risks / Trade-offs

- [Some existing message sites produce several kinds of problem with one
  string] → Split them when adding codes (for example `export.rs`'s size
  walk must tell `render/image-too-large` from `render/format-size`).
- [The code table becomes a compatibility promise] → Codes are coarse on
  purpose (`time/outside` covers `start` and `at`); fine distinctions go into
  `pointer` and later into `extendedData`.
- [Numeric codes are opaque to agents] → `domain`, `title` and `message` are
  on the same line, and the skill's `references/diagnostics.md` maps every
  code to its fix. A later `explain <code>` subcommand can do the same from
  the binary.
- [Consumers may key on `title` because it is readable] → The spec and the
  README state that only `code` is stable; tests and the skill match on
  `code`.
- [A closed top level means a new top-level field is a `v2`] → Accepted on
  purpose: new information goes into `extendedData`, which stays open.
- [`durationMs` makes `render/completed` non-deterministic] → Tests ignore
  it; everything else in the stream is deterministic for a given input.
- [Touching every diagnostic site risks changing `human` text by accident]
  → The existing CLI tests pin the text; the refactor adds a code parameter
  without editing message strings.

## Migration Plan

Additive. The default stays `human`; no existing output changes. Library
users of `Diagnostic::at`/`new` must pass a code (the crate is not published,
so there is no external API to keep).

## Open Questions

- Should `human` mode also show the code (e.g. `[PP-000011]`) behind an
  option? Left out for now to keep `human` byte-identical.
