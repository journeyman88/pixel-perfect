## ADDED Requirements

### Requirement: Output formats
Every value `--format` accepts SHALL name a format that can store any image
the engine renders exactly: decoding the file SHALL give the same RGBA8
pixels, whatever the number of distinct colors and whatever their alpha. A
format that can store only some images, for example because it limits the
colors or has no partial transparency, SHALL NOT be offered.

The only limit a format may set on a still image is its size in pixels, checked
before anything is written (`PP-00001D`, `render/format-size`).

Each format SHALL have its own file extension, which is also its `--format`
value and its `format` in `manifest.json`. `prune` SHALL treat the files with
the extension of any of these formats as images.

#### Scenario: Any image is stored exactly
- **WHEN** an image with more than 256 distinct colors, including fully transparent, partially transparent and opaque pixels, is encoded in each format `--format` accepts
- **THEN** decoding each file gives exactly the same pixels

#### Scenario: Frames of a collection are stored exactly
- **WHEN** an animation is rendered with `--single-frames` in each format `--format` accepts
- **THEN** decoding each frame file gives exactly the pixels of that frame

#### Scenario: Prune knows every format
- **WHEN** a directory holds a manifest that lists no file, and one image with the extension of each format `--format` accepts
- **THEN** `pixel-perfect prune <dir> --force` deletes all those images
