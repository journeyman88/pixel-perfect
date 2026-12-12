// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The pixel-perfect Authors

//! `pixel-perfect prune`, end to end.

mod common;

use std::path::Path;
use std::process::{Command, Output, Stdio};

use common::{fixture, log_codes, log_lines};
use pixel_perfect::export::OutputFormat;
use serde_json::{Value, json};

/// The files `tests/fixtures/prune/manifest.json` lists.
const LISTED: [&str; 3] = [
    "flipbooks/spin/0000.png",
    "flipbooks/spin/0001.png",
    "sprites/knight.png",
];

/// A directory with `out/`, which holds the manifest of the fixtures, the
/// files it lists, and `extra`.
fn output(extra: &[&str]) -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    let out = dir.path().join("out");
    for file in LISTED.iter().chain(extra) {
        write(&out, file);
    }
    std::fs::copy(fixture("prune/manifest.json"), out.join("manifest.json")).unwrap();
    dir
}

fn write(out: &Path, file: &str) {
    let path = out.join(file);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, file).unwrap();
}

/// Every file and link under `dir/out`, sorted.
fn files(dir: &Path) -> Vec<String> {
    fn walk(root: &Path, dir: &Path, found: &mut Vec<String>) {
        for entry in std::fs::read_dir(dir).unwrap() {
            let entry = entry.unwrap();
            if entry.file_type().unwrap().is_dir() {
                walk(root, &entry.path(), found);
            } else {
                let path = entry.path();
                let relative = path.strip_prefix(root).unwrap().to_string_lossy();
                found.push(relative.replace('\\', "/"));
            }
        }
    }
    let mut found = Vec::new();
    walk(&dir.join("out"), &dir.join("out"), &mut found);
    found.sort();
    found
}

/// [`LISTED`], the manifest and `extra`, sorted.
fn kept(extra: &[&str]) -> Vec<String> {
    let mut all: Vec<String> = LISTED
        .iter()
        .chain(&["manifest.json"])
        .chain(extra)
        .map(|&f| f.to_owned())
        .collect();
    all.sort();
    all
}

/// Runs `prune` with `args` in `dir`, standard input not being a terminal.
fn prune(dir: &Path, args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_pixel-perfect"))
        .arg("prune")
        .args(args)
        .current_dir(dir)
        .stdin(Stdio::null())
        .output()
        .unwrap()
}

fn stderr(out: &Output) -> String {
    String::from_utf8(out.stderr.clone())
        .unwrap()
        .replace('\\', "/")
}

fn prune_json(dir: &Path, args: &[&str]) -> (i32, Vec<Value>) {
    let mut args = args.to_vec();
    args.extend(["--log-format", "json"]);
    let out = prune(dir, &args);
    (out.status.code().unwrap(), log_lines(&out.stderr, true))
}

#[test]
fn deletes_the_images_the_manifest_does_not_list() {
    let dir = output(&[
        "sprites/hero.png",
        "flipbooks/spin/0002.png",
        "extra/deep/photo.PNG",
        "old.webp",
        "notes.txt",
        "sprites/hero.json",
        "png",
    ]);
    let out = prune(dir.path(), &["out", "--force"]);
    assert_eq!(out.status.code(), Some(0));
    assert!(out.stdout.is_empty());
    assert_eq!(
        stderr(&out),
        "removed out/extra/deep/photo.PNG\n\
         removed out/flipbooks/spin/0002.png\n\
         removed out/old.webp\n\
         removed out/sprites/hero.png\n\
         removed out/extra/deep\n\
         removed out/extra\n\
         pruned 6 files and directories\n"
    );
    assert_eq!(
        files(dir.path()),
        kept(&["notes.txt", "png", "sprites/hero.json"])
    );
    assert!(!dir.path().join("out/extra").exists());
}

#[test]
fn images_of_every_output_format_are_deleted() {
    let dir = tempfile::tempdir().unwrap();
    let out = dir.path().join("out");
    for format in OutputFormat::ALL {
        write(&out, &format!("image.{}", format.extension()));
    }
    write(&out, "image.txt");
    std::fs::write(
        out.join("manifest.json"),
        r#"{ "options": {}, "files": [] }"#,
    )
    .unwrap();
    let status = prune(dir.path(), &["out", "--force"]).status;
    assert_eq!(status.code(), Some(0));
    assert_eq!(files(dir.path()), ["image.txt", "manifest.json"]);
}

#[test]
fn nothing_to_prune_asks_nothing() {
    for args in [&["out"][..], &["out", "--force"]] {
        let dir = output(&["notes.txt"]);
        let out = prune(dir.path(), args);
        assert_eq!(out.status.code(), Some(0), "{args:?}");
        assert_eq!(stderr(&out), "pruned 0 files and directories\n");
        assert_eq!(files(dir.path()), kept(&["notes.txt"]));
    }
}

#[test]
fn the_directory_itself_is_kept() {
    let dir = tempfile::tempdir().unwrap();
    write(&dir.path().join("out"), "a/b/x.png");
    std::fs::write(
        dir.path().join("out/manifest.json"),
        r#"{ "options": {}, "files": [] }"#,
    )
    .unwrap();
    assert_eq!(
        prune(dir.path(), &["out", "--force"]).status.code(),
        Some(0)
    );
    assert_eq!(files(dir.path()), ["manifest.json"]);
    assert!(!dir.path().join("out/a").exists());
}

#[test]
fn a_name_that_differs_in_letter_case_is_kept() {
    let dir = output(&[]);
    let sprites = dir.path().join("out/sprites");
    std::fs::rename(sprites.join("knight.png"), sprites.join("Knight.PNG")).unwrap();
    let out = prune(dir.path(), &["out", "--force"]);
    assert_eq!(out.status.code(), Some(0));
    assert!(files(dir.path()).contains(&"sprites/Knight.PNG".to_owned()));
}

#[test]
fn a_partial_manifest_deletes_the_other_resources() {
    let dir = tempfile::tempdir().unwrap();
    let render = |extra: &[&str]| {
        let status = Command::new(env!("CARGO_BIN_EXE_pixel-perfect"))
            .arg("render")
            .arg(fixture("valid/watch.json"))
            .args(["-o", "out"])
            .args(extra)
            .current_dir(dir.path())
            .status()
            .unwrap();
        assert!(status.success());
    };
    render(&[]);
    render(&["--id", "/sprites/hero"]);
    assert_eq!(
        files(dir.path()),
        ["manifest.json", "sprites/coin.png", "sprites/hero.png"]
    );
    prune(dir.path(), &["out", "--force"]);
    assert_eq!(files(dir.path()), ["manifest.json", "sprites/hero.png"]);
}

// Links and permissions

#[cfg(unix)]
#[test]
fn links_are_not_followed() {
    use std::os::unix::fs::symlink;
    let dir = output(&[]);
    write(dir.path(), "elsewhere/photo.png");
    symlink(dir.path().join("elsewhere"), dir.path().join("out/art")).unwrap();
    symlink(
        dir.path().join("elsewhere/photo.png"),
        dir.path().join("out/link.png"),
    )
    .unwrap();
    let out = prune(dir.path(), &["out", "--force"]);
    assert_eq!(
        stderr(&out),
        "removed out/link.png\npruned 1 files and directories\n"
    );
    assert_eq!(files(dir.path()), kept(&["art"]));
    assert!(dir.path().join("elsewhere/photo.png").is_file());
}

#[cfg(unix)]
#[test]
fn a_file_that_cannot_be_deleted_is_a_warning() {
    use std::os::unix::fs::PermissionsExt;
    let dir = output(&["locked/a.png", "sprites/hero.png"]);
    let locked = dir.path().join("out/locked");
    let mode = |mode| std::fs::set_permissions(&locked, PermissionsExt::from_mode(mode)).unwrap();
    mode(0o555);
    let privileged = std::fs::write(locked.join("probe"), "").is_ok();
    let (code, lines) = prune_json(dir.path(), &["out", "--force"]);
    mode(0o755);
    if privileged {
        return; // root ignores the permissions
    }
    assert_eq!(code, 0);
    assert_eq!(
        log_codes(&lines),
        [
            "PP-000001",
            "PP-00003A",
            "PP-00003D",
            "PP-000042",
            "PP-000002"
        ]
    );
    assert_eq!(lines[2]["level"], "warn");
    assert_eq!(lines[2]["position"], json!({ "file": "out/locked/a.png" }));
    assert_eq!(
        lines[3]["extendedData"],
        json!({ "removed": 1, "failed": 1 })
    );
    assert_eq!(
        lines[4]["extendedData"],
        json!({ "exitCode": 0, "errors": 0, "warnings": 1 })
    );
}

// Confirmation

/// Runs `prune out` as in a terminal, with `answer` typed.
#[cfg(debug_assertions)]
fn prune_answering(dir: &Path, answer: &str) -> Output {
    use std::io::Write as _;
    let mut child = Command::new(env!("CARGO_BIN_EXE_pixel-perfect"))
        .args(["prune", "out"])
        .current_dir(dir)
        .env("PIXEL_PERFECT_TEST_TERMINAL", "1")
        .stdin(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    child
        .stdin
        .take()
        .unwrap()
        .write_all(answer.as_bytes())
        .unwrap();
    child.wait_with_output().unwrap()
}

#[cfg(debug_assertions)]
const PROMPT: &str = "out/old.png\nout/sprites/hero.png\n\
                      delete 2 files (and the directories left empty)? [y/N] ";

#[cfg(debug_assertions)]
#[test]
fn confirmed() {
    for answer in ["y\n", " YES \n"] {
        let dir = output(&["sprites/hero.png", "old.png"]);
        let out = prune_answering(dir.path(), answer);
        assert_eq!(out.status.code(), Some(0));
        assert_eq!(
            stderr(&out),
            format!(
                "{PROMPT}removed out/old.png\nremoved out/sprites/hero.png\n\
                 pruned 2 files and directories\n"
            )
        );
        assert_eq!(files(dir.path()), kept(&[]));
    }
}

#[cfg(debug_assertions)]
#[test]
fn declined() {
    for answer in ["n\n", "\n", ""] {
        let dir = output(&["sprites/hero.png", "old.png"]);
        let out = prune_answering(dir.path(), answer);
        assert_eq!(out.status.code(), Some(0), "{answer:?}");
        assert_eq!(stderr(&out), format!("{PROMPT}nothing deleted\n"));
        assert_eq!(files(dir.path()), kept(&["old.png", "sprites/hero.png"]));
    }
}

#[test]
fn without_a_terminal_force_is_required() {
    let dir = output(&["sprites/hero.png"]);
    let out = prune(dir.path(), &["out"]);
    assert_eq!(out.status.code(), Some(2));
    assert_eq!(
        stderr(&out),
        "error: prune needs confirmation, but standard input is not a terminal; \
         use --force to delete without asking\n"
    );
    let (code, lines) = prune_json(dir.path(), &["out"]);
    assert_eq!(code, 2);
    assert_eq!(log_codes(&lines), ["PP-000001", "PP-000043", "PP-000002"]);
    let message = lines[1]["message"].as_str().unwrap();
    assert!(
        message.contains("--force") && message.contains("--log-format json"),
        "{message}"
    );
    assert_eq!(files(dir.path()), kept(&["sprites/hero.png"]));
}

// Errors

#[test]
fn the_directory_is_required() {
    let dir = output(&["sprites/hero.png"]);
    for args in [&[][..], &["--force"]] {
        // In the output directory itself: it is not a default either.
        let out = prune(&dir.path().join("out"), args);
        assert_eq!(out.status.code(), Some(2), "{args:?}");
    }
    assert_eq!(files(dir.path()), kept(&["sprites/hero.png"]));
}

#[test]
fn no_manifest() {
    let dir = output(&["sprites/hero.png"]);
    std::fs::remove_file(dir.path().join("out/manifest.json")).unwrap();
    let before = files(dir.path());
    for args in [&["out"][..], &["out", "--force"]] {
        let (code, lines) = prune_json(dir.path(), args);
        assert_eq!(code, 1);
        assert_eq!(log_codes(&lines), ["PP-000001", "PP-00003F", "PP-000002"]);
    }
    assert_eq!(files(dir.path()), before);
}

#[test]
fn invalid_manifest() {
    let valid = std::fs::read_to_string(fixture("prune/manifest.json")).unwrap();
    let outside = valid.replace("sprites/knight.png", "../art/knight.png");
    let violation = valid.replace("\"static\"", "\"picture\"");
    for (text, pointer) in [
        (outside.as_str(), Some("/files/1/path")),
        (violation.as_str(), Some("/files/1")),
        ("not json", None),
    ] {
        let dir = output(&["sprites/hero.png"]);
        std::fs::write(dir.path().join("out/manifest.json"), text).unwrap();
        let (code, lines) = prune_json(dir.path(), &["out", "--force"]);
        assert_eq!(code, 1);
        assert_eq!(log_codes(&lines), ["PP-000001", "PP-000040", "PP-000002"]);
        let position = &lines[1]["position"];
        let file = position["file"].as_str().unwrap().replace('\\', "/");
        assert_eq!(file, "out/manifest.json");
        match pointer {
            Some(prefix) => {
                let at = position["pointer"].as_str().unwrap();
                assert!(at.starts_with(prefix), "{at}");
            }
            None => assert!(position.get("pointer").is_none()),
        }
        assert_eq!(files(dir.path()), kept(&["sprites/hero.png"]));
    }
}

#[test]
fn missing_directory() {
    let dir = tempfile::tempdir().unwrap();
    let (code, lines) = prune_json(dir.path(), &["missing"]);
    assert_eq!(code, 2);
    assert_eq!(log_codes(&lines), ["PP-000001", "PP-000026", "PP-000002"]);
    assert_eq!(lines[1]["position"], json!({ "file": "missing" }));
}

#[test]
fn json_summary() {
    let dir = output(&["extra/a.png", "sprites/hero.png"]);
    let (code, lines) = prune_json(dir.path(), &["out", "--force"]);
    assert_eq!(code, 0);
    assert_eq!(
        log_codes(&lines),
        [
            "PP-000001",
            "PP-00003A",
            "PP-00003A",
            "PP-00003A",
            "PP-000042",
            "PP-000002"
        ]
    );
    assert_eq!(lines[0]["extendedData"]["command"], "prune");
    assert_eq!(lines[4]["position"], json!({ "file": "out" }));
    assert_eq!(
        lines[4]["extendedData"],
        json!({ "removed": 3, "failed": 0 })
    );
    assert_eq!(lines[5]["extendedData"]["exitCode"], 0);
}
