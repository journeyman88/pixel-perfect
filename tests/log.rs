// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The pixel-perfect Authors

//! `--log-format json`: the NDJSON log on standard error, end to end.

mod common;
#[path = "common/images.rs"]
mod images;

use std::collections::BTreeSet;
use std::ffi::OsStr;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

use common::{fixture, log_codes, log_lines};
use images::rgba_png;
use pixel_perfect::Code;
use pixel_perfect::common::Image;
use pixel_perfect::common::Rgba;
use serde_json::{Value, json};

fn bin() -> Command {
    Command::new(env!("CARGO_BIN_EXE_pixel-perfect"))
}

fn run<I, S>(args: I) -> Output
where
    I: IntoIterator<Item = S>,
    S: AsRef<OsStr>,
{
    bin().args(args).output().unwrap()
}

/// Runs with `--log-format json` appended and returns the exit code and the
/// checked log lines.
fn run_json<I, S>(args: I) -> (i32, Vec<Value>, Output)
where
    I: IntoIterator<Item = S>,
    S: AsRef<OsStr>,
{
    let out = bin()
        .args(args)
        .args(["--log-format", "json"])
        .output()
        .unwrap();
    let lines = log_lines(&out.stderr, true);
    (out.status.code().unwrap(), lines, out)
}

fn codes(file: &str) -> PathBuf {
    fixture(&format!("codes/{file}"))
}

fn find<'a>(lines: &'a [Value], code: &str) -> &'a Value {
    lines
        .iter()
        .find(|l| l["code"] == code)
        .unwrap_or_else(|| panic!("no {code} in {lines:#?}"))
}

/// Writes the fixture `valid/watch.json` as `dir/sheet.json`, with sprite
/// `hero` called `id`, and renders it into `dir/out` with `--clean`.
fn clean_render(dir: &Path, id: &str) -> (i32, Vec<Value>) {
    let sheet = dir.join("sheet.json");
    let text = std::fs::read_to_string(fixture("valid/watch.json")).unwrap();
    let text = text.replace("\"hero\"", &format!("\"{id}\""));
    std::fs::write(&sheet, text).unwrap();
    let (code, lines, _) = run_json([
        OsStr::new("render"),
        sheet.as_os_str(),
        OsStr::new("-o"),
        dir.join("out").as_os_str(),
        OsStr::new("--clean"),
    ]);
    (code, lines)
}

/// A 3x2 image with 4 visible colors.
fn small() -> Image {
    const T: Rgba = pixel_perfect::common::TRANSPARENT;
    Image::new(
        3,
        2,
        vec![
            Rgba([255, 0, 0, 255]),
            Rgba([255, 0, 0, 255]),
            Rgba([0, 0, 255, 255]),
            Rgba([0, 255, 0, 255]),
            Rgba([255, 255, 255, 128]),
            T,
        ],
    )
}

/// A copy of `valid/readme-example.yaml` and a PNG in a temporary directory.
fn import_case(png: &[u8]) -> (tempfile::TempDir, PathBuf, PathBuf) {
    let dir = tempfile::tempdir().unwrap();
    let ws = dir.path().join("art.yaml");
    std::fs::copy(fixture("valid/readme-example.yaml"), &ws).unwrap();
    let png_path = dir.path().join("coin.png");
    std::fs::write(&png_path, png).unwrap();
    (dir, ws, png_path)
}

// Option

#[test]
fn human_option_is_the_default_byte_for_byte() {
    for file in ["PP-00000A.yaml", "PP-000003.json", "PP-000012.yaml"] {
        let default = run([OsStr::new("validate"), codes(file).as_os_str()]);
        let human = run([
            OsStr::new("validate"),
            codes(file).as_os_str(),
            OsStr::new("--log-format"),
            OsStr::new("human"),
        ]);
        assert_eq!(default.stderr, human.stderr, "{file}");
        assert_eq!(default.status.code(), human.status.code(), "{file}");
    }
}

#[test]
fn option_before_or_after_the_subcommand() {
    let file = codes("PP-000012.yaml");
    let after = bin()
        .arg("validate")
        .arg(&file)
        .args(["--log-format", "json"])
        .output()
        .unwrap();
    let before = bin()
        .args(["--log-format", "json", "validate"])
        .arg(&file)
        .output()
        .unwrap();
    assert_eq!(after.stderr, before.stderr);
    log_lines(&after.stderr, true);
}

#[test]
fn same_exit_codes_as_human() {
    let dir = tempfile::tempdir().unwrap();
    let full = fixture("valid/full.json");
    let invalid = codes("PP-000011.yaml");
    let unsafe_id = codes("PP-00001E.yaml");
    let cases: [Vec<&OsStr>; 5] = [
        vec!["validate".as_ref(), full.as_ref()],
        vec!["validate".as_ref(), invalid.as_ref()],
        vec!["validate".as_ref(), "missing.yaml".as_ref()],
        vec![
            "render".as_ref(),
            full.as_ref(),
            "-o".as_ref(),
            dir.path().as_ref(),
        ],
        vec!["render".as_ref(), unsafe_id.as_ref()],
    ];
    for args in cases {
        let human = run(&args).status.code();
        let (json, _, _) = run_json(&args);
        assert_eq!(Some(json), human, "{args:?}");
    }
}

#[test]
fn unknown_log_format_is_a_text_usage_error() {
    let out = run(["validate", "x.yaml", "--log-format", "xml"]);
    assert_eq!(out.status.code(), Some(2));
    let stderr = String::from_utf8(out.stderr).unwrap();
    assert!(
        stderr.contains("'xml'") && stderr.contains("human") && stderr.contains("json"),
        "{stderr}"
    );
    assert!(!stderr.starts_with('{'), "{stderr}");
}

// Fields

#[test]
fn diagnostic_with_a_pointer() {
    let file = codes("PP-000012.yaml");
    let (code, lines, _) = run_json([OsStr::new("validate"), file.as_os_str()]);
    assert_eq!(code, 1);
    assert_eq!(
        lines[1],
        json!({
            "level": "error", "code": "PP-000012", "domain": "sprite", "title": "override-row",
            "message": "row index 5 is out of range: base sprite \"s\" has 2 rows",
            "position": { "file": file.to_string_lossy(), "pointer": "/sprites/1/overrideLines/5" }
        })
    );
}

#[test]
fn syntax_error_position() {
    let file = codes("PP-000003.json");
    let (_, lines, _) = run_json([OsStr::new("validate"), file.as_os_str()]);
    let line = find(&lines, "PP-000003");
    assert_eq!(
        line["position"],
        json!({ "file": file.to_string_lossy(), "line": 1, "column": 17 })
    );
}

#[test]
fn repeated_key_position() {
    let file = codes("PP-000044.json");
    let (code, lines, _) = run_json([OsStr::new("validate"), file.as_os_str()]);
    assert_eq!(code, 1);
    let line = find(&lines, "PP-000044");
    assert_eq!(line["level"], "error");
    assert_eq!(
        line["position"],
        json!({ "file": file.to_string_lossy(), "pointer": "/sprites" })
    );
}

#[test]
fn root_pointer_is_empty() {
    let (_, lines, _) = run_json([OsStr::new("validate"), codes("PP-00000A.yaml").as_os_str()]);
    let root = lines
        .iter()
        .find(|l| l["extendedData"]["keyword"] == "required")
        .unwrap();
    assert_eq!(root["position"]["pointer"], "");
}

#[test]
fn file_only_position() {
    let (code, lines, _) = run_json(["validate", "missing.json"]);
    assert_eq!(code, 2);
    let line = find(&lines, "PP-000026");
    assert_eq!(line["position"], json!({ "file": "missing.json" }));
    assert_eq!(line["level"], "error");
}

#[test]
fn usage_problem_has_no_position() {
    let (_dir, ws, png) = import_case(&rgba_png(&small()));
    let (code, lines, _) = run_json([
        OsStr::new("import"),
        ws.as_os_str(),
        png.as_os_str(),
        OsStr::new("--id"),
        OsStr::new(""),
    ]);
    assert_eq!(code, 2);
    assert!(find(&lines, "PP-00002A").get("position").is_none());
}

#[test]
fn json_messages_match_human_ones_in_order() {
    let file = codes("PP-00000A.yaml");
    let human = run([OsStr::new("validate"), file.as_os_str()]);
    let (_, lines, _) = run_json([OsStr::new("validate"), file.as_os_str()]);
    let human: Vec<String> = String::from_utf8(human.stderr)
        .unwrap()
        .lines()
        .map(str::to_owned)
        .collect();
    let rebuilt: Vec<String> = lines[1..lines.len() - 1]
        .iter()
        .map(|l| {
            let p = &l["position"];
            let location = match p.get("pointer").and_then(Value::as_str) {
                Some("") => "(root)".to_owned(),
                Some(pointer) => pointer.to_owned(),
                None => format!("{}:{}", p["line"], p["column"]),
            };
            format!(
                "{}: {location}: {}",
                p["file"].as_str().unwrap(),
                l["message"].as_str().unwrap()
            )
        })
        .collect();
    assert_eq!(rebuilt, human);
}

#[cfg(unix)]
#[test]
fn non_utf8_path_is_replaced() {
    use std::os::unix::ffi::OsStrExt;
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join(OsStr::from_bytes(b"bad\xff.yaml"));
    // Some file systems, such as APFS on macOS, only accept UTF-8 names
    // (EILSEQ): there such a path cannot occur, and there is nothing to test.
    if let Err(e) = std::fs::copy(codes("PP-000011.yaml"), &path) {
        if e.raw_os_error() == Some(libc_eilseq()) {
            eprintln!("skipped: the file system rejects non-UTF-8 names ({e})");
            return;
        }
        panic!("cannot create {path:?}: {e}");
    }
    let (_, lines, _) = run_json([OsStr::new("validate"), path.as_os_str()]);
    let file = find(&lines, "PP-000011")["position"]["file"]
        .as_str()
        .unwrap()
        .to_owned();
    assert!(file.ends_with("bad\u{FFFD}.yaml"), "{file}");
}

/// `EILSEQ`, "Illegal byte sequence", without a dependency on `libc`.
#[cfg(unix)]
fn libc_eilseq() -> i32 {
    if cfg!(target_os = "linux") { 84 } else { 92 }
}

// Phases

#[test]
fn valid_worksheets_give_start_and_end_only() {
    let (code, lines, _) = run_json([
        OsStr::new("validate"),
        fixture("valid/readme-example.json").as_os_str(),
        fixture("valid/readme-example.yaml").as_os_str(),
    ]);
    assert_eq!(code, 0);
    assert_eq!(lines.len(), 2);
    assert_eq!(lines[0]["extendedData"]["command"], "validate");
    assert_eq!(
        lines[0]["extendedData"]["version"],
        env!("CARGO_PKG_VERSION")
    );
    assert_eq!(lines[1]["level"], "info");
    assert_eq!(
        lines[1]["extendedData"],
        json!({ "exitCode": 0, "errors": 0, "warnings": 0 })
    );
}

#[test]
fn end_counts_the_errors_of_all_files() {
    let (code, lines, _) = run_json([
        OsStr::new("validate"),
        codes("PP-00000A.yaml").as_os_str(),
        fixture("valid/full.json").as_os_str(),
        OsStr::new("missing.yaml"),
    ]);
    assert_eq!(code, 2);
    let end = lines.last().unwrap();
    assert_eq!(end["level"], "error");
    assert_eq!(
        end["extendedData"],
        json!({ "exitCode": 2, "errors": 3, "warnings": 0 })
    );
}

// Render

#[test]
fn successful_render() {
    let dir = tempfile::tempdir().unwrap();
    let out = dir.path().join("out");
    let (code, lines, output) = run_json([
        OsStr::new("render"),
        fixture("valid/full.json").as_os_str(),
        OsStr::new("-o"),
        out.as_os_str(),
    ]);
    assert_eq!(code, 0);
    assert!(output.stdout.is_empty());
    let completed = &lines[lines.len() - 2];
    assert_eq!(completed["code"], "PP-000020");
    let data = &completed["extendedData"];
    assert_eq!(data["written"], 6);
    assert_eq!(data["unchanged"], 0);
    assert_eq!(
        data["manifest"],
        out.join("manifest.json").to_string_lossy().as_ref()
    );
    assert!(data["durationMs"].is_u64());
    assert!(data.get("index").is_none());
}

#[test]
fn failed_render_is_summarized_but_not_counted() {
    let (code, lines, _) = run_json([OsStr::new("render"), codes("PP-00001E.yaml").as_os_str()]);
    assert_eq!(code, 1);
    assert_eq!(
        log_codes(&lines),
        ["PP-000001", "PP-00001E", "PP-000021", "PP-000002"]
    );
    assert_eq!(lines[2]["extendedData"], json!({ "problems": 1 }));
    assert_eq!(lines[3]["extendedData"]["errors"], 1);
}

#[test]
fn write_failure() {
    let dir = tempfile::tempdir().unwrap();
    let blocker = dir.path().join("file");
    std::fs::write(&blocker, "not a directory").unwrap();
    let (code, lines, _) = run_json([
        OsStr::new("render"),
        fixture("valid/full.json").as_os_str(),
        OsStr::new("-o"),
        blocker.join("out").as_os_str(),
    ]);
    assert_eq!(code, 2);
    let line = find(&lines, "PP-000028");
    assert!(
        line["message"]
            .as_str()
            .unwrap()
            .starts_with("cannot write: "),
        "{line}"
    );
}

#[test]
fn render_with_closed_standard_error_still_writes() {
    for format in ["human", "json"] {
        let dir = tempfile::tempdir().unwrap();
        let script = format!(
            "\"$0\" render \"$1\" -o \"$2\" --log-format {format} 2>&-; echo $? > \"$2.code\""
        );
        let status = Command::new("sh")
            .arg("-c")
            .arg(script)
            .arg(env!("CARGO_BIN_EXE_pixel-perfect"))
            .arg(codes("PP-000025.yaml"))
            .arg(dir.path().join("out"))
            .status()
            .unwrap();
        assert!(status.success());
        let code = std::fs::read_to_string(dir.path().join("out.code")).unwrap();
        assert_eq!(code.trim(), "0", "{format}");
        assert!(dir.path().join("out/manifest.json").is_file(), "{format}");
    }
}

#[test]
fn clean_render_lists_removals_before_its_completion() {
    let dir = tempfile::tempdir().unwrap();
    let (_, first) = clean_render(dir.path(), "hero");
    assert_eq!(
        log_codes(&first),
        ["PP-000001", "PP-00003B", "PP-000020", "PP-000002"]
    );
    assert_eq!(first[1]["level"], "info");
    assert_eq!(first[2]["extendedData"]["removed"], 0);

    let (code, second) = clean_render(dir.path(), "knight");
    assert_eq!(code, 0);
    assert_eq!(
        log_codes(&second),
        ["PP-000001", "PP-00003A", "PP-000020", "PP-000002"]
    );
    let hero = dir.path().join("out").join("sprites/hero.png");
    assert_eq!(
        second[1]["position"],
        json!({ "file": hero.to_string_lossy() })
    );
    assert_eq!(second[2]["extendedData"]["removed"], 1);
}

#[test]
fn an_invalid_previous_manifest_is_a_warning() {
    let dir = tempfile::tempdir().unwrap();
    clean_render(dir.path(), "hero");
    let manifest = dir.path().join("out").join("manifest.json");
    let text = std::fs::read_to_string(&manifest).unwrap();
    std::fs::write(&manifest, text.replace("\"sprites/hero", "\"../hero")).unwrap();
    let (code, lines) = clean_render(dir.path(), "knight");
    assert_eq!(code, 0);
    assert_eq!(
        log_codes(&lines),
        ["PP-000001", "PP-00003C", "PP-000020", "PP-000002"]
    );
    assert_eq!(lines[1]["level"], "warn");
    assert_eq!(
        lines[1]["position"],
        json!({ "file": manifest.to_string_lossy(), "pointer": "/files/1/path" })
    );
    assert_eq!(lines[2]["extendedData"]["removed"], 0);
    assert_eq!(lines[3]["level"], "info");
    assert_eq!(
        lines[3]["extendedData"],
        json!({ "exitCode": 0, "errors": 0, "warnings": 1 })
    );
}

#[test]
fn unknown_ids_have_the_worksheet_as_position() {
    let dir = tempfile::tempdir().unwrap();
    let sheet = fixture("valid/watch.json");
    let (code, lines, _) = run_json([
        OsStr::new("render"),
        sheet.as_os_str(),
        OsStr::new("-o"),
        dir.path().as_os_str(),
        OsStr::new("--id"),
        OsStr::new("/sprites/dragon"),
    ]);
    assert_eq!(code, 1);
    let line = find(&lines, "PP-00003E");
    assert_eq!(line["position"], json!({ "file": sheet.to_string_lossy() }));
    assert_eq!(line["extendedData"], json!({ "id": "/sprites/dragon" }));
}

// Import

#[test]
fn import_success() {
    let (_dir, ws, png) = import_case(&rgba_png(&small()));
    let (code, lines, out) = run_json([
        OsStr::new("import"),
        ws.as_os_str(),
        png.as_os_str(),
        OsStr::new("--id"),
        OsStr::new("coin"),
    ]);
    assert_eq!(code, 0);
    assert!(
        out.stdout.is_empty(),
        "{}",
        String::from_utf8_lossy(&out.stdout)
    );
    let line = find(&lines, "PP-00002E");
    assert_eq!(line["position"], json!({ "file": ws.to_string_lossy() }));
    assert_eq!(
        line["extendedData"],
        json!({ "added": ["/palettes/coin", "/sprites/coin"], "width": 3, "height": 2, "colors": 4, "dryRun": false })
    );
}

#[test]
fn import_dry_run_keeps_the_worksheet_on_standard_output() {
    let (_dir, ws, png) = import_case(&rgba_png(&small()));
    let before = std::fs::read_to_string(&ws).unwrap();
    let (code, lines, out) = run_json([
        OsStr::new("import"),
        ws.as_os_str(),
        png.as_os_str(),
        OsStr::new("--id"),
        OsStr::new("coin"),
        OsStr::new("--dry-run"),
    ]);
    assert_eq!(code, 0);
    let printed = String::from_utf8(out.stdout).unwrap();
    assert!(
        printed.starts_with(&before[..20]) && printed.contains("id: coin"),
        "{printed}"
    );
    assert_eq!(find(&lines, "PP-00002E")["extendedData"]["dryRun"], true);
    assert_eq!(std::fs::read_to_string(&ws).unwrap(), before);
}

#[test]
fn import_rejection() {
    let (_dir, ws, png) = import_case(&rgba_png(&small()));
    let (code, lines, _) = run_json([
        OsStr::new("import"),
        ws.as_os_str(),
        png.as_os_str(),
        OsStr::new("--id"),
        OsStr::new("heart"),
    ]);
    assert_eq!(code, 1);
    assert_eq!(
        find(&lines, "PP-00002F")["position"],
        json!({ "file": ws.to_string_lossy(), "pointer": "/sprites/0" })
    );
}

// Usage errors

#[test]
fn unknown_option() {
    let (code, lines, _) = run_json(["render", "hero.json", "--scael", "4"]);
    assert_eq!(code, 2);
    assert_eq!(log_codes(&lines), ["PP-000001", "PP-00002A", "PP-000002"]);
    assert_eq!(lines[0]["extendedData"]["command"], "render");
    assert_eq!(lines[2]["extendedData"]["exitCode"], 2);
    let message = lines[1]["message"].as_str().unwrap();
    assert!(
        message.contains("--scael") && !message.contains('\u{1b}'),
        "{message}"
    );
}

#[test]
fn invalid_option_value() {
    let (code, lines, _) = run_json(["render", "hero.json", "--scale", "0"]);
    assert_eq!(code, 2);
    find(&lines, "PP-00002A");
}

#[test]
fn equals_form_is_recognized() {
    let out = bin()
        .args(["render", "--scael", "4", "--log-format=json"])
        .output()
        .unwrap();
    log_lines(&out.stderr, true);
}

#[test]
fn help_stays_text() {
    let out = run(["--help", "--log-format", "json"]);
    assert_eq!(out.status.code(), Some(0));
    assert!(out.stderr.is_empty());
    assert!(String::from_utf8(out.stdout).unwrap().contains("Usage"));
}

// Panics

#[cfg(debug_assertions)]
#[test]
fn panic_is_a_json_message_followed_by_end() {
    for (mode, text) in [
        ("main", "test panic requested by PIXEL_PERFECT_TEST_PANIC"),
        ("rayon", "test panic on a worker thread"),
    ] {
        let out = bin()
            .args(["validate", "x.yaml", "--log-format", "json"])
            .env("PIXEL_PERFECT_TEST_PANIC", mode)
            .output()
            .unwrap();
        assert_eq!(out.status.code(), Some(101), "{mode}");
        let lines = log_lines(&out.stderr, true);
        assert_eq!(
            log_codes(&lines),
            ["PP-000001", "PP-FFFFFF", "PP-000002"],
            "{mode}"
        );
        assert_eq!(lines[1]["message"], text);
        assert!(lines[1].get("position").is_none());
        assert!(
            lines[1]["extendedData"]["location"]
                .as_str()
                .unwrap()
                .contains("main.rs:")
        );
        assert_eq!(lines[2]["extendedData"]["exitCode"], 101);
    }
}

#[cfg(debug_assertions)]
#[test]
fn panic_in_human_mode_is_rust_text() {
    let out = bin()
        .args(["validate", "x.yaml"])
        .env("PIXEL_PERFECT_TEST_PANIC", "main")
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(101));
    let stderr = String::from_utf8(out.stderr).unwrap();
    assert!(stderr.contains("panicked at"), "{stderr}");
}

// Coverage

/// Extra options for the fixtures of `tests/fixtures/codes/` that need a
/// render; every other fixture is validated.
fn fixture_args(file: &str) -> Vec<&'static str> {
    match &file[..9] {
        "PP-00001C" => vec!["render", "--max-image-size", "1"],
        "PP-00001D" => vec!["render", "--format", "webp"],
        "PP-000023" => vec!["render", "--max-image-size", "8"],
        "PP-00001E" | "PP-00001F" | "PP-000022" | "PP-000024" | "PP-000025" => vec!["render"],
        _ => vec!["validate"],
    }
}

#[test]
fn every_code_is_produced() {
    let dir = tempfile::tempdir().unwrap();
    let out_dir = dir.path().join("out");
    let mut seen = BTreeSet::new();
    let mut record = |lines: &[Value]| seen.extend(log_codes(lines));

    // Worksheet and render problems.
    for entry in std::fs::read_dir(fixture("codes")).unwrap() {
        let path = entry.unwrap().path();
        let name = path.file_name().unwrap().to_str().unwrap().to_owned();
        let mut args: Vec<&OsStr> = fixture_args(&name).into_iter().map(OsStr::new).collect();
        let render = args[0] == "render";
        args.push(path.as_os_str());
        if render {
            args.extend([OsStr::new("-o"), out_dir.as_os_str()]);
        }
        let (_, lines, _) = run_json(&args);
        assert!(
            lines.iter().any(|l| l["code"] == name[..9]),
            "{name} did not produce its code: {lines:#?}"
        );
        record(&lines);
    }
    // Inputs and outputs.
    record(&run_json(["validate", "missing.yaml"]).1);
    record(
        &run_json([
            OsStr::new("validate"),
            fixture("invalid/unsupported.txt").as_os_str(),
        ])
        .1,
    );
    let blocker = dir.path().join("file");
    std::fs::write(&blocker, "x").unwrap();
    record(
        &run_json([
            OsStr::new("render"),
            fixture("valid/full.json").as_os_str(),
            OsStr::new("-o"),
            blocker.join("out").as_os_str(),
        ])
        .1,
    );
    record(&run_json(["render", "x.yaml", "--scael", "4"]).1);

    // Import.
    let png = rgba_png(&small());
    let import = |extra: &[&str], png: &[u8]| {
        let (_dir, ws, png_path) = import_case(png);
        let mut args = vec![ws.into_os_string(), png_path.into_os_string()];
        args.extend(extra.iter().map(|a| a.into()));
        let mut full = vec![OsStr::new("import").to_owned()];
        full.extend(args);
        run_json(&full).1
    };
    record(&import(&["--id", "coin"], &png));
    record(&import(&["--id", "heart"], &png));
    record(&import(&["--id", "x", "--palette-id", "warm"], &png));
    record(&import(&["--id", "a/b", "--export"], &png));
    record(&import(&["--id", "x", "--palette", "nope"], &png));
    record(&import(&["--id", "x", "--palette", "warm"], &png));
    record(&import(&["--id", "x", "--max-colors", "2"], &png));
    record(&import(&["--id", "x", "--scale", "2"], &png));
    record(&import(&["--id", "x"], b"GIF89a"));
    {
        let dir = tempfile::tempdir().unwrap();
        let ws = dir.path().join("flow.yaml");
        std::fs::copy(fixture("import/yaml/flow.yaml"), &ws).unwrap();
        let png_path = dir.path().join("coin.png");
        std::fs::write(&png_path, &png).unwrap();
        record(
            &run_json([
                OsStr::new("import"),
                ws.as_os_str(),
                png_path.as_os_str(),
                OsStr::new("--id"),
                OsStr::new("coin"),
            ])
            .1,
        );
    }
    // Skill.
    record(
        &run_json([
            OsStr::new("skill"),
            OsStr::new("--install"),
            dir.path().join("skills").as_os_str(),
        ])
        .1,
    );
    // Selection, cleanup and prune.
    record(
        &run_json([
            OsStr::new("render"),
            fixture("valid/watch.json").as_os_str(),
            OsStr::new("--id"),
            OsStr::new("/sprites/dragon"),
        ])
        .1,
    );
    {
        let dir = tempfile::tempdir().unwrap();
        let out = dir.path().join("out");
        let prune = |force: bool| {
            let mut args = vec![OsStr::new("prune"), out.as_os_str()];
            args.extend(force.then_some(OsStr::new("--force")));
            run_json(args).1
        };
        std::fs::create_dir(&out).unwrap();
        record(&prune(true)); // no manifest
        record(&clean_render(dir.path(), "hero").1);
        record(&clean_render(dir.path(), "knight").1);
        std::fs::write(out.join("stale.png"), "stale").unwrap();
        record(&prune(false));
        record(&prune(true));
        std::fs::write(out.join("manifest.json"), "{}").unwrap();
        record(&prune(true)); // invalid
        record(&clean_render(dir.path(), "hero").1);
    }
    #[cfg(debug_assertions)]
    {
        let out = bin()
            .args(["validate", "x.yaml", "--log-format", "json"])
            .env("PIXEL_PERFECT_TEST_PANIC", "main")
            .output()
            .unwrap();
        record(&log_lines(&out.stderr, true));
    }

    let mut expected: BTreeSet<String> = Code::ALL.iter().map(|c| c.code().to_owned()).collect();
    // Not reachable from a test: an engine bug, an encoder failure, thread
    // start-up and the file watcher failing.
    for unreachable in [
        Code::ModelMismatch,
        Code::OutputEncode,
        Code::CliThreads,
        Code::WatchFailed,
    ] {
        expected.remove(unreachable.code());
    }
    // Produced by other tests: `watch` (tests/watch.rs), a failed check after
    // a faulty edit, which only a test editor can cause (tests/import.rs), a
    // file that cannot be deleted, which needs Unix permissions or links, and
    // an answer to the question of `prune`, never asked in JSON (tests/prune.rs).
    for elsewhere in [
        Code::WatchMissing,
        Code::ImportVerificationFailed,
        Code::CleanRemoveFailed,
        Code::PruneDeclined,
    ] {
        expected.remove(elsewhere.code());
    }
    #[cfg(not(debug_assertions))]
    expected.remove(Code::InternalPanic.code());
    let missing: Vec<&String> = expected.difference(&seen).collect();
    assert!(missing.is_empty(), "codes not produced: {missing:?}");
}
