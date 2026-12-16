## 0. Prerequisite: schema (human)

- [ ] 0.1 (Human only: Claude does not edit files under `schema/`) In `schema/worksheet.schema.json`, add the root property `imports` (array of `$defs/import`, `minItems: 1`) and `$defs/import` (`fromPath` with a loose `pattern` against absolute paths and a `$comment: "Engine: ..."` for the full relative-path check; `allowed` with the pointer pattern that includes `palettes`, `minItems: 1`, `uniqueItems: true`; `description`); remove the root `required`
- [ ] 0.2 Before any other task, check `schema/worksheet.schema.json` against 0.1. **Stop and report an error**, starting no other task, if the schema does not have all of the following:
  - an optional root array of import objects;
  - in each import, a required non-empty path string and a required non-empty list of unique pointers whose pattern accepts `palettes` and the six exportable collections;
  - a `pattern` on the path that rejects at least a leading `/` (and accepts relative paths, including `..` segments);
  - no `additionalProperties` / `unevaluatedProperties` loophole on the import object;
  - no root `required` that includes `palettes`.

  If the schema is compatible but uses different names (for the root property, the definition, or the path and pointer-list properties), the names in the schema win. Replace the expected names with the actual ones in `proposal.md`, `design.md`, every delta spec and this file before going on, and list the renames to the user. Constraints added beyond 0.1 (for example a pattern on the path) are adopted as written and reported too.

## 1. Model and codes

- [ ] 1.2 In `src/lib/worksheet/model.rs`, make `palettes` default to empty, add `imports: Vec<Import>` and a pointer type for `allowed` that covers palettes too (design, decision 8)
- [ ] 1.3 In `src/lib/common/error.rs`, add `PP-000045` (`imports/cycle`), `PP-000046` (`imports/unknown-resource`), `PP-000047` (`imports/collision`) and `PP-000048` (`imports/absolute-path`); add their rows to `docs/automation.md` and update the descriptions of `PP-000026` and `PP-000027`
- [ ] 1.4 Add the optional `file` to `Diagnostic` and make the CLI printer (human and JSON) use it in place of the command-line path (design, decision 5)
- [ ] 1.5 Tests: in `tests/schema.rs`, the scenarios of "Import declaration" (valid import, missing or empty `allowed`, repeated and malformed pointers), an absolute `fromPath` rejected by the pattern, and the empty worksheet `{}`; in `tests/model.rs`, a worksheet without `palettes` deserializes

## 2. Loading the import graph

- [ ] 2.1 Add the file-access trait (read, real path) with an `std::fs` version and an in-memory version for tests (design, decision 6)
- [ ] 2.2 In `src/lib/worksheet/graph.rs`, walk the graph depth-first from the root in `imports` order: check that `fromPath` is relative on every platform's syntax (`PP-000048`), join it to the importing file's directory, key `fileMap` by real path, give `FileId`s in first-reach order, read, parse and schema-validate each file once, fix each file's display path, report unreadable files and unsupported extensions at `/imports/<i>/fromPath`, and report cycles as `PP-000045` with the list of files (design, decision 1)
- [ ] 2.3 Per file, check duplicate ids with the existing `check_unique_ids`, then give `GenId`s (`u32` counter: `FileId`, collection, index) (design, decision 2)
- [ ] 2.4 Build the masks in post-order, each entry pointing to the defining file; check `allowed` pointers against the imported file's scope (`PP-000046`) and collisions by `(FileId, GenId)` (`PP-000047`, at the later entry, naming both files)
- [ ] 2.5 Return the list of paths tried, including those that failed, whatever the outcome
- [ ] 2.6 Tests (`tests/imports.rs`, fixtures under `tests/fixtures/imports/`): relative `fromPath`, `..` to a sibling directory, absolute paths in Unix, drive and UNC forms (`PP-000048` for those the pattern lets through), mixed formats, same file by two spellings, missing file, unsupported extension, two-file cycle, self import, diamond, unknown pointer (including a pointer to a resource that exists only deeper in the graph), local/imported and import/import collisions, same resource through two paths (direct and transitive diamond), same id in different collections

## 3. Global model and validation

- [ ] 3.1 Build the global model: every resource with its `GenId`, every `_palette`, `_sprite`, `_flipbook`, `_panel`, `_timeline` and `_scene` rewritten through the scope of its file, unresolved references reported as `PP-00000D` at their local pointer (design, decision 3)
- [ ] 3.2 Keep the `origin` table and map every pointer produced on the global model back to the file's display path and local pointer; give `semantic` and `resolve` messages the local ids through a naming function (design, Risks)
- [ ] 3.3 Run `semantic::check` once on the global model, only when every file passed syntax, schema and the checks of 2.2-2.4
- [ ] 3.4 Key the resolved maps by `GenId` and add the root's name table to `ResolvedWorksheet`; adapt planning and rendering lookups (design, decision 4)
- [ ] 3.5 Keep `load_str` / `load_value` working without `imports` and failing at `/imports` with them; add `load_str_at`
- [ ] 3.6 Tests: in `tests/imports.rs`, every scenario of "Imported resources" and "Non-exposed resources stay in their file" (imported palette used locally, local derivation with `=` and `_palette`, transitive import, imported panel in a timeline, dependency not exposed, same hidden id in both files, derived sprite keeping the hidden palette), and of "Imported files are valid worksheets" (error in an imported file, import problem blocks semantic checks, unused resource still validated, shared file reported once, exports of an imported file); in `tests/semantic.rs`, the reference-to-imported-resource and export-pointer scenarios
- [ ] 3.7 Test that diagnostics on a resource of the root, of an imported file and of a transitively imported file carry the right file, pointer and local id, and that no message contains a `GenId`
- [ ] 3.8 Test that the result does not depend on where the files are on disk (same graph in two directories gives the same model, output and manifest)

## 4. Export selection

- [ ] 4.1 In `src/lib/output/plan.rs`, select, name and hash through the root's name table: implicit exports are its non-palette names; use only the root's `exports`
- [ ] 4.2 Tests in `tests/export.rs`: implicit export of imported resources, resources not imported not exported, exports of an imported file ignored, `--id` on an imported resource, `--safe-build` hashes and paths from the root's names, and byte-identical output and manifest for an imported sprite and its local copy

## 5. CLI: validate and watch

- [ ] 5.1 `validate`: whole-graph validation, exit code 1 for problems in imported files (including unreadable ones), files given on the command line still validated independently
- [ ] 5.2 `watch`: watch the set of files reported by the loader, by full path, updating the set after every render attempt, with the same debouncing (design, decision 7)
- [ ] 5.3 Tests in `tests/cli.rs` and `tests/log.rs`: error in an imported file printed with its path (human and JSON `position`), missing import as `PP-000026` at `/imports/0/fromPath` with exit code 1, `PP-000047` position
- [ ] 5.4 Tests in `tests/watch.rs`: edit of an imported file, edit of a file imported transitively, import added, import removed, imported file deleted and restored, two files saved 40 ms apart give one render

## 6. PNG import command

- [ ] 6.1 In `src/lib/import/mod.rs`, load the original and the edited text with `load_str_at`; count imported ids in the sprite and palette conflict checks; accept an imported palette for `--palette`; compare the root file's own model in check 2
- [ ] 6.2 Tests in `tests/import.rs`: imported palette with `--palette`, imported sprite with the same id (`PP-00002F`, both files unchanged), an id used only by a non-imported resource is accepted

## 7. Codes, docs and skill

- [ ] 7.1 Fixtures for `PP-000045`, `PP-000046`, `PP-000047` and `PP-000048` under `tests/fixtures/codes/` (with their companion files), wired into `tests/codes.rs`
- [ ] 7.2 Document `imports` in the format docs and README, and add an example with a shared palette file under `examples/` (covered by `tests/examples.rs`)
- [ ] 7.3 Skill: `imports` in the resource model of `SKILL.md` and in its rules, `worksheet-format.md` snippet, `diagnostics.md` entries for the four codes (domain `imports`), and a "shared material" recipe in `recipes.md` (marked `<!-- fragment -->` if it needs a second file); `tests/skill.rs` passes

## 8. Checks

- [ ] 8.1 `cargo fmt --check`, `cargo clippy --all-targets --locked -- -D warnings`, `cargo test --locked` and `cargo test --release --locked` pass
- [ ] 8.2 The golden files do not change
