## Context

`export::plan` compares the final size of each resource with
`ImageCodec::max_side` and reports `PP-00001D` when a side is larger. The end of
the message comes from `OutputFormat::size_hint`, which compares the limit with
PNG's: below it, the hint gives the limit and recommends PNG; otherwise it is
empty.

PNG's own limit can be reached: a panel 33554432 pixels wide rendered with
`--scale 64` fails with `scaled image 2147483648x64 is too large for PNG`, and
no limit is given.

## Goals / Non-Goals

**Goals:**
- One message for every format, built only from what the codec declares.

**Non-Goals:**
- Changing the limits, or when they are checked.
- Adding the limit to `extendedData`.

## Decisions

### The message always gives the limit
`plan` already has `max_side` and the label, so it writes the whole message:

`scaled image {w}x{h} is too large for {label} (at most {max_side} pixels per side)`

`size_hint` has no other use and is removed. A new format gets a correct message
from `label` and `max_side` alone.

### No format is recommended
Alternative: keep a hint, reworded as "PNG allows larger images". It would be
true, but shared code would still name one format, and the advice is not always
useful: PNG may be too large as well, and the size is often a mistake in
`--scale`. The limit is enough to see what to change. The skill's
`references/diagnostics.md` still suggests lowering `--scale` or rendering as
PNG, which is the right place for advice.

## Risks / Trade-offs

- [Someone matches the text of the message] → Codes are the stable interface,
  and `PP-00001D` does not change.
