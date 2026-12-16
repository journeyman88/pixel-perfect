// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The pixel-perfect Authors

//! Writing a plan: rendering and encoding every output, then the manifest.
//!
//! Files are written in place, and a file that already has exactly the new
//! bytes is left untouched.

use std::path::Path;

use rayon::prelude::*;

use super::names::frame_name;
use super::plan::{Plan, PlannedOutput};
use super::{
    EntryKind, Fraction, Manifest, ManifestEntry, ManifestFrame, ManifestOptions, RenderError,
    RenderOptions,
};
use crate::common::Image;
use crate::common::frames::{FrameSequence, parallel_batch};
use crate::common::math::reduced;
use crate::render;
use crate::render::animate::Animation;
use crate::worksheet::semantic::ResolvedWorksheet;

/// The manifest entry of `output`. `frame_count` and `frames` are filled in
/// when the animation is encoded.
fn manifest_entry(output: &PlannedOutput) -> ManifestEntry {
    ManifestEntry {
        id: output.pointer.clone(),
        kind: output.kind,
        path: (output.kind != EntryKind::FrameCollection).then(|| output.path.clone()),
        width: output.width,
        height: output.height,
        frame_count: None,
        frames: None,
        loop_seconds: output.loop_seconds,
    }
}

/// Renders one planned output to its final image (after scaling).
pub fn image(ws: &ResolvedWorksheet, output: &PlannedOutput, scale: u32) -> Image {
    render::resource(ws, output.collection, &output.id).upscale(scale)
}

/// Builds the manifest of a plan. `frames` is filled in by [`write()`].
pub fn manifest(plan: &Plan, options: &RenderOptions) -> Manifest {
    let mut files: Vec<ManifestEntry> = plan.outputs.iter().map(manifest_entry).collect();
    files.sort_by(|a, b| a.id.cmp(&b.id));
    Manifest {
        options: ManifestOptions {
            format: options.format.extension(),
            scale: options.scale,
            safe_build: options.safe_build,
            single_frames: options.single_frames,
        },
        files,
    }
}

/// Renders a frame collection and writes one still image per frame under
/// its directory; returns the manifest frames in playback order.
fn write_frames(
    ws: &ResolvedWorksheet,
    output: &PlannedOutput,
    options: &RenderOptions,
    counts: &mut WriteCounts,
) -> Result<Vec<ManifestFrame>, RenderError> {
    let animation = Animation::new(ws, output.collection, &output.id)
        .expect("the export plan checked the time model");
    let frames = animation.exact_frames();
    // One color space for the whole collection, as in an animated file.
    let images: Vec<&Image> = frames.iter().map(|(image, _)| image).collect();
    let encode = options.format.encoder().stills(&images);
    let ext = options.format.extension();
    let mut out = Vec::with_capacity(frames.len());
    // Frames are encoded in parallel, batch by batch, and written in order.
    let indexed: Vec<(usize, &(Image, u64))> = frames.iter().enumerate().collect();
    for batch in indexed.chunks(parallel_batch()) {
        let encoded: Vec<Vec<u8>> = batch
            .par_iter()
            .map(|(_, (image, _))| encode(&image.upscale(options.scale)))
            .collect();
        for (&(index, (_, ticks)), bytes) in batch.iter().zip(encoded) {
            let path = format!("{}/{}.{ext}", output.path, frame_name(index, frames.len()));
            counts.add(write_file(&options.output_path.join(&path), &bytes)?);
            let (num, den) = reduced(*ticks, animation.clock);
            out.push(ManifestFrame {
                index,
                path,
                duration: Fraction { num, den },
            });
        }
    }
    Ok(out)
}

/// What [`write_file`] did with a file.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Written {
    /// The file was created or its content replaced.
    Changed,
    /// The file already had exactly these bytes and was left untouched.
    Unchanged,
}

/// Files written and left unchanged by a render.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(super) struct WriteCounts {
    pub(super) written: usize,
    pub(super) unchanged: usize,
}

impl WriteCounts {
    fn add(&mut self, outcome: Written) {
        match outcome {
            Written::Changed => self.written += 1,
            Written::Unchanged => self.unchanged += 1,
        }
    }
}

/// Writes `bytes` to `path` in place, creating its directories, unless the
/// file already has exactly these bytes: then it is left untouched, keeping
/// its modification time, so tools that reload changed files see only real
/// changes.
fn write_file(path: &Path, bytes: &[u8]) -> Result<Written, RenderError> {
    let io = |source| RenderError::Io {
        path: path.to_owned(),
        source,
    };
    let same_length = std::fs::metadata(path).is_ok_and(|m| m.len() == bytes.len() as u64);
    if same_length && std::fs::read(path).is_ok_and(|old| old == bytes) {
        return Ok(Written::Unchanged);
    }
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir).map_err(io)?;
    }
    std::fs::write(path, bytes).map_err(io)?;
    Ok(Written::Changed)
}

/// Writes every output of `plan`, then `manifest.json`.
pub fn write(
    ws: &ResolvedWorksheet,
    plan: &Plan,
    options: &RenderOptions,
) -> Result<Manifest, RenderError> {
    write_counted(ws, plan, options).map(|(manifest, _)| manifest)
}

pub(super) fn write_counted(
    ws: &ResolvedWorksheet,
    plan: &Plan,
    options: &RenderOptions,
) -> Result<(Manifest, WriteCounts), RenderError> {
    let mut counts = WriteCounts::default();
    let mut manifest = manifest(plan, options);
    for output in &plan.outputs {
        let entry = manifest
            .files
            .binary_search_by(|e| e.id.as_str().cmp(&output.pointer))
            .expect("every output has a manifest entry");
        let bytes = match output.kind {
            EntryKind::FrameCollection => {
                manifest.files[entry].frames =
                    Some(write_frames(ws, output, options, &mut counts)?);
                continue;
            }
            EntryKind::Animation => {
                let animation = Animation::new(ws, output.collection, &output.id)
                    .expect("the export plan checked the time model");
                let (bytes, frames) = options
                    .format
                    .animation_encoder()
                    .encode(&animation, options.scale)
                    .map_err(|source| RenderError::Encode {
                        pointer: output.pointer.clone(),
                        source,
                    })?;
                manifest.files[entry].frame_count = Some(frames);
                bytes
            }
            EntryKind::Static => {
                let image = image(ws, output, options.scale);
                options.format.encoder().still(&image)
            }
        };
        counts.add(write_file(&options.output_path.join(&output.path), &bytes)?);
    }
    counts.add(write_file(
        &options.output_path.join(super::manifest::FILE_NAME),
        manifest.to_json().as_bytes(),
    )?);
    Ok((manifest, counts))
}
