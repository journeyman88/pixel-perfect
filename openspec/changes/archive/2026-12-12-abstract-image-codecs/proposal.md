## Why

What depends on the output format is spread over `export.rs`, `encode.rs`,
`webp.rs`, `cleanup.rs` and the CLI. Some of those places fail silently when a
format is added: two `if format == Webp … else` branches would treat it as
APNG, and `prune` has its own list of image extensions. One internal
abstraction for formats makes the next one (BMP, for example) a new module
instead of edits across the engine.

## What Changes

- New module directory `src/lib/codec/`: `mod.rs` with the internal traits
  `ImageCodec` and `AnimationCodec`, the common error and `OutputFormat`;
  `png.rs` (PNG and APNG) and `webp.rs` with everything specific to each.
- `export.rs` plans and writes through the traits and names no format.
- The extensions `prune` looks for and the values of `--format` both come from
  `OutputFormat::ALL`, the single list of formats.
- **BREAKING** (library only): `pixel_perfect::encode` and
  `pixel_perfect::webp` become `pixel_perfect::codec::png` and
  `pixel_perfect::codec::webp`, with no alias; `export::animation_bytes` is
  no longer public; `RenderError::Encode` holds the common `EncodeError`
  instead of `WebpError`.
- New written rule: every format `--format` offers stores any rendered image
  exactly.

No new format, option, message or code. The files written stay byte-identical
and the messages do not change.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `png-export`: adds the requirement every output format must meet (lossless
  for any image, its files recognized by `prune`). PNG and WebP already meet
  it; it constrains the formats added later.

## Impact

- Code: `src/lib/encode.rs` and `src/lib/webp.rs` move to `src/lib/codec/`;
  `export.rs`, `cleanup.rs`, `animate.rs`, `lib.rs` and `src/cli/args.rs`
  change.
- Tests: `tests/encode.rs`, `apng.rs`, `webp.rs` and `export.rs` change their
  imports. Golden files do not change.
- Command line, schemas, message codes and dependencies: no change.
