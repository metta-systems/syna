//! Immutable render transactions. Coordinates and clips are in logical pixels.
#![cfg_attr(not(feature = "std"), no_std)]
extern crate alloc;

#[cfg(feature = "std")]
mod presentation;

#[cfg(feature = "std")]
pub use presentation::Presentation;

mod motion;

pub use motion::{Animate, Motion};

use alloc::{
    collections::{BTreeMap, BTreeSet},
    sync::Arc,
    vec::Vec,
};
pub use {
    syna_layout::{Rect, Size},
    syna_paint::{Affine, Brush, Layer, PathEl, Shape, Spread, VectorImage, VectorOp},
};

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct VisualId {
    slot: u32,
    generation: u32,
}

impl VisualId {
    /// Compare allocator slots across generations for lifetime diagnostics.
    pub fn same_slot(self, other: Self) -> bool {
        self.slot == other.slot
    }
}

#[derive(Default)]
pub struct Ids {
    next: u32,
    free: Vec<VisualId>,
    live: BTreeSet<VisualId>,
}

impl Ids {
    pub fn allocate(&mut self) -> VisualId {
        let id = self.free.pop().unwrap_or_else(|| {
            let slot = self.next;
            self.next = self.next.checked_add(1).expect("visual slots exhausted");
            VisualId {
                slot,
                generation: 1,
            }
        });
        self.live.insert(id);
        id
    }

    /// Only call after GPU and compositor retirement.
    pub fn retire(&mut self, id: VisualId) {
        if self.live.remove(&id)
            && let Some(generation) = id.generation.checked_add(1)
        {
            self.free.push(VisualId { generation, ..id });
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Glyph {
    pub id: u32,
    pub x: f32,
    pub y: f32,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Group {
    pub transform: Affine,
    pub opacity: f32,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Paint {
    Group(Arc<Group>),
    Layer(Arc<Layer>),
    /// A non-drawing subtree anchor.
    Clip(Arc<Shape>),
    Solid,
    Vector(Arc<VectorImage>),
    /// Straight-alpha sRGB RGBA8 stretched over the visual bounds.
    Image {
        width: u16,
        height: u16,
        pixels: Arc<[u8]>,
    },
    Glyphs {
        font: u64,
        size: f32,
        glyphs: Arc<[Glyph]>,
    },
}

#[derive(Clone, Debug, PartialEq)]
pub struct Visual {
    pub parent: Option<VisualId>,
    pub order: u64,
    pub bounds: Rect,
    pub clip: Rect,
    pub translation: [f32; 2],
    pub color: u32,
    pub paint: Paint,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Op {
    Create(VisualId, Visual),
    Set(VisualId, Visual),
    Destroy(VisualId),
    Load(u64, Arc<[u8]>),
    Release(u64),
    /// Ordered animation command. The UI supplies the sampled property changes.
    Animate(VisualId, u64),
    /// Replace the timeline of a live visual. A Set or Destroy clears it.
    Motion(VisualId, Arc<Motion>),
    StopMotion(VisualId),
}

#[derive(Clone, Debug)]
pub struct Transaction {
    /// None denotes an authoritative snapshot.
    pub base: Option<u64>,
    pub epoch: u64,
    pub ops: Vec<Op>,
}

impl Paint {
    pub fn path_mut(&mut self) -> Option<&mut Arc<[PathEl]>> {
        let shape = match self {
            Self::Clip(shape) => Arc::make_mut(shape),
            Self::Layer(layer) => match Arc::make_mut(layer) {
                Layer::Fill { shape, .. } | Layer::Stroke { shape, .. } => shape,
                _ => return None,
            },
            _ => return None,
        };
        if let Shape::Path(elements) = shape {
            Some(elements)
        } else {
            None
        }
    }

    pub fn extra_bytes(&self) -> usize {
        let path = |shape: &Shape| match shape {
            Shape::Path(elements) => size_of_val(elements.as_ref()),
            _ => 0,
        };
        match self {
            Self::Group(_) => size_of::<Group>(),
            Self::Clip(shape) => size_of::<Shape>() + path(shape),
            Self::Layer(layer) => {
                size_of::<Layer>()
                    + match layer.as_ref() {
                        Layer::Fill { shape, .. } | Layer::Stroke { shape, .. } => path(shape),
                        _ => 0,
                    }
            }
            Self::Glyphs { glyphs, .. } => size_of_val(glyphs.as_ref()),
            Self::Image { pixels, .. } => pixels.len(),
            Self::Vector(image) => size_of::<VectorImage>() + size_of_val(image.commands.as_ref()),
            Self::Solid => 0,
        }
    }
}

impl Op {
    /// Inline operation plus the immutable payload charged to the queue.
    pub fn bytes(&self) -> usize {
        size_of::<Self>()
            + match self {
                Op::Create(_, visual) | Op::Set(_, visual) => visual.paint.extra_bytes(),
                Op::Load(_, bytes) => bytes.len(),
                Op::Motion(_, motion) => motion.bytes(),
                _ => 0,
            }
    }
}

impl Transaction {
    pub fn bytes(&self) -> usize {
        size_of::<Self>()
            + (self.ops.capacity() - self.ops.len()) * size_of::<Op>()
            + self.ops.iter().map(Op::bytes).sum::<usize>()
    }
}

#[derive(Default, Clone, Debug, PartialEq)]
pub struct Scene {
    pub epoch: u64,
    motions: BTreeMap<VisualId, Arc<Motion>>,
    visuals: BTreeMap<VisualId, Visual>,
    fonts: BTreeMap<u64, Arc<[u8]>>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Error {
    Epoch,
    Visual,
    Resource,
    Geometry,
    Cycle,
}

fn valid(rect: Rect) -> bool {
    rect.size.width >= 0.
        && rect.size.height >= 0.
        && (rect.x + rect.size.width).is_finite()
        && (rect.y + rect.size.height).is_finite()
}

impl Scene {
    pub fn snapshot(&self) -> Transaction {
        let mut ops: Vec<_> = self
            .fonts
            .iter()
            .map(|(&id, data)| Op::Load(id, data.clone()))
            .collect();
        ops.extend(
            self.visuals
                .iter()
                .map(|(&id, visual)| Op::Create(id, visual.clone())),
        );
        ops.extend(
            self.motions
                .iter()
                .map(|(&id, motion)| Op::Motion(id, motion.clone())),
        );
        Transaction {
            base: None,
            epoch: self.epoch,
            ops,
        }
    }

    pub fn fonts(&self) -> impl Iterator<Item = (u64, &Arc<[u8]>)> {
        self.fonts.iter().map(|(&id, data)| (id, data))
    }

    pub fn font(&self, id: u64) -> &Arc<[u8]> {
        &self.fonts[&id]
    }

    pub fn visual(&self, id: VisualId) -> Option<&Visual> {
        self.visuals.get(&id)
    }

    /// Stage the entire transaction so a bad final operation cannot publish a prefix.
    pub fn apply(&mut self, transaction: &Transaction) -> Result<Vec<Rect>, Error> {
        if transaction.epoch <= self.epoch
            || transaction.base.is_some_and(|base| base != self.epoch)
        {
            return Err(Error::Epoch);
        }
        // Validate new command streams once, never during frame traversal.
        for operation in &transaction.ops {
            if let Op::Create(_, visual) | Op::Set(_, visual) = operation
                && let Paint::Vector(image) = &visual.paint
                && !image.valid()
            {
                return Err(Error::Resource);
            }
        }
        // Edits confined to the payload or bounds cannot change descendant
        // geometry. Validate every edit before writing any of them.
        if transaction.base.is_some()
            && transaction.ops.iter().all(|op| {
                let Op::Set(id, new) = op else { return false };
                self.visuals.get(id).is_some_and(|old| {
                    !matches!(old.paint, Paint::Clip(_) | Paint::Group(_))
                        && !matches!(new.paint, Paint::Clip(_) | Paint::Group(_))
                        && old.parent == new.parent
                        && old.order == new.order
                        && old.translation == new.translation
                        && old.clip == new.clip
                })
            })
        {
            let mut damage = Vec::new();
            for op in &transaction.ops {
                let Op::Set(id, new) = op else { unreachable!() };
                for visual in [&self.visuals[id], new] {
                    if let Some(area) = self.footprint(*id, visual)? {
                        damage.push(area);
                    }
                }
            }
            for op in &transaction.ops {
                if let Op::Set(id, new) = op {
                    self.motions.remove(id);
                    self.visuals.insert(*id, new.clone());
                }
            }
            self.epoch = transaction.epoch;
            return Ok(damage);
        }
        let mut next = if transaction.base.is_some() {
            self.clone()
        } else {
            Self::default()
        };
        for op in &transaction.ops {
            match op {
                Op::Create(id, visual) if !next.visuals.contains_key(id) => {
                    next.visuals.insert(*id, visual.clone());
                }
                Op::Set(id, visual) => {
                    next.motions.remove(id);
                    *next.visuals.get_mut(id).ok_or(Error::Visual)? = visual.clone()
                }
                Op::Destroy(id) => {
                    next.motions.remove(id);
                    next.visuals.remove(id).ok_or(Error::Visual)?;
                }
                Op::Load(id, data) => {
                    if ttf_parser::Face::parse(data, 0).is_err()
                        || next.fonts.insert(*id, data.clone()).is_some()
                    {
                        return Err(Error::Resource);
                    }
                }
                Op::Release(id) => {
                    next.fonts.remove(id).ok_or(Error::Resource)?;
                }
                Op::Motion(id, motion) => {
                    if !motion.valid(next.visual(*id).ok_or(Error::Visual)?) {
                        return Err(Error::Geometry);
                    }
                    next.motions.insert(*id, motion.clone());
                }
                Op::StopMotion(id) if next.visuals.contains_key(id) => {
                    next.motions.remove(id);
                }
                Op::Animate(id, _) if next.visuals.contains_key(id) => {}
                _ => return Err(Error::Visual),
            }
        }
        next.epoch = transaction.epoch;
        if self.visuals.is_empty() {
            // Every footprint is new. Validate the entire scene, but avoid
            // allocating and sorting a display list solely to report damage.
            let mut damage = Vec::with_capacity(next.visuals.len());
            for entry in next.checked_visuals() {
                let (id, visual) = entry?;
                if let Some(area) = next.footprint(id, visual)? {
                    damage.push(area);
                }
            }
            *self = next;
            return Ok(damage);
        }
        let damage = next.damage_since(self)?;
        *self = next;
        Ok(damage)
    }

    pub fn items(&self) -> Vec<Item<'_>> {
        self.flatten().expect("validated scene")
    }

    fn footprint(&self, id: VisualId, visual: &Visual) -> Result<Option<Rect>, Error> {
        if visual.parent.is_none()
            && visual.translation == [0., 0.]
            && matches!(visual.paint, Paint::Solid)
        {
            if !valid(visual.bounds) || !valid(visual.clip) {
                return Err(Error::Geometry);
            }
            return Ok(visual.bounds.intersect(visual.clip));
        }
        let item = self.resolve(id, visual)?;
        Ok(if matches!(visual.paint, Paint::Group(_)) {
            None
        } else {
            item.bounds.intersect(item.clip)
        })
    }

    fn resolve<'a>(&self, id: VisualId, visual: &'a Visual) -> Result<Item<'a>, Error> {
        if let Paint::Image {
            width,
            height,
            pixels,
        } = &visual.paint
            && (*width == 0
                || *height == 0
                || (usize::from(*width) * usize::from(*height)).checked_mul(4)
                    != Some(pixels.len()))
        {
            return Err(Error::Resource);
        }
        if let Paint::Glyphs { font, size, glyphs } = &visual.paint {
            if !self.fonts.contains_key(font) {
                return Err(Error::Resource);
            }
            if !size.is_finite()
                || *size <= 0.
                || glyphs
                    .iter()
                    .any(|glyph| !glyph.x.is_finite() || !glyph.y.is_finite())
            {
                return Err(Error::Geometry);
            }
        }
        match &visual.paint {
            Paint::Layer(layer) if !layer.valid() => return Err(Error::Geometry),
            Paint::Clip(shape) if !shape.valid(true) => return Err(Error::Geometry),
            _ => {}
        }
        let mut clips: Vec<PositionedClip> = Vec::new();
        let mut collapsed = false;
        let mut mapping = Affine::IDENTITY;
        let mut groups = Vec::new();
        let mut path = Vec::new();
        let mut current = Some(id);
        let mut bounds = visual.bounds;
        let mut clip = visual.clip;
        while let Some(ancestor) = current {
            if path.len() >= self.visuals.len() {
                return Err(Error::Cycle);
            }
            let node = if ancestor == id {
                visual
            } else {
                self.visuals.get(&ancestor).ok_or(Error::Visual)?
            };
            path.push((node.order, ancestor));
            if let Paint::Clip(shape) = &node.paint {
                clips.push(PositionedClip {
                    shape: shape.clone(),
                    mapping: Affine::translate((node.bounds.x as f64, node.bounds.y as f64)),
                });
            }
            if !valid(node.clip) || !valid(node.bounds) {
                return Err(Error::Geometry);
            }
            clip = clip.clipped_to(node.clip);
            let local = if let Paint::Group(group) = &node.paint {
                if !group.transform.is_finite() || !(0.0..=1.0).contains(&group.opacity) {
                    return Err(Error::Geometry);
                }
                if group.opacity < 1. {
                    groups.push((ancestor, group.opacity));
                }
                if group.transform.as_coeffs()[..4] != [1., 0., 0., 1.]
                    && clip.size.width > 0.
                    && clip.size.height > 0.
                {
                    // Preserve the exact intersection before changing coordinate spaces.
                    clips.push(PositionedClip {
                        shape: Arc::new(Shape::Rounded {
                            rect: clip.outline(),
                            radius: 0.,
                        }),
                        mapping: Affine::IDENTITY,
                    });
                }
                group.transform
            } else {
                Affine::IDENTITY
            };
            collapsed |=
                clip.size.width == 0. || clip.size.height == 0. || local.determinant() == 0.;
            let step = node.bounds.placement(local, node.translation);
            mapping = step * mapping;
            for region in &mut clips {
                region.mapping = step * region.mapping;
            }
            clip = clip.transformed(step);
            if !mapping.is_finite() || !valid(clip) {
                return Err(Error::Geometry);
            }
            current = node.parent;
        }
        groups.reverse();
        if collapsed || !mapping.inverse().is_finite() {
            clip = Rect::default();
        }
        let origin = [bounds.x, bounds.y];
        if let Paint::Layer(layer) = &visual.paint {
            let ink = layer.ink();
            bounds.x += ink.x0 as f32;
            bounds.y += ink.y0 as f32;
            bounds.size = Size {
                width: ink.width() as f32,
                height: ink.height() as f32,
            };
            if !valid(bounds) {
                return Err(Error::Geometry);
            }
        }
        bounds = bounds.transformed(mapping);
        if !valid(bounds) {
            return Err(Error::Geometry);
        }
        path.reverse();
        Ok(Item {
            mapping,
            groups,
            origin,
            clips,
            path,
            bounds,
            clip,
            visual,
        })
    }

    fn checked_visuals(&self) -> impl Iterator<Item = Result<(VisualId, &Visual), Error>> {
        // Generations of the same slot are adjacent in the ordered map.
        let mut previous_slot = None;
        self.visuals.iter().map(move |(&id, visual)| {
            if previous_slot.replace(id.slot) == Some(id.slot) {
                Err(Error::Visual)
            } else {
                Ok((id, visual))
            }
        })
    }

    fn flatten(&self) -> Result<Vec<Item<'_>>, Error> {
        let mut items = Vec::with_capacity(self.visuals.len());
        for entry in self.checked_visuals() {
            let (id, visual) = entry?;
            let item = self.resolve(id, visual)?;
            // Group damage comes from the resolved descendants, never the container box.
            if !matches!(visual.paint, Paint::Group(_)) {
                items.push(item);
            }
        }
        items.sort_by(|left, right| left.path.cmp(&right.path));
        Ok(items)
    }
}

#[derive(PartialEq)]
pub struct PositionedClip {
    pub shape: Arc<Shape>,
    pub mapping: Affine,
}

#[derive(PartialEq)]
pub struct Item<'scene> {
    path: Vec<(u64, VisualId)>,
    pub origin: [f32; 2],
    pub clips: Vec<PositionedClip>,
    pub bounds: Rect,
    pub clip: Rect,
    pub visual: &'scene Visual,
    pub mapping: Affine,
    pub groups: Vec<(VisualId, f32)>,
}
