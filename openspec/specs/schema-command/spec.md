# schema-command Specification

## Purpose

Print the JSON Schemas embedded in the binary with `pixel-perfect schema`: the
worksheet, the manifest or the log messages, always matching the version that
runs.

## Requirements

### Requirement: Schema command
The CLI SHALL provide `pixel-perfect schema [<name>]`, where `<name>` is
`worksheet`, `manifest` or `logging` and defaults to `worksheet`. It SHALL
print the chosen schema to standard output, byte for byte as the file
`schema/<name>.schema.json` of the source tree the binary was built from, and
exit with code 0. The schemas SHALL be embedded in the binary at build time,
so that the output does not depend on the working directory. Any other
`<name>` SHALL be a usage error (exit code 2) that lists the accepted names.
The command SHALL write nothing to standard error in `human` mode.

#### Scenario: Default schema
- **WHEN** `pixel-perfect schema` runs from any directory
- **THEN** standard output is byte-identical to `schema/worksheet.schema.json` and the exit code is 0

#### Scenario: Manifest schema
- **WHEN** `pixel-perfect schema manifest` runs
- **THEN** standard output is byte-identical to `schema/manifest.schema.json` and the exit code is 0

#### Scenario: Logging schema
- **WHEN** `pixel-perfect schema logging` runs
- **THEN** standard output is byte-identical to `schema/logging.schema.json` and the exit code is 0

#### Scenario: Unknown schema
- **WHEN** `pixel-perfect schema palette` runs
- **THEN** a usage error naming `worksheet`, `manifest` and `logging` is printed, nothing is written to standard output, and the exit code is 2

#### Scenario: JSON log format
- **WHEN** `pixel-perfect schema manifest --log-format json` runs
- **THEN** standard output is the manifest schema, and standard error has only `run/start` and `run/end` with `exitCode` 0

#### Scenario: Same schema as the skill
- **WHEN** `pixel-perfect schema` and `pixel-perfect skill --install <dir>` run with the same binary
- **THEN** standard output of `schema` equals `<dir>/pixel-perfect/references/worksheet.schema.json`
