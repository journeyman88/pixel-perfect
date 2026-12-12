# prune-command Specification

## Purpose

Make an output directory match its manifest with `pixel-perfect prune <dir>`:
delete every image that `manifest.json` does not list, after a confirmation or
with `--force`, without following symbolic links, and report each deletion.

## Requirements

### Requirement: Prune command
The CLI SHALL provide `pixel-perfect prune <dir> [--force]`. `<dir>` is
required and has no default, not even the current directory: a command line
without it SHALL be a usage error (exit code 2). It SHALL read
`<dir>/manifest.json` and delete every image file under `<dir>` that the
manifest does not list. An image file is a file whose name ends in `.png` or
`.webp`, compared without regard to letter case, at any depth under `<dir>`.
The listed paths are the `path` of every entry of `files` and the `path` of
every frame of `frames`. `manifest.json` and files with other extensions SHALL
never be deleted. Unless `--force` is given, the deletion SHALL be confirmed
first (see "Prune confirmation").

`prune` trusts the manifest as the complete list of wanted images. A manifest
written by `render --id` lists only the selected resources, so `prune` deletes
the images of every other resource; this SHALL be documented, not prevented.

#### Scenario: Stale images removed
- **WHEN** `out/` holds `manifest.json` listing `sprites/knight.png`, plus `sprites/hero.png`, `notes.txt` and `extra/photo.PNG`
- **THEN** `pixel-perfect prune out --force` deletes `sprites/hero.png` and `extra/photo.PNG`, keeps `sprites/knight.png`, `notes.txt` and `manifest.json`, and exits with code 0

#### Scenario: Directory required
- **WHEN** `pixel-perfect prune` or `pixel-perfect prune --force` runs without a directory
- **THEN** a usage error is printed, nothing is read or deleted, and the exit code is 2

#### Scenario: Frames kept
- **WHEN** the manifest has a frame collection with frames `flipbooks/spin/0000.png` to `0003.png`, and `flipbooks/spin/0004.png` also exists
- **THEN** `prune --force` deletes only `flipbooks/spin/0004.png`

#### Scenario: Nothing to prune
- **WHEN** every image under the directory is listed in its manifest
- **THEN** `prune` asks nothing, deletes nothing, and exits with code 0, with or without `--force` and whether or not standard input is a terminal

#### Scenario: Partial manifest
- **WHEN** `out/` was rendered in full and then with `--id /sprites/hero`, and `pixel-perfect prune out --force` runs
- **THEN** every image except `sprites/hero.png` is deleted

### Requirement: Prune confirmation
Without `--force`, when there is something to delete, `prune` SHALL ask for
confirmation before deleting anything. It SHALL print to standard error the
paths of the files to delete, one per line, joined to `<dir>` as given and
sorted, followed by the question `delete N files (and the directories left
empty)? [y/N] ` (`delete 1 file …` for a single file), and read one line from standard input. Only `y` or `yes`,
in any letter case and ignoring surrounding white space, SHALL confirm. Any
other answer, an empty line or the end of input SHALL decline: nothing is
deleted, a `PP-000041` (`prune/declined`) notice is printed, and the exit
code is 0. The listing and the question are a prompt, not log messages.

`prune` SHALL ask only when both standard input and standard error are
terminals and the log format is `human`. Otherwise, without `--force`, it
SHALL delete nothing and fail with `PP-000043`
(`prune/confirmation-required`), whose message suggests `--force`, and exit
code 2.

With `--force`, `prune` SHALL delete without asking and without printing the
listing.

#### Scenario: Confirmed
- **WHEN** `pixel-perfect prune out` runs in a terminal, would delete `sprites/hero.png`, and the user answers `y`
- **THEN** `out/sprites/hero.png` is listed, then deleted and reported as `clean/removed`, and the exit code is 0

#### Scenario: Declined
- **WHEN** the user answers `n`, or just presses Enter
- **THEN** nothing is deleted, a `prune/declined` notice is printed, and the exit code is 0

#### Scenario: Not a terminal
- **WHEN** `pixel-perfect prune out < /dev/null` runs where there is something to delete
- **THEN** a `PP-000043` (`prune/confirmation-required`) error mentioning `--force` is printed, nothing is deleted, and the exit code is 2

#### Scenario: JSON mode needs force
- **WHEN** `pixel-perfect prune out --log-format json` runs in a terminal where there is something to delete
- **THEN** standard error has only JSON lines, including `PP-000043`, nothing is deleted, and the exit code is 2

#### Scenario: Forced
- **WHEN** `pixel-perfect prune out --force < /dev/null` runs
- **THEN** the files are deleted without a prompt, and the exit code is 0

### Requirement: Prune safety
Paths SHALL be compared without regard to letter case: an image whose path
under `<dir>` equals a listed path ignoring case SHALL be kept. The scan SHALL
NOT follow symbolic links to directories; a symbolic link whose own name is an
image name SHALL be deleted as a link, never followed. After the deletions,
each directory that they leave empty SHALL be removed, then its parent, up to
and excluding `<dir>`, stopping at the first directory that is not empty.

#### Scenario: Case-insensitive match kept
- **WHEN** the manifest lists `sprites/hero.png` and the directory holds `sprites/Hero.png`
- **THEN** `sprites/Hero.png` is not deleted

#### Scenario: Symlinked directory not followed
- **WHEN** `out/art` is a symbolic link to a directory of PNG files not listed in the manifest
- **THEN** no file in the linked directory is deleted, and the link itself is kept

#### Scenario: Empty directories removed
- **WHEN** every frame of `flipbooks/spin/` is deleted and `flipbooks/` holds nothing else
- **THEN** `flipbooks/spin/` and `flipbooks/` are removed, and `<dir>` is kept

### Requirement: Prune reporting and errors
Each deleted file and removed directory SHALL be reported as `PP-00003A`
(`clean/removed`), files first sorted by path, then directories deepest
first, with the path joined to `<dir>` as given. A file or directory that
cannot be deleted SHALL be reported as `PP-00003D` (`clean/remove-failed`) and
the others SHALL still be deleted. A `prune` that is not declined and does not
fail SHALL end with one `PP-000042` (`prune/completed`) message, printed in
`human` mode as a summary line with the count; in JSON its `extendedData`
SHALL be `{ "removed": n, "failed": n }`.

`prune` SHALL fail with exit code 1 and delete nothing when:
- `<dir>/manifest.json` does not exist: `PP-00003F` (`prune/no-manifest`);
- the manifest is not valid JSON, is not valid against the embedded manifest
  schema, or lists a path that is absolute, contains a `..` or `.` segment, a
  `\`, or an empty segment (the same rules as for `--clean` in the png-export
  capability): `PP-000040` (`prune/invalid-manifest`), with the JSON pointer
  of the offending node when there is one.

A `<dir>` or manifest that cannot be read SHALL be reported as `PP-000026`
(`input/unreadable`) with exit code 2. These checks SHALL happen before any
prompt.

#### Scenario: No manifest
- **WHEN** `pixel-perfect prune assets` runs and `assets/manifest.json` does not exist
- **THEN** a `PP-00003F` error is printed without a prompt, nothing is deleted, and the exit code is 1

#### Scenario: Invalid manifest
- **WHEN** `out/manifest.json` is not valid against the manifest schema
- **THEN** a `PP-000040` error is printed, nothing is deleted, and the exit code is 1

#### Scenario: Path outside the directory
- **WHEN** `out/manifest.json` lists `"path": "../art/hero.png"`
- **THEN** a `PP-000040` error points to that `path`, nothing is deleted, and the exit code is 1

#### Scenario: Missing directory
- **WHEN** `pixel-perfect prune missing` runs and `missing` does not exist
- **THEN** a `PP-000026` error is printed and the exit code is 2

#### Scenario: JSON summary
- **WHEN** `pixel-perfect prune out --force --log-format json` deletes 2 files and 1 directory
- **THEN** standard error has 3 `clean/removed` messages, then `prune/completed` with `extendedData` `{"removed":3,"failed":0}`, then `run/end` with `exitCode` 0
