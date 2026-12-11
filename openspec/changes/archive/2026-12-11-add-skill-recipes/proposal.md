## Why

The skill tells an agent what every primitive is, but not which one to reach
for to get an effect. Tested on a 256x256 day-night pond, an agent built the
light changes by switching whole layers with `setVisible`, and stated that
the format could not change colors gradually, when a flipbook of palette
swaps does exactly that. The knowledge was in the format; the skill gave no
path from the goal ("a color that changes over time") to the primitive.

## What Changes

- A new reference of the skill, `references/recipes.md`: which primitive to
  reach for, by goal. It says up front that its recipes are suggestions, not
  limits. It holds a goal-to-primitive table, where an animation belongs
  (flipbook, timeline or sequence), and short sections with whole worksheets
  for: large areas and textures (`scale`, `tile`); variants and symmetry
  (derived sprites, `flip`, `rotate`); colors over time (a flipbook of
  derived sprites, one palette per step); light and shade (a translucent
  pixel enlarged over an area, animated the same way); keeping animations in
  step (loop lengths equal or dividing each other, long holds are cheap).
- `SKILL.md` links it from the resource model, telling agents to read it
  before building a picture, and lists it under References.
- The file is embedded in the binary and installed by
  `pixel-perfect skill --install`, like the other references.
- `examples/pond.yaml`, the worksheet of the test above, joins the examples
  as a showcase of reuse and of gradual color changes.

## Capabilities

### New Capabilities
None.

### Modified Capabilities
- `agent-skill`: the required content gains `references/recipes.md`, and
  the install scenario lists it among the files written.

## Impact

- New `skills/pixel-perfect/references/recipes.md`; `SKILL.md` gains two
  links.
- `src/cli/skill.rs`: one more embedded file. `skill --install` now writes
  five files instead of four (`written` counts in its output change).
- `tests/cli.rs`: install tests expect the new file and counts.
  `tests/skill.rs` needs no change: it already validates every worksheet and
  link of every skill file and checks the embedded list against the
  directory.
- New `examples/pond.yaml`, listed in `examples/README.md` and rendered by
  `tests/examples.rs` like every example.
- No new dependencies, no change to the engine or the worksheet format.
