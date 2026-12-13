## ADDED Requirements

### Requirement: No repeated keys
An object of a worksheet SHALL NOT define the same key more than once, at any
depth. Keys SHALL be compared as they are in the data model, after JSON escapes
are decoded and YAML integer keys are converted to strings. The engine SHALL
NOT keep one of the values and drop the others.

In JSON, and in YAML when the keys are equal only after conversion, the engine
SHALL report every repeated key, once for each object that repeats it, with the
JSON Pointer of the key and a message that names it. Schema validation SHALL
NOT run on such a worksheet. A repeated key that the YAML or TOML parser
rejects SHALL be reported as a syntax error.

#### Scenario: Repeated collection in JSON
- **WHEN** a JSON worksheet has two `sprites` lists
- **THEN** loading fails with an error whose pointer is `/sprites` and whose message names `sprites`

#### Scenario: Repeated field in a nested object
- **WHEN** the second sprite of a JSON worksheet has two `_palette` fields
- **THEN** loading fails with an error whose pointer is `/sprites/1/_palette`

#### Scenario: Several repeated keys
- **WHEN** a JSON worksheet repeats `id` in its first palette and `lines` in its first sprite
- **THEN** both are reported, at `/palettes/0/id` and `/sprites/0/lines`

#### Scenario: Key defined three times
- **WHEN** a JSON object defines the same key three times
- **THEN** one error is reported for that key

#### Scenario: Key written with an escape
- **WHEN** a JSON object has the keys `"id"` and `"\u0069d"`
- **THEN** loading fails with an error for the key `id`

#### Scenario: Same key in different objects
- **WHEN** every sprite of a JSON worksheet has its own `id` field
- **THEN** no repeated key is reported

#### Scenario: Integer and string keys in YAML overrideLines
- **WHEN** a YAML sprite has `overrideLines` with the keys `0` and `"0"`
- **THEN** loading fails with an error whose pointer is the key `0` of that `overrideLines`, e.g. `/sprites/1/overrideLines/0`

#### Scenario: Key repeated as written in YAML or TOML
- **WHEN** a YAML or TOML worksheet writes the same key twice in one mapping or table
- **THEN** loading fails with a syntax error that has a line and a column

#### Scenario: Nothing rendered
- **WHEN** a JSON worksheet with two `sprites` lists is rendered
- **THEN** the exit code is 1 and no file is written
