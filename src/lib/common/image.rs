// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The pixel-perfect Authors

//! The pixel and the image.

/// An 8-bit RGBA color, with straight (not premultiplied) alpha.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Rgba(pub [u8; 4]);

/// Default bound on the memory of images, in bytes: 1 GiB of RGBA8 pixels.
/// It is the default of `--max-image-size` when rendering, and the most an
/// imported image may take once decoded.
pub const DEFAULT_MAX_IMAGE_SIZE: u64 = 1 << 30;

/// The fully transparent pixel. Every pixel with alpha 0 is stored as this.
pub const TRANSPARENT: Rgba = Rgba([0, 0, 0, 0]);

/// Returns `color`, or [`TRANSPARENT`] if its alpha is 0.
pub fn canonical(color: Rgba) -> Rgba {
    if color.0[3] == 0 { TRANSPARENT } else { color }
}

/// An RGBA8 image in row-major order. Fully transparent pixels are always
/// stored as [`TRANSPARENT`] (canonical transparency).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Image {
    width: u32,
    height: u32,
    pixels: Vec<Rgba>,
}

impl Image {
    /// Builds an image from row-major pixels, canonicalizing transparency.
    ///
    /// Panics if `pixels.len() != width * height`.
    pub fn new(width: u32, height: u32, mut pixels: Vec<Rgba>) -> Image {
        assert_eq!(
            pixels.len() as u64,
            u64::from(width) * u64::from(height),
            "pixel count does not match {width}x{height}"
        );
        for p in &mut pixels {
            *p = canonical(*p);
        }
        Image {
            width,
            height,
            pixels,
        }
    }

    /// Builds an image by calling `f(x, y)` for every pixel.
    pub fn from_fn(width: u32, height: u32, mut f: impl FnMut(u32, u32) -> Rgba) -> Image {
        let mut pixels = Vec::with_capacity(width as usize * height as usize);
        for y in 0..height {
            for x in 0..width {
                pixels.push(f(x, y));
            }
        }
        Image::new(width, height, pixels)
    }

    /// A fully transparent image.
    pub fn transparent(width: u32, height: u32) -> Image {
        Image::new(
            width,
            height,
            vec![TRANSPARENT; width as usize * height as usize],
        )
    }

    /// Mutable pixels, for compositing. Callers keep canonical transparency.
    pub(crate) fn pixels_mut(&mut self) -> &mut [Rgba] {
        &mut self.pixels
    }

    pub fn width(&self) -> u32 {
        self.width
    }

    pub fn height(&self) -> u32 {
        self.height
    }

    /// Pixels in row-major order.
    pub fn pixels(&self) -> &[Rgba] {
        &self.pixels
    }

    /// The pixel at `(x, y)`. Panics if out of bounds.
    pub fn get(&self, x: u32, y: u32) -> Rgba {
        assert!(
            x < self.width && y < self.height,
            "({x}, {y}) is outside the image"
        );
        self.pixels[y as usize * self.width as usize + x as usize]
    }

    /// Enlarges the image by `factor` in both directions (each pixel becomes a
    /// `factor` x `factor` block).
    pub fn upscale(&self, factor: u32) -> Image {
        if factor == 1 {
            return self.clone();
        }
        if self.width == 0 {
            // No rows to widen (and `chunks_exact(0)` panics): an empty
            // image of the enlarged height, as for any other size.
            return Image::transparent(0, self.height * factor);
        }
        // Row by row: widen one source row, then repeat it. The source is
        // already canonical, so the result is too.
        let f = factor as usize;
        let (w, h) = (self.width as usize, self.height as usize);
        let mut pixels = Vec::with_capacity(w * f * h * f);
        for row in self.pixels.chunks_exact(w) {
            let start = pixels.len();
            for &p in row {
                pixels.extend(std::iter::repeat_n(p, f));
            }
            for _ in 1..f {
                pixels.extend_from_within(start..start + w * f);
            }
        }
        Image {
            width: self.width * factor,
            height: self.height * factor,
            pixels,
        }
    }

    /// Like [`Image::upscale`], but lends `self` instead of copying it when
    /// `factor` is 1.
    pub fn upscaled(&self, factor: u32) -> std::borrow::Cow<'_, Image> {
        if factor == 1 {
            std::borrow::Cow::Borrowed(self)
        } else {
            std::borrow::Cow::Owned(self.upscale(factor))
        }
    }
}
