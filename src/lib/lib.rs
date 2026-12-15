// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The pixel-perfect Authors

//! pixel-perfect: renders lossless pixel art from declarative worksheets.
//!
//! Loading pipeline: [`input`] parses JSON/YAML/TOML into a JSON value,
//! [`schema`] validates it against the embedded schema, [`model`] gives it
//! types, and [`semantic`] enforces the remaining rules and resolves
//! inheritance (via [`resolve`]).
//!
//! Output pipeline: [`render`] rasterizes resources into [`common::Image`]s
//! (composing panels and scenes with [`render::compose`], animating with
//! [`render::animate`]),
//! [`codec`] turns final images into files of each output format, and
//! [`export`] plans file names, writes the files and the manifest. The pixel
//! and image types that rendering and the codecs share are in [`common`].
//!
//! Import pipeline: [`import`] turns a PNG into a palette and a sprite and
//! adds them to a worksheet through the format-preserving [`edit`]ors.
//!
//! # Layout
//!
//! The package has two crates in two directories: this library in
//! `src/lib/`, the engine and its data model; the `pixel-perfect` binary in
//! `src/cli/`, the command line, its log on standard error, `watch` and the
//! agent skill. The library never depends on the binary (the compiler
//! enforces it), and holds nothing that only the command line needs.
//!
//! They stay one package, not a Cargo workspace, while the binary is the only
//! user of the library: two crates would mean two packages to publish and
//! version together, with `schema/` and `skills/` moved inside them (a
//! package includes only files under its own directory). A workspace becomes
//! worth it when the library gets another user (bindings, WASM, another
//! tool) or is offered on its own with a designed API; until then this
//! layout keeps that step a move of `src/lib/`.

pub mod cleanup;
pub mod codec;
pub mod common;
pub mod edit;
pub mod error;
pub mod export;
pub mod import;
pub mod input;
pub mod manifest;
pub mod model;
pub mod render;
pub mod resolve;
pub mod schema;
pub mod semantic;
pub mod time;

use std::path::Path;

pub use error::{Code, Diagnostic, Level, LoadError, Location};
pub use input::Format;
pub use semantic::ResolvedWorksheet;

/// Loads, validates and resolves the worksheet at `path`.
pub fn load_file(path: &Path) -> Result<ResolvedWorksheet, LoadError> {
    let format = Format::from_path(path).map_err(|ext| LoadError::UnsupportedExtension {
        path: path.to_owned(),
        ext,
    })?;
    let text = std::fs::read_to_string(path).map_err(|source| LoadError::Io {
        path: path.to_owned(),
        source,
    })?;
    load_str(&text, format)
}

/// Loads, validates and resolves a worksheet from text.
pub fn load_str(text: &str, format: Format) -> Result<ResolvedWorksheet, LoadError> {
    let value = input::parse(text, format)?;
    load_value(value)
}

/// Validates and resolves a worksheet already in the JSON data model.
pub fn load_value(value: serde_json::Value) -> Result<ResolvedWorksheet, LoadError> {
    let schema_errors = schema::validate(&value);
    if !schema_errors.is_empty() {
        return Err(schema_errors.into());
    }
    let model: model::Worksheet = serde_json::from_value(value).map_err(|e| {
        vec![Diagnostic::new(
            Code::ModelMismatch,
            Location::Unknown,
            format!("schema-valid worksheet does not match the model: {e}"),
        )]
    })?;
    Ok(semantic::check(model)?)
}
