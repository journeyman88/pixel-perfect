// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The pixel-perfect Authors

//! The export plan: what a render will write, decided without touching the
//! disk, with every problem of the request collected.

use std::collections::{HashMap, HashSet};

use super::names::{file_name_problem, id_hash};
use super::{EntryKind, Fraction, RenderOptions, human_size};
use crate::common::error::{Code, Diagnostic, Location};
use crate::common::frames::FrameSequence;
use crate::common::math::reduced;
use crate::render::animate::{self, Animation};
use crate::render::transform;
use crate::worksheet::model::{
    Collection, ElementSource, Panel, Transform, Transition, split_pointer,
};
use crate::worksheet::semantic::ResolvedWorksheet;

/// One resource to write: a file, or a directory of frames.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PlannedOutput {
    /// Export pointer, e.g. `/sprites/hero`.
    pub pointer: String,
    pub collection: Collection,
    pub id: String,
    pub kind: EntryKind,
    /// Path relative to the output path, with `/` separators: the file, or
    /// for a frame collection the directory of its frames (no extension).
    pub path: String,
    /// Size after scaling.
    pub width: u32,
    pub height: u32,
    /// Loop length of an animated resource; `None` for a static image.
    pub loop_seconds: Option<Fraction>,
}

/// Everything a render will do.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Plan {
    pub outputs: Vec<PlannedOutput>,
    /// Informational messages printed on standard error.
    pub notices: Vec<Notice>,
}

/// Information about a render that does not change its outcome.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Notice {
    pub code: Code,
    /// JSON Pointer of the resource the notice is about.
    pub pointer: String,
    /// The text printed after `note: `.
    pub message: String,
    /// Structured data of the notice (`extendedData`).
    pub data: serde_json::Map<String, serde_json::Value>,
}

impl std::fmt::Display for Notice {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.message)
    }
}

/// Index of the resource `id` in `collection`, and its size before scaling.
fn locate(ws: &ResolvedWorksheet, collection: Collection, id: &str) -> Option<(usize, (u32, u32))> {
    let m = &ws.model;
    match collection {
        Collection::Sprites => {
            let i = m.sprites.iter().position(|s| s.id == id)?;
            let s = ws.sprites.get(id)?;
            Some((i, (s.width(), s.height())))
        }
        Collection::Flipbooks => {
            let i = m.flipbooks.iter().position(|f| f.id == id)?;
            Some((i, (m.flipbooks[i].width, m.flipbooks[i].height)))
        }
        Collection::Panels => {
            let i = m.panels.iter().position(|p| p.id == id)?;
            Some((i, (m.panels[i].width, m.panels[i].height)))
        }
        Collection::Timelines => {
            let i = m.timelines.iter().position(|t| t.id == id)?;
            let panel = m.panels.iter().find(|p| p.id == m.timelines[i].panel)?;
            Some((i, (panel.width, panel.height)))
        }
        Collection::Scenes => {
            let i = m.scenes.iter().position(|s| s.id == id)?;
            Some((i, (m.scenes[i].width, m.scenes[i].height)))
        }
        Collection::Sequences => {
            let i = m.sequences.iter().position(|q| q.id == id)?;
            let scene = m.scenes.iter().find(|s| s.id == m.sequences[i].scene)?;
            Some((i, (scene.width, scene.height)))
        }
    }
}

fn collection_ids(ws: &ResolvedWorksheet, collection: Collection) -> Vec<&str> {
    let m = &ws.model;
    match collection {
        Collection::Sprites => m.sprites.iter().map(|s| s.id.as_str()).collect(),
        Collection::Flipbooks => m.flipbooks.iter().map(|s| s.id.as_str()).collect(),
        Collection::Panels => m.panels.iter().map(|s| s.id.as_str()).collect(),
        Collection::Timelines => m.timelines.iter().map(|s| s.id.as_str()).collect(),
        Collection::Scenes => m.scenes.iter().map(|s| s.id.as_str()).collect(),
        Collection::Sequences => m.sequences.iter().map(|s| s.id.as_str()).collect(),
    }
}

/// Checks the size of every image built to render a resource against the
/// `--max-image-size` limit, reporting each offending pointer once.
struct SizeCheck {
    limit: u64,
    diagnostics: Vec<Diagnostic>,
    reported: HashSet<String>,
}

impl SizeCheck {
    fn check(&mut self, pointer: String, what: &str, (w, h): (u64, u64)) {
        let bytes = u128::from(w) * u128::from(h) * 4;
        if bytes <= u128::from(self.limit) || !self.reported.insert(pointer.clone()) {
            return;
        }
        self.diagnostics.push(Diagnostic::at(Code::RenderImageTooLarge,
            pointer,
            format!(
                "{what} is {w}x{h} ({}), over the {} image size limit; raise it with --max-image-size",
                human_size(bytes),
                human_size(u128::from(self.limit)),
            ),
        ));
    }

    fn sprite(&mut self, ws: &ResolvedWorksheet, id: &str, pointer: String) -> (u32, u32) {
        let s = &ws.sprites[id];
        let size = (s.width(), s.height());
        self.check(pointer, &format!("sprite {id:?}"), wide(size));
        size
    }

    /// Follows a transform chain from `size`, checking each step.
    fn chain(&mut self, mut size: (u32, u32), transforms: &[Transform], base: &str) -> (u32, u32) {
        for (t, transform) in transforms.iter().enumerate() {
            size = transform::output_size(size, transform);
            self.check(
                format!("{base}/{t}"),
                "the result of this transform",
                wide(size),
            );
        }
        size
    }

    /// Every frame of a flipbook (sprite and transforms) and its canvas.
    fn flipbook(&mut self, ws: &ResolvedWorksheet, id: &str) -> (u32, u32) {
        let Some(index) = ws.model.flipbooks.iter().position(|f| f.id == id) else {
            return (0, 0);
        };
        let fb = &ws.model.flipbooks[index];
        for (k, frame) in fb.frames.iter().enumerate() {
            let base = format!("/flipbooks/{index}/frames/{k}");
            let size = self.sprite(ws, &frame.sprite, base.clone());
            self.chain(size, &frame.transforms, &format!("{base}/transforms"));
        }
        let size = (fb.width, fb.height);
        self.check(
            format!("/flipbooks/{index}"),
            &format!("flipbook {id:?}"),
            wide(size),
        );
        size
    }

    /// The source of a panel element and its own transforms; returns the size
    /// at the end of the chain.
    fn element(&mut self, ws: &ResolvedWorksheet, index: usize, e: usize) -> (u32, u32) {
        let element = &ws.model.panels[index].elements[e];
        let base = format!("/panels/{index}/elements/{e}");
        let size = match element.source() {
            ElementSource::Sprite(sprite) => self.sprite(ws, sprite, base.clone()),
            ElementSource::Flipbook(f) => self.flipbook(ws, f),
        };
        self.chain(size, &element.transforms, &format!("{base}/transforms"))
    }

    /// A panel as drawn on its own: visible elements only.
    fn panel(&mut self, ws: &ResolvedWorksheet, index: usize) {
        let panel = &ws.model.panels[index];
        for (e, element) in panel.elements.iter().enumerate() {
            if element.visible {
                self.element(ws, index, e);
            }
        }
        self.panel_canvas(index, panel);
    }

    fn panel_canvas(&mut self, index: usize, panel: &Panel) {
        self.check(
            format!("/panels/{index}"),
            &format!("panel {:?}", panel.id),
            wide((panel.width, panel.height)),
        );
    }

    /// A timeline: every element of its panel (any may become visible), and
    /// every chain extended by `appendTransforms`.
    fn timeline(&mut self, ws: &ResolvedWorksheet, index: usize) {
        let timeline = &ws.model.timelines[index];
        let Some(p) = ws.model.panels.iter().position(|p| p.id == timeline.panel) else {
            return;
        };
        let panel = &ws.model.panels[p];
        for (e, element) in panel.elements.iter().enumerate() {
            let own = self.element(ws, p, e);
            let Some(id) = &element.id else { continue };
            let mut size = own;
            for j in timeline.instant_order() {
                match &timeline.transitions[j] {
                    Transition::AppendTransforms {
                        element,
                        transforms,
                        ..
                    } if element == id => {
                        size = self.chain(
                            size,
                            transforms,
                            &format!("/timelines/{index}/transitions/{j}/transforms"),
                        );
                    }
                    Transition::ResetTransforms { element, .. } if element == id => size = own,
                    _ => {}
                }
            }
        }
        self.panel_canvas(p, panel);
    }

    fn scene(&mut self, ws: &ResolvedWorksheet, index: usize) {
        let scene = &ws.model.scenes[index];
        for layer in &scene.layers {
            if let Some(id) = &layer.panel
                && let Some(p) = ws.model.panels.iter().position(|p| &p.id == id)
            {
                self.panel(ws, p);
            }
            if let Some(id) = &layer.timeline
                && let Some(t) = ws.model.timelines.iter().position(|t| &t.id == id)
            {
                self.timeline(ws, t);
            }
        }
        self.check(
            format!("/scenes/{index}"),
            &format!("scene {:?}", scene.id),
            wide((scene.width, scene.height)),
        );
    }
}

fn wide((w, h): (u32, u32)) -> (u64, u64) {
    (w.into(), h.into())
}

/// Checks the time model of an animated export without rendering it: the loop
/// fits, the frames fit the size limit and the frame count, and the format can
/// store its timing. Returns the loop length.
fn plan_animation(
    ws: &ResolvedWorksheet,
    collection: Collection,
    id: &str,
    options: &RenderOptions,
) -> Result<Fraction, (Code, String)> {
    let animation = Animation::new(ws, collection, id).map_err(|_| {
        (
            Code::AnimationClockOverflow,
            "the clock or the loop of this animation is too long to compute".to_owned(),
        )
    })?;
    // Frames are rendered and merged before `--scale`, and each is upscaled
    // only when it is encoded: the frames before merging are bounded at their
    // size before scaling. One final frame is checked by the size walk.
    let (w, h) = (u64::from(animation.width), u64::from(animation.height));
    let frame_bytes = (w * h * 4).max(1);
    let before_scaling = if options.scale > 1 {
        " before --scale"
    } else {
        ""
    };
    let by_size = options.max_image_size.map_or(usize::MAX, |max| {
        usize::try_from(max / frame_bytes).unwrap_or(usize::MAX)
    });
    // A single frame over the limit is reported by the size walk.
    let encoder = options.format.animation_encoder();
    let max_frames = encoder.max_frames();
    let limit = by_size.clamp(1, max_frames);
    let ticks = animation.change_ticks(limit).map_err(|_| {
        let message = if by_size < max_frames {
            format!(
                "the animation needs more than {limit} frames of {w}x{h}{before_scaling} (over {}), more than the {} image size limit; raise it with --max-image-size",
                human_size(u128::from(frame_bytes) * (limit as u128 + 1)),
                human_size(u128::from(options.max_image_size.unwrap_or(0))),
            )
        } else {
            format!(
                "the animation needs more than {max_frames} frames, the {} maximum",
                options.format.encoder().label()
            )
        };
        (Code::AnimationTooManyFrames, message)
    })?;
    // With --single-frames no animated container is written, so its timing
    // limits do not apply.
    if !options.single_frames {
        encoder.check(&animation, &ticks)?;
    }
    let (num, den) = reduced(animation.loop_len, animation.clock);
    Ok(Fraction { num, den })
}

/// A length in seconds as `n` or `n/d`.
fn seconds_text(f: &Fraction) -> String {
    if f.den == 1 {
        f.num.to_string()
    } else {
        format!("{}/{}", f.num, f.den)
    }
}

/// Decides every output of a render, or returns every problem found.
pub fn plan(ws: &ResolvedWorksheet, options: &RenderOptions) -> Result<Plan, Vec<Diagnostic>> {
    let mut diagnostics = Vec::new();
    let mut notices = Vec::new();
    let mut names = Names {
        safe_build: options.safe_build,
        taken: HashMap::new(),
    };
    let mut outputs = Vec::new();
    for (collection, id) in select(ws, options, &mut diagnostics) {
        let Some((index, size)) = locate(ws, collection, &id) else {
            continue; // unreachable after validation
        };
        match plan_output(
            ws,
            options,
            (collection, index, id),
            size,
            &mut names,
            &mut notices,
        ) {
            Ok(output) => outputs.push(output),
            Err(diagnostic) => diagnostics.push(diagnostic),
        }
    }
    diagnostics.extend(check_sizes(ws, &outputs, options));
    if diagnostics.is_empty() {
        Ok(Plan { outputs, notices })
    } else {
        Err(diagnostics)
    }
}

/// The resources to export, as `(collection, id)`: the `--id` pointers, or
/// the worksheet's `exports`, or every resource. Every collection is
/// exportable. An `--id` that names no resource is reported.
fn select(
    ws: &ResolvedWorksheet,
    options: &RenderOptions,
    diagnostics: &mut Vec<Diagnostic>,
) -> Vec<(Collection, String)> {
    let mut selected: Vec<(Collection, String)> = Vec::new();
    match (&options.ids, &ws.model.exports) {
        (Some(ids), _) => {
            let mut seen = HashSet::new();
            for pointer in ids.iter().filter(|p| seen.insert(p.as_str())) {
                match split_pointer(pointer) {
                    Some((collection, id)) if locate(ws, collection, id).is_some() => {
                        selected.push((collection, id.to_owned()));
                    }
                    _ => {
                        let mut data = serde_json::Map::new();
                        data.insert("id".into(), pointer.clone().into());
                        diagnostics.push(
                            Diagnostic::new(
                                Code::ExportUnknownId,
                                Location::Unknown,
                                format!("--id {pointer}: the worksheet has no such resource"),
                            )
                            .with_data(data),
                        );
                    }
                }
            }
        }
        (None, Some(exports)) => {
            for pointer in exports {
                let Some((collection, id)) = split_pointer(pointer) else {
                    continue; // unreachable after validation
                };
                selected.push((collection, id.to_owned()));
            }
        }
        (None, None) => {
            for collection in Collection::ALL {
                for id in collection_ids(ws, collection) {
                    selected.push((collection, id.to_owned()));
                }
            }
        }
    }

    selected
}

/// Plans the output of resource `id`, at `index` in `collection`, whose size
/// before scaling is `size`: its file name, its size after scaling and, if it
/// is animated, its loop. Returns the first problem found.
fn plan_output(
    ws: &ResolvedWorksheet,
    options: &RenderOptions,
    (collection, index, id): (Collection, usize, String),
    size: (u32, u32),
    names: &mut Names,
    notices: &mut Vec<Notice>,
) -> Result<PlannedOutput, Diagnostic> {
    let id_pointer = format!("/{collection}/{index}/id");
    let name = names.claim(collection, &id, &id_pointer)?;
    let (width, height) = scaled_size(size, options, &id_pointer)?;
    let loop_seconds = loop_seconds(ws, (collection, index, &id), options, notices)?;
    let kind = match (loop_seconds.is_some(), options.single_frames) {
        (false, _) => EntryKind::Static,
        (true, false) => EntryKind::Animation,
        (true, true) => EntryKind::FrameCollection,
    };
    let ext = options.format.extension();
    Ok(PlannedOutput {
        pointer: format!("/{collection}/{id}"),
        collection,
        kind,
        path: match kind {
            EntryKind::FrameCollection => format!("{collection}/{name}"),
            _ => format!("{collection}/{name}.{ext}"),
        },
        id,
        width,
        height,
        loop_seconds,
    })
}

/// The file names given so far, to find ids whose files would collide.
struct Names {
    /// Name files by the hash of their id (`--safe-build`).
    safe_build: bool,
    /// The id that took each `(collection, key)`: the hash, or the lowercase
    /// id, since file systems may ignore case.
    taken: HashMap<(Collection, String), String>,
}

impl Names {
    /// The file name (without extension) of `id` in `collection`, or why it
    /// cannot have one. `id_pointer` locates the id in the worksheet.
    fn claim(
        &mut self,
        collection: Collection,
        id: &str,
        id_pointer: &str,
    ) -> Result<String, Diagnostic> {
        let (name, key) = if self.safe_build {
            let hash = id_hash(id);
            (hash.clone(), hash)
        } else {
            if let Some(problem) = file_name_problem(id) {
                return Err(Diagnostic::at(
                    Code::RenderUnsafeId,
                    id_pointer,
                    format!("id {id:?} {problem}; use --safe-build to name files by hash"),
                ));
            }
            (id.to_owned(), id.to_lowercase())
        };
        if let Some(other) = self.taken.get(&(collection, key.clone())) {
            let reason = if self.safe_build {
                "has the same hash as"
            } else {
                "differs only by letter case from"
            };
            return Err(Diagnostic::at(
                Code::RenderIdCollision,
                id_pointer,
                format!(
                    "id {id:?} {reason} {other:?}; their files would collide{}",
                    if self.safe_build {
                        ""
                    } else {
                        " (use --safe-build)"
                    }
                ),
            ));
        }
        self.taken.insert((collection, key), id.to_owned());
        Ok(name)
    }
}

/// The size after `--scale` of an image of `(w, h)`, if the format can store
/// it.
fn scaled_size(
    (w, h): (u32, u32),
    options: &RenderOptions,
    id_pointer: &str,
) -> Result<(u32, u32), Diagnostic> {
    let (sw, sh) = (
        u64::from(w) * u64::from(options.scale),
        u64::from(h) * u64::from(options.scale),
    );
    let max_side = options.format.encoder().max_side();
    if sw > max_side || sh > max_side {
        return Err(Diagnostic::at(
            Code::RenderFormatSize,
            id_pointer,
            format!(
                "scaled image {sw}x{sh} is too large for {} (at most {max_side} pixels per side)",
                options.format.encoder().label()
            ),
        ));
    }
    Ok((sw as u32, sh as u32))
}

/// The loop length of resource `id` if it is animated, once its time model
/// is checked (see [`plan_animation`]). A sequence that loops longer than its
/// own duration, because of its animated layers, adds a notice.
fn loop_seconds(
    ws: &ResolvedWorksheet,
    (collection, index, id): (Collection, usize, &str),
    options: &RenderOptions,
    notices: &mut Vec<Notice>,
) -> Result<Option<Fraction>, Diagnostic> {
    if !animate::is_animated(ws, collection, id) {
        return Ok(None);
    }
    let resource = format!("/{collection}/{index}");
    let seconds = plan_animation(ws, collection, id, options)
        .map_err(|(code, message)| Diagnostic::at(code, resource.clone(), message))?;
    if collection == Collection::Sequences {
        let q = &ws.model.sequences[index];
        let (num, den) = reduced(q.duration, u64::from(q.fps));
        let own = Fraction { num, den };
        if own != seconds {
            let mut data = serde_json::Map::new();
            data.insert("loop".into(), serde_json::json!(seconds));
            data.insert("duration".into(), serde_json::json!(own));
            notices.push(Notice {
                code: Code::SequenceLongerLoop,
                pointer: resource,
                message: format!(
                    "/sequences/{id} loops every {} s (its own duration is {} s) because of its animated layers",
                    seconds_text(&seconds),
                    seconds_text(&own)
                ),
                data,
            });
        }
    }
    Ok(Some(seconds))
}

/// With `--max-image-size`, checks every image built to render `outputs`
/// (see [`SizeCheck`]), and the final images after `--scale`.
fn check_sizes(
    ws: &ResolvedWorksheet,
    outputs: &[PlannedOutput],
    options: &RenderOptions,
) -> Vec<Diagnostic> {
    let Some(limit) = options.max_image_size else {
        return Vec::new();
    };
    let mut sizes = SizeCheck {
        limit,
        diagnostics: Vec::new(),
        reported: HashSet::new(),
    };
    for output in outputs {
        let Some((index, (w, h))) = locate(ws, output.collection, &output.id) else {
            continue;
        };
        match output.collection {
            Collection::Sprites => {
                sizes.sprite(ws, &output.id, format!("/sprites/{index}"));
            }
            Collection::Flipbooks => {
                sizes.flipbook(ws, &output.id);
            }
            Collection::Panels => sizes.panel(ws, index),
            Collection::Timelines => sizes.timeline(ws, index),
            Collection::Scenes => sizes.scene(ws, index),
            Collection::Sequences => {
                let scene = &ws.model.sequences[index].scene;
                if let Some(k) = ws.model.scenes.iter().position(|s| &s.id == scene) {
                    sizes.scene(ws, k);
                }
            }
        }
        if options.scale > 1 {
            let scale = u64::from(options.scale);
            sizes.check(
                format!("/{}/{index}", output.collection),
                &format!("the image after --scale {}", options.scale),
                (u64::from(w) * scale, u64::from(h) * scale),
            );
        }
    }
    sizes.diagnostics
}
