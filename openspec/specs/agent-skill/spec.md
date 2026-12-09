# agent-skill Specification

## Purpose

Teach coding agents to use pixel-perfect: a skill in the Agent Skills format,
kept in `skills/pixel-perfect/`, embedded in the binary and printed or
installed by `pixel-perfect skill`, and checked by the test suite so that its
commands, worksheets and codes always match the build.

## Requirements

### Requirement: Skill location and format
The repository SHALL contain an agent skill in `skills/pixel-perfect/`, in the
Agent Skills format: a file `SKILL.md` that starts with YAML front matter,
followed by Markdown instructions, and a directory `references/` of Markdown
files that `SKILL.md` links to by relative path. The front matter SHALL have
`name: pixel-perfect` and a `description` of at most 1024 characters that
says what the engine does and when an agent should use the skill (creating,
editing, validating or rendering pixel art worksheets, or importing PNG pixel
art). The body of `SKILL.md` SHALL be at most 500 lines; details SHALL go in
`references/`.

#### Scenario: Front matter
- **WHEN** the front matter of `skills/pixel-perfect/SKILL.md` is parsed as YAML
- **THEN** it has `name` `pixel-perfect` and a non-empty `description` of at most 1024 characters

#### Scenario: Links resolve
- **WHEN** every relative link in `SKILL.md` and `references/*.md` is followed
- **THEN** it names a file of the skill directory

### Requirement: Skill content
`SKILL.md` SHALL cover, in this order:

1. What pixel-perfect does and does not do: it renders; packing atlases and
   importing into engines are left to other tools, which read
   `manifest.json`.
2. The work loop: write or edit a worksheet; run
   `pixel-perfect validate --log-format json`; fix each message of level
   `error` from its `code` and its `position`, then validate again; run `render` with
   `--log-format json`; read `manifest.json` for the files written, never
   the directory listing.
3. The resource model: palettes, sprites, flipbooks, panels, timelines,
   scenes, sequences and `exports`, each in one or two sentences, with a link
   to `references/worksheet-format.md`.
4. The rules agents most often break, at least: every row of `lines` has the
   same width; `.` is transparent and cannot be a palette `char`; every
   character used must be in the resolved palette; `overrideLines` keys are
   row indices of the base sprite; transition and action times stay inside
   `duration`; references use the `_palette`, `_sprite`, `_flipbook`,
   `_panel`, `_timeline`, `_scene`, `_element` and `_layer` fields with an
   `id`, not a pointer; ids used as file names must be portable unless
   `--safe-build` is used.
5. The commands an agent needs (`validate`, `render`, `import`, `skill`),
   their key options and exit codes. `watch` SHALL be described as a tool for
   people, not for agents, since it does not end on its own.
6. A link to `references/diagnostics.md`.

`references/worksheet-format.md` SHALL describe every resource kind and
transform with a minimal YAML snippet, and say where the full schema is.
`references/diagnostics.md` SHALL list every code of the `json-logging`
capability that reports a problem in a worksheet or in a
render request (domains `syntax`, `conversion`, `schema`, `id`, `reference`,
`inheritance`, `palette`, `sprite`, `timeline`, `time`, `transform`,
`export`, `render`, `animation`), by code, with its `domain/title`, the
usual cause and the fix.

#### Scenario: Work loop first
- **WHEN** an agent reads `SKILL.md`
- **THEN** the work loop, with `--log-format json`, comes before the resource model

#### Scenario: Every code explained
- **WHEN** the codes in `references/diagnostics.md` are compared with the table of `json-logging`
- **THEN** every code of level `error` in the domains listed above has an entry

### Requirement: Skill stays true to the CLI
The test suite SHALL check the skill against the build it is tested with:

- every line of a fenced code block tagged `sh` that starts with
  `pixel-perfect` SHALL be accepted by the command-line parser (subcommand
  and options exist, values parse), with file arguments not required to
  exist;
- every fenced code block tagged `yaml`, `json` or `toml` that is a whole
  worksheet SHALL validate, unless the line before the block is an HTML
  comment `<!-- invalid: <code> -->`, in which case validation SHALL fail
  with a message of that `code`;
- every code written in the skill (`PP-` and six hex digits) SHALL exist in
  the table of `json-logging`, and SHALL be given with the `domain/title` of
  the same build wherever the skill names both.

A fenced block that is only a fragment of a worksheet SHALL be preceded by
`<!-- fragment -->` and is not validated.

#### Scenario: Removed option
- **WHEN** an option used in a `sh` block of the skill is renamed in the CLI
- **THEN** the skill test fails and names the file and the line

#### Scenario: Snippet drifts from the schema
- **WHEN** a worksheet snippet of `references/worksheet-format.md` no longer validates
- **THEN** the skill test fails and prints the snippet's diagnostics

#### Scenario: Intentionally invalid snippet
- **WHEN** a snippet preceded by `<!-- invalid: PP-000011 -->` has rows of different widths
- **THEN** the test passes, and fails if the snippet validates or fails with another code

### Requirement: Skill command
The CLI SHALL provide `pixel-perfect skill`, which prints the embedded
`SKILL.md` to standard output and exits with code 0. The printed front matter
SHALL include `metadata` with `pixel-perfect-version` set to the version of
the binary (as printed by `--version`). The skill files SHALL be embedded in
the binary at build time, so that the output does not depend on the working
directory.

#### Scenario: Print
- **WHEN** `pixel-perfect skill` runs from any directory
- **THEN** standard output is `SKILL.md` with `metadata.pixel-perfect-version` equal to the binary's version, and the exit code is 0

### Requirement: Skill installation
`pixel-perfect skill --install <dir>` SHALL write the skill to
`<dir>/pixel-perfect/`: `SKILL.md` as printed by `pixel-perfect skill`, and
every file of `references/`. It SHALL also write
`references/worksheet.schema.json`, the schema embedded in the binary. It
SHALL create missing directories, replace the files it writes, leave a file
that already has exactly the new content untouched, and leave other files in
the directory alone. Each file SHALL be replaced atomically. It SHALL print one
line to standard error naming the directory, and exit with code 0, or with
code 2 if a file cannot be written (reported as `PP-000028`, `output/write`).
With `--log-format json` the line SHALL be replaced by a `PP-000039`
(`skill/installed`) message of level `info`, with `position`
`{"file": "<dir>/pixel-perfect"}` and `extendedData`
`{ "written": n, "unchanged": n }`. This change adds `PP-000039`, domain
`skill`, title `installed`, level `info`, to the table of `json-logging`.

#### Scenario: Install into a project
- **WHEN** `pixel-perfect skill --install .claude/skills` runs in a directory without `.claude`
- **THEN** `.claude/skills/pixel-perfect/SKILL.md`, `.claude/skills/pixel-perfect/references/worksheet-format.md`, `references/diagnostics.md` and `references/worksheet.schema.json` exist, and the exit code is 0

#### Scenario: Upgrade keeps other files
- **WHEN** the install runs again after the user added `notes.md` to `.claude/skills/pixel-perfect/`
- **THEN** `notes.md` is unchanged and the skill files match the binary

#### Scenario: Unwritable directory
- **WHEN** `<dir>` cannot be created
- **THEN** an error naming the path is printed and the exit code is 2
