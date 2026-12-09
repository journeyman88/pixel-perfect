## Context

Agent harnesses (Claude Code, and others that adopted the Agent Skills
format) load a skill from a directory: `SKILL.md` front matter is always in
context, the body is read when the skill is triggered, and `references/` files
only when the body sends the agent there. That progressive loading is the
reason for the 500-line budget and for keeping the worksheet details out of
`SKILL.md`.

`.claude/` is in `.gitignore` in this repository, and users of the binary do
not have the repository anyway, so the skill cannot live only in a harness
directory. The `json-logging` change provides the stable codes the skill
refers to.

## Goals / Non-Goals

**Goals:**
- One source of truth for the skill, versioned with the code.
- An agent can get the skill from the binary it is about to use.
- The skill cannot silently drift from the CLI or the schema.

**Non-Goals:**
- Teaching pixel art (palettes, shading, readability). The skill is about
  the tool; art direction belongs to the user's own prompts.
- Harness-specific features (hooks, slash commands, MCP). Plain Agent Skills
  only.
- A `schema` subcommand (a later change); until then the schema ships inside
  the installed skill.
- Evaluating how well agents perform with the skill. Worth doing later with a
  set of prompts; not part of this change.

## Decisions

### Source in `skills/pixel-perfect/`, embedded with `include_str!`
The directory is a normal skill directory, so a developer can symlink it into
`.claude/skills/` while working on the repository. A module `src/skill.rs`
embeds its files with `include_str!` (a fixed list; a test checks the list
equals the directory content, so adding a reference file without embedding it
fails). `worksheet.schema.json` is not copied into the skill directory: it is
added at install time from `schema::WORKSHEET_SCHEMA`, so the repository has a
single copy.

*Alternatives:* a `build.rs` that walks the directory (more machinery for
three files); publishing the skill separately (it would drift from the
binary, which is the problem being solved).

### Version in printed front matter, not in the source
The source `SKILL.md` has no version. `skill` and `skill --install` insert
`metadata: { pixel-perfect-version: <CARGO_PKG_VERSION> }` into the front
matter when writing it out. The source cannot go stale, and an agent that
finds an installed skill can compare it with `pixel-perfect --version`.

### Snippets as tested fixtures
The checks of "Skill stays true to the CLI" run in `tests/skill.rs`:

- fenced blocks are found with a small line scanner (```` ```<tag> ```` to
  ```` ``` ````); no Markdown dependency is needed for this subset;
- `sh` lines are split with a simple shell-word splitter (quotes and
  backslash line continuations, which is all the skill uses) and passed to
  `Cli::try_parse_from`. This needs `Cli` reachable from tests without
  making it library API: `Cli` and its argument types move from `main.rs` to
  their own source file of the binary, which `main.rs` declares with `mod`
  and `tests/skill.rs` includes with `#[path = ...] mod`. The file refers to
  the library only as `pixel_perfect::…` (never `crate::…`), so it compiles in
  both crates;
- worksheet blocks are loaded with `pixel_perfect::load_str` in their format;
- codes (`PP-` and six hex digits) are checked against `Code::ALL`, and a
  `domain/title` written next to a code against that code's current
  domain and title, so a renamed title is caught in the skill.

*Alternative:* doctest-style extraction into generated files. Rejected:
harder to point a failure at the Markdown line.

*Alternative:* move `Cli` into the library. Rejected: it would put clap
types in the public API of `pixel_perfect`, which should expose the model and
the engine only. Unit tests inside `main.rs` were also rejected: they would
split the skill checks between the binary and `tests/skill.rs`. Running the
binary with each command line was rejected too: it executes the commands,
and telling a usage error from a content error by exit code is fragile.

### Writing files
Install reuses the engine's rule that an unchanged file is not rewritten,
and writes through a temporary file in the same directory renamed over the
target (as `import` does). It never deletes: an older skill version's extra
reference file stays, which is harmless because `SKILL.md` no longer links to
it.

### Content outline
`SKILL.md`:
1. Front matter (name, description).
2. "What it is" (5 lines).
3. "Work loop" with a complete `sh` block: validate → render → manifest.
4. "Resource model" table.
5. "Rules the schema does not catch" list.
6. "Commands" with exit codes.
7. Pointers to `references/worksheet-format.md` and
   `references/diagnostics.md`.

`references/worksheet-format.md`: one section per resource and transform,
each with the smallest valid YAML worksheet that shows it, plus one complete
small worksheet combining a palette, two sprites, a flipbook and a panel.
`references/diagnostics.md`: a table `code | usual cause | fix`, plus a short
section on reading `pointer`.

## Risks / Trade-offs

- [Skill and README say the same things twice] → The skill is written for an
  agent (imperative, rules first, no motivation); the README for people.
  Accept the overlap; the tests guard the parts that can go wrong.
- [`Cli` moves into its own file of the binary] → Small refactor, no
  behavior change; the existing CLI tests cover it. The file is compiled
  twice (binary and test) and the test needs `#[allow(dead_code)]` on the
  module. If the CLI sources later move to a directory of their own, only
  the `#[path]` in `tests/skill.rs` changes.
- [The `description` decides whether harnesses load the skill at all] →
  Write it around user intents ("pixel art", "sprite", "sprite sheet",
  "worksheet", "render PNG/APNG") and revisit after trying it with an agent.
- [Agent Skills front matter may evolve] → Only `name`, `description` and
  `metadata` are used, the stable core of the format.

## Migration Plan

Additive. Implement after `add-json-logging`, since the skill refers to its
option and codes.

## Open Questions

- When the `schema` subcommand lands, should the installed skill stop
  bundling `worksheet.schema.json` and tell the agent to run
  `pixel-perfect schema` instead? Leaning yes.
