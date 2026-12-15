// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The pixel-perfect Authors

//! What rendering and the codecs share: the pixel, the image and the
//! [`FrameSequence`] contract between who renders animations and who writes
//! them.
//!
//! Nothing here knows about worksheets (how a color is written in one is
//! [`crate::model`]'s business) or about a particular file format.

/// An 8-bit RGBA color, with straight (not premultiplied) alpha.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Rgba(pub [u8; 4]);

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
        Image::from_fn(self.width * factor, self.height * factor, |x, y| {
            self.get(x / factor, y / factor)
        })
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

/// Greatest common divisor.
pub fn gcd(mut a: u128, mut b: u128) -> u128 {
    while b != 0 {
        (a, b) = (b, a % b);
    }
    a
}

/// `ticks / clock` reduced to lowest terms, as `(numerator, denominator)`.
pub fn reduced(ticks: u64, clock: u64) -> (u64, u64) {
    let g = gcd(u128::from(ticks), u128::from(clock)) as u64;
    (ticks / g, clock / g)
}

/// How many frames are prepared in parallel before being consumed in order:
/// one per worker thread. Working in batches keeps the extra memory to a few
/// frames, instead of every frame of an animation at once; larger batches
/// were measured to add memory without saving time.
pub(crate) fn parallel_batch() -> usize {
    rayon::current_num_threads().max(1)
}

/// More change ticks than the caller allows.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Exceeded;

/// `(start, length)` of each segment between consecutive change ticks
/// `ticks` of a loop of `loop_len` ticks.
pub fn segments(ticks: &[u64], loop_len: u64) -> impl Iterator<Item = (u64, u64)> + '_ {
    ticks.iter().enumerate().map(move |(i, &t)| {
        let next = ticks.get(i + 1).copied().unwrap_or(loop_len);
        (t, next - t)
    })
}

/// An animation as the codecs see it: one loop on an integer clock, whose
/// image can only change at its change ticks.
///
/// Time is counted in ticks of [`Self::clock`] per second. Each format turns
/// ticks into its own unit and decides which frames to merge, through
/// [`Self::render_segments`].
pub trait FrameSequence: Sync {
    /// Width of every frame, before `--scale`.
    fn width(&self) -> u32;

    /// Height of every frame, before `--scale`.
    fn height(&self) -> u32;

    /// Ticks per second.
    fn clock(&self) -> u64;

    /// Ticks in one loop.
    fn loop_len(&self) -> u64;

    /// The distinct `fps` values the clock comes from, ascending, for messages.
    fn rates(&self) -> &[u32];

    /// Sorted ticks in `[0, loop_len)` at which a new frame may start. Fails
    /// as soon as there are more than `limit`.
    fn change_ticks(&self, limit: usize) -> Result<Vec<u64>, Exceeded>;

    /// Renders the frame starting at each tick of `segments`, given as
    /// `(tick, duration)` in any unit. Segments of duration 0 are skipped
    /// without being rendered. A frame identical to the previous one is
    /// merged into it when `merge` returns the merged duration.
    fn render_segments(
        &self,
        segments: &[(u64, u128)],
        merge: &dyn Fn(u128, u128) -> Option<u128>,
    ) -> Vec<(Image, u128)>;

    /// The distinct frames of one loop with their exact durations in ticks:
    /// consecutive identical frames are always merged, with no bound on the
    /// merged duration. The durations add up to [`Self::loop_len`].
    ///
    /// Panics if the change ticks do not fit in memory: the export plan
    /// bounds them first.
    fn exact_frames(&self) -> Vec<(Image, u64)> {
        let ticks = self
            .change_ticks(usize::MAX)
            .expect("the export plan bounds the frame count");
        let segments: Vec<(u64, u128)> = segments(&ticks, self.loop_len())
            .map(|(tick, len)| (tick, u128::from(len)))
            .collect();
        self.render_segments(&segments, &|a, b| Some(a + b))
            .into_iter()
            // At most `loop_len`, a `u64`.
            .map(|(image, ticks)| (image, ticks as u64))
            .collect()
    }
}
