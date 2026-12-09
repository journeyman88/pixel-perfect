## 1. Skill content

- [x] 1.1 Write `skills/pixel-perfect/SKILL.md`: front matter, what it is, work loop, resource model, rules the schema does not catch, commands and exit codes, links
- [x] 1.2 Write `skills/pixel-perfect/references/worksheet-format.md`: one minimal YAML worksheet per resource kind and transform, plus one combined example; mark fragments with `<!-- fragment -->`
- [x] 1.3 Write `skills/pixel-perfect/references/diagnostics.md`: every worksheet and render error code of `json-logging` with its `domain/title`, cause and fix, and at least two `<!-- invalid: <code> -->` snippets for the most common mistakes (`PP-000011` `sprite/row-width`, `PP-000015` `sprite/unknown-char`)

## 2. Consistency tests

- [x] 2.1 Move `Cli` and its argument types from `src/main.rs` to their own binary source file (declared with `mod` in `main.rs`, referring to the library only as `pixel_perfect::…`), and include it in `tests/skill.rs` with `#[path = ...] mod` so tests can call `Cli::try_parse_from` without making it library API
- [x] 2.2 Test (`tests/cli.rs`): existing CLI tests pass unchanged after the move
- [x] 2.3 `tests/skill.rs`: front matter parses, `name` is `pixel-perfect`, `description` ≤ 1024 characters, body ≤ 500 lines, relative links resolve
- [x] 2.4 `tests/skill.rs`: every `pixel-perfect` line in `sh` blocks parses with `Cli::try_parse_from`, failures name file and line
- [x] 2.5 `tests/skill.rs`: every worksheet block validates, or fails with the `code` of its `<!-- invalid: ... -->` marker; fragments are skipped
- [x] 2.6 `tests/skill.rs`: every code named in the skill exists in `Code::ALL` with the `domain/title` written next to it, and every worksheet and render error code of `Code::ALL` has an entry in `references/diagnostics.md`
- [x] 2.7 Self-test of the checker: fixtures under `tests/fixtures/skill/` with a bad command, a drifting snippet and a wrong `invalid` code make the checks fail

## 3. Skill command

- [x] 3.1 Add `src/skill.rs` embedding the skill files with `include_str!`, and a function that returns `SKILL.md` with `metadata.pixel-perfect-version` inserted
- [x] 3.2 Test: the embedded file list equals the content of `skills/pixel-perfect/`
- [x] 3.3 Add `pixel-perfect skill` printing the versioned `SKILL.md`
- [x] 3.4 Test (`tests/cli.rs`): output from a temporary working directory, version matches `--version`, exit code 0
- [x] 3.5 Add `--install <dir>`: write `pixel-perfect/` with `SKILL.md`, references and `references/worksheet.schema.json`; atomic replace, unchanged files untouched, other files kept; summary line, or `PP-000039` (`skill/installed`) in json mode (add it to `Code`)
- [x] 3.6 Tests (`tests/cli.rs`): fresh install, re-install keeps a user file and the mtime of unchanged files, unwritable directory exits 2 with `output/write` in json mode; json install writes `skill/installed` with `written`/`unchanged`

## 4. Documentation

- [x] 4.1 README: "Using pixel-perfect from an agent" section (`skill --install`, the work loop in one paragraph, link to `skills/pixel-perfect/`)
- [x] 4.2 Add `skill` to the command list in the README usage section
