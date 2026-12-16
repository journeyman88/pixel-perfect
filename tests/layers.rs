// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The pixel-perfect Authors

//! Module layers of the library: every top-level module of `src/lib/` has a
//! tier, and may use only modules of lower tiers (and itself). Modules of the
//! same tier never use each other, so the dependency graph has no cycles.
//!
//! Dependencies are read from the source: every `crate::` path, and every
//! `super::` chain that climbs out of the top-level module. Comments are
//! skipped, so documentation may mention any module.

use std::collections::BTreeSet;
use std::fs;
use std::path::{Path, PathBuf};

use regex::Regex;

/// The tiers, lowest first.
const TIERS: &[&[&str]] = &[
    // Tier 0: shared types and rules, no module dependency.
    &["common"],
    // Tier 1: reading worksheets, and the file formats.
    &["codec", "worksheet"],
    // Tier 2: rendering resolved worksheets into images.
    &["render"],
    // Tier 3: the pipelines, rendering to files and importing images.
    &["import", "output"],
];

fn tier(module: &str) -> Option<usize> {
    TIERS.iter().position(|t| t.contains(&module))
}

fn lib_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("src/lib")
}

/// The source files under `dir`, recursively.
fn rust_files(dir: &Path, out: &mut Vec<PathBuf>) {
    for entry in fs::read_dir(dir).unwrap() {
        let path = entry.unwrap().path();
        if path.is_dir() {
            rust_files(&path, out);
        } else if path.extension().is_some_and(|e| e == "rs") {
            out.push(path);
        }
    }
}

/// `source` with comments blanked out, line breaks kept so line numbers do
/// not move.
fn without_comments(source: &str) -> String {
    let block = Regex::new(r"(?s)/\*.*?\*/").unwrap();
    let source = block.replace_all(source, |c: &regex::Captures| {
        c[0].chars()
            .map(|ch| if ch == '\n' { '\n' } else { ' ' })
            .collect::<String>()
    });
    source
        .lines()
        .map(|line| line.find("//").map_or(line, |i| &line[..i]))
        .collect::<Vec<_>>()
        .join("\n")
}

/// The first segments of the paths in a `{...}` group starting at `rest`
/// (just after the `{`): `{common::Image, render}` gives common and render.
fn group_heads(rest: &str) -> Vec<String> {
    let ident = Regex::new(r"^\s*([A-Za-z_][A-Za-z0-9_]*)").unwrap();
    let mut heads = Vec::new();
    let mut depth = 1;
    let mut segment_start = true;
    for (i, ch) in rest.char_indices() {
        if segment_start && depth == 1 {
            if let Some(c) = ident.captures(&rest[i..]) {
                heads.push(c[1].to_string());
            }
            segment_start = false;
        }
        match ch {
            '{' => depth += 1,
            '}' if depth == 1 => break,
            '}' => depth -= 1,
            ',' if depth == 1 => segment_start = true,
            _ => {}
        }
    }
    heads
}

/// The top-level modules that `source` refers to, with the line of each
/// reference. `depth` is how many modules the file is below the crate root
/// (1 for `src/lib/render/mod.rs`, 2 for `src/lib/render/compose.rs`).
fn references(source: &str, depth: usize) -> Vec<(String, usize)> {
    let path = Regex::new(r"\b(crate::|(?:super::)+)(\{|[A-Za-z_][A-Za-z0-9_]*)").unwrap();
    let source = without_comments(source);
    let mut out = Vec::new();
    for c in path.captures_iter(&source) {
        let start = c.get(0).unwrap().start();
        let line = source[..start].matches('\n').count() + 1;
        let prefix = &c[1];
        // `super` chains that stay inside the module are not dependencies.
        // Inline modules make a file deeper than its path says, so this can
        // only report too much, never miss a dependency.
        if prefix != "crate::" && prefix.matches("super").count() < depth {
            continue;
        }
        let next = &c[2];
        if next == "{" {
            let rest = &source[c.get(2).unwrap().end()..];
            out.extend(group_heads(rest).into_iter().map(|h| (h, line)));
        } else {
            out.push((next.to_string(), line));
        }
    }
    out.retain(|(name, _)| name != "self");
    out
}

/// The top-level module a file belongs to, and its depth below the root.
fn module_of(path: &Path) -> (String, usize) {
    let relative = path.strip_prefix(lib_dir()).unwrap();
    let parts: Vec<_> = relative.iter().map(|p| p.to_str().unwrap()).collect();
    let module = parts[0].trim_end_matches(".rs").to_string();
    let depth = match parts.last().unwrap() {
        &"mod.rs" => parts.len() - 1,
        _ => parts.len(),
    };
    (module, depth)
}

#[test]
fn every_module_has_a_tier() {
    let lib = fs::read_to_string(lib_dir().join("lib.rs")).unwrap();
    let declared =
        Regex::new(r"(?m)^\s*(?:pub(?:\([^)]*\))?\s+)?mod\s+([a-z_][a-z0-9_]*)\s*;").unwrap();
    let modules: BTreeSet<&str> = declared
        .captures_iter(&lib)
        .map(|c| c.get(1).unwrap().as_str())
        .collect();
    let tiered: BTreeSet<&str> = TIERS.iter().flat_map(|t| t.iter().copied()).collect();
    assert_eq!(
        modules, tiered,
        "every module declared in lib.rs needs exactly one tier in TIERS"
    );
}

#[test]
fn modules_use_only_lower_tiers() {
    let mut files = Vec::new();
    rust_files(&lib_dir(), &mut files);
    files.retain(|f| f.file_name().unwrap() != "lib.rs");
    files.sort();
    let mut violations = Vec::new();
    for file in &files {
        let (module, depth) = module_of(file);
        let own = tier(&module).unwrap_or_else(|| panic!("{module} has no tier"));
        let source = fs::read_to_string(file).unwrap();
        for (target, line) in references(&source, depth) {
            let shown = format!(
                "{}:{line}: {module} (tier {own}) uses {target}",
                file.strip_prefix(env!("CARGO_MANIFEST_DIR"))
                    .unwrap()
                    .display()
            );
            match tier(&target) {
                _ if target == module => {}
                Some(t) if t < own => {}
                Some(t) => violations.push(format!("{shown} (tier {t})")),
                None => violations.push(format!("{shown}, which is not a tiered module")),
            }
        }
    }
    assert!(
        violations.is_empty(),
        "a module may use only modules of lower tiers:\n{}",
        violations.join("\n")
    );
}

#[test]
fn references_are_found() {
    let found = |source: &str, depth| -> Vec<String> {
        references(source, depth)
            .into_iter()
            .map(|(m, _)| m)
            .collect()
    };
    assert_eq!(found("use crate::common::Image;", 1), ["common"]);
    assert_eq!(
        found("use crate::{self, common::{Image, math}, render};", 1),
        ["common", "render"]
    );
    assert_eq!(
        found("let x = crate::codec::png::MAX_FRAMES;", 2),
        ["codec"]
    );
    // `super` inside the module is not a dependency; out of it, it is.
    assert_eq!(found("use super::compose;", 2), [] as [&str; 0]);
    assert_eq!(found("use super::super::output::plan;", 2), ["output"]);
    assert_eq!(
        found("use super::{output, codec::png};", 1),
        ["output", "codec"]
    );
    // Comments do not count.
    assert_eq!(
        found("// see crate::import\n/* crate::output */", 1),
        [] as [&str; 0]
    );
}
