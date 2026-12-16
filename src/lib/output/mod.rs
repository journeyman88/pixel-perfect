// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The pixel-perfect Authors

//! Output: export planning, file naming and writing, the manifest, and
//! cleaning an output directory.
//!
//! Rendering runs in two phases: [`plan()`] decides every output and collects
//! all errors without touching the disk; [`write()`] renders and writes only a
//! clean plan, so an invalid request never leaves a half-written output.
//! [`render_report`] runs both, then deletes what the previous render left
//! behind when `--clean` asks for it ([`cleanup`]).

pub mod cleanup;
pub mod manifest;
mod names;
mod plan;
mod write;

use std::path::PathBuf;

use crate::codec::EncodeError;
use crate::common::error::{Code, Diagnostic};
use crate::worksheet::semantic::ResolvedWorksheet;
use cleanup::{Removal, RemoveFailure};
use manifest::Problem;

pub use crate::codec::OutputFormat;
pub use manifest::{EntryKind, Fraction, Manifest, ManifestEntry, ManifestFrame, ManifestOptions};
pub use names::{file_name_problem, frame_name, id_hash};
pub use plan::{Notice, Plan, PlannedOutput, plan};
pub use write::{image, manifest, write};

const UNITS: [(&str, u64); 4] = [
    ("TiB", 1 << 40),
    ("GiB", 1 << 30),
    ("MiB", 1 << 20),
    ("KiB", 1 << 10),
];

/// Parses a `--max-image-size` value: a positive number of bytes, optionally
/// followed by `KiB`, `MiB`, `GiB` or `TiB` (any case), or `none` (no limit).
pub fn parse_size(text: &str) -> Result<Option<u64>, String> {
    if text.eq_ignore_ascii_case("none") {
        return Ok(None);
    }
    let lower = text.to_ascii_lowercase();
    let (digits, factor) = UNITS
        .iter()
        .find_map(|(unit, factor)| {
            lower
                .strip_suffix(&unit.to_ascii_lowercase())
                .map(|d| (d, *factor))
        })
        .unwrap_or((&lower, 1));
    if digits.is_empty() || !digits.bytes().all(|b| b.is_ascii_digit()) {
        let decimal = ["kb", "mb", "gb", "tb"].iter().any(|u| {
            lower
                .strip_suffix(u)
                .is_some_and(|d| !d.is_empty() && d.bytes().all(|b| b.is_ascii_digit()))
        });
        return Err(if decimal {
            format!("{text:?}: use binary units (KiB, MiB, GiB, TiB)")
        } else {
            format!(
                "{text:?}: expected a number of bytes, optionally with KiB, MiB, GiB or TiB, or \"none\""
            )
        });
    }
    let n: u64 = digits
        .parse()
        .map_err(|_| format!("{text:?} is too large"))?;
    if n == 0 {
        return Err("the size must be greater than 0".to_owned());
    }
    n.checked_mul(factor)
        .map(Some)
        .ok_or_else(|| format!("{text:?} is too large"))
}

/// A byte count in the largest binary unit that keeps it at least 1, e.g.
/// `1 GiB` or `1.49 GiB`.
pub fn human_size(bytes: u128) -> String {
    for (unit, factor) in UNITS {
        let factor = u128::from(factor);
        if bytes >= factor {
            return if bytes.is_multiple_of(factor) {
                format!("{} {unit}", bytes / factor)
            } else {
                format!("{:.2} {unit}", bytes as f64 / factor as f64)
            };
        }
    }
    format!("{bytes} B")
}

/// Options of a render.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RenderOptions {
    pub output_path: PathBuf,
    pub format: OutputFormat,
    /// Integer upscale factor, 1 to 64.
    pub scale: u32,
    /// Name files by the hash of their id instead of the id.
    pub safe_build: bool,
    /// Write animated resources as one still image per frame.
    pub single_frames: bool,
    /// Largest image, in bytes of RGBA8, the engine may build; `None` for no
    /// limit. See [`crate::common::DEFAULT_MAX_IMAGE_SIZE`].
    pub max_image_size: Option<u64>,
    /// Export pointers to render instead of the worksheet's `exports`
    /// (`--id`). A pointer given twice counts once.
    pub ids: Option<Vec<String>>,
    /// After the render, delete the files the previous manifest lists and
    /// the new one does not (`--clean`).
    pub clean: bool,
}

/// Why a render failed.
#[derive(Debug, thiserror::Error)]
pub enum RenderError {
    /// The export request is invalid; nothing was written.
    #[error("{} error(s) in export plan", .0.len())]
    Plan(Vec<Diagnostic>),
    /// Encoding an output failed after the plan accepted it.
    #[error("{pointer}: {source}")]
    Encode {
        pointer: String,
        #[source]
        source: EncodeError,
    },
    /// Writing failed.
    #[error("{}: cannot write: {source}", path.display())]
    Io {
        path: PathBuf,
        #[source]
        source: std::io::Error,
    },
}

impl RenderError {
    /// The code of the problem; a rejected plan reports each diagnostic with
    /// its own code, and this is the code of the first one.
    pub fn code(&self) -> Code {
        match self {
            RenderError::Plan(diagnostics) => {
                diagnostics.first().map_or(Code::ModelMismatch, |d| d.code)
            }
            RenderError::Encode { .. } => Code::OutputEncode,
            RenderError::Io { .. } => Code::OutputWrite,
        }
    }
}

/// The result of a render, with how many files it wrote.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RenderReport {
    pub plan: Plan,
    pub manifest: Manifest,
    /// Files created or whose content changed, `manifest.json` included.
    pub written: usize,
    /// Files that already had exactly the new content and were left untouched.
    pub unchanged: usize,
    /// Why `--clean` did not clean, if it could not.
    pub clean_skipped: Option<CleanSkipped>,
    /// Deleted by `--clean`: files sorted by path, then the directories they
    /// left empty, deepest first.
    pub removed: Vec<PathBuf>,
    /// What `--clean` could not delete.
    pub remove_failures: Vec<RemoveFailure>,
}

/// Why a render with `--clean` deleted nothing: it has no usable list of the
/// files of the previous render.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CleanSkipped {
    /// The output path has no manifest.
    NoManifest,
    /// The manifest cannot be used.
    InvalidManifest(Problem),
}

/// Plans and writes a render.
pub fn render(
    ws: &ResolvedWorksheet,
    options: &RenderOptions,
) -> Result<(Plan, Manifest), RenderError> {
    render_report(ws, options).map(|r| (r.plan, r.manifest))
}

/// Plans and writes a render, then cleans up after the previous one if
/// asked to, reporting what was written and deleted.
pub fn render_report(
    ws: &ResolvedWorksheet,
    options: &RenderOptions,
) -> Result<RenderReport, RenderError> {
    let plan = plan(ws, options).map_err(RenderError::Plan)?;
    // Read before writing: the new manifest replaces the previous one.
    let (previous, clean_skipped) =
        match options.clean.then(|| manifest::read(&options.output_path)) {
            None => (None, None),
            Some(Ok(Some(paths))) => (Some(paths), None),
            Some(Ok(None)) => (None, Some(CleanSkipped::NoManifest)),
            Some(Err(problem)) => (None, Some(CleanSkipped::InvalidManifest(problem))),
        };
    let (manifest, counts) = write::write_counted(ws, &plan, options)?;
    let Removal { removed, failures } = previous.map_or_else(Removal::default, |previous| {
        let current = manifest.paths();
        let stale = previous
            .iter()
            .filter(|p| !current.contains(p) && !p.eq_ignore_ascii_case(manifest::FILE_NAME));
        cleanup::remove(&options.output_path, stale.map(PathBuf::from))
    });
    Ok(RenderReport {
        plan,
        manifest,
        written: counts.written,
        unchanged: counts.unchanged,
        clean_skipped,
        removed,
        remove_failures: failures,
    })
}
