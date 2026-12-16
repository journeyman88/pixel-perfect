## MODIFIED Requirements

### Requirement: Reusing an existing palette
With `--palette <id>`, the importer SHALL NOT create a palette: the sprite's
`_palette` SHALL be `<id>`, which MUST be a palette of the worksheet, its own
or one it imports (see the worksheet-imports capability). Each
non-transparent color of the image SHALL be written with the character of the
resolved palette (after `_palette` inheritance) whose color, converted to 8
bits, is equal to it; when several characters match, the first one in the
resolved palette's order SHALL be used. If any color of the image has no
matching character, the import SHALL fail with an error listing the missing
colors (at most 10, with the first pixel where each appears) and the total
number missing.

#### Scenario: Shared palette
- **WHEN** `slime-blue.png` uses only colors of palette `slime` and the import uses `--palette slime --id slime-blue`
- **THEN** only sprite `slime-blue` is added, with `_palette: slime`, and its lines use the characters of `slime`

#### Scenario: Inherited colors
- **WHEN** palette `ice` derives from `slime` and the PNG uses an eye color defined only in `slime`
- **THEN** the importer uses the eye character inherited by `ice`

#### Scenario: Imported palette
- **WHEN** the worksheet imports `/palettes/slime` and the import uses `--palette slime --id slime-blue`
- **THEN** only sprite `slime-blue` is added, with `_palette: slime`, and the imported file is unchanged

#### Scenario: Missing color
- **WHEN** the PNG contains `(255, 0, 255)`, first at pixel (2, 7), and palette `slime` has no such color
- **THEN** the import fails with an error naming `(255, 0, 255)` at (2, 7) and the worksheet is unchanged

#### Scenario: Unknown palette
- **WHEN** `--palette nope` is given and the worksheet has no palette `nope`
- **THEN** the import fails and the worksheet is unchanged

### Requirement: No overwriting
The import SHALL fail, leaving the worksheet unchanged, if the worksheet
already has a sprite with id `--id` or, when a palette is created, a palette
with the new palette's id, counting the resources it imports as its own. The
new ids MUST be valid ids per the schema. The importer SHALL never modify or
remove existing entries, and SHALL never modify a file reached through
`imports`: only the worksheet given on the command line is edited.

#### Scenario: Existing sprite
- **WHEN** the worksheet already has sprite `coin`
- **THEN** importing with `--id coin` fails with an error pointing to that sprite

#### Scenario: Existing palette
- **WHEN** the worksheet has palette `coin` but no sprite `coin`
- **THEN** importing with `--id coin` fails with an error suggesting `--palette coin` or `--palette-id`

#### Scenario: Imported sprite with the same id
- **WHEN** the worksheet imports `/sprites/coin` and the import uses `--id coin`
- **THEN** the import fails with `PP-00002F`, and neither the worksheet nor the imported file is changed

#### Scenario: Id used only by a non-imported resource
- **WHEN** an imported file defines sprite `coin`, the worksheet does not import it, and the import uses `--id coin`
- **THEN** the import succeeds and adds sprite `coin` to the worksheet
