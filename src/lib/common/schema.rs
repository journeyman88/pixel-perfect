// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The pixel-perfect Authors

//! The embedded JSON Schemas, and structural validation of worksheets and
//! manifests.

use std::sync::OnceLock;

use jsonschema::Validator;
use serde_json::Value;

use super::error::{Code, Diagnostic};

/// The worksheet JSON Schema (draft 2020-12), embedded at build time.
pub const WORKSHEET_SCHEMA: &str = include_str!("../../../schema/worksheet.schema.json");

/// The JSON Schema of `manifest.json`, embedded at build time.
pub const MANIFEST_SCHEMA: &str = include_str!("../../../schema/manifest.schema.json");

/// The JSON Schema of one `--log-format json` line, embedded at build time.
pub const LOGGING_SCHEMA: &str = include_str!("../../../schema/logging.schema.json");

fn compile(schema: &str) -> Validator {
    let schema: Value = serde_json::from_str(schema).expect("embedded schema is valid JSON");
    jsonschema::draft202012::new(&schema).expect("embedded schema compiles")
}

/// The first violation of the manifest schema in `instance`: the JSON
/// Pointer of the node and what is wrong with it.
pub(crate) fn manifest_violation(instance: &Value) -> Option<(String, String)> {
    static VALIDATOR: OnceLock<Validator> = OnceLock::new();
    VALIDATOR
        .get_or_init(|| compile(MANIFEST_SCHEMA))
        .iter_errors(instance)
        .next()
        .map(|e| (e.instance_path().to_string(), e.to_string()))
}

/// Validates `instance` against the worksheet schema, returning every violation.
pub fn validate(instance: &Value) -> Vec<Diagnostic> {
    static VALIDATOR: OnceLock<Validator> = OnceLock::new();
    VALIDATOR
        .get_or_init(|| compile(WORKSHEET_SCHEMA))
        .iter_errors(instance)
        .map(|error| {
            let mut data = serde_json::Map::new();
            data.insert("keyword".into(), error.kind().keyword().into());
            Diagnostic::at(
                Code::SchemaViolation,
                error.instance_path().to_string(),
                error.to_string(),
            )
            .with_data(data)
        })
        .collect()
}
