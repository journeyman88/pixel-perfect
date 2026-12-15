// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The pixel-perfect Authors

//! Drawing an animation: the static images it needs, prepared once, and the
//! image at a tick of its clock.

use std::borrow::Cow;
use std::collections::{BTreeMap, BTreeSet, HashMap};

use rayon::prelude::*;

use super::state::{drawable, flipbook_frame, frame_starts, sequence_state, timeline_state};
use super::{Kind, find_flipbook, layer_kinds, sequence_layer_kinds};
use crate::common::Image;
use crate::render;
use crate::render::compose::{self, Placed};
use crate::render::transform;
use crate::worksheet::model::{Element, ElementSource, Flipbook, Layer, Transform};
use crate::worksheet::semantic::ResolvedWorksheet;

/// Images of an animation that do not change over time: its sprites, the
/// frames of its flipbooks on their canvas and its static panels.
///
/// Built once per animation by [`Prepared::new`], then shared by every
/// rendering thread as `&Prepared`: the compiler forbids changing it through
/// a shared reference, so threads read it without any lock. Lookups that miss
/// compute the image on the spot without storing it, so a gap in
/// [`Kind::needs`] costs time, never correctness; debug builds (and so the
/// tests) flag it.
pub(super) struct Prepared<'a> {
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
    pub(super) fn new(ws: &'a ResolvedWorksheet, kind: Kind<'a>) -> Self {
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
    pub(super) fn render<'p>(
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
