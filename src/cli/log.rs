// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The pixel-perfect Authors

//! Messages on standard error, as text (`--log-format human`) or as NDJSON
//! following `schema/logging.schema.json` (`--log-format json`).
//!
//! Every message the CLI prints goes through one [`Sink`]. In `human` mode
//! the text is exactly what the CLI printed before the log format existed;
//! in `json` mode each message is one line, written and flushed at once.
//! Write errors are ignored in both modes: a reader that went away must not
//! stop a render.

use std::any::Any;
use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Duration;

use serde_json::{Map, Value, json};

use pixel_perfect::common::error::{Code, Diagnostic, Level, LoadError, Location};
use pixel_perfect::import::{Imported, Problem};
use pixel_perfect::output::cleanup::{PruneError, Removal, RemoveFailure};
use pixel_perfect::output::manifest;
use pixel_perfect::output::{CleanSkipped, Notice, RenderError, RenderReport};

use crate::skill::Installed;

/// The URN of the log schema, written on the `start` message.
pub const SCHEMA: &str = "urn:pixelPerfect:logging:v1";

/// How messages are written.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LogFormat {
    Human,
    Json,
}

/// One message, before it is written.
#[derive(Debug, Clone, PartialEq)]
pub struct Message {
    pub code: Code,
    /// The level, when it differs from the code's own (only `run/end`).
    pub level: Option<Level>,
    pub message: String,
    pub file: Option<String>,
    pub location: Location,
    pub data: Option<Map<String, Value>>,
}

impl Message {
    pub fn new(code: Code, message: impl Into<String>) -> Self {
        Message {
            code,
            level: None,
            message: message.into(),
            file: None,
            location: Location::Unknown,
            data: None,
        }
    }

    pub fn file(mut self, file: &Path) -> Self {
        self.file = Some(file.to_string_lossy().into_owned());
        self
    }

    pub fn location(mut self, location: Location) -> Self {
        self.location = location;
        self
    }

    pub fn data(mut self, data: Map<String, Value>) -> Self {
        self.data = Some(data);
        self
    }

    pub fn level(&self) -> Level {
        self.level.unwrap_or(self.code.level())
    }

    /// The JSON object of this message, as one line of the log.
    pub fn to_json(&self) -> Value {
        let mut line = Map::new();
        match self.code {
            Code::RunStart => {
                line.insert("phase".into(), "start".into());
                line.insert("$schema".into(), SCHEMA.into());
            }
            Code::RunEnd => {
                line.insert("phase".into(), "end".into());
            }
            _ => {}
        }
        line.insert("level".into(), self.level().as_str().into());
        line.insert("code".into(), self.code.code().into());
        line.insert("domain".into(), self.code.domain().into());
        line.insert("title".into(), self.code.title().into());
        line.insert("message".into(), self.message.clone().into());
        if let Some(file) = &self.file {
            let mut position = Map::new();
            position.insert("file".into(), file.clone().into());
            match &self.location {
                Location::Pointer(p) => {
                    position.insert("pointer".into(), p.clone().into());
                }
                Location::LineColumn { line: l, column } => {
                    position.insert("line".into(), (*l).into());
                    position.insert("column".into(), (*column).into());
                }
                Location::Unknown => {}
            }
            line.insert("position".into(), Value::Object(position));
        }
        if let Some(data) = &self.data {
            line.insert("extendedData".into(), Value::Object(data.clone()));
        }
        Value::Object(line)
    }
}

/// The text of a panic payload: the payload itself when it is a string.
pub fn panic_message(payload: &(dyn Any + Send)) -> String {
    if let Some(s) = payload.downcast_ref::<&str>() {
        (*s).to_owned()
    } else if let Some(s) = payload.downcast_ref::<String>() {
        s.clone()
    } else {
        "panic".to_owned()
    }
}

/// The `internal/panic` message for a panic with `payload` at `location`
/// (`file:line:column`).
pub fn panic_line(payload: &(dyn Any + Send), location: Option<String>) -> Message {
    let mut message = Message::new(Code::InternalPanic, panic_message(payload));
    if let Some(location) = location {
        let mut data = Map::new();
        data.insert("location".into(), location.into());
        message = message.data(data);
    }
    message
}

/// Where every message of a command goes. Safe to share with the panic hook.
#[derive(Debug)]
pub struct Sink {
    format: LogFormat,
    errors: AtomicUsize,
    warnings: AtomicUsize,
}

impl Sink {
    pub fn new(format: LogFormat) -> Self {
        Sink {
            format,
            errors: AtomicUsize::new(0),
            warnings: AtomicUsize::new(0),
        }
    }

    pub fn format(&self) -> LogFormat {
        self.format
    }

    /// Writes `message` as JSON, or `human` as text. `human` is `None` for
    /// messages that have no text form.
    fn emit(&self, message: Message, human: Option<String>) {
        if message.code != Code::RenderFailed {
            match message.level() {
                Level::Error => {
                    self.errors.fetch_add(1, Ordering::Relaxed);
                }
                Level::Warn => {
                    self.warnings.fetch_add(1, Ordering::Relaxed);
                }
                Level::Info => {}
            }
        }
        let text = match self.format {
            LogFormat::Json => message.to_json().to_string(),
            LogFormat::Human => match human {
                Some(text) => text,
                None => return,
            },
        };
        let mut err = std::io::stderr().lock();
        let _ = writeln!(err, "{text}");
        let _ = err.flush();
    }

    /// `run/start`: the first message.
    pub fn start(&self, command: Option<&str>) {
        let mut data = Map::new();
        data.insert("version".into(), env!("CARGO_PKG_VERSION").into());
        if let Some(command) = command {
            data.insert("command".into(), command.into());
        }
        let text = match command {
            Some(c) => format!("pixel-perfect {} {c}", env!("CARGO_PKG_VERSION")),
            None => format!("pixel-perfect {}", env!("CARGO_PKG_VERSION")),
        };
        self.emit(Message::new(Code::RunStart, text).data(data), None);
    }

    /// `run/end`: the last message.
    pub fn end(&self, exit_code: u8) {
        let errors = self.errors.load(Ordering::Relaxed);
        let warnings = self.warnings.load(Ordering::Relaxed);
        let mut message = Message::new(
            Code::RunEnd,
            format!(
                "exit code {exit_code}: {errors} error{}, {warnings} warning{}",
                plural(errors),
                plural(warnings)
            ),
        )
        .data(
            json!({ "exitCode": exit_code, "errors": errors, "warnings": warnings })
                .as_object()
                .cloned()
                .unwrap_or_default(),
        );
        message.level = Some(if exit_code == 0 {
            Level::Info
        } else {
            Level::Error
        });
        self.emit(message, None);
    }

    /// A problem in the worksheet at `file`.
    pub fn diagnostic(&self, file: &Path, d: &Diagnostic) {
        let mut message = Message::new(d.code, d.message.clone())
            .file(file)
            .location(d.location.clone());
        message.data = d.data.clone();
        let human = match d.code {
            // About the command line: there is no place in the file to show.
            Code::ExportUnknownId => format!("{}: {}", file.display(), d.message),
            _ => format!("{}: {d}", file.display()),
        };
        self.emit(message, Some(human));
    }

    /// Information about the render of `file`.
    pub fn notice(&self, file: &Path, notice: &Notice) {
        let message = Message::new(notice.code, notice.message.clone())
            .file(file)
            .location(Location::pointer(notice.pointer.clone()))
            .data(notice.data.clone());
        self.emit(message, Some(format!("{}: note: {notice}", file.display())));
    }

    /// A worksheet that cannot be read or has no known format. An invalid
    /// worksheet is reported with [`Sink::diagnostic`] instead.
    pub fn load_error(&self, e: &LoadError) {
        let mut message = Message::new(e.code(), e.message());
        if let Some(path) = e.path() {
            message = message.file(path);
        }
        self.emit(message, Some(e.to_string()));
    }

    /// A render of `file` that failed after its plan was accepted.
    pub fn render_error(&self, file: &Path, e: &RenderError) {
        let message = match e {
            RenderError::Plan(_) => Message::new(e.code(), e.to_string()).file(file),
            RenderError::Encode { pointer, source } => Message::new(e.code(), source.to_string())
                .file(file)
                .location(Location::pointer(pointer.clone())),
            RenderError::Io { path, source } => {
                Message::new(e.code(), format!("cannot write: {source}")).file(path)
            }
        };
        self.emit(message, Some(e.to_string()));
    }

    /// An import that did not happen.
    pub fn problem(&self, p: &Problem) {
        let mut message = Message::new(p.code, p.message.clone());
        if let Some(file) = &p.file {
            message = message.file(file);
            if let Some(pointer) = &p.pointer {
                message = message.location(Location::pointer(pointer.clone()));
            }
        }
        self.emit(message, Some(p.to_string()));
    }

    /// Any other problem: `human` is the text form, `message` the text of
    /// the JSON message.
    pub fn error(&self, code: Code, file: Option<&Path>, message: String, human: String) {
        let mut m = Message::new(code, message);
        if let Some(file) = file {
            m = m.file(file);
        }
        self.emit(m, Some(human));
    }

    /// `--clean` deletes nothing, because of the manifest at `manifest`.
    pub fn clean_skipped(&self, manifest: &Path, why: &CleanSkipped) {
        let file = manifest.display();
        match why {
            CleanSkipped::NoManifest => self.emit(
                Message::new(
                    Code::CleanNoManifest,
                    "no previous manifest; nothing to clean",
                )
                .file(manifest),
                Some(format!("no previous manifest at {file}; nothing to clean")),
            ),
            CleanSkipped::InvalidManifest(problem) => {
                let text = format!("cannot use the previous manifest, nothing cleaned: {problem}");
                let mut message = Message::new(Code::CleanInvalidManifest, text.clone());
                message = message.file(manifest);
                let mut place = file.to_string();
                if let manifest::Problem::Invalid {
                    pointer: Some(pointer),
                    ..
                } = problem
                {
                    let location = Location::pointer(pointer.clone());
                    place = format!("{place}: {location}");
                    message = message.location(location);
                }
                self.emit(message, Some(format!("warning: {place}: {text}")));
            }
        }
    }

    /// What `--clean` or `prune` deleted, and what it could not.
    pub fn removal(&self, removed: &[PathBuf], failures: &[RemoveFailure]) {
        for path in removed {
            self.emit(
                Message::new(Code::CleanRemoved, "removed").file(path),
                Some(format!("removed {}", path.display())),
            );
        }
        for RemoveFailure { path, reason } in failures {
            self.emit(
                Message::new(Code::CleanRemoveFailed, format!("cannot remove: {reason}"))
                    .file(path),
                Some(format!(
                    "warning: cannot remove {}: {reason}",
                    path.display()
                )),
            );
        }
    }

    /// `prune` cannot use the directory `dir`.
    pub fn prune_error(&self, dir: &Path, e: &PruneError) {
        let manifest = dir.join(manifest::FILE_NAME);
        let message = match e {
            PruneError::NoManifest => Message::new(
                Code::PruneNoManifest,
                "no manifest here: not the output path of a render",
            )
            .file(&manifest),
            PruneError::Unreadable { path, reason } => {
                Message::new(Code::InputUnreadable, reason.clone()).file(path)
            }
            PruneError::InvalidManifest { message, pointer } => {
                let m = Message::new(Code::PruneInvalidManifest, message.clone()).file(&manifest);
                match pointer {
                    Some(pointer) => m.location(Location::pointer(pointer.clone())),
                    None => m,
                }
            }
        };
        let file = message.file.as_deref().unwrap_or_default();
        let human = match &message.location {
            Location::Unknown => format!("{file}: {}", message.message),
            place => format!("{file}: {place}: {}", message.message),
        };
        self.emit(message, Some(human));
    }

    /// `prune` would delete files of `dir` but cannot ask, because of `why`.
    pub fn prune_needs_force(&self, dir: &Path, why: &str) {
        let text =
            format!("prune needs confirmation, but {why}; use --force to delete without asking");
        let human = format!("error: {text}");
        self.emit(
            Message::new(Code::PruneConfirmationRequired, text).file(dir),
            Some(human),
        );
    }

    /// The user did not confirm `prune`.
    pub fn prune_declined(&self, dir: &Path) {
        let text = "nothing deleted";
        self.emit(
            Message::new(Code::PruneDeclined, text).file(dir),
            Some(text.into()),
        );
    }

    /// `prune` finished on `dir`.
    pub fn prune_completed(&self, dir: &Path, removal: &Removal) {
        let mut data = Map::new();
        data.insert("removed".into(), removal.removed.len().into());
        data.insert("failed".into(), removal.failures.len().into());
        let text = format!("pruned {} files and directories", removal.removed.len());
        self.emit(
            Message::new(Code::PruneCompleted, text.clone())
                .file(dir)
                .data(data),
            Some(text),
        );
    }

    /// A successful render of `file`. `removed` counts what `--clean`
    /// deleted, if it was given. `index` is the render number of `watch`;
    /// `render` has none and prints nothing in `human` mode.
    pub fn render_completed(
        &self,
        file: &Path,
        report: &RenderReport,
        removed: Option<usize>,
        manifest: &Path,
        elapsed: Duration,
        index: Option<usize>,
    ) {
        let mut data = Map::new();
        data.insert("written".into(), report.written.into());
        data.insert("unchanged".into(), report.unchanged.into());
        data.insert(
            "manifest".into(),
            manifest.to_string_lossy().into_owned().into(),
        );
        data.insert("durationMs".into(), (elapsed.as_millis() as u64).into());
        if let Some(n) = removed {
            data.insert("removed".into(), n.into());
        }
        if let Some(n) = index {
            data.insert("index".into(), n.into());
        }
        let text = format!(
            "rendered: {} written, {} unchanged, {}{} ms",
            report.written,
            report.unchanged,
            removed.map_or(String::new(), |n| format!("{n} removed, ")),
            elapsed.as_millis()
        );
        let human = index.map(|n| format!("[{n}] {text}"));
        self.emit(
            Message::new(Code::RenderCompleted, text)
                .file(file)
                .data(data),
            human,
        );
    }

    /// A failed render of `file`, after its problems were reported.
    pub fn render_failed(&self, file: &Path, problems: usize, index: Option<usize>) {
        let mut data = Map::new();
        data.insert("problems".into(), problems.into());
        if let Some(n) = index {
            data.insert("index".into(), n.into());
        }
        let text = format!(
            "failed: {problems} {}",
            if problems == 1 {
                "diagnostic"
            } else {
                "diagnostics"
            }
        );
        let human = index.map(|n| format!("[{n}] {text}"));
        self.emit(
            Message::new(Code::RenderFailed, text).file(file).data(data),
            human,
        );
    }

    /// The skill was installed into `installed.dir`.
    pub fn skill_installed(&self, installed: &Installed) {
        let mut data = Map::new();
        data.insert("written".into(), installed.written.into());
        data.insert("unchanged".into(), installed.unchanged.into());
        let text = format!(
            "skill installed: {} written, {} unchanged",
            installed.written, installed.unchanged
        );
        let human = format!("{}: {text}", installed.dir.display());
        self.emit(
            Message::new(Code::SkillInstalled, text)
                .file(&installed.dir)
                .data(data),
            Some(human),
        );
    }

    /// `watch` waits for a deleted worksheet.
    pub fn missing(&self, file: &Path) {
        let text = "missing, waiting for it to come back";
        self.emit(
            Message::new(Code::WatchMissing, text).file(file),
            Some(format!("{}: {text}", file.display())),
        );
    }

    /// A successful import into `file`. In `human` mode the summary goes to
    /// standard output, or to standard error with `--dry-run`; in `json`
    /// mode it is a message on standard error.
    pub fn imported(&self, file: &Path, imported: &Imported, dry_run: bool) {
        match self.format {
            LogFormat::Human if !dry_run => {
                let mut out = std::io::stdout().lock();
                let _ = writeln!(out, "{}", imported.summary);
                let _ = out.flush();
            }
            LogFormat::Human => self.emit(
                Message::new(Code::ImportCompleted, ""),
                Some(imported.summary.clone()),
            ),
            LogFormat::Json => {
                let mut data = Map::new();
                data.insert("added".into(), json!(imported.added));
                data.insert("width".into(), imported.width.into());
                data.insert("height".into(), imported.height.into());
                data.insert("colors".into(), imported.colors.into());
                data.insert("dryRun".into(), dry_run.into());
                let prefix = format!("{}: ", file.display());
                let text = imported
                    .summary
                    .strip_prefix(&prefix)
                    .unwrap_or(&imported.summary)
                    .to_owned();
                self.emit(
                    Message::new(Code::ImportCompleted, text)
                        .file(file)
                        .data(data),
                    None,
                );
            }
        }
    }

    /// A panic, from the panic hook (`json` mode only).
    pub fn panic(&self, payload: &(dyn Any + Send), location: Option<String>) {
        self.emit(panic_line(payload, location), None);
    }
}

fn plural(n: usize) -> &'static str {
    if n == 1 { "" } else { "s" }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn panic_line_with_string_payload_and_location() {
        let payload: Box<dyn Any + Send> = Box::new("index out of bounds");
        let line = panic_line(payload.as_ref(), Some("src/render.rs:12:5".into())).to_json();
        assert_eq!(
            line,
            json!({
                "level": "error", "code": "PP-FFFFFF", "domain": "internal", "title": "panic",
                "message": "index out of bounds",
                "extendedData": { "location": "src/render.rs:12:5" }
            })
        );
    }

    #[test]
    fn panic_line_with_formatted_payload() {
        let payload: Box<dyn Any + Send> = Box::new(String::from("bad tick 7"));
        let line = panic_line(payload.as_ref(), None).to_json();
        assert_eq!(line["message"], "bad tick 7");
        assert!(line.get("extendedData").is_none());
    }

    #[test]
    fn panic_line_with_other_payload() {
        let payload: Box<dyn Any + Send> = Box::new(42u32);
        assert_eq!(panic_line(payload.as_ref(), None).message, "panic");
    }

    #[test]
    fn root_pointer_is_empty() {
        let line = Message::new(Code::SchemaViolation, "x")
            .file(Path::new("a.json"))
            .location(Location::pointer(""))
            .to_json();
        assert_eq!(line["position"], json!({ "file": "a.json", "pointer": "" }));
    }

    #[test]
    fn phases_and_schema() {
        let start = Message::new(Code::RunStart, "x").to_json();
        assert_eq!(start["phase"], "start");
        assert_eq!(start["$schema"], SCHEMA);
        let end = Message::new(Code::RunEnd, "x").to_json();
        assert_eq!(end["phase"], "end");
        assert!(end.get("$schema").is_none());
        let process = Message::new(Code::SpriteRowWidth, "x").to_json();
        assert!(process.get("phase").is_none());
        assert!(process.get("position").is_none());
    }
}
