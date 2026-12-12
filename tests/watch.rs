// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The pixel-perfect Authors

//! `pixel-perfect watch` end to end: the real binary, a real file watcher and
//! a worksheet edited on disk. Every wait polls for up to 10 s, so a slow
//! machine makes these tests slower, not flaky.

mod common;

use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant, SystemTime};

const TIMEOUT: Duration = Duration::from_secs(10);

/// A running `watch` on a copy of `tests/fixtures/valid/watch.json`, with its
/// standard error captured in a file. Killed when dropped.
struct Watch {
    child: Child,
    dir: tempfile::TempDir,
}

impl Watch {
    fn start() -> Watch {
        Watch::start_with(&[])
    }

    /// Starts `watch` with `extra` options.
    fn start_with(extra: &[&str]) -> Watch {
        Watch::start_over(None, extra)
    }

    /// Starts `watch` with `extra` options, over an output directory that
    /// already has `manifest` as its manifest.
    fn start_over(manifest: Option<&str>, extra: &[&str]) -> Watch {
        let dir = tempfile::tempdir().unwrap();
        std::fs::copy(
            common::fixture("valid/watch.json"),
            dir.path().join("watch.json"),
        )
        .unwrap();
        if let Some(manifest) = manifest {
            std::fs::create_dir(dir.path().join("out")).unwrap();
            std::fs::write(dir.path().join("out/manifest.json"), manifest).unwrap();
        }
        let log = std::fs::File::create(dir.path().join("watch.log")).unwrap();
        let child = Command::new(env!("CARGO_BIN_EXE_pixel-perfect"))
            .args(["watch", "watch.json", "-o", "out"])
            .args(extra)
            .current_dir(dir.path())
            .stdout(Stdio::null())
            .stderr(log)
            .spawn()
            .unwrap();
        let watch = Watch { child, dir };
        watch.wait_for_renders(1);
        watch
    }

    fn path(&self, relative: &str) -> PathBuf {
        self.dir.path().join(relative)
    }

    fn log(&self) -> String {
        std::fs::read_to_string(self.path("watch.log")).unwrap_or_default()
    }

    /// Render attempts reported so far, successful or not.
    fn renders(&self) -> usize {
        self.log()
            .lines()
            .filter(|l| {
                l.contains("] rendered:")
                    || l.contains("] failed:")
                    || l.contains("\"PP-000020\"")
                    || l.contains("\"PP-000021\"")
            })
            .count()
    }

    fn wait_for_renders(&self, n: usize) {
        wait_until(|| self.renders() >= n, || self.log());
    }

    /// Writes the worksheet in place, as most editors do.
    fn save(&self, text: &str) {
        std::fs::write(self.path("watch.json"), text).unwrap();
    }

    fn running(&mut self) -> bool {
        self.child.try_wait().unwrap().is_none()
    }
}

impl Drop for Watch {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

fn wait_until(mut done: impl FnMut() -> bool, context: impl Fn() -> String) {
    let start = Instant::now();
    while !done() {
        assert!(start.elapsed() < TIMEOUT, "timed out; log:\n{}", context());
        std::thread::sleep(Duration::from_millis(20));
    }
}

/// The fixture with sprite `hero` drawn as `lines`.
fn worksheet(hero: [&str; 2]) -> String {
    let text = std::fs::read_to_string(common::fixture("valid/watch.json")).unwrap();
    text.replace(
        r#"["rg", "gr"]"#,
        &format!(r#"["{}", "{}"]"#, hero[0], hero[1]),
    )
}

fn mtime(path: &Path) -> SystemTime {
    std::fs::metadata(path).unwrap().modified().unwrap()
}

/// Sets the modification time of `path` an hour in the past, so a rewrite is
/// visible whatever the file system's time resolution.
fn age(path: &Path) -> SystemTime {
    let past = SystemTime::now() - Duration::from_secs(3600);
    std::fs::File::options()
        .write(true)
        .open(path)
        .unwrap()
        .set_modified(past)
        .unwrap();
    mtime(path)
}

#[test]
fn edit_triggers_a_render() {
    let watch = Watch::start();
    let hero = watch.path("out/sprites/hero.png");
    let before = std::fs::read(&hero).unwrap();
    let coin_time = age(&watch.path("out/sprites/coin.png"));
    watch.save(&worksheet(["gg", "rr"]));
    wait_until(|| std::fs::read(&hero).unwrap() != before, || watch.log());
    watch.wait_for_renders(2);
    assert_eq!(mtime(&watch.path("out/sprites/coin.png")), coin_time);
    assert!(
        watch.log().contains("[2] rendered: 1 written, 2 unchanged"),
        "{}",
        watch.log()
    );
}

#[test]
fn save_by_rename_is_detected_every_time() {
    let watch = Watch::start();
    let hero = watch.path("out/sprites/hero.png");
    for (n, lines) in [(2, ["gg", "rr"]), (3, ["rr", "rr"])] {
        let before = std::fs::read(&hero).unwrap();
        let tmp = watch.path("watch.json.tmp");
        std::fs::write(&tmp, worksheet(lines)).unwrap();
        std::fs::rename(&tmp, watch.path("watch.json")).unwrap();
        wait_until(|| std::fs::read(&hero).unwrap() != before, || watch.log());
        watch.wait_for_renders(n);
    }
}

#[test]
fn error_keeps_the_last_output_until_fixed() {
    let mut watch = Watch::start();
    let hero = watch.path("out/sprites/hero.png");
    let before = std::fs::read(&hero).unwrap();
    watch.save("{\n  \"palettes\": [\n");
    watch.wait_for_renders(2);
    let log = watch.log();
    assert!(log.contains("watch.json: 3:"), "line and column: {log}");
    assert!(log.contains("[2] failed: 1 diagnostic"), "{log}");
    assert_eq!(std::fs::read(&hero).unwrap(), before);
    assert!(watch.running());
    watch.save(&worksheet(["gg", "rr"]));
    wait_until(|| std::fs::read(&hero).unwrap() != before, || watch.log());
    watch.wait_for_renders(3);
    assert!(watch.log().contains("[3] rendered:"), "{}", watch.log());
}

#[test]
fn idle_watch_does_not_render_again() {
    // Each render reads the worksheet; the access events this causes must
    // not trigger another render.
    let watch = Watch::start();
    std::thread::sleep(Duration::from_secs(1));
    assert_eq!(watch.renders(), 1, "{}", watch.log());
}

#[test]
fn missing_worksheet_at_start_is_a_usage_error() {
    let dir = tempfile::tempdir().unwrap();
    let output = Command::new(env!("CARGO_BIN_EXE_pixel-perfect"))
        .args(["watch", "missing.json"])
        .current_dir(dir.path())
        .output()
        .unwrap();
    assert_eq!(output.status.code(), Some(2));
    let stderr = String::from_utf8(output.stderr).unwrap();
    assert!(
        stderr.contains("missing.json: cannot read file"),
        "{stderr}"
    );
}

#[cfg(unix)]
#[test]
fn interrupt_ends_watch_with_code_0() {
    let mut watch = Watch::start();
    let status = Command::new("kill")
        .args(["-INT", &watch.child.id().to_string()])
        .status()
        .unwrap();
    assert!(status.success());
    let start = Instant::now();
    let code = loop {
        if let Some(status) = watch.child.try_wait().unwrap() {
            break status.code();
        }
        assert!(start.elapsed() < TIMEOUT, "still running");
        std::thread::sleep(Duration::from_millis(20));
    };
    assert_eq!(code, Some(0), "{}", watch.log());
    let manifest: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(watch.path("out/manifest.json")).unwrap())
            .unwrap();
    for entry in manifest["files"].as_array().unwrap() {
        let path = entry["path"].as_str().unwrap();
        assert!(watch.path("out").join(path).is_file(), "{path}");
    }
}

/// The two drawings of `hero` the saves alternate between.
fn alternate(i: usize) -> [&'static str; 2] {
    if i.is_multiple_of(2) {
        ["gg", "rr"]
    } else {
        ["rr", "gg"]
    }
}

/// `hero.png` as `pixel-perfect render` writes it for the fixture with sprite
/// `hero` drawn as `lines`.
fn rendered_hero(lines: [&str; 2]) -> Vec<u8> {
    let dir = tempfile::tempdir().unwrap();
    let sheet = dir.path().join("watch.json");
    std::fs::write(&sheet, worksheet(lines)).unwrap();
    let status = Command::new(env!("CARGO_BIN_EXE_pixel-perfect"))
        .args([
            "render",
            sheet.to_str().unwrap(),
            "-o",
            dir.path().join("out").to_str().unwrap(),
        ])
        .status()
        .unwrap();
    assert!(status.success());
    std::fs::read(dir.path().join("out/sprites/hero.png")).unwrap()
}

#[test]
fn a_burst_of_saves_gives_few_renders() {
    // The file watcher delays and groups events, so the gaps the watch sees
    // are not the gaps between the saves, and the exact number of renders
    // is not predictable here; the unit tests in `src/cli/watch.rs` check it.
    // End to end: a burst is debounced, and its last save is rendered.
    let watch = Watch::start();
    let hero = watch.path("out/sprites/hero.png");
    for (burst, (writes, apart)) in [(3, 40), (10, 100)].into_iter().enumerate() {
        let before = watch.renders();
        for i in 0..writes {
            watch.save(&worksheet(alternate(i)));
            std::thread::sleep(Duration::from_millis(apart));
        }
        let expected = rendered_hero(alternate(writes - 1));
        wait_until(|| std::fs::read(&hero).unwrap() == expected, || watch.log());
        // Well past the quiet interval, so late events have been rendered.
        std::thread::sleep(Duration::from_millis(600));
        let renders = watch.renders() - before;
        assert!(
            (1..=writes.div_ceil(2)).contains(&renders),
            "burst {burst}: {writes} saves {apart} ms apart gave {renders} \
             renders; log:\n{}",
            watch.log()
        );
    }
}

#[test]
fn saves_that_never_pause_still_render() {
    let watch = Watch::start();
    let start = Instant::now();
    let mut i = 0;
    while start.elapsed() < Duration::from_secs(5) {
        watch.save(&worksheet(alternate(i)));
        i += 1;
        std::thread::sleep(Duration::from_millis(50));
    }
    let during = watch.renders() - 1;
    assert!(
        during >= 2,
        "renders while saving every 50 ms for 5 s: {during}; log:\n{}",
        watch.log()
    );
    // The last save is rendered too: the output matches it.
    let expected = rendered_hero(alternate(i - 1));
    let hero = watch.path("out/sprites/hero.png");
    wait_until(|| std::fs::read(&hero).unwrap() == expected, || watch.log());
}

#[cfg(unix)]
#[test]
fn json_log_of_a_watch_session() {
    let mut watch = Watch::start_with(&["--log-format", "json"]);
    watch.save("{\n  \"palettes\": [\n");
    watch.wait_for_renders(2);
    std::fs::remove_file(watch.path("watch.json")).unwrap();
    wait_until(|| watch.log().contains("\"PP-00002D\""), || watch.log());
    let status = Command::new("kill")
        .args(["-INT", &watch.child.id().to_string()])
        .status()
        .unwrap();
    assert!(status.success());
    let start = Instant::now();
    let code = loop {
        if let Some(status) = watch.child.try_wait().unwrap() {
            break status.code();
        }
        assert!(start.elapsed() < TIMEOUT, "still running");
        std::thread::sleep(Duration::from_millis(20));
    };
    assert_eq!(code, Some(0), "{}", watch.log());

    let lines = common::log_lines(watch.log().as_bytes(), true);
    let codes = common::log_codes(&lines);
    assert_eq!(
        codes,
        [
            "PP-000001",
            "PP-000020",
            "PP-000003",
            "PP-000021",
            "PP-00002D",
            "PP-000002"
        ],
        "{}",
        watch.log()
    );
    assert_eq!(lines[0]["extendedData"]["command"], "watch");
    assert_eq!(lines[1]["extendedData"]["index"], 1);
    assert_eq!(lines[3]["extendedData"]["index"], 2);
    assert_eq!(lines[3]["extendedData"]["problems"], 1);
    assert_eq!(
        lines[4]["position"],
        serde_json::json!({ "file": "watch.json" })
    );
    assert_eq!(
        lines[5]["extendedData"],
        serde_json::json!({ "exitCode": 0, "errors": 1, "warnings": 0 })
    );
}

/// The fixture with sprite `hero` called `id`.
fn renamed(id: &str) -> String {
    worksheet(["rg", "gr"]).replace("\"hero\"", &format!("\"{id}\""))
}

#[test]
fn clean_removes_the_file_of_a_renamed_sprite() {
    let watch = Watch::start_with(&["--clean"]);
    let (hero, knight) = (
        watch.path("out/sprites/hero.png"),
        watch.path("out/sprites/knight.png"),
    );
    watch.save("{");
    watch.wait_for_renders(2);
    assert!(hero.is_file(), "a failed render cleans nothing");
    watch.save(&renamed("knight"));
    wait_until(|| knight.is_file(), || watch.log());
    watch.wait_for_renders(3);
    assert!(!hero.exists());
    let log = watch.log().replace('\\', "/");
    assert!(log.contains("removed out/sprites/hero.png\n"), "{log}");
    assert!(
        log.contains("[3] rendered: 2 written, 1 unchanged, 1 removed, "),
        "{log}"
    );
}

#[test]
fn an_invalid_manifest_at_start_is_reported_once() {
    let watch = Watch::start_over(Some("not json"), &["--clean", "--log-format", "json"]);
    watch.save(&renamed("knight"));
    let hero = watch.path("out/sprites/hero.png");
    wait_until(|| !hero.exists(), || watch.log());
    watch.wait_for_renders(2);
    let lines = common::log_lines(watch.log().as_bytes(), false);
    assert_eq!(
        common::log_codes(&lines),
        [
            "PP-000001",
            "PP-00003C",
            "PP-000020",
            "PP-00003A",
            "PP-000020"
        ],
        "{}",
        watch.log()
    );
}

#[test]
fn deleting_the_selected_sprite_fails_the_render_only() {
    let mut watch = Watch::start_with(&["--id", "/sprites/hero"]);
    assert!(!watch.path("out/sprites/coin.png").exists());
    watch.save(&renamed("knight"));
    watch.wait_for_renders(2);
    let log = watch.log();
    assert!(log.contains("[2] failed: 1 diagnostic"), "{log}");
    assert!(log.contains("/sprites/hero"), "{log}");
    assert!(watch.running());
    watch.save(&worksheet(["gg", "rr"]));
    watch.wait_for_renders(3);
    assert!(watch.log().contains("[3] rendered:"), "{}", watch.log());
}
