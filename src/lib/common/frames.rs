// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The pixel-perfect Authors

//! The [`FrameSequence`] contract between who renders animations and who
//! writes them, and what both sides share about frames.

use super::image::Image;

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
