// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The pixel-perfect Authors

//! Output formats: how images and animations become files.
//!
//! Each format has a module with everything specific to it, behind the traits
//! `ImageCodec` and, if it has animations, `AnimationCodec`; the rest of
//! the engine works through [`OutputFormat`] and never asks which format it
//! is. To add one, write its module, then add it to [`OutputFormat`] and to
//! [`OutputFormat::ALL`].
//!
//! A format must store any RGBA8 image exactly: one that limits the colors or
//! has no partial transparency does not belong here. Files are only written:
//! [`import`](crate::import) reads PNG with rules of its own.

use crate::animate::Animation;
use crate::error::Code;
use crate::raster::Image;

pub mod png;
pub mod webp;

/// Encodes images that share one color space (see [`ImageCodec::stills`]).
pub(crate) type StillEncoder = Box<dyn Fn(&Image) -> Vec<u8> + Sync>;

/// A format for still images.
pub(crate) trait ImageCodec: Sync {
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
    fn stills(&self, images: &[&Image]) -> StillEncoder;

    /// Encodes one image.
    fn still(&self, image: &Image) -> Vec<u8> {
        self.stills(&[image])(image)
    }

    /// The animations of the format, `None` if it has none.
    fn animation(&self) -> Option<&dyn AnimationCodec>;
}

/// A format that can also store animations. It takes the [`Animation`], not
/// frames with their durations, because formats measure time differently.
pub(crate) trait AnimationCodec: ImageCodec {
    /// Checks that the format can store the timing of `animation`, whose
    /// change ticks are `ticks`, before anything is written.
    fn check(&self, animation: &Animation, ticks: &[u64]) -> Result<(), (Code, String)>;

    /// Encodes one loop of `animation`, enlarged by `scale`; returns the file
    /// and the number of frames written. [`Self::check`] must have passed.
    fn encode(&self, animation: &Animation, scale: u32) -> Result<(Vec<u8>, usize), EncodeError>;
}

/// Why an output could not be encoded after the plan accepted it.
#[derive(Debug, Clone, thiserror::Error, PartialEq, Eq)]
#[error("{0}")]
pub struct EncodeError(pub String);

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
        self.codec().extension()
    }

    pub(crate) fn codec(self) -> &'static dyn ImageCodec {
        match self {
            OutputFormat::Png => &png::Png,
            OutputFormat::Webp => &webp::Webp,
        }
    }

    /// The codec of animations. Every format has one: see the test
    /// `every_format_has_animations` before adding a format that does not.
    pub(crate) fn animation_codec(self) -> &'static dyn AnimationCodec {
        self.codec()
            .animation()
            .expect("every output format has animations")
    }

    /// What to add to the message for an image over [`ImageCodec::max_side`].
    pub(crate) fn size_hint(self) -> String {
        let max_side = self.codec().max_side();
        if max_side < OutputFormat::Png.codec().max_side() {
            format!(" (at most {max_side} pixels per side); PNG has no such limit")
        } else {
            String::new()
        }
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
    /// make `export::plan` report an animated resource as an error, with a
    /// new code and a message that suggests `--single-frames`; then
    /// `animation_codec` can return an `Option`.
    #[test]
    fn every_format_has_animations() {
        for format in OutputFormat::ALL {
            assert!(format.codec().animation().is_some(), "{format:?}");
        }
    }
}
