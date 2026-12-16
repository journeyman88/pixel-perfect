## MODIFIED Requirements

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
   scenes, sequences, `exports` and `imports`, each in one or two sentences, with a link
   to `references/worksheet-format.md`, and a link to
   `references/recipes.md` that tells agents to read it before building a
   picture.
4. The rules agents most often break, at least: every row of `lines` has the
   same width; `.` is transparent and cannot be a palette `char`; every
   character used must be in the resolved palette; `overrideLines` keys are
   row indices of the base sprite; transition and action times stay inside
   `duration`; references use the `_palette`, `_sprite`, `_flipbook`,
   `_panel`, `_timeline`, `_scene`, `_element` and `_layer` fields with an
   `id`, not a pointer; ids used as file names must be portable unless
   `--safe-build` is used; `fromPath` is relative to the importing file;
   only the resources listed in `allowed` are visible, and an imported id
   must not be used by another resource of the same collection.
5. The commands an agent needs (`validate`, `render`, `import`, `skill`,
   `schema`, `prune`), their key options, including `--id` to render a few resources
   without editing `exports` and `--clean` to delete stale outputs, and their
   exit codes. `watch` SHALL be described as a tool for
   people, not for agents, since it does not end on its own. `prune` SHALL
   be described as a command an agent runs only on the user's explicit
   request, never as a step it plans on its own (to tidy an output
   directory, after a render with `--id`, or to fix stale files). When the
   user asks for it, the agent SHALL first ask the user to confirm, naming
   the directory and stating that every `.png` and `.webp` file under it that
   `manifest.json` does not list will be deleted, and only after the user
   confirms SHALL it run `pixel-perfect prune <dir> --force`, since an agent
   cannot answer the interactive prompt. `--clean` remains the way for an
   agent to remove the stale outputs of its own renders.
6. A link to `references/diagnostics.md`.

`references/worksheet-format.md` SHALL describe every resource kind and
transform with a minimal YAML snippet, and say where the full schema is.
`references/diagnostics.md` SHALL list every code of the `json-logging`
capability that reports a problem in a worksheet or in a
render request (domains `syntax`, `conversion`, `schema`, `id`, `reference`,
`inheritance`, `palette`, `sprite`, `timeline`, `time`, `transform`,
`export`, `render`, `animation`, `imports`), by code, with its `domain/title`, the
usual cause and the fix.

`references/recipes.md` SHALL say which primitive to reach for, by goal, and
SHALL state before any recipe that its recipes are suggestions, not limits.
It SHALL contain a table from goal to primitive, say when an animation
belongs in a flipbook, a timeline or a sequence, and cover at least:

- large areas and textures: a 1-pixel or 1xN sprite enlarged with `scale`,
  a small sprite repeated with `tile`;
- variants and symmetry: derived sprites with `_sprite`, `_palette` and
  `overrideLines`, and one piece placed again with `flip` and `rotate`;
- colors that change over time: a flipbook of derived sprites, one
  `_palette` per step, as the way to change a color gradually;
- light and shade: one translucent pixel enlarged with `scale` over an
  area, changed over time the same way;
- shared material: palettes or pieces kept in one worksheet and reused by
  others through `imports`, listing in `allowed` only what they need;
- keeping animations in step: loop lengths, counted in seconds, equal or
  dividing each other; consecutive identical frames are merged, so long
  holds add little to the file.

Its worksheets SHALL be whole worksheets or marked `<!-- fragment -->`, so
that the checks of the skill validate them.

#### Scenario: Work loop first
- **WHEN** an agent reads `SKILL.md`
- **THEN** the work loop, with `--log-format json`, comes before the resource model

#### Scenario: Every code explained
- **WHEN** the codes in `references/diagnostics.md` are compared with the table of `json-logging`
- **THEN** every code of level `error` in the domains listed above has an entry

#### Scenario: Recipes are suggestions
- **WHEN** an agent reads `references/recipes.md`
- **THEN** the statement that recipes are suggestions, not limits, comes before the first recipe

#### Scenario: Gradual color change
- **WHEN** an agent looks in `references/recipes.md` for a color that changes over time
- **THEN** it finds a whole worksheet with a flipbook of derived sprites that differ only in `_palette`, and that worksheet validates

#### Scenario: Prune only on explicit request
- **WHEN** an agent reads the commands section of `SKILL.md`
- **THEN** `prune` is described as run only on the user's explicit request, after the agent has asked the user to confirm and received confirmation, and then with `--force`

#### Scenario: Schema command named
- **WHEN** an agent reads the commands section of `SKILL.md`
- **THEN** it finds `pixel-perfect schema` with the names `worksheet`, `manifest` and `logging`

#### Scenario: Imports in the resource model
- **WHEN** an agent reads the resource model in `SKILL.md`
- **THEN** it finds `imports`, with `fromPath` relative to the importing file and `allowed` as the only visible resources
