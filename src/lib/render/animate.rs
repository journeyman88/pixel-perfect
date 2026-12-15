// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The pixel-perfect Authors

//! Animation evaluation: flipbook playback, timeline state, the change ticks of
//! an animated resource and its sequence of merged frames.
//!
//! Every animated resource is evaluated on its own clock `F` (see
//! [`Animation::clock`]); a component with `fps` advances one frame-unit every
//! `F / fps` ticks.

use std::borrow::Cow;
use std::collections::{BTreeMap, BTreeSet, HashMap};

use rayon::prelude::*;

use crate::common::Image;
use crate::model::{
    Action, Collection, Element, ElementSource, Flipbook, Layer, Panel, Scene, Sequence, Timeline,
    Transform, Transition,
};
use crate::render;
use crate::render::compose::{self, Placed, find_panel, find_scene, is_animated_panel};
use crate::render::transform;
use crate::semantic::ResolvedWorksheet;
use crate::time::{self, Exceeded, Periodic};

/// Most frames an APNG can hold (`num_frames` is a 31-bit value).
pub const MAX_FRAMES: usize = (1 << 31) - 1;

/// How many frames are prepared in parallel before being consumed in order:
/// one per worker thread. Working in batches keeps the extra memory to a few
/// frames, instead of every frame of an animation at once; larger batches
/// were measured to add memory without saving time.
pub(crate) fn parallel_batch() -> usize {
    rayon::current_num_threads().max(1)
}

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

// Flipbooks

/// Loop length of a flipbook in frame-units.
pub fn flipbook_units(fb: &Flipbook) -> u64 {
    fb.frames.iter().map(|f| u64::from(f.duration)).sum()
}

/// Frame-unit at which each frame starts.
fn frame_starts(fb: &Flipbook) -> Vec<u64> {
    fb.frames
        .iter()
        .scan(0, |acc, f| {
            let start = *acc;
            *acc += u64::from(f.duration);
            Some(start)
        })
        .collect()
}

/// Index of the frame shown at frame-unit `unit` (taken modulo the loop).
pub fn flipbook_frame(fb: &Flipbook, unit: u64) -> usize {
    let unit = unit % flipbook_units(fb);
    let starts = frame_starts(fb);
    starts.partition_point(|&s| s <= unit) - 1
}

// Timelines

/// The state of one panel element at a frame-unit of a timeline.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ElementState {
    pub coordinates: [i64; 2],
    pub z_index: i64,
    pub visible: bool,
    pub transforms: Vec<Transform>,
    /// The last `seekFlipbook` applied, as `(at, frameIndex)`. `None` means the
    /// flipbook plays from the start of the timeline loop.
    pub seek: Option<(u64, usize)>,
}

/// `n / d` rounded to the nearest integer, halves away from zero (`d > 0`).
pub fn round_away(n: i128, d: i128) -> i128 {
    let q = (2 * n.abs() + d) / (2 * d);
    if n < 0 { -q } else { q }
}

/// Coordinates at frame-unit `t` of something starting at `initial` and moved
/// by `moves`, as `(start, duration, target)`: the linear movement rule shared
/// by timeline elements and sequence layers. Moves must not overlap.
pub fn moved(mut moves: Vec<(u64, u64, [i64; 2])>, initial: [i64; 2], t: u64) -> [i64; 2] {
    moves.sort_by_key(|m| m.0);
    let mut p = initial;
    for (start, duration, p1) in moves {
        if t < start {
            break;
        }
        if t >= start + duration {
            p = p1;
            continue;
        }
        let step = |axis: usize| {
            let delta = i128::from(p1[axis]) - i128::from(p[axis]);
            let offset = round_away(delta * i128::from(t - start), i128::from(duration));
            (i128::from(p[axis]) + offset) as i64
        };
        return [step(0), step(1)];
    }
    p
}

/// Coordinates of the element `id` at frame-unit `t`, starting from `initial`.
fn position(timeline: &Timeline, id: &str, initial: [i64; 2], t: u64) -> [i64; 2] {
    let moves = timeline
        .transitions
        .iter()
        .filter_map(|tr| match tr {
            Transition::MoveTo {
                element,
                coordinates,
                start,
                duration,
            } if element == id => Some((*start, *duration, *coordinates)),
            _ => None,
        })
        .collect();
    moved(moves, initial, t)
}

/// The state of every element of `panel` (same order as `panel.elements`) at
/// frame-unit `t` of `timeline`.
pub fn timeline_state(timeline: &Timeline, panel: &Panel, t: u64) -> Vec<ElementState> {
    let mut states: Vec<ElementState> = panel
        .elements
        .iter()
        .map(|e| ElementState {
            coordinates: e.coordinates,
            z_index: e.z_index,
            visible: e.visible,
            transforms: e.transforms.clone(),
            seek: None,
        })
        .collect();
    let index_of = |id: &str| {
        panel
            .elements
            .iter()
            .position(|e| e.id.as_deref() == Some(id))
    };
    for j in timeline.instant_order() {
        let transition = &timeline.transitions[j];
        if transition.at().is_some_and(|at| at > t) {
            break;
        }
        let Some(k) = index_of(transition.element()) else {
            continue;
        };
        let state = &mut states[k];
        match transition {
            Transition::SetVisible { value, .. } => state.visible = *value,
            Transition::MoveToZ { value, .. } => state.z_index = *value,
            Transition::AppendTransforms { transforms, .. } => {
                state.transforms.extend_from_slice(transforms)
            }
            Transition::ResetTransforms { .. } => {
                state.transforms = panel.elements[k].transforms.clone()
            }
            Transition::SeekFlipbook {
                at, frame_index, ..
            } => state.seek = Some((*at, *frame_index)),
            Transition::MoveTo { .. } => unreachable!("not an instant transition"),
        }
    }
    for (state, element) in states.iter_mut().zip(&panel.elements) {
        if let Some(id) = &element.id {
            state.coordinates = position(timeline, id, element.coordinates, t);
        }
    }
    states
}

// Sequences

/// The state of one scene layer at a frame-unit of a sequence.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LayerState {
    pub coordinates: [i64; 2],
    pub z_index: i64,
    pub visible: bool,
}

/// The state of every layer of `scene` (same order as `scene.layers`) at
/// frame-unit `t` of `sequence`.
pub fn sequence_state(sequence: &Sequence, scene: &Scene, t: u64) -> Vec<LayerState> {
    let mut states: Vec<LayerState> = scene
        .layers
        .iter()
        .map(|l| LayerState {
            coordinates: l.coordinates,
            z_index: l.z_index,
            visible: l.visible,
        })
        .collect();
    let index_of = |id: &str| {
        scene
            .layers
            .iter()
            .position(|l| l.id.as_deref() == Some(id))
    };
    for j in sequence.instant_order() {
        let action = &sequence.actions[j];
        if action.at().is_some_and(|at| at > t) {
            break;
        }
        let Some(k) = index_of(action.layer()) else {
            continue;
        };
        match *action {
            Action::SetVisible { value, .. } => states[k].visible = value,
            Action::MoveToZ { value, .. } => states[k].z_index = value,
            Action::MoveTo { .. } => unreachable!("not an instant action"),
        }
    }
    for (state, layer) in states.iter_mut().zip(&scene.layers) {
        if let Some(id) = &layer.id {
            let moves = sequence
                .actions
                .iter()
                .filter(|a| a.layer() == id)
                .filter_map(Action::movement)
                .collect();
            state.coordinates = moved(moves, layer.coordinates, t);
        }
    }
    states
}

/// True if `layer` can be drawn during `sequence`: it starts visible, or a
/// `setVisible` makes it visible.
fn drawable(sequence: &Sequence, layer: &Layer) -> bool {
    layer.visible
        || layer.id.as_deref().is_some_and(|id| {
            sequence
                .actions
                .iter()
                .any(|a| matches!(a, Action::SetVisible { layer, value: true, .. } if layer == id))
        })
}

// Resources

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

/// Flipbooks drawn by the visible flipbook elements of a panel.
fn visible_flipbooks<'a>(ws: &'a ResolvedWorksheet, panel: &'a Panel) -> Vec<&'a Flipbook> {
    panel
        .elements
        .iter()
        .filter(|e| e.visible)
        .filter_map(|e| match e.source() {
            ElementSource::Flipbook(f) => Some(find_flipbook(ws, f)),
            ElementSource::Sprite(_) => None,
        })
        .collect()
}

/// Flipbooks of every flipbook element of a panel, visible or not.
fn all_flipbooks<'a>(ws: &'a ResolvedWorksheet, panel: &'a Panel) -> Vec<&'a Flipbook> {
    panel
        .elements
        .iter()
        .filter_map(|e| match e.source() {
            ElementSource::Flipbook(f) => Some(find_flipbook(ws, f)),
            ElementSource::Sprite(_) => None,
        })
        .collect()
}

impl<'a> Kind<'a> {
    fn rates(self, ws: &'a ResolvedWorksheet, out: &mut Vec<u32>) {
        match self {
            Kind::Flipbook(fb) => out.push(fb.fps),
            Kind::Panel(p) => out.extend(visible_flipbooks(ws, p).iter().map(|f| f.fps)),
            Kind::Timeline(t, p) => {
                out.push(t.fps);
                out.extend(all_flipbooks(ws, p).iter().map(|f| f.fps));
            }
            Kind::Scene(s) => {
                for layer in layer_kinds(ws, s).into_iter().flatten() {
                    layer.rates(ws, out);
                }
            }
            Kind::Sequence(q, s) => {
                out.push(q.fps);
                for layer in sequence_layer_kinds(ws, q, s).into_iter().flatten() {
                    layer.rates(ws, out);
                }
            }
        }
    }

    /// Loop length in ticks of `clock`.
    fn loop_len(self, ws: &'a ResolvedWorksheet, clock: u64) -> Option<u64> {
        let ticks = |units: u64, fps: u32| units.checked_mul(clock / u64::from(fps));
        match self {
            Kind::Flipbook(fb) => ticks(flipbook_units(fb), fb.fps),
            Kind::Panel(p) => visible_flipbooks(ws, p).into_iter().try_fold(1, |acc, fb| {
                time::lcm(acc, ticks(flipbook_units(fb), fb.fps)?)
            }),
            Kind::Timeline(t, _) => ticks(t.duration, t.fps),
            Kind::Scene(s) => layer_kinds(ws, s)
                .into_iter()
                .flatten()
                .try_fold(1, |acc, k| time::lcm(acc, k.loop_len(ws, clock)?)),
            Kind::Sequence(q, s) => sequence_layer_kinds(ws, q, s)
                .into_iter()
                .flatten()
                .try_fold(ticks(q.duration, q.fps)?, |acc, k| {
                    time::lcm(acc, k.loop_len(ws, clock)?)
                }),
        }
    }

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

/// Ticks of one period of a flipbook played from tick 0.
fn flipbook_periodic(fb: &Flipbook, clock: u64) -> Periodic {
    let v = clock / u64::from(fb.fps);
    Periodic::new(
        flipbook_units(fb) * v,
        frame_starts(fb).into_iter().map(|s| s * v).collect(),
    )
}

/// Frame boundaries of a flipbook between ticks `start` and `end`, when it
/// shows frame-unit `offset` at `start` and advances one unit every `v` ticks.
fn flipbook_boundaries(
    fb: &Flipbook,
    v: u64,
    (start, end, offset): (u64, u64, u64),
    out: &mut Vec<u64>,
    limit: usize,
) -> Result<(), Exceeded> {
    let total = flipbook_units(fb);
    let starts = frame_starts(fb);
    let offset = offset % total;
    // Candidates grow with `cycle` and `b`, so the first one at or after `end`
    // ends the walk.
    for cycle in 0.. {
        let base = cycle * total;
        for &b in &starts {
            let Some(n) = (base + b).checked_sub(offset).filter(|&n| n > 0) else {
                continue;
            };
            let tick = start + n * v;
            if tick >= end {
                return Ok(());
            }
            out.push(tick);
            if out.len() > limit {
                return Err(Exceeded);
            }
        }
    }
    Ok(())
}

/// Ticks of one loop of a timeline at which its state or a flipbook element can
/// change.
fn timeline_periodic(
    ws: &ResolvedWorksheet,
    timeline: &Timeline,
    panel: &Panel,
    clock: u64,
    limit: usize,
) -> Result<Periodic, Exceeded> {
    let u = clock / u64::from(timeline.fps);
    let period = timeline.duration * u;
    let mut events = Vec::new();
    for transition in &timeline.transitions {
        match *transition {
            Transition::MoveTo {
                start, duration, ..
            } => {
                for t in start + 1..=(start + duration).min(timeline.duration - 1) {
                    events.push(t * u);
                    if events.len() > limit {
                        return Err(Exceeded);
                    }
                }
            }
            _ => events.extend(transition.at().map(|at| at * u)),
        }
    }
    let order = timeline.instant_order();
    for element in &panel.elements {
        let ElementSource::Flipbook(f) = element.source() else {
            continue;
        };
        let fb = find_flipbook(ws, f);
        let starts = frame_starts(fb);
        // Phase segments: (start tick, frame-unit shown at that tick).
        let mut segments: Vec<(u64, u64)> = vec![(0, 0)];
        for &j in &order {
            if let Transition::SeekFlipbook {
                element: target,
                frame_index,
                at,
            } = &timeline.transitions[j]
                && element.id.as_deref() == Some(target.as_str())
            {
                let seg = (at * u, starts[*frame_index]);
                if segments.last().is_some_and(|s| s.0 == seg.0) {
                    segments.pop();
                }
                segments.push(seg);
            }
        }
        let v = clock / u64::from(fb.fps);
        for (i, &(start, offset)) in segments.iter().enumerate() {
            let end = segments.get(i + 1).map_or(period, |s| s.0);
            events.push(start);
            flipbook_boundaries(fb, v, (start, end, offset), &mut events, limit)?;
        }
    }
    Ok(Periodic::new(period, events))
}

/// Ticks of one loop of a sequence at which a layer state can change.
fn sequence_periodic(sequence: &Sequence, clock: u64, limit: usize) -> Result<Periodic, Exceeded> {
    let u = clock / u64::from(sequence.fps);
    let mut events = vec![0];
    for action in &sequence.actions {
        match action.movement() {
            Some((start, duration, _)) => {
                for t in start + 1..=(start + duration).min(sequence.duration - 1) {
                    events.push(t * u);
                    if events.len() > limit {
                        return Err(Exceeded);
                    }
                }
            }
            None => events.extend(action.at().map(|at| at * u)),
        }
    }
    Ok(Periodic::new(sequence.duration * u, events))
}

impl<'a> Kind<'a> {
    fn periodics(
        self,
        ws: &'a ResolvedWorksheet,
        clock: u64,
        limit: usize,
        out: &mut Vec<Periodic>,
    ) -> Result<(), Exceeded> {
        match self {
            Kind::Flipbook(fb) => out.push(flipbook_periodic(fb, clock)),
            Kind::Panel(p) => out.extend(
                visible_flipbooks(ws, p)
                    .into_iter()
                    .map(|fb| flipbook_periodic(fb, clock)),
            ),
            Kind::Timeline(t, p) => out.push(timeline_periodic(ws, t, p, clock, limit)?),
            Kind::Scene(s) => {
                for kind in layer_kinds(ws, s).into_iter().flatten() {
                    kind.periodics(ws, clock, limit, out)?;
                }
            }
            Kind::Sequence(q, s) => {
                out.push(sequence_periodic(q, clock, limit)?);
                for kind in sequence_layer_kinds(ws, q, s).into_iter().flatten() {
                    kind.periodics(ws, clock, limit, out)?;
                }
            }
        }
        Ok(())
    }
}

/// Images of an animation that do not change over time: its sprites, the
/// frames of its flipbooks on their canvas and its static panels.
///
/// Built once per animation by [`Prepared::new`], then shared by every
/// rendering thread as `&Prepared`: the compiler forbids changing it through
/// a shared reference, so threads read it without any lock. Lookups that miss
/// compute the image on the spot without storing it, so a gap in
/// [`Kind::needs`] costs time, never correctness; debug builds (and so the
/// tests) flag it.
struct Prepared<'a> {
    sprites: HashMap<&'a str, Image>,
    frames: HashMap<(&'a str, usize), Image>,
    panels: HashMap<&'a str, Image>,
}

/// What an animation draws that does not change over time, gathered by
/// [`Kind::needs`] before rendering.
#[derive(Default)]
struct Needs<'a> {
    sprites: BTreeSet<&'a str>,
    flipbooks: BTreeMap<&'a str, &'a Flipbook>,
    panels: BTreeSet<&'a str>,
}

impl<'a> Needs<'a> {
    fn flipbook(&mut self, fb: &'a Flipbook) {
        for frame in &fb.frames {
            self.sprites.insert(&frame.sprite);
        }
        self.flipbooks.insert(&fb.id, fb);
    }

    fn element(&mut self, ws: &'a ResolvedWorksheet, element: &'a Element) {
        match element.source() {
            ElementSource::Sprite(s) => {
                self.sprites.insert(s);
            }
            ElementSource::Flipbook(f) => self.flipbook(find_flipbook(ws, f)),
        }
    }
}

/// Frame `index` of `fb` on the flipbook canvas, from the sprite it shows.
fn flipbook_frame_image(sprite: &Image, fb: &Flipbook, index: usize) -> Image {
    let frame = &fb.frames[index];
    let image = transform::apply_all(sprite, &frame.transforms);
    compose::flatten(
        fb.width,
        fb.height,
        &[Placed {
            image: &image,
            coordinates: frame.coordinates,
            z_index: 0,
        }],
    )
}

impl<'a> Prepared<'a> {
    /// Computes, in parallel, every static image `kind` draws.
    fn new(ws: &'a ResolvedWorksheet, kind: Kind<'a>) -> Self {
        let mut needs = Needs::default();
        kind.needs(ws, &mut needs);
        let sprites: HashMap<&'a str, Image> = needs
            .sprites
            .par_iter()
            .map(|&id| (id, render::sprite(ws, id)))
            .collect();
        let frame_keys: Vec<(&'a Flipbook, usize)> = needs
            .flipbooks
            .values()
            .flat_map(|&fb| (0..fb.frames.len()).map(move |i| (fb, i)))
            .collect();
        let frames = frame_keys
            .par_iter()
            .map(|&(fb, i)| {
                let sprite = &sprites[fb.frames[i].sprite.as_str()];
                ((fb.id.as_str(), i), flipbook_frame_image(sprite, fb, i))
            })
            .collect();
        let panels = needs
            .panels
            .par_iter()
            .map(|&id| (id, compose::panel(ws, id)))
            .collect();
        Prepared {
            sprites,
            frames,
            panels,
        }
    }

    // Lookups lend the prepared image instead of copying it, so drawing reads
    // it in place. Only a missing entry gives an owned, freshly computed one.

    fn sprite(&self, ws: &ResolvedWorksheet, id: &str) -> Cow<'_, Image> {
        match self.sprites.get(id) {
            Some(image) => Cow::Borrowed(image),
            None => {
                debug_assert!(false, "sprite {id:?} was not prepared");
                Cow::Owned(render::sprite(ws, id))
            }
        }
    }

    /// Frame `index` of `fb` on the flipbook canvas.
    fn frame(&self, ws: &ResolvedWorksheet, fb: &'a Flipbook, index: usize) -> Cow<'_, Image> {
        match self.frames.get(&(fb.id.as_str(), index)) {
            Some(image) => Cow::Borrowed(image),
            None => {
                debug_assert!(false, "frame {index} of {:?} was not prepared", fb.id);
                let sprite = self.sprite(ws, &fb.frames[index].sprite);
                Cow::Owned(flipbook_frame_image(&sprite, fb, index))
            }
        }
    }

    fn static_panel(&self, ws: &ResolvedWorksheet, id: &str) -> Cow<'_, Image> {
        match self.panels.get(id) {
            Some(image) => Cow::Borrowed(image),
            None => {
                debug_assert!(false, "panel {id:?} was not prepared");
                Cow::Owned(compose::panel(ws, id))
            }
        }
    }
}

impl<'a> Kind<'a> {
    /// Gathers the static images drawn by this animation: exactly what
    /// [`Kind::render`] can look up, following the same visibility rules.
    fn needs(self, ws: &'a ResolvedWorksheet, out: &mut Needs<'a>) {
        match self {
            Kind::Flipbook(fb) => out.flipbook(fb),
            Kind::Panel(panel) => {
                for element in panel.elements.iter().filter(|e| e.visible) {
                    out.element(ws, element);
                }
            }
            // A timeline can show any element at some point.
            Kind::Timeline(_, panel) => {
                for element in &panel.elements {
                    out.element(ws, element);
                }
            }
            Kind::Scene(scene) => {
                let layers = scene.layers.iter().zip(layer_kinds(ws, scene));
                for (layer, kind) in layers.filter(|(layer, _)| layer.visible) {
                    Kind::layer_needs(ws, layer, kind, out);
                }
            }
            Kind::Sequence(sequence, scene) => {
                let layers = scene
                    .layers
                    .iter()
                    .zip(sequence_layer_kinds(ws, sequence, scene));
                for (layer, kind) in layers.filter(|(layer, _)| drawable(sequence, layer)) {
                    Kind::layer_needs(ws, layer, kind, out);
                }
            }
        }
    }

    fn layer_needs(
        ws: &'a ResolvedWorksheet,
        layer: &'a Layer,
        kind: Option<Kind<'a>>,
        out: &mut Needs<'a>,
    ) {
        match (kind, &layer.panel) {
            (Some(kind), _) => kind.needs(ws, out),
            (None, Some(p)) => {
                out.panels.insert(p);
            }
            (None, None) => {}
        }
    }
}

/// One element ready to be placed: lent by [`Prepared`] when it is a static
/// image drawn as is, owned when it was transformed or composed.
struct Drawn<'p> {
    image: Cow<'p, Image>,
    coordinates: [i64; 2],
    z_index: i64,
}

/// `source` with `transforms` applied; lent through unchanged when there are
/// none, the common case.
fn transformed<'p>(source: Cow<'p, Image>, transforms: &[Transform]) -> Cow<'p, Image> {
    if transforms.is_empty() {
        source
    } else {
        Cow::Owned(transform::apply_all(&source, transforms))
    }
}

fn flatten_drawn(width: u32, height: u32, drawn: &[Drawn]) -> Image {
    let items: Vec<Placed> = drawn
        .iter()
        .map(|d| Placed {
            image: &d.image,
            coordinates: d.coordinates,
            z_index: d.z_index,
        })
        .collect();
    compose::flatten(width, height, &items)
}

impl<'a> Kind<'a> {
    /// The image at `tick` of the resource clock. A flipbook lends its
    /// prepared frame; compositions are drawn on a new canvas.
    fn render<'p>(
        self,
        ws: &'a ResolvedWorksheet,
        clock: u64,
        tick: u64,
        cache: &'p Prepared<'a>,
    ) -> Cow<'p, Image> {
        match self {
            Kind::Flipbook(fb) => {
                let unit = tick / (clock / u64::from(fb.fps));
                cache.frame(ws, fb, flipbook_frame(fb, unit))
            }
            Kind::Panel(panel) => {
                let mut drawn = Vec::new();
                for element in panel.elements.iter().filter(|e| e.visible) {
                    let source = match element.source() {
                        ElementSource::Sprite(s) => cache.sprite(ws, s),
                        ElementSource::Flipbook(f) => {
                            let fb = find_flipbook(ws, f);
                            let unit = tick / (clock / u64::from(fb.fps));
                            cache.frame(ws, fb, flipbook_frame(fb, unit))
                        }
                    };
                    drawn.push(Drawn {
                        image: transformed(source, &element.transforms),
                        coordinates: element.coordinates,
                        z_index: element.z_index,
                    });
                }
                Cow::Owned(flatten_drawn(panel.width, panel.height, &drawn))
            }
            Kind::Timeline(timeline, panel) => {
                let u = clock / u64::from(timeline.fps);
                let local = tick % (timeline.duration * u);
                let states = timeline_state(timeline, panel, local / u);
                let mut drawn = Vec::new();
                for (element, state) in panel.elements.iter().zip(&states) {
                    if !state.visible {
                        continue;
                    }
                    let source = match element.source() {
                        ElementSource::Sprite(s) => cache.sprite(ws, s),
                        ElementSource::Flipbook(f) => {
                            let fb = find_flipbook(ws, f);
                            let v = clock / u64::from(fb.fps);
                            let unit = match state.seek {
                                Some((at, index)) => frame_starts(fb)[index] + (local - at * u) / v,
                                None => local / v,
                            };
                            cache.frame(ws, fb, flipbook_frame(fb, unit))
                        }
                    };
                    drawn.push(Drawn {
                        image: transformed(source, &state.transforms),
                        coordinates: state.coordinates,
                        z_index: state.z_index,
                    });
                }
                Cow::Owned(flatten_drawn(panel.width, panel.height, &drawn))
            }
            Kind::Scene(scene) => {
                let kinds = layer_kinds(ws, scene);
                let drawn: Vec<Drawn> = scene
                    .layers
                    .iter()
                    .zip(kinds)
                    .filter(|(layer, _)| layer.visible)
                    .map(|(layer, kind)| Drawn {
                        image: match (kind, &layer.panel) {
                            (Some(kind), _) => kind.render(ws, clock, tick, cache),
                            (None, Some(p)) => cache.static_panel(ws, p),
                            (None, None) => unreachable!("timeline layers are animated"),
                        },
                        coordinates: layer.coordinates,
                        z_index: layer.z_index,
                    })
                    .collect();
                Cow::Owned(flatten_drawn(scene.width, scene.height, &drawn))
            }
            Kind::Sequence(sequence, scene) => {
                let u = clock / u64::from(sequence.fps);
                let local = tick % (sequence.duration * u);
                let states = sequence_state(sequence, scene, local / u);
                let kinds = sequence_layer_kinds(ws, sequence, scene);
                let mut drawn = Vec::new();
                for ((layer, kind), state) in scene.layers.iter().zip(kinds).zip(states) {
                    if !state.visible {
                        continue;
                    }
                    // Animated layers run on the global time, not the
                    // sequence's local time.
                    let image = match (kind, &layer.panel) {
                        (Some(kind), _) => kind.render(ws, clock, tick, cache),
                        (None, Some(p)) => cache.static_panel(ws, p),
                        (None, None) => unreachable!("timeline layers are animated"),
                    };
                    drawn.push(Drawn {
                        image,
                        coordinates: state.coordinates,
                        z_index: state.z_index,
                    });
                }
                Cow::Owned(flatten_drawn(scene.width, scene.height, &drawn))
            }
        }
    }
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
        let clock = time::lcm_all(rates.iter().map(|&r| u64::from(r))).ok_or(TimeError::TooLong)?;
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

    /// Sorted ticks in `[0, loop_len)` at which a new frame may start. Fails if
    /// there are more than `limit`.
    pub fn change_ticks(&self, limit: usize) -> Result<Vec<u64>, Exceeded> {
        let mut periodics = Vec::new();
        self.kind
            .periodics(self.ws, self.clock, limit, &mut periodics)?;
        time::change_ticks(&periodics, self.loop_len, limit)
    }

    /// The first pair of consecutive change ticks whose distance cannot be
    /// written as an APNG delay, as `(tick, ticks until the next change)`.
    pub fn delay_overflow(&self, ticks: &[u64]) -> Option<(u64, u64)> {
        segments(ticks, self.loop_len).find(|&(_, len)| !time::delay_fits(len, self.clock))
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

    /// The frames of one loop with their durations in ticks, merging
    /// consecutive identical frames when the merged delay still fits APNG.
    pub fn frames(&self) -> Vec<(Image, u64)> {
        let ticks = self.all_change_ticks();
        let lengths = segments(&ticks, self.loop_len).map(|(_, len)| len);
        self.merged(&ticks, lengths, |a, b| {
            time::delay_fits(a + b, self.clock).then_some(a + b)
        })
    }

    /// The distinct frames of one loop with their exact durations in ticks:
    /// consecutive identical frames are always merged, with no bound on the
    /// merged duration. The durations add up to [`Self::loop_len`].
    pub fn exact_frames(&self) -> Vec<(Image, u64)> {
        let ticks = self.all_change_ticks();
        let lengths = segments(&ticks, self.loop_len).map(|(_, len)| len);
        self.merged(&ticks, lengths, |a, b| Some(a + b))
    }

    /// The frames of one loop with their WebP durations in milliseconds (see
    /// [`time::ms_durations`]): segments of 0 ms are skipped without being
    /// rendered, then consecutive identical frames are merged. Durations may
    /// exceed what one WebP frame can hold; the encoder splits them.
    pub fn ms_frames(&self) -> Vec<(Image, u128)> {
        let ticks = self.all_change_ticks();
        let durations = self.ms_durations(&ticks);
        self.merged(&ticks, durations.into_iter(), |a, b| Some(a + b))
    }

    /// Upper bound of the WebP frames written for `ticks` (from
    /// [`Self::change_ticks`]), counting every non-zero segment split into
    /// parts of at most `max_ms`. Merging only lowers the count.
    pub fn ms_frame_bound(&self, ticks: &[u64], max_ms: u128) -> u128 {
        self.ms_durations(ticks)
            .into_iter()
            .map(|d| d.div_ceil(max_ms))
            .sum()
    }

    fn all_change_ticks(&self) -> Vec<u64> {
        self.change_ticks(MAX_FRAMES)
            .expect("the export plan bounds the frame count")
    }

    fn ms_durations(&self, ticks: &[u64]) -> Vec<u128> {
        let ends: Vec<u64> = segments(ticks, self.loop_len)
            .map(|(start, len)| start + len)
            .collect();
        time::ms_durations(&ends, self.clock)
    }

    /// Renders the segment starting at each of `ticks`, with the matching
    /// duration from `durations`. Segments whose duration is zero are skipped
    /// without rendering. A frame identical to the previous one is merged
    /// into it when `merge` returns the merged duration.
    fn merged<D>(
        &self,
        ticks: &[u64],
        durations: impl Iterator<Item = D>,
        merge: impl Fn(D, D) -> Option<D>,
    ) -> Vec<(Image, D)>
    where
        D: Copy + Default + PartialEq + Send + Sync,
    {
        let segments: Vec<(u64, D)> = ticks
            .iter()
            .copied()
            .zip(durations)
            .filter(|&(_, duration)| duration != D::default())
            .collect();
        let mut frames: Vec<(Image, D)> = Vec::new();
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

/// `(start, length)` of each segment between consecutive change ticks.
fn segments(ticks: &[u64], loop_len: u64) -> impl Iterator<Item = (u64, u64)> + '_ {
    ticks.iter().enumerate().map(move |(i, &t)| {
        let next = ticks.get(i + 1).copied().unwrap_or(loop_len);
        (t, next - t)
    })
}
