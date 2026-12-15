// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The pixel-perfect Authors

//! `manifest.json`: its types, its serialization, and reading it back.
//!
//! This is the only module that knows the format. Rendering builds a
//! [`Manifest`] and writes its [`Manifest::to_json`]; cleaning an output
//! directory needs only the files a manifest lists, its [`Paths`], taken
//! from a fresh [`Manifest`] or from the file on disk with [`read`]. An
//! existing manifest is untrusted input: [`read`] accepts it only if it is
//! valid against `schema/manifest.schema.json` and no path leaves its
//! directory.

use std::collections::HashSet;
use std::io;
use std::path::Path;

use serde::Serialize;
use serde_json::Value;

use crate::common::schema;

/// Name of the manifest, directly under the output path.
pub const FILE_NAME: &str = "manifest.json";

/// An exact number of seconds, reduced to lowest terms.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct Fraction {
    pub num: u64,
    pub den: u64,
}

/// The `manifest.json` written next to the outputs, as defined by
/// `schema/manifest.schema.json`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Manifest {
    pub options: ManifestOptions,
    /// One entry per exported resource, sorted by `id`.
    pub files: Vec<ManifestEntry>,
}

impl Manifest {
    /// The entry of the resource with export pointer `id`.
    pub fn entry(&self, id: &str) -> Option<&ManifestEntry> {
        let i = self
            .files
            .binary_search_by(|e| e.id.as_str().cmp(id))
            .ok()?;
        Some(&self.files[i])
    }

    /// The exact text of `manifest.json`.
    pub fn to_json(&self) -> String {
        let mut json = serde_json::to_string_pretty(self).expect("manifest serializes");
        json.push('\n');
        json
    }

    /// Every file the manifest lists.
    pub fn paths(&self) -> Paths {
        self.files
            .iter()
            .flat_map(|entry| {
                let frames = entry.frames.iter().flatten().map(|f| f.path.clone());
                entry.path.clone().into_iter().chain(frames)
            })
            .collect()
    }
}

/// The command-line options a render was made with.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ManifestOptions {
    pub format: &'static str,
    pub scale: u32,
    pub safe_build: bool,
    pub single_frames: bool,
}

/// How a resource is written.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum EntryKind {
    /// A single still image.
    Static,
    /// A single animated image.
    Animation,
    /// One still image per frame (`--single-frames`).
    FrameCollection,
}

/// Fields are serialized in declaration order.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ManifestEntry {
    /// Export pointer, e.g. `/sprites/hero`.
    pub id: String,
    pub kind: EntryKind,
    /// The file; `None` for a frame collection.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub path: Option<String>,
    pub width: u32,
    pub height: u32,
    /// Frames written, for an animation.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub frame_count: Option<usize>,
    /// The frame files in playback order, for a frame collection.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub frames: Option<Vec<ManifestFrame>>,
    /// Loop length in seconds, for animated resources.
    #[serde(rename = "loop", skip_serializing_if = "Option::is_none")]
    pub loop_seconds: Option<Fraction>,
}

/// One frame of a frame collection.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ManifestFrame {
    pub index: usize,
    pub path: String,
    /// How long the frame is shown, in seconds.
    pub duration: Fraction,
}

/// The files a manifest lists, relative to its directory, with `/`
/// separators.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Paths {
    list: Vec<String>,
    lowercase: HashSet<String>,
}

impl Paths {
    /// The paths, in manifest order.
    pub fn iter(&self) -> impl Iterator<Item = &str> {
        self.list.iter().map(String::as_str)
    }

    /// Whether `path` is listed, ignoring letter case: on a case-insensitive
    /// file system, paths that differ only by case are the same file.
    pub fn contains(&self, path: &str) -> bool {
        self.lowercase.contains(&path.to_lowercase())
    }
}

impl FromIterator<String> for Paths {
    fn from_iter<I: IntoIterator<Item = String>>(paths: I) -> Self {
        let list: Vec<String> = paths.into_iter().collect();
        let lowercase = list.iter().map(|p| p.to_lowercase()).collect();
        Paths { list, lowercase }
    }
}

/// Why an existing manifest cannot be used.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum Problem {
    /// The file exists but cannot be read.
    #[error("cannot read file: {0}")]
    Unreadable(String),
    /// The file is not a valid manifest.
    #[error("{message}")]
    Invalid {
        message: String,
        /// JSON Pointer of the node at fault, when there is one.
        pointer: Option<String>,
    },
}

/// Reads the manifest of the output directory `dir` and returns the files it
/// lists, or `None` if there is no manifest.
pub fn read(dir: &Path) -> Result<Option<Paths>, Problem> {
    let bytes = match std::fs::read(dir.join(FILE_NAME)) {
        Ok(bytes) => bytes,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(Problem::Unreadable(e.to_string())),
    };
    let value: Value = serde_json::from_slice(&bytes).map_err(|e| Problem::Invalid {
        message: format!("invalid JSON: {e}"),
        pointer: None,
    })?;
    if let Some((pointer, message)) = schema::manifest_violation(&value) {
        return Err(Problem::Invalid {
            message,
            pointer: Some(pointer),
        });
    }
    let listed = listed(&value);
    for (pointer, path) in &listed {
        if let Some(problem) = path_problem(path) {
            return Err(Problem::Invalid {
                message: format!("path {path:?} {problem}"),
                pointer: Some(pointer.clone()),
            });
        }
    }
    Ok(Some(listed.into_iter().map(|(_, path)| path).collect()))
}

/// Every path of a schema-valid manifest, with its JSON Pointer.
fn listed(manifest: &Value) -> Vec<(String, String)> {
    let items = |value: &Value| value.as_array().cloned().unwrap_or_default();
    let mut paths = Vec::new();
    for (i, entry) in items(&manifest["files"]).iter().enumerate() {
        if let Some(path) = entry["path"].as_str() {
            paths.push((format!("/files/{i}/path"), path.to_owned()));
        }
        for (k, frame) in items(&entry["frames"]).iter().enumerate() {
            if let Some(path) = frame["path"].as_str() {
                paths.push((format!("/files/{i}/frames/{k}/path"), path.to_owned()));
            }
        }
    }
    paths
}

/// Why `path` is not one the engine writes, if it could name a file outside
/// the directory of the manifest. The rules are the same on every system, so
/// a Windows drive is refused everywhere.
fn path_problem(path: &str) -> Option<&'static str> {
    let bytes = path.as_bytes();
    let drive = bytes.len() >= 2 && bytes[0].is_ascii_alphabetic() && bytes[1] == b':';
    if path.starts_with('/') || drive {
        Some("is absolute")
    } else if path.contains('\\') {
        Some("contains a backslash")
    } else if path.split('/').any(str::is_empty) {
        Some("has an empty segment")
    } else if path.split('/').any(|s| s == "." || s == "..") {
        Some("has a \".\" or \"..\" segment")
    } else {
        None
    }
}
