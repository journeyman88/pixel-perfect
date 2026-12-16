// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The pixel-perfect Authors

//! Animation evaluation: flipbook playback, timeline state, and the change
//! ticks and frames of an animated resource, given to the codecs as a
//! [`FrameSequence`].
//!
//! Every animated resource is evaluated on its own clock `F` (see
//! [`Animation::clock`]); a component with `fps` advances one frame-unit every
//! `F / fps` ticks.
//!
//! The work is split by question, each adding its methods to the private
//! `Kind` of the resource:
//! - `state`: what a flipbook shows, and where timeline elements and
//!   sequence layers are, at a frame-unit;
//! - `ticks`: the clock, the loop length and the ticks at which the image can
//!   change;
//! - `draw`: the image at a tick, from static images prepared once.

mod draw;
mod state;
mod ticks;

pub use state::{
    ElementState, LayerState, flipbook_frame, flipbook_units, moved, round_away, sequence_state,
    timeline_state,
};

use rayon::prelude::*;

use crate::common::Image;
use crate::common::frames::{Exceeded, FrameSequence, parallel_batch};
use crate::common::math;
use crate::render::compose::{self, find_panel, find_scene, is_animated_panel};
use crate::worksheet::model::{Collection, Flipbook, Layer, Panel, Scene, Sequence, Timeline};
use crate::worksheet::semantic::ResolvedWorksheet;

use draw::Prepared;
use state::drawable;

/// True if the resource is rendered as an animation.
pub fn is_animated(ws: &ResolvedWorksheet, collection: Collection, id: &str) -> bool {
    match collection {
        Collection::Sprites => false,
        Collection::Flipbooks | Collection::Timelines | Collection::Sequences => true,
        Collection::Panels => find_panel(ws, id).is_some_and(is_animated_panel),
        Collection::Scenes => find_scene(ws, id).is_some_and(|s| compose::is_animated_scene(ws, s)),
    }
}

fn find_flipbook<'a>(ws: &'a ResolvedWorksheet, id: &str) -> &'a Flipbook {
    ws.model
        .flipbooks
        .iter()
        .find(|f| f.id == id)
        .unwrap_or_else(|| panic!("unknown flipbook {id:?}"))
}

fn find_sequence<'a>(ws: &'a ResolvedWorksheet, id: &str) -> &'a Sequence {
    ws.model
        .sequences
        .iter()
        .find(|q| q.id == id)
        .unwrap_or_else(|| panic!("unknown sequence {id:?}"))
}

fn find_timeline<'a>(ws: &'a ResolvedWorksheet, id: &str) -> &'a Timeline {
    ws.model
        .timelines
        .iter()
        .find(|t| t.id == id)
        .unwrap_or_else(|| panic!("unknown timeline {id:?}"))
}

/// An animated resource with the model entities it draws from.
#[derive(Debug, Clone, Copy)]
enum Kind<'a> {
    Flipbook(&'a Flipbook),
    Panel(&'a Panel),
    Timeline(&'a Timeline, &'a Panel),
    Scene(&'a Scene),
    Sequence(&'a Sequence, &'a Scene),
}

/// Errors found while setting up the time model of a resource.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TimeError {
    /// The clock or the loop length does not fit in 64 bits.
    TooLong,
}

/// An animated resource with its clock and loop length.
#[derive(Debug, Clone)]
pub struct Animation<'a> {
    ws: &'a ResolvedWorksheet,
    kind: Kind<'a>,
    /// Ticks per second.
    pub clock: u64,
    /// Ticks in one loop.
    pub loop_len: u64,
    pub width: u32,
    pub height: u32,
    /// Distinct `fps` values involved, ascending.
    pub rates: Vec<u32>,
}

impl Kind<'_> {
    fn size(self) -> (u32, u32) {
        match self {
            Kind::Flipbook(fb) => (fb.width, fb.height),
            Kind::Panel(p) | Kind::Timeline(_, p) => (p.width, p.height),
            Kind::Scene(s) | Kind::Sequence(_, s) => (s.width, s.height),
        }
    }
}

/// The animated kind of each scene layer that `drawn` accepts, `None` for
/// static panel layers and layers that are never drawn.
fn layer_kinds_where<'a>(
    ws: &'a ResolvedWorksheet,
    scene: &'a Scene,
    drawn: impl Fn(&Layer) -> bool,
) -> Vec<Option<Kind<'a>>> {
    scene
        .layers
        .iter()
        .map(|layer| match (&layer.panel, &layer.timeline) {
            _ if !drawn(layer) => None,
            (Some(p), _) => {
                let panel = find_panel(ws, p).expect("validated reference");
                is_animated_panel(panel).then_some(Kind::Panel(panel))
            }
            (None, Some(t)) => {
                let timeline = find_timeline(ws, t);
                let panel = find_panel(ws, &timeline.panel).expect("validated reference");
                Some(Kind::Timeline(timeline, panel))
            }
            (None, None) => unreachable!("schema requires _panel or _timeline"),
        })
        .collect()
}

/// The animated kind of each layer of the scene of a sequence: layers that a
/// `setVisible` can show count even if they start hidden.
fn sequence_layer_kinds<'a>(
    ws: &'a ResolvedWorksheet,
    sequence: &'a Sequence,
    scene: &'a Scene,
) -> Vec<Option<Kind<'a>>> {
    layer_kinds_where(ws, scene, |l| drawable(sequence, l))
}

/// The animated kind of each layer of a plain scene: hidden layers are never
/// drawn there.
fn layer_kinds<'a>(ws: &'a ResolvedWorksheet, scene: &'a Scene) -> Vec<Option<Kind<'a>>> {
    layer_kinds_where(ws, scene, |l| l.visible)
}

impl<'a> Animation<'a> {
    /// The animation of resource `id` in `collection`. Panics if the resource
    /// is not animated (see [`is_animated`]).
    pub fn new(
        ws: &'a ResolvedWorksheet,
        collection: Collection,
        id: &str,
    ) -> Result<Self, TimeError> {
        let kind = match collection {
            Collection::Flipbooks => Kind::Flipbook(find_flipbook(ws, id)),
            Collection::Panels => Kind::Panel(find_panel(ws, id).expect("validated reference")),
            Collection::Timelines => {
                let timeline = find_timeline(ws, id);
                Kind::Timeline(
                    timeline,
                    find_panel(ws, &timeline.panel).expect("validated reference"),
                )
            }
            Collection::Scenes => Kind::Scene(find_scene(ws, id).expect("validated reference")),
            Collection::Sequences => {
                let sequence = find_sequence(ws, id);
                Kind::Sequence(
                    sequence,
                    find_scene(ws, &sequence.scene).expect("validated reference"),
                )
            }
            Collection::Sprites => unreachable!("sprites are not animated"),
        };
        let mut rates = Vec::new();
        kind.rates(ws, &mut rates);
        rates.sort_unstable();
        rates.dedup();
        let clock = math::lcm_all(rates.iter().map(|&r| u64::from(r))).ok_or(TimeError::TooLong)?;
        let loop_len = kind.loop_len(ws, clock).ok_or(TimeError::TooLong)?;
        let (width, height) = kind.size();
        Ok(Animation {
            ws,
            kind,
            clock,
            loop_len,
            width,
            height,
            rates,
        })
    }

    /// The image at `tick` of the loop, before `--scale`.
    pub fn render_at(&self, tick: u64) -> Image {
        self.kind
            .render(
                self.ws,
                self.clock,
                tick,
                &Prepared::new(self.ws, self.kind),
            )
            .into_owned()
    }
}

impl FrameSequence for Animation<'_> {
    fn width(&self) -> u32 {
        self.width
    }

    fn height(&self) -> u32 {
        self.height
    }

    fn clock(&self) -> u64 {
        self.clock
    }

    fn loop_len(&self) -> u64 {
        self.loop_len
    }

    fn rates(&self) -> &[u32] {
        &self.rates
    }

    fn change_ticks(&self, limit: usize) -> Result<Vec<u64>, Exceeded> {
        let mut periodics = Vec::new();
        self.kind
            .periodics(self.ws, self.clock, limit, &mut periodics)?;
        ticks::change_ticks(&periodics, self.loop_len, limit)
    }

    fn render_segments(
        &self,
        segments: &[(u64, u128)],
        merge: &dyn Fn(u128, u128) -> Option<u128>,
    ) -> Vec<(Image, u128)> {
        let segments: Vec<(u64, u128)> = segments
            .iter()
            .copied()
            .filter(|&(_, duration)| duration != 0)
            .collect();
        let mut frames: Vec<(Image, u128)> = Vec::new();
        // Static images are computed once, then shared read-only by every
        // thread. Segments are rendered in parallel, batch by batch; merging
        // then runs in order, so the result is the same as rendering one
        // segment at a time.
        let prepared = Prepared::new(self.ws, self.kind);
        for batch in segments.chunks(parallel_batch()) {
            let images: Vec<Image> = batch
                .par_iter()
                .map(|&(tick, _)| {
                    // Owned, since the frames outlive `prepared`: a copy only
                    // for a flipbook, whose frame is lent by the cache.
                    self.kind
                        .render(self.ws, self.clock, tick, &prepared)
                        .into_owned()
                })
                .collect();
            for (image, &(_, duration)) in images.into_iter().zip(batch) {
                if let Some(last) = frames.last_mut()
                    && last.0 == image
                    && let Some(sum) = merge(last.1, duration)
                {
                    last.1 = sum;
                    continue;
                }
                frames.push((image, duration));
            }
        }
        frames
    }
}
