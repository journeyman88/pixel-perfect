// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The pixel-perfect Authors

//! Deterministic lossless WebP encoding, still and animated, in pure Rust.
//!
//! `image-webp` encodes each image to a `VP8L` bitstream; the RIFF container
//! around it (simple for stills, `VP8X` + `ANIM` + `ANMF` for animations) is
//! written here, so the file layout does not depend on the crate.

use image_webp::{ColorType, EncoderParams, WebPEncoder};
use rayon::prelude::*;

use crate::codec::delta::{self, Rect};
use crate::codec::{AnimationEncoder, EncodeError, ImageEncoder, SharedEncoder};
use crate::common::Image;
use crate::common::error::Code;
use crate::common::frames::{FrameSequence, segments};

/// Largest width or height a `VP8L` bitstream can store (14 bits).
pub const MAX_SIDE: u32 = 16384;

/// Longest duration of one `ANMF` frame, in milliseconds (24 bits).
pub const MAX_DURATION_MS: u128 = 0xff_ffff;

/// Most frames written in one animation. The container stores no frame
/// count, so this is the bound shared with APNG, not a WebP limit: the RIFF
/// size limit is checked while encoding.
pub const MAX_FRAMES: usize = (1 << 31) - 1;

/// Lossless WebP, still and animated.
pub(crate) struct Webp;

impl ImageEncoder for Webp {
    fn extension(&self) -> &'static str {
        "webp"
    }

    fn label(&self) -> &'static str {
        "WebP"
    }

    fn max_side(&self) -> u64 {
        MAX_SIDE.into()
    }

    /// Every file is true color, so there is no color space to share.
    fn stills(&self, _: &[&Image]) -> SharedEncoder {
        Box::new(still)
    }

    fn animation(&self) -> Option<&dyn AnimationEncoder> {
        Some(self)
    }
}

impl AnimationEncoder for Webp {
    fn max_frames(&self) -> usize {
        MAX_FRAMES
    }

    /// The frames stay within the maximum once the long ones are split.
    fn check(&self, seq: &dyn FrameSequence, ticks: &[u64]) -> Result<(), (Code, String)> {
        let bound = ms_frame_bound(seq, ticks, MAX_DURATION_MS);
        if bound <= MAX_FRAMES as u128 {
            return Ok(());
        }
        Err((
            Code::AnimationTooManyFrames,
            format!(
                "the animation may need up to {bound} WebP frames, more than the {MAX_FRAMES} maximum (frames longer than {MAX_DURATION_MS} ms are split)"
            ),
        ))
    }

    fn encode(&self, seq: &dyn FrameSequence, scale: u32) -> Result<(Vec<u8>, usize), EncodeError> {
        let frames = ms_frames(seq);
        let frames: Vec<WebpFrame> = frames
            .iter()
            .map(|(image, duration_ms)| WebpFrame {
                image,
                duration_ms: *duration_ms,
            })
            .collect();
        animated_scaled(&frames, scale)
    }
}

/// `ticks / clock` seconds in milliseconds, rounded to the nearest, halves up.
/// `u128`, because a `u64` tick count in milliseconds can exceed `u64`.
fn round_ms(ticks: u64, clock: u64) -> u128 {
    let (t, c) = (u128::from(ticks), u128::from(clock));
    (2 * 1000 * t + c) / (2 * c)
}

/// WebP frame durations in milliseconds for frames ending at the sorted ticks
/// `ends` of a clock of `clock` ticks per second; the first frame starts at 0.
/// Each end is rounded to the nearest millisecond and durations are the
/// differences, so rounding errors never accumulate. Durations may be 0.
pub fn ms_durations(ends: &[u64], clock: u64) -> Vec<u128> {
    let mut previous = 0;
    ends.iter()
        .map(|&end| {
            let ms = round_ms(end, clock);
            let duration = ms - previous;
            previous = ms;
            duration
        })
        .collect()
}

/// The durations in milliseconds of the segments of `seq` starting at its
/// change ticks `ticks` (see [`ms_durations`]).
fn segment_ms(seq: &dyn FrameSequence, ticks: &[u64]) -> Vec<u128> {
    let ends: Vec<u64> = segments(ticks, seq.loop_len())
        .map(|(start, len)| start + len)
        .collect();
    ms_durations(&ends, seq.clock())
}

/// The frames of one loop of `seq` with their WebP durations in milliseconds
/// (see [`ms_durations`]): segments of 0 ms are skipped without being
/// rendered, then consecutive identical frames are merged. Durations may
/// exceed what one WebP frame can hold; the encoder splits them.
///
/// Panics if `seq` has more than [`MAX_FRAMES`] change ticks: the export plan
/// rejects it first.
pub fn ms_frames(seq: &dyn FrameSequence) -> Vec<(Image, u128)> {
    let ticks = seq
        .change_ticks(MAX_FRAMES)
        .expect("the export plan bounds the frame count");
    let segments: Vec<(u64, u128)> = ticks.iter().copied().zip(segment_ms(seq, &ticks)).collect();
    seq.render_segments(&segments, &|a, b| Some(a + b))
}

/// Upper bound of the WebP frames written for the change ticks `ticks` of
/// `seq`, counting every non-zero segment split into parts of at most
/// `max_ms`. Merging only lowers the count.
pub fn ms_frame_bound(seq: &dyn FrameSequence, ticks: &[u64], max_ms: u128) -> u128 {
    segment_ms(seq, ticks)
        .into_iter()
        .map(|d| d.div_ceil(max_ms))
        .sum()
}

/// `VP8X` flag: the file contains an animation.
const ANIMATION_FLAG: u8 = 1 << 1;
/// `VP8X` flag: some pixel has alpha below 255.
const ALPHA_FLAG: u8 = 1 << 4;
/// `ANMF` flag: do not blend with the previous canvas (disposal bit 0 = none).
const NO_BLEND_FLAG: u8 = 1 << 1;

/// One animation frame: the image and how long it is shown, in milliseconds.
/// The duration may exceed [`MAX_DURATION_MS`]; [`animated`] splits it.
#[derive(Debug, Clone, Copy)]
pub struct WebpFrame<'a> {
    pub image: &'a Image,
    pub duration_ms: u128,
}

fn too_large() -> EncodeError {
    EncodeError(
        "the WebP file would exceed 4 GiB, the largest size its RIFF container can hold".into(),
    )
}

/// True if some pixel of `image` has alpha below 255.
fn has_alpha(image: &Image) -> bool {
    image.pixels().iter().any(|p| p.0[3] < 255)
}

/// The `VP8L` bitstream of `image`, with fixed parameters. With `alpha` it is
/// encoded as RGBA8 and its header says alpha is used; without, as RGB8 (every
/// pixel must be opaque). Decoders such as libwebp reject a `VP8L` frame that
/// uses alpha when the `VP8X` alpha flag is off, so the two must agree.
///
/// Panics if a side is 0 or over [`MAX_SIDE`]; the export plan rejects those.
fn vp8l(image: &Image, alpha: bool) -> Vec<u8> {
    let (data, color): (Vec<u8>, ColorType) = if alpha {
        let data = image.pixels().iter().flat_map(|p| p.0).collect();
        (data, ColorType::Rgba8)
    } else {
        debug_assert!(!has_alpha(image));
        let data = image
            .pixels()
            .iter()
            .flat_map(|p| [p.0[0], p.0[1], p.0[2]])
            .collect();
        (data, ColorType::Rgb8)
    };
    // Set every parameter explicitly, so a new default in `image-webp` shows up
    // as a code change, not as a silent change of the output.
    let mut params = EncoderParams::default();
    params.use_predictor_transform = true;
    let mut file = Vec::new();
    let mut encoder = WebPEncoder::new(&mut file);
    encoder.set_params(params);
    encoder
        .encode(&data, image.width(), image.height(), color)
        .expect("the export plan checked the WebP size limit");
    // Without metadata, `image-webp` writes the simple format:
    // RIFF <size> WEBP VP8L <size> <bitstream> [padding].
    assert_eq!(&file[0..4], b"RIFF");
    assert_eq!(&file[8..16], b"WEBPVP8L");
    let len = u32::from_le_bytes(file[16..20].try_into().unwrap()) as usize;
    assert_eq!(20 + len + len % 2, file.len(), "a single VP8L chunk");
    file[20..20 + len].to_vec()
}

/// Appends a RIFF chunk: FourCC, little-endian size, payload, even padding.
fn chunk(out: &mut Vec<u8>, fourcc: &[u8; 4], payload: &[u8]) {
    out.extend_from_slice(fourcc);
    out.extend_from_slice(&(payload.len() as u32).to_le_bytes());
    out.extend_from_slice(payload);
    if payload.len() % 2 == 1 {
        out.push(0);
    }
}

/// Size of a chunk with this payload length, header and padding included.
fn chunk_len(payload: usize) -> u64 {
    8 + payload as u64 + payload as u64 % 2
}

/// A little-endian 24-bit field. Panics if `value` does not fit.
fn u24(value: u32) -> [u8; 3] {
    assert!(value <= 0xff_ffff, "{value} does not fit 24 bits");
    let [a, b, c, _] = value.to_le_bytes();
    [a, b, c]
}

/// Wraps chunks into a RIFF WEBP file.
fn riff(body: Vec<u8>) -> Result<Vec<u8>, EncodeError> {
    let size = u32::try_from(body.len() + 4).map_err(|_| too_large())?;
    let mut out = Vec::with_capacity(body.len() + 12);
    out.extend_from_slice(b"RIFF");
    out.extend_from_slice(&size.to_le_bytes());
    out.extend_from_slice(b"WEBP");
    out.extend(body);
    Ok(out)
}

/// Encodes a still image as a simple lossless WebP: `RIFF`, `WEBP`, one `VP8L`
/// chunk, using alpha only if some pixel has alpha below 255. Same image, same
/// bytes.
pub fn still(image: &Image) -> Vec<u8> {
    let mut body = Vec::new();
    chunk(&mut body, b"VP8L", &vp8l(image, has_alpha(image)));
    riff(body).expect("one image of at most 16384x16384 fits the RIFF size")
}

/// The durations of the `ANMF` frames written for one frame of `duration_ms`:
/// parts of [`MAX_DURATION_MS`], then the remainder if any.
pub fn split_duration(duration_ms: u128) -> impl Iterator<Item = u32> {
    let full = duration_ms / MAX_DURATION_MS;
    let rest = duration_ms % MAX_DURATION_MS;
    let full = std::iter::repeat_n(MAX_DURATION_MS as u32, full as usize);
    full.chain((rest != 0).then_some(rest as u32))
}

/// Encodes an animation as an animated lossless WebP: `VP8X` (animation flag,
/// alpha flag if some pixel of some frame has alpha below 255; every `VP8L`
/// then uses alpha, otherwise none does), `ANIM` (transparent
/// background, infinite loop), then one `ANMF` per frame that does not blend
/// and does not dispose: the first covers the canvas, each later one only the
/// area that changed (extended to even offsets; 1x1 at (0, 0) when nothing
/// changed), so the canvas always equals the current frame.
/// Frames longer than [`MAX_DURATION_MS`] are written as several identical
/// frames. Returns the bytes and the number of `ANMF` chunks.
///
/// Panics if `frames` is empty, the images differ in size or a duration is 0.
pub fn animated(frames: &[WebpFrame]) -> Result<(Vec<u8>, usize), EncodeError> {
    animated_scaled(frames, 1)
}

/// Like [`animated`] for frames given before `--scale`: the file shows them
/// upscaled by `scale`, and is the same as [`animated`] of the upscaled
/// frames. Each frame is upscaled only inside its own encoding job.
pub fn animated_scaled(frames: &[WebpFrame], scale: u32) -> Result<(Vec<u8>, usize), EncodeError> {
    assert!(scale > 0, "scale is at least 1");
    let first = frames
        .first()
        .expect("an animation has at least one frame")
        .image;
    let (width, height) = (first.width(), first.height());
    // Upscaling adds no colors, so no alpha either.
    let alpha = frames.par_iter().any(|f| has_alpha(f.image));

    let mut body = Vec::new();
    let mut vp8x = vec![ANIMATION_FLAG | if alpha { ALPHA_FLAG } else { 0 }, 0, 0, 0];
    vp8x.extend(u24(width * scale - 1));
    vp8x.extend(u24(height * scale - 1));
    chunk(&mut body, b"VP8X", &vp8x);
    // Background color (B, G, R, A) and loop count 0 (forever).
    chunk(&mut body, b"ANIM", &[0, 0, 0, 0, 0, 0]);

    for frame in frames {
        assert_eq!(
            (frame.image.width(), frame.image.height()),
            (width, height),
            "every frame has the canvas size"
        );
        assert!(
            frame.duration_ms > 0,
            "zero-length frames are dropped earlier"
        );
    }
    // The first part of each frame shows the new frame: its changed area,
    // encoded as VP8L. It depends only on the frame and the previous one, so
    // every frame is encoded in parallel; the container is then assembled in
    // order, so the file is the same as when encoding one frame at a time.
    // The bitstreams are compressed, so keeping them all costs little memory.
    let firsts: Vec<(Rect, Vec<u8>)> = (0..frames.len())
        .into_par_iter()
        .map(|i| {
            // This job upscales the two frames it compares.
            let image = frames[i].image.upscaled(scale);
            let rect = match i {
                0 => Rect::full(&image),
                _ => delta::align_even(
                    delta::changed_rect(&frames[i - 1].image.upscaled(scale), &image)
                        .unwrap_or(Rect::UNCHANGED),
                ),
            };
            (rect, vp8l(&delta::crop(&image, rect), alpha))
        })
        .collect();

    let mut count = 0;
    for (frame, (first_rect, first)) in frames.iter().zip(firsts) {
        // The parts of a split duration after the first change nothing.
        let mut repeat: Option<Vec<u8>> = None;
        for (part, duration) in split_duration(frame.duration_ms).enumerate() {
            let (rect, bitstream) = if part == 0 {
                (first_rect, &first)
            } else {
                // The 1x1 area at (0, 0) is the same pixel before and after
                // upscaling, so the frame as given is enough.
                let unchanged = repeat
                    .get_or_insert_with(|| vp8l(&delta::crop(frame.image, Rect::UNCHANGED), alpha));
                (Rect::UNCHANGED, &*unchanged)
            };
            let frame_len = chunk_len(16 + chunk_len(bitstream.len()) as usize);
            if body.len() as u64 + frame_len + 4 > u64::from(u32::MAX) {
                return Err(too_large());
            }
            let mut payload = Vec::with_capacity(16 + bitstream.len() + 9);
            payload.extend(u24(rect.x / 2));
            payload.extend(u24(rect.y / 2));
            payload.extend(u24(rect.width - 1));
            payload.extend(u24(rect.height - 1));
            payload.extend(u24(duration));
            payload.push(NO_BLEND_FLAG);
            chunk(&mut payload, b"VP8L", bitstream);
            chunk(&mut body, b"ANMF", &payload);
            count += 1;
        }
    }
    Ok((riff(body)?, count))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn thirds_of_a_second() {
        assert_eq!(ms_durations(&[1, 2, 3], 3), [333, 334, 333]);
    }
    #[test]
    fn whole_millisecond_loop_sums_exactly() {
        // 45 frame-units at 30 fps: 1.5 s.
        let ends: Vec<u64> = (1..=45).collect();
        let durations = ms_durations(&ends, 30);
        assert_eq!(durations.iter().sum::<u128>(), 1500);
        assert!(durations.iter().all(|&d| d == 33 || d == 34));
    }
    #[test]
    fn half_millisecond_rounds_up() {
        // 1/2000 s = 0.5 ms, 3/2000 s = 1.5 ms.
        assert_eq!(ms_durations(&[1, 3], 2000), [1, 1]);
    }
    #[test]
    fn sub_millisecond_segment_is_zero() {
        // fps 100 and 99 on a 9900 ticks-per-second clock: 1/100 s = 99 ticks,
        // 1/99 s = 100 ticks. Both round to 10 ms.
        assert_eq!(ms_durations(&[99, 100], 9900), [10, 0]);
    }
    #[test]
    fn huge_tick_counts_do_not_overflow() {
        assert_eq!(ms_durations(&[u64::MAX], 1), [u128::from(u64::MAX) * 1000]);
    }

    #[test]
    fn long_durations_split_into_full_parts_and_a_rest() {
        // 20000 s.
        let parts: Vec<u32> = split_duration(20_000_000).collect();
        assert_eq!(parts, [16_777_215, 3_222_785]);
        let parts: Vec<u32> = split_duration(2 * MAX_DURATION_MS).collect();
        assert_eq!(parts, [16_777_215, 16_777_215]);
        let parts: Vec<u32> = split_duration(40).collect();
        assert_eq!(parts, [40]);
    }

    #[test]
    fn odd_chunks_are_padded() {
        let mut out = Vec::new();
        chunk(&mut out, b"TEST", &[1, 2, 3]);
        assert_eq!(out, b"TEST\x03\x00\x00\x00\x01\x02\x03\x00");
        assert_eq!(chunk_len(3), 12);
    }
}
