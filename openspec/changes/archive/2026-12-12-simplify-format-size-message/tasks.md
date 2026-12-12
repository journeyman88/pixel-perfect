## 1. Message

- [x] 1.1 In `src/lib/export.rs`, write the whole `PP-00001D` message in `plan` from the size, the codec's label and `max_side`, as in the design
- [x] 1.2 Remove `OutputFormat::size_hint` from `src/lib/codec/mod.rs`

## 2. Tests

- [x] 2.1 In `tests/export.rs`, update the text expected by `webp_side_limit`
- [x] 2.2 In `tests/export.rs`, add `png_side_limit` for the scenario "Image too large for PNG": the full text of the error and no file written

## 3. Checks

- [x] 3.1 `cargo fmt --check`, `cargo clippy --all-targets -- -D warnings` and `cargo test` pass
- [x] 3.2 No code, test or document outside `openspec/` still says that PNG has no such limit
