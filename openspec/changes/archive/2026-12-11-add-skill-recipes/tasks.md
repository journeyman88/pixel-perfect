## 1. Recipes reference

- [x] 1.1 Write `skills/pixel-perfect/references/recipes.md`: the "suggestions, not limits" statement first, the goal-to-primitive table, where an animation belongs (flipbook, timeline, sequence), and sections for areas and textures, variants and symmetry, colors over time, light and shade, keeping animations in step
- [x] 1.2 Give the sections on areas, colors over time, and light and shade a whole worksheet each (no `<!-- fragment -->`), so `tests/skill.rs` validates them
- [x] 1.3 Link `references/recipes.md` from the resource model of `SKILL.md` (read it before building a picture) and from its References list

## 2. Embedding and install

- [x] 2.1 Add `references/recipes.md` to `SOURCES` in `src/cli/skill.rs`
- [x] 2.2 Test (`tests/skill.rs`, existing): the embedded list equals the skill directory; links resolve; the recipe worksheets validate
- [x] 2.3 Tests (`tests/cli.rs`): fresh install writes `references/recipes.md` with the source content and reports 5 written; re-install reports 1 written, 4 unchanged; json install reports `written` 5

## 3. Spec scenarios

- [x] 3.1 Test (`tests/skill.rs`): in `references/recipes.md`, the words "suggestions, not limits" come before the first `##` heading (scenario "Recipes are suggestions")
- [x] 3.2 Test (`tests/skill.rs`): `references/recipes.md` has a whole YAML worksheet with a flipbook whose frames are sprites derived from one base with `_sprite` and differing only in `_palette` (scenario "Gradual color change"); its validation is already covered by 2.2

## 4. Example and documentation

- [x] 4.1 Add `examples/pond.yaml`, the day-night pond, with a header comment listing what it produces and how it reuses sprites; `tests/examples.rs` renders it
- [x] 4.2 List `pond.yaml` in `examples/README.md`
- [x] 4.3 Run the whole test suite (`cargo test`) and `cargo clippy --all-targets` before archiving
