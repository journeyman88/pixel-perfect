// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The pixel-perfect Authors

//! The embedded worksheet JSON Schema and structural validation.

use std::sync::OnceLock;

use jsonschema::Validator;
use serde_json::Value;

use crate::error::{Code, Diagnostic};

/// The worksheet JSON Schema (draft 2020-12), embedded at build time.
pub const WORKSHEET_SCHEMA: &str = include_str!("../../schema/worksheet.schema.json");

fn validator() -> &'static Validator {
    static VALIDATOR: OnceLock<Validator> = OnceLock::new();
    VALIDATOR.get_or_init(|| {
        let schema: Value =
            serde_json::from_str(WORKSHEET_SCHEMA).expect("embedded schema is valid JSON");
        jsonschema::draft202012::new(&schema).expect("embedded schema compiles")
    })
}

/// Validates `instance` against the worksheet schema, returning every violation.
pub fn validate(instance: &Value) -> Vec<Diagnostic> {
    validator()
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
