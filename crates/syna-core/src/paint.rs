use crate::{Component, Entity, Layout, Local, Property, PropertyRegistry, Rect, World, passes};

/// RGBA fill in layout coordinates. None uses the arranged bounds.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Background {
    pub color: u32,
    pub bounds: Option<Rect>,
}

/// The clip applies before translation. Both affect the logical subtree.
#[derive(Default, Clone, Debug)]
pub struct PaintStyle {
    pub background: Local<Background>,
    pub clip: Local<Rect>,
    pub translation: Local<[f32; 2]>,
}

fn valid(rect: &Rect) -> bool {
    rect.size.width >= 0.
        && rect.size.height >= 0.
        && (rect.x + rect.size.width).is_finite()
        && (rect.y + rect.size.height).is_finite()
}
impl Component for PaintStyle {
    fn register_properties(registry: &mut PropertyRegistry<Self>) {
        registry.register(Self::BACKGROUND);
        registry.register(Self::CLIP);
        registry.register(Self::TRANSLATION);
    }
}
static BACKGROUND: Property<PaintStyle, Background> = Property {
    name: "background",
    read: |style| &style.background,
    write: |style| &mut style.background,
    inherit: false,
    default: None,
    validate: |fill| fill.bounds.as_ref().is_none_or(valid),
    equal: PartialEq::eq,
    affects: passes::EXTRACT,
};
static CLIP: Property<PaintStyle, Rect> = Property {
    name: "clip",
    read: |style| &style.clip,
    write: |style| &mut style.clip,
    inherit: false,
    default: None,
    validate: valid,
    equal: PartialEq::eq,
    affects: passes::EXTRACT | passes::HIT_TEST,
};
static TRANSLATION: Property<PaintStyle, [f32; 2]> = Property {
    name: "translation",
    read: |style| &style.translation,
    write: |style| &mut style.translation,
    inherit: false,
    default: None,
    validate: |offset| offset.iter().all(|value| value.is_finite()),
    equal: PartialEq::eq,
    affects: passes::EXTRACT | passes::HIT_TEST,
};
impl PaintStyle {
    pub const BACKGROUND: &'static Property<Self, Background> = &BACKGROUND;
    pub const CLIP: &'static Property<Self, Rect> = &CLIP;
    pub const TRANSLATION: &'static Property<Self, [f32; 2]> = &TRANSLATION;
}

/// Placement relative to the nearest ancestor with a background, matching
/// the scene's visual hierarchy even through non-painting containers.
#[derive(Clone, Copy, Debug)]
pub struct PaintGeometry {
    pub bounds: Rect,
    pub clip: Rect,
    pub translation: [f32; 2],
    pub parent: Option<Entity>,
}
impl PaintGeometry {
    /// Reserve the lower bits for the visual roles of a single entity.
    pub fn order(&self, preorder: usize) -> u64 {
        (preorder as u64) << 32
    }

    /// Apply a previously resolved parent placement to obtain window geometry.
    pub fn in_window(self, parent: Option<&Self>) -> Self {
        let mut absolute = self;
        let [x, y] = self.translation;
        for rect in [&mut absolute.bounds, &mut absolute.clip] {
            rect.x += x;
            rect.y += y;
        }
        if let Some(parent) = parent {
            for rect in [&mut absolute.bounds, &mut absolute.clip] {
                rect.x += parent.translation[0];
                rect.y += parent.translation[1];
            }
            absolute.clip = absolute.clip.clipped_to(parent.clip);
            absolute.translation[0] += parent.translation[0];
            absolute.translation[1] += parent.translation[1];
        }
        absolute.parent = None;
        absolute
    }
}
impl Layout {
    pub fn paint_geometry(&self, world: &World, entity: Entity) -> Option<PaintGeometry> {
        let (bounds, mut clip) = self.geometry(entity)?;
        let mut translation = [0., 0.];
        let mut cursor = Some(entity);
        while let Some(node) = cursor {
            if node != entity && world.resolve(node, PaintStyle::BACKGROUND).is_some() {
                break;
            }
            if let Some(value) = world.resolve(node, PaintStyle::CLIP) {
                let mut region = value.value;
                region.x -= translation[0];
                region.y -= translation[1];
                clip = clip.clipped_to(region);
            }
            if let Some(value) = world.resolve(node, PaintStyle::TRANSLATION) {
                translation[0] += value.value[0];
                translation[1] += value.value[1];
            }
            cursor = world.parent(node);
        }
        Some(PaintGeometry {
            bounds,
            clip,
            translation,
            parent: cursor,
        })
    }
}
