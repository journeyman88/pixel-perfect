// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The pixel-perfect Authors

//! The transform operations of sprites, panel elements and frames.

use crate::common::Image;
use crate::worksheet::model::{Axis, Rotation, Transform};

/// Applies one transform. Bounds of `crop` are validated when the worksheet is
/// loaded; an out-of-bounds crop here is a bug and panics.
pub fn apply(image: &Image, transform: &Transform) -> Image {
    let (w, h) = (image.width(), image.height());
    match *transform {
        Transform::Flip { axis: Axis::X } => Image::from_fn(w, h, |x, y| image.get(w - 1 - x, y)),
        Transform::Flip { axis: Axis::Y } => Image::from_fn(w, h, |x, y| image.get(x, h - 1 - y)),
        Transform::Rotate {
            degrees: Rotation::Deg90,
        } => Image::from_fn(h, w, |x, y| image.get(y, h - 1 - x)),
        Transform::Rotate {
            degrees: Rotation::Deg180,
        } => Image::from_fn(w, h, |x, y| image.get(w - 1 - x, h - 1 - y)),
        Transform::Rotate {
            degrees: Rotation::Deg270,
        } => Image::from_fn(h, w, |x, y| image.get(w - 1 - y, x)),
        Transform::Scale { width, height } => Image::from_fn(width, height, |x, y| {
            let sx = u64::from(x) * u64::from(w) / u64::from(width);
            let sy = u64::from(y) * u64::from(h) / u64::from(height);
            image.get(sx as u32, sy as u32)
        }),
        Transform::Crop {
            area: [cx, cy, cw, ch],
        } => {
            assert!(
                u64::from(cx) + u64::from(cw) <= u64::from(w)
                    && u64::from(cy) + u64::from(ch) <= u64::from(h),
                "crop area [{cx}, {cy}, {cw}, {ch}] outside {w}x{h} image"
            );
            Image::from_fn(cw, ch, |x, y| image.get(cx + x, cy + y))
        }
        Transform::Tile { width, height } => {
            Image::from_fn(width, height, |x, y| image.get(x % w, y % h))
        }
    }
}

/// Size of the image produced by `transform` from an image of `size`,
/// without building it. A `crop` gives its area size (bounds are validated
/// when the worksheet is loaded).
pub fn output_size(size: (u32, u32), transform: &Transform) -> (u32, u32) {
    match *transform {
        Transform::Flip { .. }
        | Transform::Rotate {
            degrees: Rotation::Deg180,
        } => size,
        Transform::Rotate { .. } => (size.1, size.0),
        Transform::Scale { width, height } | Transform::Tile { width, height } => (width, height),
        Transform::Crop { area: [_, _, w, h] } => (w, h),
    }
}

/// Applies `transforms` in array order.
pub fn apply_all(image: &Image, transforms: &[Transform]) -> Image {
    // The first transform reads `image` directly: copying it first would
    // only be thrown away.
    match transforms.split_first() {
        None => image.clone(),
        Some((first, rest)) => rest
            .iter()
            .fold(apply(image, first), |img, t| apply(&img, t)),
    }
}
