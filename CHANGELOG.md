# Changelog

Notable changes to the `pixel-perfect` command line and its documented
interfaces: the worksheet format, `manifest.json` and the JSON log. The Rust
library in the package is internal, so its changes are not listed.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/).

## [0.1.0] - 2026-12-18

First release.

### Worksheets

- Worksheets in JSON, YAML or TOML, with the same data model and the same JSON
  Schema.
- Palettes and sprites drawn as rows of characters. Both can derive from
  another one and override only what changes.
- Animations (flipbooks, timelines, sequences) and compositions (panels,
  scenes).
- `flip`, `rotate`, `scale`, `crop` and `tile` transforms.

### Commands

- `validate` checks worksheets without writing anything, and reports where
  each problem is.
- `render` writes the exported resources as images, with integer upscaling
  from 1 to 64. `--id` renders only some of them, and `--clean` deletes the
  files that only the previous render wrote.
- `watch` renders again every time the worksheet is saved.
- `import` adds an existing PNG to a worksheet as a palette and a sprite,
  without losing any color and keeping comments and formatting.
- `prune` deletes the images that the manifest of a directory does not list.
- `schema` prints the JSON Schema of worksheets, of the manifest or of the log.
- `skill` prints or installs a skill that teaches coding agents to use
  pixel-perfect.

### Output

- Lossless PNG and WebP. Animations are written as APNG or animated WebP, or
  as one still image per frame with `--single-frames`.
- Deterministic: the same build with the same worksheet and options writes the
  same bytes, for any number of threads.
- Files whose content has not changed are not rewritten.
- A `manifest.json` with every render, so that other tools can find and read
  the images.
- `--log-format json` on every command: one JSON object per line, with stable
  message codes.

### Known limitations

- WebP files are larger than the same images in PNG or APNG, because the
  current encoder does not use WebP's palette transform.
- WebP frame times are rounded to whole milliseconds. APNG times are exact.
- `import` does not read animated PNGs, and in YAML it refuses some layouts,
  such as a `sprites` list written in flow style.

[0.1.0]: https://github.com/journeyman88/pixel-perfect/releases/tag/v0.1.0
