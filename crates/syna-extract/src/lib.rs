//! Translate committed UI output into retained scene transactions.
#![cfg_attr(not(feature = "std"), no_std)]
extern crate alloc;
use core_maths::CoreFloat;

use {
    alloc::{
        collections::{BTreeMap, VecDeque},
        vec::Vec,
    },
    core::time::Duration,
    syna_core::{Entity, FrameStats, Layout, PaintStyle, World},
    syna_scene::{Error, Glyph, Ids, Op, Paint, Scene, Transaction, Visual, VisualId},
};

/// Attach to a control to animate changes in its resolved visual properties.
#[derive(Clone, Copy, Default, Debug)]
pub struct Transitions(pub syna_scene::Animate);

impl syna_core::Component for Transitions {}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Ord, PartialOrd)]
pub enum VisualRole {
    Group,
    Clip,
    Layer(usize),
    Background,
    Image,
    Decoration(usize),
    Text { font: usize, occurrence: usize },
}

type Roles = BTreeMap<VisualRole, VisualId>;

#[derive(Default)]
pub struct Extractor {
    scene: Scene,
    ids: Ids,
    roles: BTreeMap<Entity, Roles>,
    fonts: BTreeMap<u64, usize>,
    waiting: VecDeque<(u64, VisualId)>,
    geometry_revision: Option<u64>,
    visited: usize,
}

impl Extractor {
    pub fn scene(&self) -> &Scene {
        &self.scene
    }

    pub fn visited(&self) -> usize {
        self.visited
    }

    /// All current visuals of this generation in role order.
    pub fn visuals(&self, entity: Entity) -> impl Iterator<Item = (VisualRole, VisualId)> + '_ {
        self.roles
            .get(&entity)
            .into_iter()
            .flatten()
            .map(|(&role, &id)| (role, id))
    }

    pub fn id(&self, entity: Entity, role: VisualRole) -> Option<VisualId> {
        self.roles.get(&entity)?.get(&role).copied()
    }

    /// The backend confirms that all uses through this scene epoch ended.
    pub fn retire_through(&mut self, epoch: u64) {
        while self.waiting.front().is_some_and(|(last, _)| *last <= epoch) {
            let (_, id) = self.waiting.pop_front().unwrap();
            self.ids.retire(id);
        }
    }

    /// Call once after each successful layout commit. A failed extraction
    /// leaves the previous scene intact and forces a complete retry.
    pub fn extract(
        &mut self,
        world: &World,
        layout: &Layout,
        frame: &FrameStats,
    ) -> Result<Option<Transaction>, Error> {
        self.extract_at(world, layout, frame, Duration::ZERO, true)
    }

    /// Use the render worker clock. Reduced motion also stops in-flight tracks
    /// on frames where the model did not change.
    pub fn extract_at(
        &mut self,
        world: &World,
        layout: &Layout,
        frame: &FrameStats,
        now: Duration,
        reduced: bool,
    ) -> Result<Option<Transaction>, Error> {
        self.visited = 0;
        let revision = layout.geometry_revision(world);
        let same = revision.is_some() && self.geometry_revision == revision;
        let delta = self
            .geometry_revision
            .filter(|_| !same && revision.is_some())
            .and_then(|previous| layout.geometry_changes_since(previous));
        let stop = reduced && self.scene.motions().next().is_some();
        if same
            && !stop
            && frame.changed.is_empty()
            && frame.removed.is_empty()
            && frame.geometry_changed.is_empty()
            && !frame.tree_changed
        {
            return Ok(None);
        }
        let tree = world.traversal();
        let mut ranges = Vec::new();
        let mut replacements = BTreeMap::<Entity, Roles>::new();
        if !same && delta.is_none() {
            ranges.push(0..tree.preorder().len());
            for &entity in self.roles.keys() {
                if !world.contains(entity) {
                    replacements.insert(entity, Roles::new());
                }
            }
        } else {
            if let Some(delta) = delta {
                // Resizing every box can still affect just a few visuals. New
                // paint roles and labels are scheduled separately below.
                if !frame.tree_changed
                    && delta.covers_all(tree.preorder().len())
                    && self.roles.len() < tree.preorder().len() / 2
                {
                    ranges.extend(self.roles.keys().filter_map(|&entity| {
                        let index = tree.subtree_range(entity)?.start;
                        Some(index..index + 1)
                    }));
                } else {
                    ranges.extend_from_slice(&delta.ranges);
                }
                for &entity in &delta.removed {
                    replacements.insert(entity, Roles::new());
                }
            }
            ranges.extend(
                frame
                    .changed
                    .iter()
                    .chain(&frame.removed)
                    .filter_map(|&entity| tree.subtree_range(entity)),
            );
            ranges.sort_unstable_by_key(|range| range.start);
        }
        // Resolve parents first and never emit a visual twice when spans overlap.
        let mut covered = 0;
        let indices = ranges.into_iter().flat_map(|range| {
            let start = covered.max(range.start);
            covered = covered.max(range.end);
            start..range.end
        });
        let base = self.scene.epoch;
        let mut ops = Vec::new();
        if stop {
            ops.extend(self.scene.motions().map(Op::StopMotion));
        }
        let mut fonts = self.fonts.clone();
        let mut allocated = Vec::new();
        let mut destroyed = Vec::new();
        self.geometry_revision = None;
        for index in indices {
            self.visited += 1;
            let entity = tree.preorder()[index].entity;
            let mut roles = Roles::new();
            let visuals = collect(world, layout, entity, index, |ancestor| {
                let roles = replacements
                    .get(&ancestor)
                    .or_else(|| self.roles.get(&ancestor))?;
                roles
                    .get(&VisualRole::Background)
                    .or_else(|| roles.get(&VisualRole::Clip))
                    .or_else(|| roles.get(&VisualRole::Group))
                    .copied()
            });
            for (role, mut visual) in visuals {
                if let Some(&anchor) = roles
                    .get(&VisualRole::Background)
                    .or_else(|| roles.get(&VisualRole::Clip))
                    .or_else(|| roles.get(&VisualRole::Group))
                {
                    visual.parent = Some(anchor);
                    visual.translation = [0., 0.];
                }
                let id = if let Some(id) = self.id(entity, role) {
                    if self.scene.visual(id) != Some(&visual) {
                        let motion = if reduced {
                            None
                        } else {
                            let mut rule = world
                                .get::<Transitions>(entity)
                                .copied()
                                .unwrap_or_default()
                                .0;
                            if rule.opacity.is_none() && role == VisualRole::Group {
                                rule.opacity = world
                                    .get::<syna_style::OpacityTiming>(entity)
                                    .map(|timing| timing.0);
                            }
                            if role == VisualRole::Group
                                || rule.opacity.is_some()
                                || rule.color.is_some()
                                || rule.offset.is_some()
                            {
                                self.scene.transition(id, &visual, rule, now)
                            } else {
                                None
                            }
                        };
                        ops.push(Op::Set(id, visual));
                        if let Some(motion) = motion {
                            ops.push(Op::Motion(id, motion.into()));
                        }
                    }
                    id
                } else {
                    let id = self.ids.allocate();
                    allocated.push(id);
                    if let VisualRole::Text { font, .. } = role {
                        *fonts.entry(font as u64 + 1).or_default() += 1;
                    }
                    ops.push(Op::Create(id, visual));
                    id
                };
                roles.insert(role, id);
            }
            if !roles.is_empty() || self.roles.contains_key(&entity) {
                replacements.insert(entity, roles);
            }
        }
        for (entity, new) in &replacements {
            if let Some(old) = self.roles.get(entity) {
                for (role, &id) in old {
                    if !new.contains_key(role) {
                        if let VisualRole::Text { font, .. } = role {
                            *fonts.get_mut(&(*font as u64 + 1)).unwrap() -= 1;
                        }
                        destroyed.push(id);
                        ops.push(Op::Destroy(id));
                    }
                }
            }
        }
        fonts.retain(|_, count| *count != 0);
        let mut resources = Vec::new();
        for (id, bytes) in self.scene.fonts() {
            if !fonts.contains_key(&id) || layout.font(id as usize - 1) != Some(bytes) {
                resources.push(Op::Release(id));
            }
        }
        for &id in fonts.keys() {
            let bytes = layout.font(id as usize - 1).expect("shaped font");
            if !self.fonts.contains_key(&id) || self.scene.font(id) != bytes {
                resources.push(Op::Load(id, bytes.clone()));
            }
        }
        if !resources.is_empty() {
            resources.append(&mut ops);
            ops = resources;
        }
        if ops.is_empty() {
            self.geometry_revision = revision;
            return Ok(None);
        }
        let transaction = Transaction {
            base: Some(base),
            epoch: base + 1,
            ops,
        };
        if let Err(error) = self.scene.apply(&transaction) {
            for id in allocated {
                self.ids.retire(id)
            }
            return Err(error);
        }
        self.waiting
            .extend(destroyed.into_iter().map(|id| (base, id)));
        self.fonts = fonts;
        for (entity, roles) in replacements {
            if roles.is_empty() {
                self.roles.remove(&entity);
            } else {
                self.roles.insert(entity, roles);
            }
        }
        self.geometry_revision = revision;
        Ok(Some(transaction))
    }
}

// Group and clip anchors enclose the background, content and descendants.
fn collect(
    world: &World,
    layout: &Layout,
    entity: Entity,
    index: usize,
    anchor: impl Fn(Entity) -> Option<VisualId>,
) -> Vec<(VisualRole, Visual)> {
    let mut visuals = Vec::new();
    let Some((geometry, transform)) = layout.paint_geometry_with_transform(world, entity) else {
        return visuals;
    };
    let syna_core::PaintGeometry {
        bounds,
        clip,
        translation,
        parent,
        ..
    } = geometry;
    let parent = parent.and_then(anchor);
    let order = geometry.order(index);
    let opacity = world.resolve(entity, PaintStyle::OPACITY).unwrap().value;
    let tint =
        |color: u32| (color & 0xffffff00) | CoreFloat::round((color & 255) as f32 * opacity) as u32;
    let alpha = world.resolve(entity, PaintStyle::GROUP_OPACITY);
    // A clip above a rotated child stays in the parent's coordinate space.
    let needs_clip_anchor = world.resolve(entity, PaintStyle::CLIP).is_some()
        && world.resolve(entity, PaintStyle::BACKGROUND).is_none()
        && world.resolve(entity, PaintStyle::SHAPE_CLIP).is_none();
    if transform.is_some() || alpha.is_some() || needs_clip_anchor || geometry.clips_children {
        let group = syna_scene::Group {
            transform: transform.unwrap_or(syna_scene::Affine::IDENTITY),
            opacity: alpha.map_or(1., |value| value.value),
        };
        visuals.push((
            VisualRole::Group,
            Visual {
                parent,
                order,
                bounds,
                clip,
                translation,
                color: 0,
                paint: Paint::Group(group.into()),
            },
        ));
    }
    if let Some(shape) = world.resolve(entity, PaintStyle::SHAPE_CLIP) {
        visuals.push((
            VisualRole::Clip,
            Visual {
                parent,
                order,
                bounds,
                clip,
                translation,
                color: 0,
                paint: Paint::Clip(shape.value),
            },
        ));
    }
    if let Some(fill) = world.resolve(entity, PaintStyle::BACKGROUND) {
        visuals.push((
            VisualRole::Background,
            Visual {
                parent,
                order,
                bounds: fill.value.bounds.unwrap_or(bounds),
                clip,
                translation,
                color: tint(fill.value.color),
                paint: Paint::Solid,
            },
        ));
    }
    let mut order = order + 1;
    if let Some(layers) = world.resolve(entity, PaintStyle::LAYERS) {
        for (index, layer) in layers.value.iter().enumerate() {
            visuals.push((
                VisualRole::Layer(index),
                Visual {
                    parent,
                    order,
                    bounds,
                    clip,
                    translation,
                    color: tint(0xffffffff),
                    paint: Paint::Layer(alloc::sync::Arc::new(layer.clone())),
                },
            ));
            order += 1;
        }
    }
    if let Some(source) = world
        .resolve(entity, PaintStyle::IMAGE)
        .map(|property| property.value)
        .or_else(|| {
            world
                .resolve(entity, PaintStyle::BITMAP)
                .map(|bitmap| bitmap.value.into())
        })
    {
        visuals.push((
            VisualRole::Image,
            Visual {
                parent,
                order,
                bounds,
                clip,
                translation,
                color: tint(0xffffffff),
                paint: match source {
                    syna_core::ImageSource::Vector(image) => Paint::Vector(image),
                    syna_core::ImageSource::Bitmap(image) => Paint::Image {
                        width: image.width,
                        height: image.height,
                        pixels: image.pixels,
                    },
                },
            },
        ));
    }
    let Some(label) = layout.label(entity) else {
        return visuals;
    };
    let Some(paragraph) = &label.paragraph else {
        return visuals;
    };
    let mut area = bounds;
    let mut text_order = order + 1;
    if let Some(decorations) = world.resolve(entity, syna_core::TextStyle::DECORATIONS) {
        area.x -= decorations.value.scroll;
        for (index, (mut rect, color)) in decorations.value.marks.into_iter().enumerate() {
            rect.x += area.x;
            rect.y += area.y;
            visuals.push((
                VisualRole::Decoration(index),
                Visual {
                    parent,
                    order: text_order,
                    bounds: rect,
                    clip,
                    translation,
                    color: tint(color),
                    paint: Paint::Solid,
                },
            ));
            text_order += 1;
        }
    }
    let origin = area;
    if let Some(ink) = paragraph.ink {
        let left = CoreFloat::floor(ink.x.min(0.));
        let top = CoreFloat::floor(ink.y.min(0.));
        area.x += left;
        area.y += top;
        area.size.width = CoreFloat::ceil(paragraph.size.width.max(ink.x + ink.size.width)) - left;
        area.size.height =
            CoreFloat::ceil(paragraph.size.height.max(ink.y + ink.size.height)) - top;
    }
    let mut counts = BTreeMap::<usize, usize>::new();
    for (position, run) in paragraph
        .lines
        .iter()
        .flat_map(|line| &line.runs)
        .enumerate()
    {
        let occurrence = counts.entry(run.font).or_default();
        let role = VisualRole::Text {
            font: run.font,
            occurrence: *occurrence,
        };
        *occurrence += 1;
        // The renderer clips and tracks damage by visual bounds. Keep a
        // logical pixel of antialiasing margin around each outline union.
        // Preserve the label box for single-line text and unknown outlines.
        let run_area = run
            .ink
            .filter(|_| paragraph.lines.len() > 1)
            .map_or(area, |ink| {
                let left = CoreFloat::floor(ink.x) - 1.;
                let top = CoreFloat::floor(ink.y) - 1.;
                syna_core::Rect {
                    x: origin.x + left,
                    y: origin.y + top,
                    size: syna_core::Size {
                        width: CoreFloat::ceil(ink.x + ink.size.width) + 1. - left,
                        height: CoreFloat::ceil(ink.y + ink.size.height) + 1. - top,
                    },
                }
                .clipped_to(area)
            });
        let glyphs = run
            .glyphs
            .iter()
            .map(|glyph| Glyph {
                id: glyph.id,
                x: glyph.x + (origin.x - run_area.x),
                y: glyph.y + (bounds.y - run_area.y),
            })
            .collect();
        let paint = Paint::Glyphs {
            font: run.font as u64 + 1,
            size: run.size,
            glyphs,
        };
        visuals.push((
            role,
            Visual {
                parent,
                order: text_order + position as u64,
                bounds: run_area,
                clip,
                translation,
                color: tint(label.color),
                paint,
            },
        ));
    }
    visuals
}
