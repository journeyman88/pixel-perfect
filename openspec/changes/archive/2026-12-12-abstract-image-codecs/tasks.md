## 1. Baseline

- [x] 1.1 With the engine as it is, render every worksheet in `examples/` with each format, with and without `--single-frames`, at `--scale` 1 and 4, outside the repository; keep the trees and the total time to compare with
- [x] 1.2 Test (`tests/export.rs`), written before the refactoring: the full text of the messages for the WebP side limit, the WebP frame limit and the APNG delay; it must pass unchanged at the end

## 2. Move the encoders

- [x] 2.1 `git mv` `src/lib/encode.rs` to `src/lib/codec/png.rs` and `src/lib/webp.rs` to `src/lib/codec/webp.rs`, with a `src/lib/codec/mod.rs` that declares both; rename `png` and `png_with` to `still` and `still_with`; move `parallel_batch` to `animate.rs`; update `lib.rs` (modules and documentation) and every `use`, with no alias for the old paths
- [x] 2.2 Update the imports of `tests/encode.rs`, `tests/apng.rs`, `tests/webp.rs` and `tests/export.rs`; every test passes with no other change and the golden files are untouched

## 3. Traits

- [x] 3.1 In `codec/mod.rs`: `ImageCodec`, `AnimationCodec` and `EncodeError`; move `OutputFormat` there, re-exported from `export`, with `ALL` and `codec()`
- [x] 3.2 Implement both traits for PNG: `stills` with `choose_all`, the APNG delay check from `plan_animation`, the APNG branch of `animation_bytes`, `MAX_PNG_SIDE`
- [x] 3.3 Implement both traits for WebP: the frame-count check from `plan_animation`, the WebP branch of `animation_bytes`; replace `WebpError` with `EncodeError`, same text
- [x] 3.4 `export.rs`: use the traits in `plan`, `plan_animation`, `write_frames` and `write_counted`; remove `animation_bytes`; the size hint depends on `max_side`; no code outside `codec/` branches on a specific format
- [x] 3.5 Test (unit test in `codec/mod.rs`): extensions are distinct; every format has animations, with a comment on what to do for one that does not

## 4. One list of formats

- [x] 4.1 `cleanup.rs`: derive the image extensions from `OutputFormat::ALL`
- [x] 4.2 `src/cli/args.rs`: take the values of `--format` from `OutputFormat::ALL` and remove the `Format` enum; `--help` and the usage error for an unknown format do not change
- [x] 4.3 Test (`tests/export.rs`): for every format in `ALL`, an image with more than 256 colors and every kind of alpha decodes to the same pixels, and so do the frames of an animation with `single_frames`
- [x] 4.4 Test (`tests/prune.rs`): with an empty manifest, one image per format in `ALL` is deleted
- [x] 4.5 Test (`tests/cli.rs`): `--format` accepts the extension of every format in `ALL`, and its usage error lists them

## 5. Final checks

- [x] 5.1 Render the examples again as in 1.1: the trees are identical and the time is not worse beyond measurement noise
- [x] 5.2 `cargo fmt --check`, `cargo clippy --all-targets -- -D warnings`, `cargo test --release`, and `cargo doc` without broken links
