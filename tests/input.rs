// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The pixel-perfect Authors

//! Multi-format input (tasks 2.5, 2.6).

mod common;

use std::path::Path;

use common::fixture;
use pixel_perfect::worksheet::input::{self, Format};
use pixel_perfect::{Code, LoadError, Location};

fn read(relative: &str) -> String {
    std::fs::read_to_string(fixture(relative)).unwrap()
}

#[test]
fn format_is_chosen_by_extension_case_insensitively() {
    assert_eq!(Format::from_path(Path::new("a.json")), Ok(Format::Json));
    assert_eq!(Format::from_path(Path::new("a.JSON")), Ok(Format::Json));
    assert_eq!(Format::from_path(Path::new("a.yaml")), Ok(Format::Yaml));
    assert_eq!(Format::from_path(Path::new("a.Yml")), Ok(Format::Yaml));
    assert_eq!(Format::from_path(Path::new("a.toml")), Ok(Format::Toml));
    assert_eq!(Format::from_path(Path::new("a.txt")), Err("txt".to_owned()));
    assert_eq!(Format::from_path(Path::new("noext")), Err(String::new()));
}

#[test]
fn unknown_extension_is_rejected_before_parsing() {
    let err = pixel_perfect::load_file(&fixture("invalid/unsupported.txt")).unwrap_err();
    assert!(matches!(err, LoadError::UnsupportedExtension { ref ext, .. } if ext == "txt"));
    let message = err.to_string();
    assert!(
        message.contains(".json") && message.contains(".toml"),
        "{message}"
    );
}

#[test]
fn same_worksheet_in_three_formats_is_the_same_data() {
    let json = input::parse(&read("valid/readme-example.json"), Format::Json).unwrap();
    let yaml = input::parse(&read("valid/readme-example.yaml"), Format::Yaml).unwrap();
    let toml = input::parse(&read("valid/readme-example.toml"), Format::Toml).unwrap();
    assert_eq!(json, yaml);
    assert_eq!(json, toml);

    let models: Vec<_> = ["json", "yaml", "toml"]
        .iter()
        .map(|ext| {
            pixel_perfect::load_file(&fixture(&format!("valid/readme-example.{ext}"))).unwrap()
        })
        .collect();
    assert_eq!(models[0], models[1]);
    assert_eq!(models[0], models[2]);
}

#[test]
fn yaml_integer_keys_become_strings() {
    let ws = pixel_perfect::load_file(&fixture("valid/override-int-keys.yaml")).unwrap();
    let derived = &ws.sprites["derived"];
    let rows: Vec<String> = derived.rows.iter().map(|r| r.iter().collect()).collect();
    assert_eq!(rows, ["rr", "gr", "rr"]);
}

#[test]
fn yaml_non_scalar_key_is_rejected() {
    let errors = input::parse("palettes:\n  ? [1, 2]\n  : x\n", Format::Yaml).unwrap_err();
    assert_eq!(errors[0].location, Location::Pointer("/palettes".into()));
}

#[test]
fn yaml_tag_is_rejected() {
    let errors = input::parse("palettes: !custom value\n", Format::Yaml).unwrap_err();
    assert_eq!(errors[0].location, Location::Pointer("/palettes".into()));
    assert!(errors[0].message.contains("tag"));
}

#[test]
fn toml_date_time_is_rejected_with_its_location() {
    let err = pixel_perfect::load_file(&fixture("invalid/datetime.toml")).unwrap_err();
    let d = &err.diagnostics()[0];
    assert_eq!(d.location, Location::Pointer("/palettes/0/created".into()));
    assert!(d.message.contains("date-time"), "{d}");
}

#[test]
fn malformed_json_reports_its_line() {
    let err = pixel_perfect::load_file(&fixture("invalid/malformed.json")).unwrap_err();
    let d = &err.diagnostics()[0];
    assert!(
        matches!(d.location, Location::LineColumn { line: 12, .. }),
        "{d}"
    );
}

#[test]
fn malformed_yaml_and_toml_report_their_line() {
    let yaml = input::parse("palettes:\n  - id: p\n   bad: [\n", Format::Yaml).unwrap_err();
    assert!(
        matches!(yaml[0].location, Location::LineColumn { .. }),
        "{}",
        yaml[0]
    );
    let toml = input::parse("palettes = 1\nbroken = \n", Format::Toml).unwrap_err();
    assert!(
        matches!(toml[0].location, Location::LineColumn { line: 2, .. }),
        "{}",
        toml[0]
    );
}

#[test]
fn missing_file_is_an_io_error() {
    let err = pixel_perfect::load_file(&fixture("valid/does-not-exist.json")).unwrap_err();
    assert!(matches!(err, LoadError::Io { .. }));
}

/// The code and the pointer of every error of `text`, none if it parses.
fn pointers(text: &str, format: Format) -> Vec<(Code, String)> {
    let errors = input::parse(text, format).err().unwrap_or_default();
    errors
        .into_iter()
        .map(|d| match d.location {
            Location::Pointer(p) => (d.code, p),
            other => panic!("expected a pointer, got {other:?}"),
        })
        .collect()
}

fn duplicates(pointers: &[&str]) -> Vec<(Code, String)> {
    pointers
        .iter()
        .map(|p| (Code::ConversionDuplicateKey, (*p).to_owned()))
        .collect()
}

#[test]
fn repeated_json_collection_is_rejected() {
    let err = pixel_perfect::load_file(&fixture("codes/PP-000044.json")).unwrap_err();
    let [d] = err.diagnostics() else {
        panic!("expected one error, got {:?}", err.diagnostics());
    };
    assert_eq!(d.code, Code::ConversionDuplicateKey);
    assert_eq!(d.location, Location::Pointer("/sprites".into()));
    assert_eq!(
        d.message,
        r#"key "sprites" is defined more than once in this object"#
    );
}

#[test]
fn every_repeated_json_key_is_reported_once_per_object() {
    for (text, expected) in [
        // In a nested object.
        (
            r#"{"sprites": [{"_palette": "p"}, {"_palette": "p", "_palette": "q"}]}"#,
            duplicates(&["/sprites/1/_palette"]),
        ),
        // Several keys.
        (
            r#"{"palettes": [{"id": "p", "id": "q"}], "sprites": [{"lines": [], "lines": []}]}"#,
            duplicates(&["/palettes/0/id", "/sprites/0/lines"]),
        ),
        // Three times.
        (r#"{"a": 1, "a": 2, "a": 3}"#, duplicates(&["/a"])),
        // Written with an escape.
        (r#"{"id": 1, "\u0069d": 2}"#, duplicates(&["/id"])),
        // Inside a value that is itself dropped.
        (
            r#"{"a": {"b": 1, "b": 2}, "a": null}"#,
            duplicates(&["/a/b", "/a"]),
        ),
        // Characters special in a JSON Pointer.
        (r#"{"x/y~": 1, "x/y~": 2}"#, duplicates(&["/x~1y~0"])),
        // The same key in different objects, and every kind of value.
        (
            r#"{"id": "x", "sprites": [{"id": -1}, {"id": 1.5, "c": {"id": true}}]}"#,
            duplicates(&[]),
        ),
    ] {
        assert_eq!(pointers(text, Format::Json), expected, "{text}");
    }
}

#[test]
fn json_syntax_error_hides_repeated_keys() {
    let errors = input::parse(r#"{"a": 1, "a": 2, }"#, Format::Json).unwrap_err();
    let codes: Vec<Code> = errors.iter().map(|d| d.code).collect();
    assert_eq!(codes, [Code::SyntaxJson]);
}

#[test]
fn yaml_keys_equal_after_conversion_are_rejected() {
    let text = r#"
sprites:
  - id: a
  - overrideLines:
      0: r
      "0": g
      1: r
"#;
    assert_eq!(
        pointers(text, Format::Yaml),
        duplicates(&["/sprites/1/overrideLines/0"])
    );
}

#[test]
fn keys_repeated_as_written_are_yaml_and_toml_syntax_errors() {
    for (text, format, code) in [
        ("{a: 1, b: 2, a: 3}", Format::Yaml, Code::SyntaxYaml),
        ("t = {a = 1, b = 2, a = 3}", Format::Toml, Code::SyntaxToml),
    ] {
        let errors = input::parse(text, format).unwrap_err();
        assert_eq!(errors.len(), 1, "{errors:?}");
        assert_eq!(errors[0].code, code);
        assert!(
            matches!(errors[0].location, Location::LineColumn { .. }),
            "{errors:?}"
        );
    }
}
