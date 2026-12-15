// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The pixel-perfect Authors

//! The state of an animation at a frame-unit: which flipbook frame is shown,
//! and where timeline elements and sequence layers are.

use crate::worksheet::model::{
    Action, Flipbook, Layer, Panel, Scene, Sequence, Timeline, Transform, Transition,
};

// Flipbooks

/// Loop length of a flipbook in frame-units.
pub fn flipbook_units(fb: &Flipbook) -> u64 {
    fb.frames.iter().map(|f| u64::from(f.duration)).sum()
}

/// Frame-unit at which each frame starts.
pub(super) fn frame_starts(fb: &Flipbook) -> Vec<u64> {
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
pub(super) fn drawable(sequence: &Sequence, layer: &Layer) -> bool {
    layer.visible
        || layer.id.as_deref().is_some_and(|id| {
            sequence
                .actions
                .iter()
                .any(|a| matches!(a, Action::SetVisible { layer, value: true, .. } if layer == id))
        })
}
