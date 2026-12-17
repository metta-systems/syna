use crate::{Component, Entity, Layout, Local, Property, PropertyRegistry, Rect, World, passes};
use alloc::sync::Arc;
use syna_paint::{Layer, Shape};

/// RGBA fill in layout coordinates. None uses the arranged bounds.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Background {
    pub color: u32,
    pub bounds: Option<Rect>,
}

/// Straight-alpha sRGB pixels, tightly packed RGBA8.
#[derive(Clone, Debug, PartialEq)]
pub struct Bitmap {
    pub width: u16,
    pub height: u16,
    pub pixels: alloc::sync::Arc<[u8]>,
}

/// The clip applies before translation. Both affect the logical subtree.
#[derive(Default, Clone, Debug)]
pub struct PaintStyle {
    pub layers: Local<Arc<[Layer]>>,
    pub shape_clip: Local<Arc<Shape>>,
    pub bitmap: Local<Bitmap>,
    pub background: Local<Background>,
    pub clip: Local<Rect>,
    pub translation: Local<[f32; 2]>,
    pub offset: Local<[f32; 2]>,
    pub opacity: Local<f32>,
}

fn valid(rect: &Rect) -> bool {
    rect.size.width >= 0.
        && rect.size.height >= 0.
        && (rect.x + rect.size.width).is_finite()
        && (rect.y + rect.size.height).is_finite()
}
impl Component for PaintStyle {
    fn register_properties(registry: &mut PropertyRegistry<Self>) {
        registry.register(Self::BITMAP);
        registry.register(Self::LAYERS);
        registry.register(Self::SHAPE_CLIP);
        registry.register(Self::BACKGROUND);
        registry.register(Self::CLIP);
        registry.register(Self::TRANSLATION);
        registry.register(Self::OFFSET);
        registry.register(Self::OPACITY);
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
static OFFSET: Property<PaintStyle, [f32; 2]> = Property {
    name: "offset",
    read: |style| &style.offset,
    write: |style| &mut style.offset,
    inherit: false,
    default: None,
    validate: |value| value.iter().all(|coordinate| coordinate.is_finite()),
    equal: PartialEq::eq,
    affects: passes::EXTRACT | passes::HIT_TEST,
};
static OPACITY: Property<PaintStyle, f32> = Property {
    name: "opacity",
    read: |style| &style.opacity,
    write: |style| &mut style.opacity,
    inherit: false,
    default: Some(|| 1.),
    validate: |value| (0.0..=1.0).contains(value),
    equal: PartialEq::eq,
    affects: passes::EXTRACT,
};
static BITMAP: Property<PaintStyle, Bitmap> = Property {
    name: "bitmap",
    read: |style| &style.bitmap,
    write: |style| &mut style.bitmap,
    inherit: false,
    default: None,
    validate: |image| {
        image.width > 0
            && image.height > 0
            && (usize::from(image.width) * usize::from(image.height)).checked_mul(4)
                == Some(image.pixels.len())
    },
    equal: PartialEq::eq,
    affects: passes::EXTRACT,
};
static LAYERS: Property<PaintStyle, Arc<[Layer]>> = Property {
    name: "layers",
    read: |style| &style.layers,
    write: |style| &mut style.layers,
    inherit: false,
    default: None,
    validate: |layers| layers.iter().all(Layer::valid),
    equal: PartialEq::eq,
    affects: passes::EXTRACT,
};
static SHAPE_CLIP: Property<PaintStyle, Arc<Shape>> = Property {
    name: "shape_clip",
    read: |style| &style.shape_clip,
    write: |style| &mut style.shape_clip,
    inherit: false,
    default: None,
    validate: |shape| shape.valid(true),
    equal: PartialEq::eq,
    affects: passes::EXTRACT | passes::HIT_TEST,
};
impl PaintStyle {
    /// Back to front after the solid background and before image and text content.
    pub const LAYERS: &'static Property<Self, Arc<[Layer]>> = &LAYERS;
    /// Local to the arranged box. Applies to this entity and its descendants.
    pub const SHAPE_CLIP: &'static Property<Self, Arc<Shape>> = &SHAPE_CLIP;

    /// Stretch a bitmap over this entity's arranged background.
    pub const BITMAP: &'static Property<Self, Bitmap> = &BITMAP;
    /// Presentation offset added to the authored translation.
    pub const OFFSET: &'static Property<Self, [f32; 2]> = &OFFSET;
    /// Multiplies the alpha of this entity's visuals.
    pub const OPACITY: &'static Property<Self, f32> = &OPACITY;
    pub const BACKGROUND: &'static Property<Self, Background> = &BACKGROUND;
    pub const CLIP: &'static Property<Self, Rect> = &CLIP;
    pub const TRANSLATION: &'static Property<Self, [f32; 2]> = &TRANSLATION;
}

/// Placement relative to the nearest ancestor with a background or shaped clip, matching
/// the scene's visual hierarchy even through non-painting containers.
#[derive(Clone, Copy, Debug)]
pub struct PaintGeometry {
    pub bounds: Rect,
    pub clip: Rect,
    pub translation: [f32; 2],
    pub parent: Option<Entity>,
    pub overlay: bool,
}
impl PaintGeometry {
    /// Reserve the lower bits for the visual roles of a single entity.
    pub fn order(&self, preorder: usize) -> u64 {
        (u64::from(self.overlay) << 63) | ((preorder as u64) << 32)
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
        let overlay_root = self.overlay_root(entity);
        let mut cursor = Some(entity);
        while let Some(node) = cursor {
            if node != entity
                && (world.resolve(node, PaintStyle::BACKGROUND).is_some()
                    || world.resolve(node, PaintStyle::SHAPE_CLIP).is_some())
            {
                break;
            }
            if let Some(value) = world.resolve(node, PaintStyle::CLIP) {
                let mut region = value.value;
                region.x -= translation[0];
                region.y -= translation[1];
                clip = clip.clipped_to(region);
            }
            for property in [PaintStyle::TRANSLATION, PaintStyle::OFFSET] {
                let Some(value) = world.resolve(node, property) else {
                    continue;
                };
                translation[0] += value.value[0];
                translation[1] += value.value[1];
            }
            cursor = if Some(node) == overlay_root {
                None
            } else {
                world.parent(node)
            };
        }
        Some(PaintGeometry {
            bounds,
            clip,
            translation,
            parent: cursor,
            overlay: overlay_root.is_some(),
        })
    }
}
