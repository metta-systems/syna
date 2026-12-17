//! Immutable render transactions. Coordinates and clips are in logical pixels.
extern crate alloc;

use alloc::{
    collections::{BTreeMap, BTreeSet},
    sync::Arc,
};
pub use syna_layout::{Rect, Size};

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
pub enum Paint {
    Solid,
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
}
#[derive(Clone, Debug)]
pub struct Transaction {
    /// None denotes an authoritative snapshot.
    pub base: Option<u64>,
    pub epoch: u64,
    pub ops: Vec<Op>,
}
impl Op {
    /// Inline operation plus the immutable payload charged to the queue.
    pub fn bytes(&self) -> usize {
        size_of::<Self>()
            + match self {
                Op::Create(_, visual) | Op::Set(_, visual) => match &visual.paint {
                    Paint::Glyphs { glyphs, .. } => size_of_val(glyphs.as_ref()),
                    Paint::Image { pixels, .. } => pixels.len(),
                    _ => 0,
                },
                Op::Load(_, bytes) => bytes.len(),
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
        // Edits confined to the payload or bounds cannot change descendant
        // geometry. Validate every edit before writing any of them.
        if transaction.base.is_some()
            && transaction.ops.iter().all(|op| {
                let Op::Set(id, new) = op else { return false };
                self.visuals.get(id).is_some_and(|old| {
                    old.parent == new.parent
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
                    let item = self.resolve(*id, visual)?;
                    if let Some(area) = item.bounds.intersect(item.clip) {
                        damage.push(area);
                    }
                }
            }
            for op in &transaction.ops {
                if let Op::Set(id, new) = op {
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
                    *next.visuals.get_mut(id).ok_or(Error::Visual)? = visual.clone()
                }
                Op::Destroy(id) => {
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
                Op::Animate(id, _) if next.visuals.contains_key(id) => {}
                _ => return Err(Error::Visual),
            }
        }
        next.epoch = transaction.epoch;
        let after = next.flatten()?;
        let before = self.flatten()?;
        let mut damage = Vec::new();
        // Compare resolved placement as well as payloads. Parent moves and
        // changes to painter order can affect otherwise unchanged children.
        for index in 0..before.len().max(after.len()) {
            let old = before.get(index);
            let new = after.get(index);
            if old != new || self.fonts != next.fonts {
                for item in [old, new].into_iter().flatten() {
                    if let Some(area) = item.bounds.intersect(item.clip) {
                        damage.push(area)
                    }
                }
            }
        }
        *self = next;
        Ok(damage)
    }
    pub fn items(&self) -> Vec<Item<'_>> {
        self.flatten().expect("validated scene")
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
            if !valid(node.clip) || !valid(node.bounds) {
                return Err(Error::Geometry);
            }
            clip = clip.clipped_to(node.clip);
            for rect in [&mut bounds, &mut clip] {
                rect.x += node.translation[0];
                rect.y += node.translation[1];
            }
            if !valid(bounds) || !valid(clip) {
                return Err(Error::Geometry);
            }
            current = node.parent;
        }
        path.reverse();
        Ok(Item {
            path,
            bounds,
            clip,
            visual,
        })
    }

    fn flatten(&self) -> Result<Vec<Item<'_>>, Error> {
        let mut items = Vec::with_capacity(self.visuals.len());
        // VisualId sorts by slot first. Different generations of the same
        // slot must be adjacent in the ordered map.
        let mut previous_slot = None;
        for (&id, visual) in &self.visuals {
            if previous_slot.replace(id.slot) == Some(id.slot) {
                return Err(Error::Visual);
            }
            items.push(self.resolve(id, visual)?);
        }
        items.sort_by(|left, right| left.path.cmp(&right.path));
        Ok(items)
    }
}

#[derive(PartialEq)]
pub struct Item<'scene> {
    path: Vec<(u64, VisualId)>,
    pub bounds: Rect,
    pub clip: Rect,
    pub visual: &'scene Visual,
}
