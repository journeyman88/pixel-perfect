// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The pixel-perfect Authors

//! Log codes: the table itself, and one fixture per worksheet or render
//! problem under `tests/fixtures/codes/`, named after the code it produces.

mod common;

use std::collections::HashSet;
use std::path::Path;

use pixel_perfect::output::{self, OutputFormat, RenderOptions};
use pixel_perfect::{Code, LoadError};

/// How a fixture is checked: loaded (`validate`), or loaded and planned for
/// a render with some options.
#[derive(Clone, Copy)]
enum Check {
    Load,
    Render(fn(&mut RenderOptions)),
}

fn defaults(_: &mut RenderOptions) {}

/// Every fixture of `tests/fixtures/codes/`, with how to check it. The file
/// name starts with the code it must produce.
const CASES: &[(&str, Check)] = &[
    ("PP-000003.json", Check::Load),
    ("PP-000004.yaml", Check::Load),
    ("PP-000005.toml", Check::Load),
    ("PP-000006.yaml", Check::Load),
    ("PP-000007.yaml", Check::Load),
    ("PP-000008.toml", Check::Load),
    ("PP-000009.toml", Check::Load),
    ("PP-00000A.yaml", Check::Load),
    ("PP-00000C.yaml", Check::Load),
    ("PP-00000D.yaml", Check::Load),
    ("PP-00000E.yaml", Check::Load),
    ("PP-00000F.yaml", Check::Load),
    ("PP-000010.yaml", Check::Load),
    ("PP-000011.yaml", Check::Load),
    ("PP-000012.yaml", Check::Load),
    ("PP-000013.yaml", Check::Load),
    ("PP-000014.yaml", Check::Load),
    ("PP-000015.yaml", Check::Load),
    ("PP-000016.yaml", Check::Load),
    ("PP-000017.yaml", Check::Load),
    ("PP-000018.yaml", Check::Load),
    ("PP-000019.yaml", Check::Load),
    ("PP-00001A.yaml", Check::Load),
    ("PP-00001B.yaml", Check::Load),
    (
        "PP-00001C.yaml",
        Check::Render(|o| o.max_image_size = Some(1)),
    ),
    (
        "PP-00001D.yaml",
        Check::Render(|o| o.format = OutputFormat::Webp),
    ),
    ("PP-00001E.yaml", Check::Render(defaults)),
    ("PP-00001F.yaml", Check::Render(defaults)),
    ("PP-000022.yaml", Check::Render(defaults)),
    (
        "PP-000023.yaml",
        Check::Render(|o| o.max_image_size = Some(8)),
    ),
    ("PP-000024.yaml", Check::Render(defaults)),
    ("PP-000025.yaml", Check::Render(defaults)),
    ("PP-000044.json", Check::Load),
];

fn code_of(file: &str) -> Code {
    let code = &file[..9];
    *Code::ALL
        .iter()
        .find(|c| c.code() == code)
        .unwrap_or_else(|| panic!("{file}: no code {code}"))
}

fn options() -> RenderOptions {
    RenderOptions {
        output_path: Path::new("out").to_owned(),
        format: OutputFormat::Png,
        scale: 1,
        safe_build: false,
        single_frames: false,
        max_image_size: Some(pixel_perfect::common::DEFAULT_MAX_IMAGE_SIZE),
        ids: None,
        clean: false,
    }
}

/// The codes `file` produces when checked as `check`.
fn produced(file: &str, check: Check) -> Vec<Code> {
    let path = common::fixture(&format!("codes/{file}"));
    let loaded = pixel_perfect::load_file(&path);
    match (check, loaded) {
        (Check::Load, Err(LoadError::Invalid { diagnostics })) => {
            diagnostics.iter().map(|d| d.code).collect()
        }
        (Check::Load, other) => panic!("{file}: expected an invalid worksheet, got {other:?}"),
        (Check::Render(set), Ok(ws)) => {
            let mut opts = options();
            set(&mut opts);
            match output::plan(&ws, &opts) {
                Ok(plan) => plan.notices.iter().map(|n| n.code).collect(),
                Err(diagnostics) => diagnostics.iter().map(|d| d.code).collect(),
            }
        }
        (Check::Render(_), Err(e)) => {
            panic!(
                "{file}: expected a valid worksheet, got {:#?}",
                e.diagnostics()
            )
        }
    }
}

#[test]
fn every_fixture_produces_its_code() {
    for &(file, check) in CASES {
        let expected = code_of(file);
        let codes = produced(file, check);
        assert!(
            codes.contains(&expected),
            "{file}: expected {}, got {:?}",
            expected.code(),
            codes.iter().map(|c| c.code()).collect::<Vec<_>>()
        );
    }
}

#[test]
fn every_fixture_is_listed() {
    let listed: HashSet<&str> = CASES.iter().map(|(f, _)| *f).collect();
    for entry in std::fs::read_dir(common::fixture("codes")).unwrap() {
        let name = entry.unwrap().file_name().into_string().unwrap();
        assert!(listed.contains(name.as_str()), "{name} is not in CASES");
    }
}

#[test]
fn schema_violation_carries_the_keyword() {
    let path = common::fixture("codes/PP-00000A.yaml");
    let Err(LoadError::Invalid { diagnostics }) = pixel_perfect::load_file(&path) else {
        panic!("expected an invalid worksheet");
    };
    let keywords: Vec<&str> = diagnostics
        .iter()
        .map(|d| {
            assert_eq!(d.code, Code::SchemaViolation);
            d.data.as_ref().unwrap()["keyword"].as_str().unwrap()
        })
        .collect();
    assert!(keywords.contains(&"required"), "{keywords:?}");
    assert!(keywords.contains(&"type"), "{keywords:?}");
}

#[test]
fn codes_are_well_formed_and_distinct() {
    let mut codes = HashSet::new();
    let mut titles = HashSet::new();
    for c in Code::ALL {
        let code = c.code();
        assert!(
            code.len() == 9
                && code.starts_with("PP-")
                && code[3..]
                    .chars()
                    .all(|ch| ch.is_ascii_digit() || ('A'..='F').contains(&ch)),
            "{code} is not PP- and six uppercase hex digits"
        );
        assert!(codes.insert(code), "{code} is used twice");
        assert!(
            titles.insert((c.domain(), c.title())),
            "{}/{} is used twice",
            c.domain(),
            c.title()
        );
        for name in [c.domain(), c.title()] {
            assert!(
                !name.is_empty()
                    && name
                        .split('-')
                        .all(|w| !w.is_empty() && w.chars().all(|ch| ch.is_ascii_lowercase())),
                "{name:?} is not lowercase kebab-case"
            );
        }
    }
}

#[test]
fn codes_are_assigned_in_sequence() {
    // Codes are a counter: in table order, each code is the next one, except
    // the reserved PP-FFFFFF for panics.
    let sequence: Vec<u32> = Code::ALL
        .iter()
        .filter(|c| **c != Code::InternalPanic)
        .map(|c| u32::from_str_radix(&c.code()[3..], 16).unwrap())
        .collect();
    let expected: Vec<u32> = (1..=sequence.len() as u32).collect();
    assert_eq!(sequence, expected);
    assert_eq!(Code::InternalPanic.code(), "PP-FFFFFF");
}

#[test]
fn longer_loop_notice_has_exact_fractions() {
    let ws = pixel_perfect::load_file(&common::fixture("codes/PP-000025.yaml")).unwrap();
    let plan = output::plan(&ws, &options()).unwrap();
    let [notice] = plan.notices.as_slice() else {
        panic!("expected one notice, got {:?}", plan.notices);
    };
    assert_eq!(notice.pointer, "/sequences/0");
    assert_eq!(
        serde_json::Value::Object(notice.data.clone()),
        serde_json::json!({ "loop": { "num": 12, "den": 1 }, "duration": { "num": 4, "den": 1 } })
    );
}

#[test]
fn existing_invalid_fixtures_have_their_codes() {
    for (file, expected) in [
        ("invalid/datetime.toml", Code::ConversionDateTime),
        ("invalid/format-char.yaml", Code::SchemaViolation),
        ("invalid/malformed.json", Code::SyntaxJson),
        (
            "invalid/sequence-unknown-layer.yaml",
            Code::ReferenceUnknown,
        ),
        ("invalid/unknown-palette.toml", Code::ReferenceUnknown),
    ] {
        let Err(LoadError::Invalid { diagnostics }) =
            pixel_perfect::load_file(&common::fixture(file))
        else {
            panic!("{file}: expected an invalid worksheet");
        };
        assert!(
            diagnostics.iter().all(|d| d.code == expected),
            "{file}: expected only {}, got {:?}",
            expected.code(),
            diagnostics
                .iter()
                .map(|d| d.code.code())
                .collect::<Vec<_>>()
        );
    }
}

#[test]
fn code_table_matches_the_codes() {
    // The rows of the code table in docs/automation.md, "Machine-readable
    // output": | `PP-000011` | `sprite` | `row-width` | error | ... |
    let doc =
        std::fs::read_to_string(Path::new(env!("CARGO_MANIFEST_DIR")).join("docs/automation.md"))
            .unwrap();
    let rows: Vec<(String, String, String, String)> = doc
        .lines()
        .filter(|l| l.starts_with("| `PP-") && l.matches(" | ").count() >= 4)
        .map(|l| {
            let cells: Vec<String> = l
                .trim_matches('|')
                .split(" | ")
                .map(|c| c.trim().trim_matches('`').to_owned())
                .collect();
            (
                cells[0].clone(),
                cells[1].clone(),
                cells[2].clone(),
                cells[3].clone(),
            )
        })
        .collect();
    let expected: Vec<(String, String, String, String)> = Code::ALL
        .iter()
        .map(|c| {
            let level = if *c == Code::RunEnd {
                "info / error".to_owned()
            } else {
                c.level().as_str().to_owned()
            };
            (c.code().into(), c.domain().into(), c.title().into(), level)
        })
        .collect();
    assert_eq!(rows, expected);
}
