## MODIFIED Requirements

### Requirement: WebP size limit
With `--format webp`, before writing anything, the engine SHALL reject every
exported resource whose final image (after `--scale`) is wider or taller than
16384 pixels, the largest side a `VP8L` bitstream can store. The error SHALL
point to the resource and give its size and the 16384 limit; nothing SHALL be
written and the exit code SHALL be 1. This check SHALL apply regardless of
`--max-image-size`, including `none`.

#### Scenario: Upscale past the limit
- **WHEN** a 300x300 sprite is rendered with `--format webp --scale 64` (19200x19200)
- **THEN** rendering fails with an error pointing to the sprite that mentions 16384, no file is written and the exit code is 1

#### Scenario: Same render as PNG
- **WHEN** the same sprite is rendered with `--format png --scale 64`
- **THEN** the WebP limit does not apply
