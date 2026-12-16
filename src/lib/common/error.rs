// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The pixel-perfect Authors

//! Diagnostics reported while loading a worksheet.

use std::fmt;
use std::path::PathBuf;

/// Where a diagnostic points inside the worksheet.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Location {
    /// A JSON Pointer into the worksheet data model (`""` is the root).
    Pointer(String),
    /// A 1-based line and column in the source text (syntax errors).
    LineColumn { line: usize, column: usize },
    /// No precise location is available.
    Unknown,
}

impl Location {
    /// Builds a pointer location from already-escaped segments.
    pub fn pointer(path: impl Into<String>) -> Self {
        Location::Pointer(path.into())
    }
}

impl fmt::Display for Location {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Location::Pointer(p) if p.is_empty() => f.write_str("(root)"),
            Location::Pointer(p) => f.write_str(p),
            Location::LineColumn { line, column } => write!(f, "{line}:{column}"),
            Location::Unknown => f.write_str("?"),
        }
    }
}

/// The severity of a log message (`level` in `schema/logging.schema.json`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Level {
    Error,
    Warn,
    Info,
}

impl Level {
    /// The value written in the `level` field.
    pub fn as_str(self) -> &'static str {
        match self {
            Level::Error => "error",
            Level::Warn => "warn",
            Level::Info => "info",
        }
    }
}

/// Declares [`Code`] from one table, so that the code, its domain, its title
/// and its level cannot disagree. Rows are `Variant = (code, domain, title,
/// level)`.
macro_rules! codes {
    ($($(#[$meta:meta])* $variant:ident = ($code:literal, $domain:literal, $title:literal, $level:ident),)*) => {
        /// The kind of a log message.
        ///
        /// Only the code string (`PP-` and six hexadecimal digits) is stable
        /// across versions; the domain and the title are descriptive and may
        /// change. Codes are assigned in sequence and never reused;
        /// `PP-FFFFFF` is reserved for panics.
        #[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
        #[non_exhaustive]
        pub enum Code {
            $($(#[$meta])* $variant,)*
        }

        impl Code {
            /// Every code, in table order.
            pub const ALL: &'static [Code] = &[$(Code::$variant,)*];

            /// The stable identifier, such as `PP-000011`.
            pub fn code(self) -> &'static str {
                match self { $(Code::$variant => $code,)* }
            }

            /// The group the kind belongs to (descriptive).
            pub fn domain(self) -> &'static str {
                match self { $(Code::$variant => $domain,)* }
            }

            /// A short name of the kind, unique within its domain (descriptive).
            pub fn title(self) -> &'static str {
                match self { $(Code::$variant => $title,)* }
            }

            /// The level of messages of this kind. `RunEnd` is `Info` here;
            /// its message takes `Error` when the exit code is not 0.
            pub fn level(self) -> Level {
                match self { $(Code::$variant => Level::$level,)* }
            }
        }
    };
}

codes! {
    RunStart = ("PP-000001", "run", "start", Info),
    RunEnd = ("PP-000002", "run", "end", Info),
    SyntaxJson = ("PP-000003", "syntax", "json", Error),
    SyntaxYaml = ("PP-000004", "syntax", "yaml", Error),
    SyntaxToml = ("PP-000005", "syntax", "toml", Error),
    ConversionKey = ("PP-000006", "conversion", "key", Error),
    ConversionTag = ("PP-000007", "conversion", "tag", Error),
    ConversionDateTime = ("PP-000008", "conversion", "date-time", Error),
    ConversionNumber = ("PP-000009", "conversion", "number", Error),
    SchemaViolation = ("PP-00000A", "schema", "violation", Error),
    ModelMismatch = ("PP-00000B", "model", "mismatch", Error),
    IdDuplicate = ("PP-00000C", "id", "duplicate", Error),
    ReferenceUnknown = ("PP-00000D", "reference", "unknown", Error),
    ReferenceWrongKind = ("PP-00000E", "reference", "wrong-kind", Error),
    InheritanceCycle = ("PP-00000F", "inheritance", "cycle", Error),
    PaletteDuplicateChar = ("PP-000010", "palette", "duplicate-char", Error),
    SpriteRowWidth = ("PP-000011", "sprite", "row-width", Error),
    SpriteOverrideRow = ("PP-000012", "sprite", "override-row", Error),
    SpriteOverrideWidth = ("PP-000013", "sprite", "override-width", Error),
    SpriteDeclaredSize = ("PP-000014", "sprite", "declared-size", Error),
    SpriteUnknownChar = ("PP-000015", "sprite", "unknown-char", Error),
    TimelineFrameIndex = ("PP-000016", "timeline", "frame-index", Error),
    TimeOutside = ("PP-000017", "time", "outside", Error),
    TimeOverrun = ("PP-000018", "time", "overrun", Error),
    TimeOverlap = ("PP-000019", "time", "overlap", Error),
    TransformCropBounds = ("PP-00001A", "transform", "crop-bounds", Error),
    ExportUnresolved = ("PP-00001B", "export", "unresolved", Error),
    RenderImageTooLarge = ("PP-00001C", "render", "image-too-large", Error),
    RenderFormatSize = ("PP-00001D", "render", "format-size", Error),
    RenderUnsafeId = ("PP-00001E", "render", "unsafe-id", Error),
    RenderIdCollision = ("PP-00001F", "render", "id-collision", Error),
    RenderCompleted = ("PP-000020", "render", "completed", Info),
    RenderFailed = ("PP-000021", "render", "failed", Error),
    AnimationClockOverflow = ("PP-000022", "animation", "clock-overflow", Error),
    AnimationTooManyFrames = ("PP-000023", "animation", "too-many-frames", Error),
    AnimationApngDelay = ("PP-000024", "animation", "apng-delay", Error),
    SequenceLongerLoop = ("PP-000025", "sequence", "longer-loop", Info),
    InputUnreadable = ("PP-000026", "input", "unreadable", Error),
    InputUnsupportedExtension = ("PP-000027", "input", "unsupported-extension", Error),
    OutputWrite = ("PP-000028", "output", "write", Error),
    OutputEncode = ("PP-000029", "output", "encode", Error),
    CliUsage = ("PP-00002A", "cli", "usage", Error),
    CliThreads = ("PP-00002B", "cli", "threads", Error),
    WatchFailed = ("PP-00002C", "watch", "failed", Error),
    WatchMissing = ("PP-00002D", "watch", "missing", Info),
    ImportCompleted = ("PP-00002E", "import", "completed", Info),
    ImportSpriteExists = ("PP-00002F", "import", "sprite-exists", Error),
    ImportPaletteExists = ("PP-000030", "import", "palette-exists", Error),
    ImportUnexportableId = ("PP-000031", "import", "unexportable-id", Error),
    ImportPaletteNotFound = ("PP-000032", "import", "palette-not-found", Error),
    ImportUnsupportedImage = ("PP-000033", "import", "unsupported-image", Error),
    ImportNotEnlarged = ("PP-000034", "import", "not-enlarged", Error),
    ImportTooManyColors = ("PP-000035", "import", "too-many-colors", Error),
    ImportColorNotInPalette = ("PP-000036", "import", "color-not-in-palette", Error),
    ImportUnsupportedLayout = ("PP-000037", "import", "unsupported-layout", Error),
    ImportVerificationFailed = ("PP-000038", "import", "verification-failed", Error),
    SkillInstalled = ("PP-000039", "skill", "installed", Info),
    CleanRemoved = ("PP-00003A", "clean", "removed", Info),
    CleanNoManifest = ("PP-00003B", "clean", "no-manifest", Info),
    CleanInvalidManifest = ("PP-00003C", "clean", "invalid-manifest", Warn),
    CleanRemoveFailed = ("PP-00003D", "clean", "remove-failed", Warn),
    ExportUnknownId = ("PP-00003E", "export", "unknown-id", Error),
    PruneNoManifest = ("PP-00003F", "prune", "no-manifest", Error),
    PruneInvalidManifest = ("PP-000040", "prune", "invalid-manifest", Error),
    PruneDeclined = ("PP-000041", "prune", "declined", Info),
    PruneCompleted = ("PP-000042", "prune", "completed", Info),
    PruneConfirmationRequired = ("PP-000043", "prune", "confirmation-required", Error),
    ConversionDuplicateKey = ("PP-000044", "conversion", "duplicate-key", Error),
    InternalPanic = ("PP-FFFFFF", "internal", "panic", Error),
}

/// One problem found in a worksheet.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Diagnostic {
    pub code: Code,
    pub location: Location,
    pub message: String,
    /// Structured data of the problem (`extendedData`), when its code has any.
    pub data: Option<serde_json::Map<String, serde_json::Value>>,
}

impl Diagnostic {
    pub fn new(code: Code, location: Location, message: impl Into<String>) -> Self {
        Diagnostic {
            code,
            location,
            message: message.into(),
            data: None,
        }
    }

    pub fn at(code: Code, pointer: impl Into<String>, message: impl Into<String>) -> Self {
        Diagnostic::new(code, Location::pointer(pointer), message)
    }

    /// Adds `extendedData`.
    pub fn with_data(mut self, data: serde_json::Map<String, serde_json::Value>) -> Self {
        self.data = Some(data);
        self
    }
}

impl fmt::Display for Diagnostic {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}: {}", self.location, self.message)
    }
}

/// Why a worksheet could not be loaded.
#[derive(Debug, thiserror::Error)]
pub enum LoadError {
    /// The file could not be read.
    #[error("{}: cannot read file: {source}", path.display())]
    Io {
        path: PathBuf,
        #[source]
        source: std::io::Error,
    },
    /// The file extension does not map to a supported input format.
    #[error(
        "{}: unsupported extension {ext:?} (supported: .json, .yaml, .yml, .toml)",
        path.display()
    )]
    UnsupportedExtension { path: PathBuf, ext: String },
    /// The worksheet was read but is not valid.
    #[error("{} error(s) in worksheet", diagnostics.len())]
    Invalid { diagnostics: Vec<Diagnostic> },
}

impl LoadError {
    /// The code of the problem; an invalid worksheet reports each
    /// diagnostic with its own code, and this is the code of the first one.
    pub fn code(&self) -> Code {
        match self {
            LoadError::Io { .. } => Code::InputUnreadable,
            LoadError::UnsupportedExtension { .. } => Code::InputUnsupportedExtension,
            LoadError::Invalid { diagnostics } => {
                diagnostics.first().map_or(Code::ModelMismatch, |d| d.code)
            }
        }
    }

    /// The file the problem is about, when it is not a worksheet diagnostic.
    pub fn path(&self) -> Option<&std::path::Path> {
        match self {
            LoadError::Io { path, .. } | LoadError::UnsupportedExtension { path, .. } => Some(path),
            LoadError::Invalid { .. } => None,
        }
    }

    /// The message without the file prefix that `Display` adds.
    pub fn message(&self) -> String {
        match self {
            LoadError::Io { source, .. } => format!("cannot read file: {source}"),
            LoadError::UnsupportedExtension { ext, .. } => {
                format!("unsupported extension {ext:?} (supported: .json, .yaml, .yml, .toml)")
            }
            LoadError::Invalid { .. } => self.to_string(),
        }
    }

    /// Diagnostics of an invalid worksheet; empty for the other variants.
    pub fn diagnostics(&self) -> &[Diagnostic] {
        match self {
            LoadError::Invalid { diagnostics } => diagnostics,
            _ => &[],
        }
    }
}

impl From<Vec<Diagnostic>> for LoadError {
    fn from(diagnostics: Vec<Diagnostic>) -> Self {
        LoadError::Invalid { diagnostics }
    }
}
