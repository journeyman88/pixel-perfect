## Why

The error for an image too large for the output format (`PP-00001D`) ends, for
WebP, with "PNG has no such limit". That is not true: PNG has a limit too, of
2147483647 pixels per side, and an image over it gets an error that does not
say what the limit is. It also makes the code shared by all formats treat PNG as
a special case.

## What Changes

- The error gives the limit of the format in use, in the same words for every
  format: `scaled image 19200x19200 is too large for WebP (at most 16384 pixels
  per side)`.
- The WebP error no longer mentions PNG.
- The limits, the code `PP-00001D`, the pointer and the exit code do not change.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `png-export`: "Output formats" says what the size error contains, for every
  format.
- `webp-export`: "WebP size limit" no longer requires the error to mention PNG.

## Impact

- Code: the message in `src/lib/export.rs`; `OutputFormat::size_hint` in
  `src/lib/codec/mod.rs` is removed.
- Tests: the expected text in `tests/export.rs`, and a new test for PNG.
- Documentation: none. `docs/automation.md`, `docs/usage.md` and the skill
  describe the error without quoting it.
