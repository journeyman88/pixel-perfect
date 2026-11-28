// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The pixel-perfect Authors

use std::ffi::OsString;
use std::panic::{self, AssertUnwindSafe};
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::sync::OnceLock;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc;
use std::time::{Duration, Instant};

use clap::{Args, Parser, Subcommand, ValueEnum};
use notify::{RecursiveMode, Watcher};
use pixel_perfect::export::{self, OutputFormat, RenderError, RenderOptions, RenderReport};
use pixel_perfect::import::{self, ImportError, ImportOptions};
use pixel_perfect::log::{LogFormat, Sink};
use pixel_perfect::{Code, LoadError, ResolvedWorksheet, watch};

/// Renders lossless pixel art from declarative worksheets.
#[derive(Parser)]
#[command(version, about)]
struct Cli {
    /// Format of the messages on standard error: text, or one JSON object
    /// per line (see schema/logging.schema.json).
    #[arg(long, global = true, value_enum, default_value_t = Log::Human)]
    log_format: Log,
    #[command(subcommand)]
    command: Command,
}

#[derive(Clone, Copy, ValueEnum)]
enum Log {
    Human,
    Json,
}

#[derive(Subcommand)]
enum Command {
    /// Validate worksheets (.json, .yaml, .yml, .toml) without rendering.
    Validate {
        /// Worksheet files to validate.
        #[arg(required = true)]
        files: Vec<PathBuf>,
    },
    /// Render the exported resources of a worksheet to image files.
    Render {
        #[command(flatten)]
        args: RenderArgs,
    },
    /// Render a worksheet, then render it again every time it is saved.
    ///
    /// Takes the same options as `render`. An invalid worksheet prints its
    /// diagnostics and keeps the last good output; Ctrl+C stops watching.
    Watch {
        #[command(flatten)]
        args: RenderArgs,
    },
    /// Add a PNG to a worksheet as a new palette and sprite, losslessly.
    ///
    /// Only the new entries are inserted: comments and formatting are kept.
    /// The result is validated and rendered before the file is replaced.
    Import {
        /// Worksheet to add to (.json, .yaml, .yml, .toml); edited in place.
        worksheet: PathBuf,
        /// PNG image to import.
        png: PathBuf,
        /// Id of the new sprite (and of the new palette, unless --palette-id).
        #[arg(long)]
        id: String,
        /// Reuse this palette of the worksheet instead of creating one.
        #[arg(long, value_name = "ID", conflicts_with = "palette_id")]
        palette: Option<String>,
        /// Id of the new palette (default: the sprite id).
        #[arg(long, value_name = "ID")]
        palette_id: Option<String>,
        /// The PNG is an N x enlargement: each N x N block becomes one pixel.
        #[arg(long, default_value_t = 1, value_parser = clap::value_parser!(u32).range(1..=64))]
        scale: u32,
        /// Description of the new sprite.
        #[arg(long)]
        description: Option<String>,
        /// Also add the sprite to the worksheet's `exports` list, if it has one.
        #[arg(long)]
        export: bool,
        /// Most distinct colors to accept; the importer never quantizes.
        #[arg(long, value_name = "N", default_value_t = import::DEFAULT_MAX_COLORS)]
        max_colors: usize,
        /// Print the resulting worksheet instead of writing it.
        #[arg(long)]
        dry_run: bool,
    },
}

impl Command {
    fn name(&self) -> &'static str {
        match self {
            Command::Validate { .. } => "validate",
            Command::Render { .. } => "render",
            Command::Watch { .. } => "watch",
            Command::Import { .. } => "import",
        }
    }
}

/// The subcommand names, for `run/start` when the command line does not parse.
const COMMANDS: &[&str] = &["validate", "render", "watch", "import"];

/// The worksheet and render options, shared by `render` and `watch` so that
/// the two commands always accept the same options.
#[derive(Args)]
struct RenderArgs {
    /// Worksheet file (.json, .yaml, .yml, .toml).
    worksheet: PathBuf,
    /// Root output directory; files go to <collection>/<name>.<format>.
    #[arg(short = 'o', long, default_value = ".")]
    output_path: PathBuf,
    /// Output image format.
    #[arg(long, value_enum, default_value_t = Format::Png)]
    format: Format,
    /// Integer upscale factor (each pixel becomes an N x N block).
    #[arg(long, default_value_t = 1, value_parser = clap::value_parser!(u32).range(1..=64))]
    scale: u32,
    /// Name files by the BLAKE2b-64 hash of their id (any id works).
    #[arg(long)]
    safe_build: bool,
    /// Write animations as one still image per frame, under <collection>/<name>/.
    #[arg(long)]
    single_frames: bool,
    /// Largest image the engine may build, as RGBA8 bytes: a number with an
    /// optional KiB/MiB/GiB/TiB suffix, or "none". A guard against
    /// mistakes, not a memory budget.
    #[arg(long, value_name = "SIZE", default_value = "1GiB", value_parser = parse_max_image_size)]
    max_image_size: MaxImageSize,
    /// Worker threads for rendering and encoding (default: the number of
    /// physical CPU cores, or RAYON_NUM_THREADS if set). Output does not
    /// depend on it.
    #[arg(long, value_name = "N", value_parser = clap::value_parser!(u16).range(1..))]
    threads: Option<u16>,
}

impl RenderArgs {
    fn options(&self) -> RenderOptions {
        RenderOptions {
            output_path: self.output_path.clone(),
            format: match self.format {
                Format::Png => OutputFormat::Png,
                Format::Webp => OutputFormat::Webp,
            },
            scale: self.scale,
            safe_build: self.safe_build,
            single_frames: self.single_frames,
            max_image_size: self.max_image_size.0,
        }
    }
}

/// Parsed `--max-image-size`: `None` means no limit. A newtype, because clap
/// would treat a bare `Option` as an optional argument.
#[derive(Clone, Copy)]
struct MaxImageSize(Option<u64>);

fn parse_max_image_size(text: &str) -> Result<MaxImageSize, String> {
    export::parse_size(text).map(MaxImageSize)
}

#[derive(Clone, Copy, ValueEnum)]
enum Format {
    Png,
    Webp,
}

/// Success.
const OK: u8 = 0;
/// At least one worksheet or the export request is invalid.
const INVALID: u8 = 1;
/// Usage error, unreadable or unsupported file, or write failure.
const USAGE: u8 = 2;
/// A panic: the exit code Rust uses for one.
const PANIC: u8 = 101;

/// The sink of the command, shared with the panic hook.
static SINK: OnceLock<Sink> = OnceLock::new();

fn main() -> ExitCode {
    let cli = match Cli::try_parse() {
        Ok(cli) => cli,
        Err(e) => return ExitCode::from(usage_error(&e)),
    };
    let format = match cli.log_format {
        Log::Human => LogFormat::Human,
        Log::Json => LogFormat::Json,
    };
    let sink: &'static Sink = SINK.get_or_init(|| Sink::new(format));
    if format == LogFormat::Json {
        panic::set_hook(Box::new(|info| {
            let location = info
                .location()
                .map(|l| format!("{}:{}:{}", l.file(), l.line(), l.column()));
            if let Some(sink) = SINK.get() {
                sink.panic(info.payload(), location);
            }
        }));
    }
    sink.start(Some(cli.command.name()));
    let code = match format {
        LogFormat::Human => run(cli.command, sink),
        // A panic that reaches the command still ends the log with `run/end`.
        LogFormat::Json => {
            panic::catch_unwind(AssertUnwindSafe(|| run(cli.command, sink))).unwrap_or(PANIC)
        }
    };
    sink.end(code);
    ExitCode::from(code)
}

/// Runs the command, returning its exit code.
fn run(command: Command, sink: &'static Sink) -> u8 {
    test_panic();
    let threads = match &command {
        Command::Render { args } | Command::Watch { args } => args.threads.map(usize::from),
        _ => None,
    };
    if let Err(e) = configure_threads(threads) {
        sink.error(
            Code::CliThreads,
            None,
            format!("cannot start the worker threads: {e}"),
            format!("cannot start the worker threads: {e}"),
        );
        return USAGE;
    }
    match command {
        Command::Validate { files } => validate(&files, sink),
        Command::Render { args } => render(&args.worksheet, &args.options(), sink),
        Command::Watch { args } => watch(&args.worksheet, &args.options(), sink),
        Command::Import {
            worksheet,
            png,
            id,
            palette,
            palette_id,
            scale,
            description,
            export,
            max_colors,
            dry_run,
        } => import(
            &ImportOptions {
                worksheet,
                png,
                id,
                palette,
                palette_id,
                scale,
                description,
                export,
                max_colors,
                dry_run,
            },
            sink,
        ),
    }
}

/// In debug builds, panics when `PIXEL_PERFECT_TEST_PANIC` is set, so that
/// tests can check how panics are reported: `main` panics on the main
/// thread, `rayon` on a worker thread.
fn test_panic() {
    #[cfg(debug_assertions)]
    match std::env::var("PIXEL_PERFECT_TEST_PANIC").as_deref() {
        Ok("rayon") => {
            rayon::join(|| (), || panic!("test panic on a worker thread"));
        }
        Ok(_) => panic!("test panic requested by PIXEL_PERFECT_TEST_PANIC"),
        Err(_) => {}
    }
}

/// Reports a command line that clap cannot parse, and returns the exit code.
/// With `--log-format json` among the arguments the error is a `cli/usage`
/// message framed by `run/start` and `run/end`; otherwise, and for `--help`
/// and `--version`, clap prints it as usual.
fn usage_error(e: &clap::Error) -> u8 {
    use clap::error::ErrorKind;
    let code = if e.use_stderr() { USAGE } else { OK };
    let args: Vec<OsString> = std::env::args_os().skip(1).collect();
    let help = matches!(
        e.kind(),
        ErrorKind::DisplayHelp
            | ErrorKind::DisplayVersion
            | ErrorKind::DisplayHelpOnMissingArgumentOrSubcommand
    );
    if help || !json_requested(&args) {
        let _ = e.print();
        return code;
    }
    let sink = Sink::new(LogFormat::Json);
    let command = args
        .iter()
        .filter_map(|a| a.to_str())
        .find(|a| !a.starts_with('-'))
        .filter(|a| COMMANDS.contains(a));
    sink.start(command);
    let text = e.render().to_string();
    sink.error(
        Code::CliUsage,
        None,
        text.trim_end().to_owned(),
        text.trim_end().to_owned(),
    );
    sink.end(code);
    code
}

/// True if the arguments ask for `--log-format json`.
fn json_requested(args: &[OsString]) -> bool {
    args.iter().enumerate().any(|(i, a)| {
        a == "--log-format=json"
            || (a == "--log-format" && args.get(i + 1).is_some_and(|v| v == "json"))
    })
}

/// Worker threads to use when neither `--threads` nor `RAYON_NUM_THREADS`
/// says: the physical CPU cores, at most the CPUs this process may use.
/// Measured on an 8-core, 16-thread machine, using every logical thread gave
/// the same wall time for PNG output as one thread per core, with 20-35% more
/// CPU time and more memory: two threads sharing a core mostly compete.
fn default_threads() -> usize {
    let usable = std::thread::available_parallelism().map_or(1, |n| n.get());
    num_cpus::get_physical().clamp(1, usable)
}

/// Sizes the global rayon pool: `requested` (`--threads`) first, then
/// `RAYON_NUM_THREADS`, then [`default_threads`].
fn configure_threads(requested: Option<usize>) -> Result<(), rayon::ThreadPoolBuildError> {
    let from_env = std::env::var("RAYON_NUM_THREADS")
        .ok()
        .and_then(|v| v.parse::<usize>().ok())
        .filter(|&n| n > 0);
    let threads = requested.or(from_env).unwrap_or_else(default_threads);
    rayon::ThreadPoolBuilder::new()
        .num_threads(threads)
        .build_global()
}

/// Loads a worksheet, reporting its problems. Returns the exit code on failure.
fn load(path: &Path, sink: &Sink) -> Result<ResolvedWorksheet, (u8, usize)> {
    pixel_perfect::load_file(path).map_err(|e| match e {
        LoadError::Invalid { diagnostics } => {
            for d in &diagnostics {
                sink.diagnostic(path, d);
            }
            (INVALID, diagnostics.len())
        }
        e => {
            sink.load_error(&e);
            (USAGE, 1)
        }
    })
}

fn validate(files: &[PathBuf], sink: &Sink) -> u8 {
    files
        .iter()
        .map(|path| load(path, sink).err().map_or(OK, |(code, _)| code))
        .max()
        .unwrap_or(OK)
}

/// The outcome of one render, once its messages have been printed.
enum Rendered {
    Done(RenderReport),
    /// `code` is the exit code `render` would return; `problems` counts the
    /// diagnostics printed (1 for an error that is not a diagnostic).
    Failed {
        code: u8,
        problems: usize,
    },
}

/// Loads and renders `path`, printing notices and diagnostics as `render`
/// does. Shared by `render` and `watch`.
fn render_once(path: &Path, options: &RenderOptions, sink: &Sink) -> Rendered {
    let ws = match load(path, sink) {
        Ok(ws) => ws,
        Err((code, problems)) => return Rendered::Failed { code, problems },
    };
    match export::render_report(&ws, options) {
        Ok(report) => {
            for notice in &report.plan.notices {
                sink.notice(path, notice);
            }
            Rendered::Done(report)
        }
        Err(RenderError::Plan(diagnostics)) => {
            for d in &diagnostics {
                sink.diagnostic(path, d);
            }
            Rendered::Failed {
                code: INVALID,
                problems: diagnostics.len(),
            }
        }
        Err(e) => {
            sink.render_error(path, &e);
            Rendered::Failed {
                code: USAGE,
                problems: 1,
            }
        }
    }
}

/// Renders once and reports the outcome; `index` is the render number of
/// `watch`.
fn render_reported(path: &Path, options: &RenderOptions, sink: &Sink, index: Option<usize>) -> u8 {
    let start = Instant::now();
    match render_once(path, options, sink) {
        Rendered::Done(report) => {
            let manifest = options.output_path.join("manifest.json");
            sink.render_completed(path, &report, &manifest, start.elapsed(), index);
            OK
        }
        Rendered::Failed { code, problems } => {
            sink.render_failed(path, problems, index);
            code
        }
    }
}

fn render(path: &Path, options: &RenderOptions, sink: &Sink) -> u8 {
    render_reported(path, options, sink, None)
}

/// How long `watch` waits after a change for the next one, before rendering:
/// a burst of changes gives a single render, after its last change.
const QUIET: Duration = Duration::from_millis(150);

/// The longest `watch` waits, from the first change of a burst, when the
/// changes never pause: a file written without pause still renders this often.
const MAX_WAIT: Duration = Duration::from_secs(2);

/// The `watch` session: renders `path` and prints a summary line per render.
struct WatchSession<'a> {
    path: &'a Path,
    options: &'a RenderOptions,
    sink: &'a Sink,
    renders: usize,
}

impl watch::Session for WatchSession<'_> {
    fn exists(&self) -> bool {
        self.path.is_file()
    }

    fn render(&mut self) {
        self.renders += 1;
        render_reported(self.path, self.options, self.sink, Some(self.renders));
    }

    fn missing(&mut self) {
        self.sink.missing(self.path);
    }
}

/// Renders `path`, then again after every change, until Ctrl+C. Returns 2 if
/// the worksheet cannot be used or watched at start, 0 when interrupted.
fn watch(path: &Path, options: &RenderOptions, sink: &'static Sink) -> u8 {
    // A missing file or an unsupported extension ends the command at start;
    // an invalid worksheet does not: `watch` waits for a fix.
    if let Err(e @ (LoadError::Io { .. } | LoadError::UnsupportedExtension { .. })) =
        pixel_perfect::load_file(path)
    {
        sink.load_error(&e);
        return USAGE;
    }
    let Some(name) = path.file_name().map(|n| n.to_owned()) else {
        sink.error(
            Code::InputUnreadable,
            Some(path),
            "not a file".into(),
            format!("{}: not a file", path.display()),
        );
        return USAGE;
    };
    // Watch the directory, not the file: editors that save by renaming a
    // temporary file over the worksheet would otherwise detach the watch.
    let dir = match path.parent() {
        Some(dir) if !dir.as_os_str().is_empty() => dir.to_owned(),
        _ => PathBuf::from("."),
    };
    let (tx, rx) = mpsc::channel();
    let events = tx.clone();
    // Raw events: the watch loop does the debouncing (see `watch::run`).
    let watcher = notify::recommended_watcher(move |result: notify::Result<notify::Event>| {
        match result {
            // Reading the worksheet, as every render does, gives access
            // events: ignoring them keeps a render from triggering the next.
            Ok(event) if !event.kind.is_access() && watch::concerns(&name, &event.paths) => {
                let _ = events.send(watch::Signal::Changed);
            }
            Ok(_) => {}
            Err(e) => sink.error(
                Code::WatchFailed,
                None,
                e.to_string(),
                format!("watch: {e}"),
            ),
        }
    });
    let mut watcher = match watcher {
        Ok(w) => w,
        Err(e) => {
            sink.error(
                Code::WatchFailed,
                None,
                format!("cannot start the file watcher: {e}"),
                format!("watch: cannot start the file watcher: {e}"),
            );
            return USAGE;
        }
    };
    if let Err(e) = watcher.watch(&dir, RecursiveMode::NonRecursive) {
        sink.error(
            Code::WatchFailed,
            Some(&dir),
            format!("cannot watch: {e}"),
            format!("{}: cannot watch: {e}", dir.display()),
        );
        return USAGE;
    }
    // First Ctrl+C: stop after the render in progress. Second: exit now.
    let interrupted = AtomicBool::new(false);
    if let Err(e) = ctrlc::set_handler(move || {
        if interrupted.swap(true, Ordering::SeqCst) {
            std::process::exit(130);
        }
        let _ = tx.send(watch::Signal::Stop);
    }) {
        sink.error(
            Code::WatchFailed,
            None,
            format!("cannot handle Ctrl+C: {e}"),
            format!("watch: cannot handle Ctrl+C: {e}"),
        );
        return USAGE;
    }
    watch::run(
        &rx,
        QUIET,
        MAX_WAIT,
        &mut WatchSession {
            path,
            options,
            sink,
            renders: 0,
        },
    );
    OK
}

fn import(options: &ImportOptions, sink: &Sink) -> u8 {
    match import::run(options) {
        Ok(imported) => {
            if options.dry_run {
                print!("{}", imported.text);
            }
            sink.imported(&options.worksheet, &imported, options.dry_run);
            OK
        }
        Err(ImportError::InvalidWorksheet { diagnostics }) => {
            for d in &diagnostics {
                sink.diagnostic(&options.worksheet, d);
            }
            INVALID
        }
        Err(ImportError::Rejected(problem)) => {
            sink.problem(&problem);
            INVALID
        }
        Err(ImportError::Usage(problem)) => {
            sink.problem(&problem);
            USAGE
        }
    }
}
