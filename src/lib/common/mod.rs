// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The pixel-perfect Authors

//! The base layer: what the rest of the engine shares, with no knowledge of
//! worksheets, rendering or any file format.
//!
//! A module here depends only on other modules of `common`, never on the rest
//! of the crate, so that every other module can use it.
//!
//! - [`image`]: the pixel and the image, re-exported here;
//! - [`frames`]: the [`frames::FrameSequence`] contract between rendering and
//!   the codecs;
//! - [`math`]: exact integer arithmetic;
//! - [`error`]: message codes, diagnostics and loading errors;
//! - [`schema`]: the embedded JSON Schemas and structural validation.

pub mod error;
pub mod frames;
pub mod image;
pub mod math;
pub mod schema;

pub use image::{DEFAULT_MAX_IMAGE_SIZE, Image, Rgba, TRANSPARENT, canonical};
