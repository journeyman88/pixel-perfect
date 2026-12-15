// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The pixel-perfect Authors

//! Image formats: how images and animations become files, and how files
//! become images.
//!
//! Each format has a module with everything specific to it, behind traits:
//! `ImageEncoder` and, if it has animations, `AnimationEncoder` for
//! writing; `ImageDecoder` for reading. The rest of the engine writes
//! through [`OutputFormat`] and reads through [`decode`], and never asks which
//! format it is.
//!
//! An output format must store any RGBA8 image exactly: one that limits the
//! colors or has no partial transparency does not belong in [`OutputFormat`].
//! To add one, write its module, then add it to [`OutputFormat`] and to
//! [`OutputFormat::ALL`].
//!
//! A decoder must read a file exactly or refuse it, never approximate. It
//! can therefore exist for a format that cannot be an output format, such as
//! one limited to 256 colors. To add one, implement `ImageDecoder` and add
//! it to `DECODERS`.
//!
//! Codecs work on [`Image`]s and on [`FrameSequence`]s, never on worksheet
//! resources: they do not depend on rendering. Each format keeps its own
//! rules of time (APNG delays as 16-bit fractions, WebP durations in
//! milliseconds) and decides which identical frames to merge.
//!
//! [`delta`] finds what changes between two frames, for the formats whose
//! animations store only that.

use crate::common::Image;
use crate::common::error::Code;
use crate::common::frames::FrameSequence;

pub mod delta;
pub mod png;
pub mod webp;

/// Encodes images that share one color space (see [`ImageEncoder::stills`]).
pub(crate) type SharedEncoder = Box<dyn Fn(&Image) -> Vec<u8> + Sync>;

/// A format that still images can be written to.
pub(crate) trait ImageEncoder: Sync {
    /// File extension, also the `--format` value and the name in the manifest.
    fn extension(&self) -> &'static str;

    /// Name used in messages.
    fn label(&self) -> &'static str;

    /// Largest image side the format can store. The export plan rejects
    /// larger images, so the encoders never see one.
    fn max_side(&self) -> u64;

    /// An encoder for images that share one color space, chosen from all of
    /// `images` together. They may be given before `--scale`: upscaling adds
    /// no colors.
    fn stills(&self, images: &[&Image]) -> SharedEncoder;

    /// Encodes one image.
    fn still(&self, image: &Image) -> Vec<u8> {
        self.stills(&[image])(image)
    }

    /// The animations of the format, `None` if it has none.
    fn animation(&self) -> Option<&dyn AnimationEncoder>;
}

/// A format that can also store animations. It takes a [`FrameSequence`],
/// not frames with their durations, because formats measure time
/// differently.
pub(crate) trait AnimationEncoder: ImageEncoder {
    /// Most change ticks an animation may have. The export plan rejects an
    /// animation with more, so the encoders never see one.
    fn max_frames(&self) -> usize;

    /// Checks that the format can store the timing of `seq`, whose change
    /// ticks are `ticks`, before anything is written.
    fn check(&self, seq: &dyn FrameSequence, ticks: &[u64]) -> Result<(), (Code, String)>;

    /// Encodes one loop of `seq`, enlarged by `scale`; returns the file and
    /// the number of frames written. [`Self::check`] must have passed.
    fn encode(&self, seq: &dyn FrameSequence, scale: u32) -> Result<(Vec<u8>, usize), EncodeError>;
}

/// Why an output could not be encoded after the plan accepted it.
#[derive(Debug, Clone, thiserror::Error, PartialEq, Eq)]
#[error("{0}")]
pub struct EncodeError(pub String);

/// A format that still images can be read from.
pub(crate) trait ImageDecoder: Sync {
    /// True if `bytes` start like a file of this format. Only the start of
    /// the file is looked at: [`Self::decode`] may still refuse it.
    fn recognizes(&self, bytes: &[u8]) -> bool;

    /// Decodes a file into 8-bit RGBA exactly, or explains why it cannot: a
    /// file whose pixels have no exact RGBA8 value is refused, never
    /// approximated. `max_bytes` bounds what the decoder may allocate.
    fn decode(&self, bytes: &[u8], max_bytes: usize) -> Result<Image, String>;
}

/// Every decoder, tried in this order by [`decode`].
const DECODERS: [&dyn ImageDecoder; 1] = [&png::Png];

/// Decodes an image file in any format that has a decoder, chosen from the
/// start of the file. `max_bytes` bounds what the decoder may allocate.
pub fn decode(bytes: &[u8], max_bytes: usize) -> Result<Image, String> {
    let decoder = DECODERS
        .into_iter()
        .find(|d| d.recognizes(bytes))
        // PNG is the only format read so far, and the png-import spec asks
        // for this message.
        .ok_or("not a PNG file")?;
    decoder.decode(bytes, max_bytes)
}

/// Output file format.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OutputFormat {
    Png,
    Webp,
}

impl OutputFormat {
    /// Every format: the values of `--format`, and the images `prune` looks for.
    pub const ALL: [OutputFormat; 2] = [OutputFormat::Png, OutputFormat::Webp];

    pub fn extension(self) -> &'static str {
        self.encoder().extension()
    }

    pub(crate) fn encoder(self) -> &'static dyn ImageEncoder {
        match self {
            OutputFormat::Png => &png::Png,
            OutputFormat::Webp => &webp::Webp,
        }
    }

    /// The encoder of animations. Every format has one: see the test
    /// `every_format_has_animations` before adding a format that does not.
    pub(crate) fn animation_encoder(self) -> &'static dyn AnimationEncoder {
        self.encoder()
            .animation()
            .expect("every output format has animations")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn extensions_are_distinct() {
        for (i, a) in OutputFormat::ALL.iter().enumerate() {
            for b in &OutputFormat::ALL[i + 1..] {
                assert_ne!(a.extension(), b.extension());
            }
        }
    }

    /// The export plan counts on this. For a format without animations, first
    /// make `output::plan` report an animated resource as an error, with a
    /// new code and a message that suggests `--single-frames`; then
    /// `animation_encoder` can return an `Option`.
    #[test]
    fn every_format_has_animations() {
        for format in OutputFormat::ALL {
            assert!(format.encoder().animation().is_some(), "{format:?}");
        }
    }
}
