// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The pixel-perfect Authors

//! Worksheets: reading them into a validated model, and adding to their text.
//!
//! Reading goes [`input`] (text to JSON value), [`crate::common::schema`]
//! (structure), [`model`] (types), [`semantic`] (the remaining rules, with
//! inheritance resolved by [`resolve`]). [`edit`] adds items to the text of
//! a worksheet without re-serializing it.

pub mod edit;
pub mod input;
pub mod model;
pub mod resolve;
pub mod semantic;

use std::path::Path;

use crate::common::error::{Code, Diagnostic, LoadError, Location};
use crate::common::schema;
use input::Format;
use semantic::ResolvedWorksheet;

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
