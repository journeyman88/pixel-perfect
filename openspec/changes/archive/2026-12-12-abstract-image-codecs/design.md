## Context

Two formats exist, PNG (APNG when animated) and WebP. Their encoders are
separate modules, `encode.rs` and `webp.rs`, but the rest of what makes a
format is in the callers:

| Where | What depends on the format | With a third format |
|---|---|---|
| `export.rs`, `OutputFormat` | extension, label, largest side | compile error |
| `export.rs`, `plan` | hint of the "too large" message | compile error |
| `export.rs`, `plan_animation` | timing limits: `if Webp … else` APNG | **treated as APNG** |
| `export.rs`, `animation_bytes` | frame durations, encoder: `if Webp …` | **written as APNG** |
| `export.rs`, `write_frames`, `write_counted` | still encoder | compile error |
| `cleanup.rs` | `IMAGE_EXTENSIONS` | **ignored by `prune`** |
| `src/cli/args.rs` | a copy of the enum for clap | not selectable |

`RenderError::Encode` also holds a `WebpError`, and `encode.rs` holds
`parallel_batch`, which `animate.rs` uses and which has nothing to do with PNG.

The project sends refactorings that keep the behavior straight to code. This
one has a change of its own because it also fixes a rule for the formats to
come (see the `png-export` delta) and breaks library paths.

## Goals / Non-Goals

**Goals:**
- Adding a format is one module, one variant of `OutputFormat` and its entry in
  `ALL`. Nothing else in `src/` changes, and forgetting a step cannot go
  unnoticed.
- `export.rs` has no branch on the format.
- Output byte-identical to today's, same messages, no slower.

**Non-Goals:**
- A new format. BMP and AVIF are examples of what could follow.
- A plugin system, or a public trait: formats are added in this crate.
- Decoding. `import` reads PNG with rules of its own (no APNG, 16-bit only
  when exact) and stays where it is.
- An error for animations in a format that has none. No format needs it yet;
  it comes with the first still-only format (see "Formats without animations").
- Compatibility aliases for the old paths. The project is in early development.

## Decisions

### `src/lib/codec/`, one file per format
```text
src/lib/codec/
  mod.rs    ImageCodec, AnimationCodec, EncodeError, OutputFormat
  png.rs    PNG and APNG, from encode.rs
  webp.rs   WebP, from webp.rs
```
`mod.rs` follows `edit/` and `import/`. The name says what the modules are and
avoids `format`: `pixel_perfect::Format` is the *input* format (JSON, YAML,
TOML). `OutputFormat` keeps its name, because it is the user's choice, while
the codec is what carries it out. `export` re-exports it, as it does with the
manifest types.

`codec`, `codec::png` and `codec::webp` are public, because the integration
tests call the encoders directly; the traits are `pub(crate)`. In `png.rs` the
functions `png` and `png_with` become `still` and `still_with`, so that calls
read `png::still` like `webp::still`.

Two things do not move with the encoders. `delta.rs` compares images for both
formats and knows neither. `parallel_batch` goes to `animate.rs`, whose
rendering it paces, and `export.rs` uses it from there.

### Two traits: images, and animations on top
```rust
pub(crate) trait ImageCodec: Sync {
    fn extension(&self) -> &'static str;
    fn label(&self) -> &'static str;
    fn max_side(&self) -> u64;

    /// An encoder for images that share one color space, chosen from
    /// `images` together. They may be given before `--scale`, which adds no
    /// colors.
    fn stills(&self, images: &[&Image]) -> StillEncoder; // Box<dyn Fn(&Image) -> Vec<u8> + Sync>

    fn still(&self, image: &Image) -> Vec<u8> {
        self.stills(&[image])(image)
    }

    /// `None` if the format has no animations.
    fn animation(&self) -> Option<&dyn AnimationCodec>;
}

pub(crate) trait AnimationCodec: ImageCodec {
    /// Limits of the format on the timing of an animation, checked before
    /// anything is written. `ticks` are the animation's change ticks.
    fn check(&self, animation: &Animation, ticks: &[u64]) -> Result<(), (Code, String)>;

    /// The file, with frames enlarged by `scale`, and its number of frames.
    fn encode(&self, animation: &Animation, scale: u32) -> Result<(Vec<u8>, usize), EncodeError>;
}
```

- **Two traits, not one.** A still-only format implements only `ImageCodec`,
  with no animation methods that must never be called. `animation()` connects
  them, since Rust cannot ask a `&dyn ImageCodec` whether its type also
  implements `AnimationCodec`. It has no default body: each format says
  explicitly whether it has animations.
- **`AnimationCodec` takes the `Animation`, not frames with durations.** Time
  is where the formats differ: APNG stores exact fractions (`frames` and
  `time::delays`), WebP whole milliseconds with the rounding error carried
  along (`ms_frames`). A list of frames with durations already computed would
  impose one model on the other.
- **`stills` returns a function.** The frames of a collection share one
  palette, chosen once, and are then encoded in parallel. The function owns
  that choice. PNG computes it with `choose_all`; WebP ignores the images,
  which also saves the palette scan `write_frames` does today for nothing. The
  argument is `&[&Image]` because callers hold `(Image, ticks)` pairs.
- **`check` returns a code and a text**, as `plan_animation` does. The codec
  does not know where the resource is in the worksheet; `plan` adds the
  pointer.
- **`still` cannot fail.** Formats that cannot store some images are excluded
  by the new requirement, so there is no "wrong colors" error to plan for. The
  size is the only limit and `plan` checks it through `max_side`.

Alternatives rejected: an `enum` with exhaustive `match`es only. It is enough
for the compiler to find the places, but they stay spread over `export.rs`.
Generics (`fn render<C: ImageCodec>`) instead of `dyn`: the format is chosen at
run time, and one virtual call per image costs nothing next to encoding it.

### `OutputFormat` is the registry
`OutputFormat` gains `ALL` and `pub(crate) fn codec(self) -> &'static dyn
ImageCodec`, the only `match` on formats in the engine. `extension()` goes
through the codec.

`cleanup.rs` drops `IMAGE_EXTENSIONS` and asks `ALL`. The CLI drops its own
`Format` enum: the accepted values of `--format` are the extensions of `ALL`
(`PossibleValuesParser`, mapped back to `OutputFormat`), so `--help` and usage
errors stay the same. This is also what protects `ALL`, which the compiler
cannot check against the variants: a format missing from it cannot be selected,
so the omission shows up the first time the format is tried, not as files that
`prune` skips.

### Limits and messages stay as they are
- The "too large" message for WebP ends with `(at most 16384 pixels per side);
  PNG has no such limit`. The rule becomes: when the format's `max_side` is
  below PNG's, add the hint. Same text today, and right for a future format.
- The checks common to every animation (clock overflow, frames over the size
  limit or over `MAX_FRAMES`) stay in `plan_animation`, which then calls
  `check`, unless `--single-frames` is set: no animated file is written then.
- `EncodeError` is a struct with the text of the problem. `webp.rs` gives the
  text `WebpError::TooLarge` has now, and the code stays `PP-000029`
  (`output/encode`).

### Formats without animations
Today every format has animations, so `plan_animation` and the writer call
`animation().expect(…)`. A diagnostic would need a new code that no test can
produce. The `expect` is in one place, `OutputFormat::animation_codec`. A unit
test checks that every format in `ALL` has animations, and its
comment says what to do when one does not: add the diagnostic, which suggests
`--single-frames`, in `plan`. Writing single frames without being asked was
rejected, because it would change the layout of the output silently.

### Three steps, each with the tests green
Move the files and fix the paths; add the traits and empty `export.rs`; derive
`prune` and `--format` from `ALL`. The first is large but mechanical, so it can
be reviewed as a move, apart from the logic.

## Risks / Trade-offs

- [The output changes by some byte] → The golden files cover stills,
  animations, scenes, sequences and single frames in both formats. In addition,
  every example is rendered before and after with each format, with and without
  `--single-frames`, at scale 1 and 4, and the trees are compared.
- [An abstraction drawn from two formats does not fit the third] → The traits
  are internal, so they can change with it. BMP was checked on paper: it
  implements `ImageCodec` only.
- [Slower through `dyn`, or through one palette chosen per still] → One call
  per image, and stills already choose a palette each. The time of the examples
  is measured before and after.
- [`git log` and `git blame` on the moved files] → `git mv`, with the renames
  kept apart from the logic changes, so `git log --follow` works.
- [Inside `codec/mod.rs`, `png` is our module, not the `png` crate] → Only
  `codec/png.rs` uses the crate, and there the name is not ambiguous.
