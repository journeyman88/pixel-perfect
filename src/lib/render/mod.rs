// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The pixel-perfect Authors

//! Rendering: resolved resources become images, static or over time.
//!
//! This module draws sprites and static resources; [`compose`] composites
//! panels and scenes, and [`animate`] renders animated resources frame by
//! frame.

use crate::worksheet::model::Collection;
pub mod animate;
pub mod compose;
pub mod time;
pub mod transform;

use crate::common::{Image, TRANSPARENT};
use crate::worksheet::resolve;
use crate::worksheet::semantic::ResolvedWorksheet;

/// Rasterizes the sprite `id`: each character becomes its palette color and
/// `.` becomes transparent.
///
/// Panics if `id` is not a resolved sprite; callers pass ids from a validated
/// worksheet.
pub fn sprite(ws: &ResolvedWorksheet, id: &str) -> Image {
    let sprite = &ws.sprites[id];
    let palette = &ws.palettes[&sprite.palette];
    Image::from_fn(sprite.width(), sprite.height(), |x, y| {
        match sprite.rows[y as usize][x as usize] {
            resolve::TRANSPARENT => TRANSPARENT,
            c => palette.colors[&c],
        }
    })
}

/// Renders the static resource `id` of `collection` (sprites, panels or
/// scenes), before `--scale`.
///
/// Panics for other collections and for animated panels and scenes; the export
/// plan only passes supported resources.
pub fn resource(ws: &ResolvedWorksheet, collection: Collection, id: &str) -> Image {
    match collection {
        Collection::Sprites => sprite(ws, id),
        Collection::Panels => compose::panel(ws, id),
        Collection::Scenes => compose::scene(ws, id),
        Collection::Flipbooks | Collection::Timelines | Collection::Sequences => {
            unreachable!("{collection} are always animated")
        }
    }
}
