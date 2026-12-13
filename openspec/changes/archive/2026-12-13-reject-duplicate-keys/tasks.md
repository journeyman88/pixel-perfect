## 1. Code

- [x] 1.1 In `src/lib/error.rs`, add `ConversionDuplicateKey` (`PP-000044`, `conversion`, `duplicate-key`, error) after `PP-000043`
- [x] 1.2 In `docs/automation.md`, add its row to the code table

## 2. Loading

- [x] 2.1 In `src/lib/input.rs`, make `parse_json` read the text a second time after a successful parse, with a visitor that records the repeated keys of every object, and return them as errors (design, decisions 2 and 3)
- [x] 2.2 In `yaml_to_json`, record an error when a converted key is already in the object, once for each key

## 3. Tests

- [x] 3.1 Add the fixture `tests/fixtures/codes/PP-000044.json` (two `sprites` lists) and list it in `tests/codes.rs`
- [x] 3.2 In `tests/input.rs`, test the JSON scenarios: repeated collection, nested field, several keys, key defined three times, key written with an escape, same key in different objects
- [x] 3.3 In `tests/input.rs`, test YAML: the keys `0` and `"0"` in `overrideLines` give `PP-000044` at the pointer of the key; a key repeated as written stays `PP-000004` with a line and a column, and in TOML `PP-000005`
- [x] 3.4 In `tests/input.rs`, check that a JSON text with a repeated key and a later syntax error gives only `PP-000003`
- [x] 3.5 In `tests/cli.rs`, check that `render` of `PP-000044.json` exits with 1 and writes nothing
- [x] 3.6 In `tests/log.rs`, check the `code` and `position` of the message with `--log-format json`
- [x] 3.7 In `tests/import.rs`, check that `import` into a JSON worksheet with a repeated key is rejected and leaves the file unchanged

## 4. Agent skill

- [x] 4.1 In `skills/pixel-perfect/references/diagnostics.md`, add `PP-000044` with its cause and fix, say in "Reading the position" that its pointer names the key and not one of the occurrences, and mention repeated keys in the entry of `PP-000004`

## 5. Checks

- [x] 5.1 `cargo fmt --check`, `cargo clippy --all-targets --locked -- -D warnings`, `cargo test --locked` and `cargo test --release --locked` pass
- [x] 5.2 The golden files do not change
