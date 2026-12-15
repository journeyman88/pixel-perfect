// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The pixel-perfect Authors

//! Typed worksheet model, deserialized from schema-valid data.
//!
//! Field names follow the schema exactly; `_*` reference fields are renamed to
//! plain Rust names (e.g. `_palette` -> `palette`).

use std::collections::BTreeMap;
use std::fmt;

use serde::Deserialize;

/// A collection of resources that can be exported: every list of the
/// worksheet except `palettes`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Collection {
    Sprites,
    Flipbooks,
    Panels,
    Timelines,
    Scenes,
    Sequences,
}

impl Collection {
    /// Every collection, in worksheet order.
    pub const ALL: [Collection; 6] = [
        Collection::Sprites,
        Collection::Flipbooks,
        Collection::Panels,
        Collection::Timelines,
        Collection::Scenes,
        Collection::Sequences,
    ];

    /// The name of the list in the worksheet, also used in export pointers
    /// and output paths.
    pub fn name(self) -> &'static str {
        match self {
            Collection::Sprites => "sprites",
            Collection::Flipbooks => "flipbooks",
            Collection::Panels => "panels",
            Collection::Timelines => "timelines",
            Collection::Scenes => "scenes",
            Collection::Sequences => "sequences",
        }
    }

    /// The collection called `name`, if there is one.
    pub fn from_name(name: &str) -> Option<Collection> {
        Collection::ALL.into_iter().find(|c| c.name() == name)
    }
}

impl fmt::Display for Collection {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.name())
    }
}

/// Splits an export pointer, `/<collection>/<id>`, into its collection and
/// its id, which can contain `/`. `None` if it has another form or names a
/// collection that cannot be exported.
pub fn split_pointer(pointer: &str) -> Option<(Collection, &str)> {
    let (collection, id) = pointer.strip_prefix('/')?.split_once('/')?;
    let collection = Collection::from_name(collection)?;
    (!id.is_empty()).then_some((collection, id))
}

/// A whole worksheet.
#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct Worksheet {
    #[serde(rename = "$schema")]
    pub schema: Option<String>,
    pub description: Option<String>,
    #[serde(default)]
    pub palettes: Vec<Palette>,
    #[serde(default)]
    pub sprites: Vec<Sprite>,
    #[serde(default)]
    pub flipbooks: Vec<Flipbook>,
    #[serde(default)]
    pub panels: Vec<Panel>,
    #[serde(default)]
    pub timelines: Vec<Timeline>,
    #[serde(default)]
    pub scenes: Vec<Scene>,
    #[serde(default)]
    pub sequences: Vec<Sequence>,
    pub exports: Option<Vec<String>>,
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct Palette {
    pub id: String,
    #[serde(rename = "_palette")]
    pub palette: Option<String>,
    pub description: Option<String>,
    #[serde(default)]
    pub colors: Vec<Color>,
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct Color {
    pub char: char,
    pub rgba: Rgba,
    pub description: Option<String>,
}

/// An 8-bit RGBA color. Alpha is authored as 0.0-1.0 and converted with
/// `round_half_up(alpha * 255)`; it defaults to 255 (opaque).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Deserialize)]
#[serde(try_from = "Vec<serde_json::Number>")]
pub struct Rgba(pub [u8; 4]);

impl Rgba {
    /// Converts an authored alpha (0.0-1.0) to 8 bits, rounding halves up.
    ///
    /// The small epsilon makes the result match the decimal value the author
    /// wrote: `0.3 * 255` is `76.4999...` in binary floating point but `76.5`
    /// in decimal, which rounds up to 77.
    pub fn alpha_to_u8(alpha: f64) -> u8 {
        (alpha.clamp(0.0, 1.0) * 255.0 + 0.5 + 1e-9)
            .floor()
            .min(255.0) as u8
    }
}

impl TryFrom<Vec<serde_json::Number>> for Rgba {
    type Error = String;

    fn try_from(channels: Vec<serde_json::Number>) -> Result<Self, Self::Error> {
        let channel = |i: usize| -> Result<u8, String> {
            channels[i]
                .as_u64()
                .and_then(|v| u8::try_from(v).ok())
                .ok_or_else(|| format!("channel {i} must be an integer 0-255"))
        };
        match channels.len() {
            3 | 4 => {
                let alpha = match channels.get(3) {
                    Some(a) => Rgba::alpha_to_u8(a.as_f64().ok_or("alpha must be a number")?),
                    None => 255,
                };
                Ok(Rgba([channel(0)?, channel(1)?, channel(2)?, alpha]))
            }
            n => Err(format!("rgba must have 3 or 4 channels, found {n}")),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Sprite {
    pub id: String,
    #[serde(rename = "_sprite")]
    pub sprite: Option<String>,
    #[serde(rename = "_palette")]
    pub palette: Option<String>,
    pub description: Option<String>,
    pub width: Option<u32>,
    pub height: Option<u32>,
    pub lines: Option<Vec<String>>,
    /// Keyed by the 0-based row index as written in the worksheet.
    pub override_lines: Option<BTreeMap<String, String>>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Axis {
    X,
    Y,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(try_from = "u16")]
pub enum Rotation {
    Deg90,
    Deg180,
    Deg270,
}

impl TryFrom<u16> for Rotation {
    type Error = String;

    fn try_from(degrees: u16) -> Result<Self, Self::Error> {
        match degrees {
            90 => Ok(Rotation::Deg90),
            180 => Ok(Rotation::Deg180),
            270 => Ok(Rotation::Deg270),
            d => Err(format!("rotation must be 90, 180 or 270, found {d}")),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum Transform {
    Flip {
        axis: Axis,
    },
    Rotate {
        degrees: Rotation,
    },
    Scale {
        width: u32,
        height: u32,
    },
    /// `[x, y, width, height]`.
    Crop {
        area: [u32; 4],
    },
    /// Repeats the image from its top-left corner to `width` x `height`.
    Tile {
        width: u32,
        height: u32,
    },
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct Flipbook {
    pub id: String,
    pub description: Option<String>,
    pub fps: u32,
    pub width: u32,
    pub height: u32,
    pub frames: Vec<Frame>,
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct Frame {
    #[serde(rename = "_sprite")]
    pub sprite: String,
    pub description: Option<String>,
    pub coordinates: [i64; 2],
    #[serde(default)]
    pub transforms: Vec<Transform>,
    pub duration: u32,
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Element {
    pub id: Option<String>,
    #[serde(rename = "_sprite")]
    pub sprite: Option<String>,
    #[serde(rename = "_flipbook")]
    pub flipbook: Option<String>,
    pub description: Option<String>,
    pub coordinates: [i64; 2],
    #[serde(default)]
    pub z_index: i64,
    #[serde(default = "default_true")]
    pub visible: bool,
    #[serde(default)]
    pub transforms: Vec<Transform>,
}

/// What a panel element draws. The schema guarantees exactly one source.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ElementSource<'a> {
    Sprite(&'a str),
    Flipbook(&'a str),
}

impl Element {
    pub fn source(&self) -> ElementSource<'_> {
        match (&self.sprite, &self.flipbook) {
            (Some(s), _) => ElementSource::Sprite(s),
            (None, Some(f)) => ElementSource::Flipbook(f),
            (None, None) => unreachable!("schema requires _sprite or _flipbook"),
        }
    }
}

fn default_true() -> bool {
    true
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct Panel {
    pub id: String,
    pub description: Option<String>,
    pub width: u32,
    pub height: u32,
    pub elements: Vec<Element>,
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum Transition {
    MoveTo {
        #[serde(rename = "_element")]
        element: String,
        coordinates: [i64; 2],
        start: u64,
        duration: u64,
    },
    SetVisible {
        #[serde(rename = "_element")]
        element: String,
        value: bool,
        at: u64,
    },
    MoveToZ {
        #[serde(rename = "_element")]
        element: String,
        value: i64,
        at: u64,
    },
    AppendTransforms {
        #[serde(rename = "_element")]
        element: String,
        transforms: Vec<Transform>,
        at: u64,
    },
    ResetTransforms {
        #[serde(rename = "_element")]
        element: String,
        at: u64,
    },
    SeekFlipbook {
        #[serde(rename = "_element")]
        element: String,
        /// Index into the flipbook's `frames`, not a frame-unit.
        #[serde(default, rename = "frameIndex")]
        frame_index: usize,
        at: u64,
    },
}

impl Transition {
    /// Id of the panel element this transition targets.
    pub fn element(&self) -> &str {
        match self {
            Transition::MoveTo { element, .. }
            | Transition::SetVisible { element, .. }
            | Transition::MoveToZ { element, .. }
            | Transition::AppendTransforms { element, .. }
            | Transition::ResetTransforms { element, .. }
            | Transition::SeekFlipbook { element, .. } => element,
        }
    }

    /// Frame-unit at which an instant transition takes effect; `None` for `moveTo`.
    pub fn at(&self) -> Option<u64> {
        match *self {
            Transition::MoveTo { .. } => None,
            Transition::SetVisible { at, .. }
            | Transition::MoveToZ { at, .. }
            | Transition::AppendTransforms { at, .. }
            | Transition::ResetTransforms { at, .. }
            | Transition::SeekFlipbook { at, .. } => Some(at),
        }
    }
}

impl Timeline {
    /// Indices of the instant transitions in application order: by `at`, ties
    /// in array order.
    pub fn instant_order(&self) -> Vec<usize> {
        instant_order(&self.transitions, Transition::at)
    }
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct Timeline {
    pub id: String,
    pub description: Option<String>,
    #[serde(rename = "_panel")]
    pub panel: String,
    pub fps: u32,
    pub duration: u64,
    pub transitions: Vec<Transition>,
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Layer {
    /// Target of sequence actions; unique inside the scene.
    pub id: Option<String>,
    #[serde(rename = "_panel")]
    pub panel: Option<String>,
    #[serde(rename = "_timeline")]
    pub timeline: Option<String>,
    pub description: Option<String>,
    pub coordinates: [i64; 2],
    #[serde(default)]
    pub z_index: i64,
    #[serde(default = "default_true")]
    pub visible: bool,
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct Scene {
    pub id: String,
    pub description: Option<String>,
    pub width: u32,
    pub height: u32,
    pub layers: Vec<Layer>,
}

/// A change applied over time to a layer of a sequence's scene.
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum Action {
    MoveTo {
        #[serde(rename = "_layer")]
        layer: String,
        coordinates: [i64; 2],
        start: u64,
        duration: u64,
    },
    SetVisible {
        #[serde(rename = "_layer")]
        layer: String,
        value: bool,
        at: u64,
    },
    MoveToZ {
        #[serde(rename = "_layer")]
        layer: String,
        value: i64,
        at: u64,
    },
}

impl Action {
    /// Id of the scene layer this action targets.
    pub fn layer(&self) -> &str {
        match self {
            Action::MoveTo { layer, .. }
            | Action::SetVisible { layer, .. }
            | Action::MoveToZ { layer, .. } => layer,
        }
    }

    /// Frame-unit at which an instant action takes effect; `None` for `moveTo`.
    pub fn at(&self) -> Option<u64> {
        match *self {
            Action::MoveTo { .. } => None,
            Action::SetVisible { at, .. } | Action::MoveToZ { at, .. } => Some(at),
        }
    }

    /// `(start, duration, coordinates)` of a `moveTo`.
    pub fn movement(&self) -> Option<(u64, u64, [i64; 2])> {
        match *self {
            Action::MoveTo {
                start,
                duration,
                coordinates,
                ..
            } => Some((start, duration, coordinates)),
            _ => None,
        }
    }
}

/// A scene-level animation: actions applied to the layers of `_scene`.
#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct Sequence {
    pub id: String,
    pub description: Option<String>,
    #[serde(rename = "_scene")]
    pub scene: String,
    pub fps: u32,
    pub duration: u64,
    pub actions: Vec<Action>,
}

impl Sequence {
    /// Indices of the instant actions in application order: by `at`, ties in
    /// array order.
    pub fn instant_order(&self) -> Vec<usize> {
        instant_order(&self.actions, Action::at)
    }
}

/// Indices of the items with an `at`, ordered by `at` with ties in array
/// order. Shared by timelines and sequences.
pub fn instant_order<T>(items: &[T], at: impl Fn(&T) -> Option<u64>) -> Vec<usize> {
    let mut order: Vec<usize> = (0..items.len())
        .filter(|&i| at(&items[i]).is_some())
        .collect();
    order.sort_by_key(|&i| at(&items[i])); // stable: ties keep array order
    order
}
