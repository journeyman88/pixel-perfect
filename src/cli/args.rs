// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The pixel-perfect Authors

//! The command line of the binary.
//!
//! `main.rs` declares it with `mod args`, and `tests/skill.rs` includes it
//! with `#[path]` to check the command lines written in the agent skill, so
//! it refers to the library only as `pixel_perfect::…` and to no other
//! module of the binary.

use std::path::PathBuf;

use clap::builder::{PossibleValuesParser, TypedValueParser};
use clap::{Args, Parser, Subcommand, ValueEnum};
use pixel_perfect::common::schema;
use pixel_perfect::export::{self, OutputFormat, RenderOptions};
use pixel_perfect::import;
use pixel_perfect::worksheet::model::{Collection, split_pointer};

/// Renders lossless pixel art from declarative worksheets.
#[derive(Parser)]
#[command(version, about)]
pub struct Cli {
    /// Format of the messages on standard error: text, or one JSON object
    /// per line (see schema/logging.schema.json).
    #[arg(long, global = true, value_enum, default_value_t = Log::Human)]
    pub log_format: Log,
    #[command(subcommand)]
    pub command: Command,
}

#[derive(Clone, Copy, ValueEnum)]
pub enum Log {
    Human,
    Json,
}

#[derive(Subcommand)]
pub enum Command {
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
    /// Print the skill that teaches coding agents to use pixel-perfect.
    ///
    /// Prints SKILL.md, or with --install writes the whole skill directory.
    Skill {
        /// Write the skill to <DIR>/pixel-perfect/ (for example
        /// .claude/skills) instead of printing SKILL.md.
        #[arg(long, value_name = "DIR")]
        install: Option<PathBuf>,
    },
    /// Print a JSON Schema: of worksheets, of manifest.json, or of the
    /// messages of --log-format json.
    Schema {
        /// The schema to print.
        #[arg(value_enum, default_value_t = SchemaName::Worksheet)]
        name: SchemaName,
    },
    /// Delete the images of a directory that its manifest.json does not list.
    ///
    /// Deletes every .png and .webp file under <DIR>, at any depth, that
    /// <DIR>/manifest.json does not list, whoever made it, then the
    /// directories left empty. After a render with --id the manifest lists
    /// only the selected resources. Lists the files and asks first.
    Prune {
        /// Directory to clean: the output path of a render.
        dir: PathBuf,
        /// Delete without asking. Required when there is no terminal to ask
        /// on, and with --log-format json.
        #[arg(long)]
        force: bool,
    },
}

/// The schemas `schema` prints.
#[derive(Clone, Copy, ValueEnum)]
pub enum SchemaName {
    Worksheet,
    Manifest,
    Logging,
}

impl SchemaName {
    /// The text of the schema.
    pub fn text(self) -> &'static str {
        match self {
            SchemaName::Worksheet => schema::WORKSHEET_SCHEMA,
            SchemaName::Manifest => schema::MANIFEST_SCHEMA,
            SchemaName::Logging => schema::LOGGING_SCHEMA,
        }
    }
}

impl Command {
    pub fn name(&self) -> &'static str {
        match self {
            Command::Validate { .. } => "validate",
            Command::Render { .. } => "render",
            Command::Watch { .. } => "watch",
            Command::Import { .. } => "import",
            Command::Skill { .. } => "skill",
            Command::Schema { .. } => "schema",
            Command::Prune { .. } => "prune",
        }
    }
}

/// The subcommand names, for `run/start` when the command line does not parse.
pub const COMMANDS: &[&str] = &[
    "validate", "render", "watch", "import", "skill", "schema", "prune",
];

/// The worksheet and render options, shared by `render` and `watch` so that
/// the two commands always accept the same options.
#[derive(Args)]
pub struct RenderArgs {
    /// Worksheet file (.json, .yaml, .yml, .toml).
    pub worksheet: PathBuf,
    /// Root output directory; files go to <collection>/<name>.<format>.
    #[arg(short = 'o', long, default_value = ".")]
    pub output_path: PathBuf,
    /// Output image format.
    #[arg(long, default_value = OutputFormat::Png.extension(), value_parser = format_parser())]
    pub format: OutputFormat,
    /// Integer upscale factor (each pixel becomes an N x N block).
    #[arg(long, default_value_t = 1, value_parser = clap::value_parser!(u32).range(1..=64))]
    pub scale: u32,
    /// Name files by the BLAKE2b-64 hash of their id (any id works).
    #[arg(long)]
    pub safe_build: bool,
    /// Write animations as one still image per frame, under <collection>/<name>/.
    #[arg(long)]
    pub single_frames: bool,
    /// Largest image the engine may build, as RGBA8 bytes: a number with an
    /// optional KiB/MiB/GiB/TiB suffix, or "none". A guard against
    /// mistakes, not a memory budget.
    #[arg(long, value_name = "SIZE", default_value = "1GiB", value_parser = parse_max_image_size)]
    pub max_image_size: MaxImageSize,
    /// Worker threads for rendering and encoding (default: the number of
    /// physical CPU cores, or RAYON_NUM_THREADS if set). Output does not
    /// depend on it.
    #[arg(long, value_name = "N", value_parser = clap::value_parser!(u16).range(1..))]
    pub threads: Option<u16>,
    /// Render only this resource, given as /<collection>/<id> (for example
    /// /sprites/hero), instead of the worksheet's `exports`. Repeat it for
    /// more. manifest.json then lists only these resources.
    #[arg(long = "id", value_name = "POINTER", value_parser = parse_pointer)]
    pub ids: Vec<String>,
    /// After the render, delete the files of the previous render (listed in
    /// the previous manifest.json) that this one does not produce.
    #[arg(long, conflicts_with = "ids")]
    pub clean: bool,
}

impl RenderArgs {
    pub fn options(&self) -> RenderOptions {
        RenderOptions {
            output_path: self.output_path.clone(),
            format: self.format,
            scale: self.scale,
            safe_build: self.safe_build,
            single_frames: self.single_frames,
            max_image_size: self.max_image_size.0,
            ids: (!self.ids.is_empty()).then(|| self.ids.clone()),
            clean: self.clean,
        }
    }
}

/// Parsed `--max-image-size`: `None` means no limit. A newtype, because clap
/// would treat a bare `Option` as an optional argument.
#[derive(Clone, Copy)]
pub struct MaxImageSize(pub Option<u64>);

/// The values of `--format`: the extension of every output format.
fn format_parser() -> impl TypedValueParser<Value = OutputFormat> {
    PossibleValuesParser::new(OutputFormat::ALL.map(OutputFormat::extension)).map(|name| {
        OutputFormat::ALL
            .into_iter()
            .find(|format| format.extension() == name)
            .expect("the parser accepts only these names")
    })
}

fn parse_max_image_size(text: &str) -> Result<MaxImageSize, String> {
    export::parse_size(text).map(MaxImageSize)
}

fn parse_pointer(text: &str) -> Result<String, String> {
    match split_pointer(text) {
        Some(_) => Ok(text.to_owned()),
        None => {
            let names: Vec<&str> = Collection::ALL.iter().map(|c| c.name()).collect();
            Err(format!(
                "expected /<collection>/<id>, with collection one of {}",
                names.join(", ")
            ))
        }
    }
}
