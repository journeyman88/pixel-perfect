## Context

The skill (`skills/pixel-perfect/`) has `SKILL.md` and two references:
`worksheet-format.md` (every resource kind and transform) and
`diagnostics.md` (every error code). Both describe what exists. An agent
asked for a 256x256 animated day-night pond used the format correctly but
picked primitives by habit: it switched whole layers with `setVisible` for
every light change, and concluded that gradual color changes were not
possible. A flipbook of palette swaps, which the format has always allowed,
gave smooth transitions once the user pointed it out.

The skill files are embedded in the binary (`src/cli/skill.rs`, `SOURCES`),
installed by `pixel-perfect skill --install`, and checked by
`tests/skill.rs`: links resolve, `sh` lines parse, whole worksheets
validate, and the embedded list equals the directory.

## Goals / Non-Goals

**Goals:**
- Give agents a path from a visual goal to the primitive that suits it.
- Make plain that recipes are suggestions, so agents do not read them as the
  only ways to use the format.
- Keep every worksheet in the recipes checked by the existing skill tests.

**Non-Goals:**
- No change to the engine, the worksheet format or the CLI options.
- No tooling to generate interpolated palettes: the recipe suggests a
  script, the agent writes its own.
- No exhaustive cookbook: the recipes cover the choices that were missed or
  that cost the most to rediscover.

## Decisions

**A separate reference, not a section of `SKILL.md`.** `SKILL.md` is loaded
whenever the skill is, and is capped at 500 lines by the spec; recipes are
needed only when composing a picture. A reference loaded on demand keeps
`SKILL.md` short. `SKILL.md` links it from the resource model, where an
agent decides how to build, and from References.
Alternative: a "choosing primitives" section in `SKILL.md`, rejected for
size; a section in `worksheet-format.md`, rejected because that file is
organized by primitive, the opposite axis.

**Organized by goal.** The table's first column is what the picture needs
("a color that changes over time"), the second the primitive. The sections
follow the same goals.

**"Suggestions, not limits", stated first.** A recipe list read as a closed
set would narrow what agents try. The statement comes before the table.

**Whole worksheets as examples.** Small, complete worksheets are validated
by `tests/skill.rs` with no new test code, so a recipe that drifts from the
format fails the build.

**The pond as an example.** `examples/pond.yaml` is the worksheet that
prompted the change, after the fix: it shows the recipes together at full
size, and `tests/examples.rs` keeps it rendering.

## Risks / Trade-offs

- [Recipes read as the only way] → The opening statement, and wording such
  as "reach for" rather than "use".
- [Advice drifts from engine behavior, such as frame merging or loop
  lengths] → The worksheets are validated; prose claims about timing are
  the same as those in `worksheet-format.md` and the animation specs, so a
  change there should update both.
- [One more file to install] → `skill --install` writes 5 files instead of
  4; the `written`/`unchanged` counts in its output change, which only the
  install tests rely on.
- [`examples/pond.yaml` is large, about 2000 lines, mostly generated
  palettes] → It renders in well under a second; its header explains how it
  is built.
