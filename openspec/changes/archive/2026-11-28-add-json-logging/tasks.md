## 1. Codes in the library

- [x] 1.1 Add `Code` (`#[non_exhaustive]`) to `src/error.rs` generated from one table of `(code, domain, title, level)`, with `code()`, `domain()`, `title()`, `level()` and `Code::ALL`; add `code` to `Diagnostic` and to its constructors
- [x] 1.2 Unit test: every code matches `^PP-[0-9A-F]{6}$`, codes are distinct, titles are distinct within their domain, codes follow the sequence, and the table equals the one in the README, which carries the spec's table (codes, domains, titles, levels)
- [x] 1.3 Pass codes at every diagnostic site in `input.rs`, `lib.rs`, `semantic.rs`, `resolve.rs` and `export.rs` (split sites that cover several codes), without changing any message text
- [x] 1.4 Report every schema error as `PP-00000A` with the failed keyword in `extendedData.keyword` (`schema.rs`)
- [x] 1.5 Tests (`tests/semantic.rs`, `tests/schema.rs`, `tests/input.rs`, `tests/export.rs`): assert the code of each existing invalid fixture's diagnostics; add fixtures under `tests/fixtures/invalid/` for codes not covered yet
- [x] 1.6 Turn `Plan::notices` into structured `Notice { code, pointer, message, data }`; fill `data` for `sequence/longer-loop`
- [x] 1.7 Test: the longer-loop notice of a fixture under `tests/fixtures/valid/` has its `loop` and `duration` fractions in lowest terms
- [x] 1.8 Add `fn code()` to `LoadError` and `RenderError`
- [x] 1.9 Refactor `ImportError::Rejected`/`Usage` to a structured `Problem` (code, file, pointer, message) whose `Display` gives today's text; make the import summary structured
- [x] 1.10 Tests (`tests/import.rs`): each rejection fixture under `tests/fixtures/import/` reports the expected code, file and pointer, and the same text as before

## 2. Log sink and option

- [x] 2.1 Add global `--log-format <human|json>` to `Cli`
- [x] 2.2 Introduce the `Sink` (human/json) in `main.rs`; move every `eprintln!` into its human branch unchanged; thread it through `validate`, `render_once`, `watch`, `import`
- [x] 2.3 Test (`tests/cli.rs`): existing human-output tests still pass unchanged; `--log-format human` is byte-identical to no option
- [x] 2.4 Implement the JSON branch: `LogLine` serialization, `position` (file only, pointer, or line/column; root pointer `""`), `phase` omitted on process lines
- [x] 2.5 Write `run/start` (with `$schema`, `version`, `command`) first and `run/end` (with `exitCode`, `errors`, `warnings`, level from the exit code) last, from `main`
- [x] 2.6 Write `render/completed` / `render/failed` from `render` and `watch` (with `index` for `watch`), and `watch/missing`
- [x] 2.7 Write `import/completed`, moving the summary off standard output in json mode
- [x] 2.8 Pre-scan arguments for `--log-format json` and report clap parse errors as `run/start` + `cli/usage` + `run/end`; keep `--help`/`--version` as text
- [x] 2.9 Tests (`tests/cli.rs`): one test per scenario of the `json-logging` spec (option position, diagnostic with pointer, syntax position, root pointer, file only, no file, phases and counts, render success, import success/dry-run/rejection, usage errors)
- [x] 2.10 Test (`tests/watch.rs`): `render/completed` and `render/failed` with `index`, `watch/missing`, and `run/end` after a first interrupt
- [x] 2.11 Write each JSON line with one locked `writeln!` and flush it immediately; write paths with `to_string_lossy`; in both formats, ignore write errors on standard error (no `eprintln!`, which panics on failure)
- [x] 2.12 Tests (`tests/cli.rs`): json messages equal the human ones one to one and in order on a fixture with several diagnostics; a worksheet path with a non-UTF-8 byte gives valid JSON with U+FFFD (Unix only); with standard error closed, `render` writes its files and exits 0 in both formats; `--log-format xml` gives clap's text error and exit code 2
- [x] 2.13 In json mode, install a panic hook that writes `PP-FFFFFF` (payload, `location`) instead of the default text, and wrap the command in `catch_unwind` so that `main` writes `run/end` with exit code 101
- [x] 2.14 Tests: a unit test of the panic line format (string and non-string payload, with and without location); a CLI test that triggers a panic through a test-only hook (debug builds only, e.g. an environment variable read only under `cfg(debug_assertions)`) and checks the `PP-FFFFFF` line, `run/end` and exit code 101

## 3. Schema and coverage

- [x] 3.1 Finalize `schema/logging.schema.json`: require `$schema` on `phase: start` (the content of `extendedData` is defined per code by the spec, not by the schema)
- [x] 3.2 Test helper in `tests/common/` that runs a command in json mode, validates every line against the schema and checks the framing (start first, end last, no `phase` elsewhere, `$schema` only on start); use it in all json tests
- [x] 3.3 Test: the union of codes produced by the fixture runs equals `Code::ALL` minus `PP-00000B`, `PP-000029`, `PP-00002B`, `PP-00002C`, `PP-FFFFFF`, and each line's `level` matches `Code::level`

## 4. Documentation

- [x] 4.1 README: "Machine-readable output" section with the option, an example stream, phases, the code table (stating that only `code` is stable, `title` is a shorthand) and the compatibility rules
- [x] 4.2 Mention `--log-format` in the option tables of `render`/`watch` and in the `validate` and `import` sections
