// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The pixel-perfect Authors

//! File names of outputs: ids as file names, their hashes, and frame names.

use blake2::{Blake2b, Digest, digest::consts::U8};

/// File stem of frame `index` in a collection of `count` frames: zero-padded
/// to 4 digits, or to the width of the last index when that is more, so names
/// sort in playback order.
pub fn frame_name(index: usize, count: usize) -> String {
    let width = count.saturating_sub(1).to_string().len().max(4);
    format!("{index:0width$}")
}

/// BLAKE2b with an 8-byte digest (`b2sum -l 64`) of the id, as 16 hex digits.
pub fn id_hash(id: &str) -> String {
    Blake2b::<U8>::digest(id.as_bytes())
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}

/// Why `id` cannot be used as a portable file name, if it cannot.
pub fn file_name_problem(id: &str) -> Option<&'static str> {
    if id == "." || id == ".." {
        return Some("is a relative directory name");
    }
    if let Some(c) = id.chars().find(|c| {
        matches!(c, '/' | '\\' | ':' | '*' | '?' | '"' | '<' | '>' | '|') || c.is_control()
    }) {
        return Some(if c.is_control() {
            "contains a control character"
        } else {
            "contains a character not allowed in file names"
        });
    }
    if id.ends_with('.') || id.ends_with(' ') {
        return Some("ends with a dot or a space");
    }
    None
}
