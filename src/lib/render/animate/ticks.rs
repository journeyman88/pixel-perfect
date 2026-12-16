// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The pixel-perfect Authors

//! The time model of an animation: its clock, loop length and change ticks.
//! Everything is integer; a tick is `1 / F` seconds for the clock `F` of the
//! resource being rendered. How a format writes durations is up to its codec.

use std::cmp::Reverse;
use std::collections::BinaryHeap;

use super::state::{flipbook_units, frame_starts};
use super::{Kind, find_flipbook, layer_kinds, sequence_layer_kinds};
use crate::common::frames::Exceeded;
use crate::common::math;
use crate::worksheet::model::{ElementSource, Flipbook, Panel, Sequence, Timeline, Transition};
use crate::worksheet::semantic::ResolvedWorksheet;

/// A set of ticks repeating with `period`: `events` are the ticks of one period,
/// sorted, unique, all in `[0, period)`, and include 0.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Periodic {
    pub period: u64,
    pub events: Vec<u64>,
}

impl Periodic {
    pub fn new(period: u64, mut events: Vec<u64>) -> Periodic {
        events.push(0);
        events.retain(|&e| e < period);
        events.sort_unstable();
        events.dedup();
        Periodic { period, events }
    }
}

/// The sorted, unique ticks in `[0, loop_len)` at which some sequence has an
/// event. Fails as soon as more than `limit` ticks are found, so a huge loop
/// costs at most `limit` steps.
pub fn change_ticks(
    sequences: &[Periodic],
    loop_len: u64,
    limit: usize,
) -> Result<Vec<u64>, Exceeded> {
    // (tick, sequence, repetition, index in the period)
    let mut heap: BinaryHeap<Reverse<(u64, usize, u64, usize)>> = sequences
        .iter()
        .enumerate()
        .filter(|(_, s)| !s.events.is_empty())
        .map(|(i, s)| Reverse((s.events[0], i, 0, 0)))
        .collect();
    let mut ticks: Vec<u64> = Vec::new();
    if sequences.is_empty() {
        ticks.push(0);
    }
    while let Some(Reverse((tick, s, rep, idx))) = heap.pop() {
        if tick >= loop_len {
            continue;
        }
        if ticks.last() != Some(&tick) {
            if ticks.len() == limit {
                return Err(Exceeded);
            }
            ticks.push(tick);
        }
        let seq = &sequences[s];
        let (rep, idx) = if idx + 1 < seq.events.len() {
            (rep, idx + 1)
        } else {
            (rep + 1, 0)
        };
        if let Some(next) = rep
            .checked_mul(seq.period)
            .and_then(|base| base.checked_add(seq.events[idx]))
        {
            heap.push(Reverse((next, s, rep, idx)));
        }
    }
    Ok(ticks)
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
    pub(super) fn rates(self, ws: &'a ResolvedWorksheet, out: &mut Vec<u32>) {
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
    pub(super) fn loop_len(self, ws: &'a ResolvedWorksheet, clock: u64) -> Option<u64> {
        let ticks = |units: u64, fps: u32| units.checked_mul(clock / u64::from(fps));
        match self {
            Kind::Flipbook(fb) => ticks(flipbook_units(fb), fb.fps),
            Kind::Panel(p) => visible_flipbooks(ws, p).into_iter().try_fold(1, |acc, fb| {
                math::lcm(acc, ticks(flipbook_units(fb), fb.fps)?)
            }),
            Kind::Timeline(t, _) => ticks(t.duration, t.fps),
            Kind::Scene(s) => layer_kinds(ws, s)
                .into_iter()
                .flatten()
                .try_fold(1, |acc, k| math::lcm(acc, k.loop_len(ws, clock)?)),
            Kind::Sequence(q, s) => sequence_layer_kinds(ws, q, s)
                .into_iter()
                .flatten()
                .try_fold(ticks(q.duration, q.fps)?, |acc, k| {
                    math::lcm(acc, k.loop_len(ws, clock)?)
                }),
        }
    }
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
    pub(super) fn periodics(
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn merge_of_periodic_sequences() {
        let a = Periodic::new(4, vec![2]);
        let b = Periodic::new(6, vec![3]);
        assert_eq!(
            change_ticks(&[a, b], 12, 100),
            Ok(vec![0, 2, 3, 4, 6, 8, 9, 10])
        );
    }

    #[test]
    fn limit_stops_early() {
        let a = Periodic::new(1, vec![]);
        assert_eq!(
            change_ticks(std::slice::from_ref(&a), u64::MAX, 10),
            Err(Exceeded)
        );
        assert_eq!(change_ticks(&[a], 10, 10).map(|t| t.len()), Ok(10));
    }
}
