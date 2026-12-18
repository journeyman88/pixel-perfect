// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The pixel-perfect Authors

//! pixel-perfect: renders lossless pixel art from declarative worksheets.
//!
//! <div class="warning">
//!
//! **This library is not a public API.** It exists to serve the
//! `pixel-perfect` command line, and every release may change it in
//! incompatible ways, including patch releases. Do not depend on it.
//!
//! To use pixel-perfect, install the command line
//! (`cargo install pixel-perfect --locked`) and drive it through its
//! documented interfaces: the worksheet format, the `manifest.json` written
//! by every render, and the JSON log (`--log-format json`). Those are
//! versioned and described by the JSON Schemas that `pixel-perfect schema`
//! prints.
//!
//! A library with a designed, stable API is planned as a separate crate
//! (`pixel-perfect-core`). If you need one, please open an issue describing
//! your use case: it will help shape that API.
//!
//! </div>
//!
//! Loading pipeline ([`worksheet`]): [`worksheet::input`] parses
//! JSON/YAML/TOML into a JSON value, [`common::schema`] validates it against
//! the embedded schema, [`worksheet::model`] gives it types, and
//! [`worksheet::semantic`] enforces the remaining rules and resolves
//! inheritance (via [`worksheet::resolve`]).
//!
//! Output pipeline: [`render`] rasterizes resources into [`common::Image`]s
//! (composing panels and scenes with [`render::compose`], animating with
//! [`render::animate`]),
//! [`codec`] turns final images into files of each output format, and
//! [`output`] plans file names, writes the files and the manifest. The pixel
//! and image types that rendering and the codecs share are in [`common`].
//!
//! Import pipeline: [`import`] turns a PNG into a palette and a sprite and
//! adds them to a worksheet through the format-preserving
//! [`worksheet::edit`]ors.
//!
//! # Layers
//!
//! Each module has a tier and uses only modules of lower tiers, so the
//! dependency graph has no cycles:
//!
//! 0. [`common`]: no module dependency;
//! 1. [`worksheet`], [`codec`];
//! 2. [`render`];
//! 3. [`output`], [`import`].
//!
//! `tests/layers.rs` checks it against the source.
//!
//! # Layout
//!
//! The package has two crates in two directories: this library in
//! `src/lib/`, the engine and its data model; the `pixel-perfect` binary in
//! `src/cli/`, the command line, its log on standard error, `watch` and the
//! agent skill. The library never depends on the binary (the compiler
//! enforces it), and holds nothing that only the command line needs.
//!
//! They stay one package, not a Cargo workspace, while the binary is the only
//! user of the library: two crates would mean two packages to publish and
//! version together, with `schema/` and `skills/` moved inside them (a
//! package includes only files under its own directory). A workspace becomes
//! worth it when the library gets another user (bindings, WASM, another
//! tool) or is offered on its own with a designed API; until then this
//! layout keeps that step a move of `src/lib/`.

pub mod codec;
pub mod common;
pub mod import;
pub mod output;
pub mod render;
pub mod worksheet;

pub use common::error::{Code, Diagnostic, Level, LoadError, Location};
pub use worksheet::input::Format;
pub use worksheet::semantic::ResolvedWorksheet;
pub use worksheet::{load_file, load_str, load_value};
