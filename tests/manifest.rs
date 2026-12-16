// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The pixel-perfect Authors

//! Reading `manifest.json` back: validation, and the files it lists.

mod common;

use std::path::Path;

use pixel_perfect::output::manifest::{self, Paths, Problem};
use pixel_perfect::output::{self, OutputFormat, RenderOptions};
use serde_json::{Value, json};

fn read_text(text: &str) -> Result<Option<Paths>, Problem> {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join(manifest::FILE_NAME), text).unwrap();
    manifest::read(dir.path())
}

fn fixture(name: &str) -> String {
    std::fs::read_to_string(common::fixture(&format!("manifest/{name}"))).unwrap()
}

/// The pointer and message of an invalid manifest.
fn invalid(text: &str) -> (Option<String>, String) {
    match read_text(text) {
        Err(Problem::Invalid { message, pointer }) => (pointer, message),
        other => panic!("expected an invalid manifest, got {other:?}"),
    }
}

fn listed(paths: &Paths) -> Vec<&str> {
    paths.iter().collect()
}

#[test]
fn absent_manifest() {
    let dir = tempfile::tempdir().unwrap();
    assert_eq!(manifest::read(dir.path()), Ok(None));
    assert_eq!(manifest::read(&dir.path().join("missing")), Ok(None));
}

#[test]
fn unreadable_manifest() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::create_dir(dir.path().join(manifest::FILE_NAME)).unwrap();
    assert!(matches!(
        manifest::read(dir.path()),
        Err(Problem::Unreadable(_))
    ));
}

#[test]
fn not_json() {
    let (pointer, message) = invalid(&fixture("not-json.json"));
    assert_eq!(pointer, None);
    assert!(message.contains("invalid JSON"), "{message}");
}

#[test]
fn schema_violations_have_a_pointer() {
    let (pointer, _) = invalid(&fixture("schema-violation.json"));
    assert_eq!(pointer.as_deref(), Some("/files/0/width"));
    assert_eq!(invalid("{}").0.as_deref(), Some(""));
}

#[test]
fn paths_that_could_leave_the_directory_are_invalid() {
    let valid: Value = serde_json::from_str(&fixture("valid.json")).unwrap();
    for (path, reason) in [
        ("/etc/hero.png", "absolute"),
        ("C:/hero.png", "absolute"),
        ("../hero.png", "\"..\""),
        ("sprites/../../hero.png", "\"..\""),
        ("./hero.png", "\".\""),
        ("sprites\\hero.png", "backslash"),
        ("sprites//hero.png", "empty segment"),
        ("sprites/", "empty segment"),
        ("", "empty segment"),
    ] {
        for pointer in ["/files/1/path", "/files/0/frames/1/path"] {
            let mut doc = valid.clone();
            common::set(&mut doc, pointer, json!(path));
            let (at, message) = invalid(&doc.to_string());
            assert_eq!(at.as_deref(), Some(pointer), "{path:?}");
            assert!(message.contains(reason), "{path:?}: {message}");
        }
    }
}

#[test]
fn every_kind_lists_its_files() {
    let paths = read_text(&fixture("valid.json")).unwrap().unwrap();
    assert_eq!(
        listed(&paths),
        [
            "flipbooks/spin/0000.png",
            "flipbooks/spin/0001.png",
            "sprites/hero.png",
            "timelines/walk.png"
        ]
    );
}

#[test]
fn membership_ignores_letter_case() {
    let paths: Paths = ["sprites/Élan.png".to_owned()].into_iter().collect();
    assert!(paths.contains("sprites/Élan.png"));
    assert!(paths.contains("SPRITES/élan.PNG"));
    assert!(!paths.contains("sprites/elan.png"));
}

#[test]
fn written_manifests_read_back() {
    let ws = pixel_perfect::load_file(&common::fixture("valid/full.json")).unwrap();
    for (format, single_frames, safe_build) in [
        (OutputFormat::Png, false, false),
        (OutputFormat::Png, true, false),
        (OutputFormat::Webp, true, true),
    ] {
        let dir = tempfile::tempdir().unwrap();
        let options = RenderOptions {
            output_path: dir.path().to_owned(),
            format,
            scale: 1,
            safe_build,
            single_frames,
            max_image_size: None,
            ids: None,
            clean: false,
        };
        let (_, written) = output::render(&ws, &options).unwrap();
        let paths = manifest::read(dir.path()).unwrap().unwrap();
        assert_eq!(paths, written.paths());
        assert!(!listed(&paths).is_empty());
        for path in paths.iter() {
            assert!(dir.path().join(Path::new(path)).is_file(), "{path}");
        }
    }
}
