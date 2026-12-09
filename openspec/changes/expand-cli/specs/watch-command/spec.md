## MODIFIED Requirements

### Requirement: Watch command
The CLI SHALL provide `pixel-perfect watch <worksheet>` with the same render
options as `render`: `--output-path` (`-o`), `--format`, `--scale`,
`--safe-build`, `--single-frames`, `--max-image-size`, `--threads`, `--clean`
and `--id`, with the same defaults and validation, including the usage error
when `--clean` and `--id` are given together. Any option added to `render`
SHALL also be accepted by `watch`. Each render made by `watch` SHALL write,
and with `--clean` delete, exactly what `render` would with the same worksheet
and options, given the files on disk when that render starts. With `--clean`,
the previous manifest of each render is therefore the one written by the last
successful render, or the one on disk at start for the first render. A
previous manifest that `--clean` rejects disables the cleanup of that render
only, as in `render`; the render itself succeeds.

#### Scenario: Same options as render
- **WHEN** `pixel-perfect watch hero.json -o out --scale 4 --format webp` starts on a valid worksheet
- **THEN** `out/` gets the same files and `manifest.json` as `pixel-perfect render hero.json -o out --scale 4 --format webp`

#### Scenario: Usage error
- **WHEN** `pixel-perfect watch hero.json --scale 0` runs
- **THEN** a usage error is printed and the exit code is 2

#### Scenario: Thread count while watching
- **WHEN** `pixel-perfect watch hero.json --threads 2` starts
- **THEN** every render it makes uses 2 worker threads and writes what `render` would

#### Scenario: Clean after a rename
- **WHEN** `pixel-perfect watch hero.json -o out --clean` is running and sprite `hero` is renamed to `knight` and saved
- **THEN** the next render writes `out/sprites/knight.png` and deletes `out/sprites/hero.png`

#### Scenario: Clean skipped by a failed render
- **WHEN** `watch` runs with `--clean`, sprite `hero` is renamed while another edit makes the worksheet invalid, and the worksheet is then fixed
- **THEN** the failed render deletes nothing, and the render after the fix deletes `sprites/hero.png`

#### Scenario: Selection while watching
- **WHEN** `pixel-perfect watch art.yaml --id /sprites/dog` is running and sprite `cat` is edited
- **THEN** each render writes only `sprites/dog.png` and the manifest

#### Scenario: Selected resource removed
- **WHEN** `watch` runs with `--id /sprites/dog` and sprite `dog` is deleted from the worksheet and saved
- **THEN** the render fails with `PP-00003E` (`export/unknown-id`), nothing is written, and `watch` keeps running

### Requirement: Render summary
After each render attempt, `watch` SHALL print one line to standard error:
- for a successful render: the render number (1 for the render at start,
  then counting up), the number of files written, the number of unchanged
  files, with `--clean` the number of files and directories removed, and the
  duration;
- for a failed render: the render number and the number of diagnostics.

Notices and warnings from the render, including those of `--clean`, SHALL be
printed as `render` prints them, before the summary line.

#### Scenario: Summary of an edit
- **WHEN** the pixels of one sprite out of five are changed, without changing its size, and the worksheet is rendered
- **THEN** the summary line gives the next render number, and reports 1 file written and 5 unchanged (the other four sprites and `manifest.json`)

#### Scenario: Summary with clean
- **WHEN** `watch` runs with `--clean` and one sprite out of five is renamed
- **THEN** the `clean/removed` notice for the old file comes first, and the summary line reports 2 files written (the renamed sprite and `manifest.json`), 4 unchanged and 1 removed
