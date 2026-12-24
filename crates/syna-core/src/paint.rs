use {
    crate::{Component, Entity, Layout, Local, Property, PropertyRegistry, Rect, World, passes},
    alloc::sync::Arc,
    syna_paint::{Affine, Layer, Shape},
};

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

/// Shared source for a naturally sized image leaf.
#[derive(Clone, Debug, PartialEq)]
pub enum ImageSource {
    Bitmap(Bitmap),
    Vector(Arc<syna_paint::VectorImage>),
}

impl From<Bitmap> for ImageSource {
    fn from(bitmap: Bitmap) -> Self {
        Self::Bitmap(bitmap)
    }
}

impl ImageSource {
    pub fn size(&self) -> crate::Size {
        let (width, height) = match self {
            Self::Bitmap(image) => (image.width.into(), image.height.into()),
            Self::Vector(image) => (image.width, image.height),
        };
        crate::Size { width, height }
    }

    pub fn bitmap(&self) -> Option<&Bitmap> {
        match self {
            Self::Bitmap(bitmap) => Some(bitmap),
            Self::Vector(_) => None,
        }
    }
}

/// The clip applies before translation. Both affect the logical subtree.
#[derive(Default, Clone, Debug)]
pub struct PaintStyle {
    pub transform: Local<Affine>,
    pub group_opacity: Local<f32>,
    pub layers: Local<Arc<[Layer]>>,
    pub shape_clip: Local<Arc<Shape>>,
    pub image: Local<ImageSource>,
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
        registry.register(Self::TRANSFORM);
        registry.register(Self::GROUP_OPACITY);
        registry.register(Self::BITMAP);
        registry.register(Self::IMAGE);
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
static TRANSFORM: Property<PaintStyle, Affine> = Property {
    name: "transform",
    read: |style| &style.transform,
    write: |style| &mut style.transform,
    inherit: false,
    default: None,
    validate: Affine::is_finite,
    equal: PartialEq::eq,
    affects: passes::EXTRACT | passes::HIT_TEST | passes::SEMANTICS,
};
static GROUP_OPACITY: Property<PaintStyle, f32> = Property {
    name: "group_opacity",
    read: |style| &style.group_opacity,
    write: |style| &mut style.group_opacity,
    inherit: false,
    default: None,
    validate: |value| (0.0..=1.0).contains(value),
    equal: PartialEq::eq,
    affects: passes::EXTRACT,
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
static IMAGE: Property<PaintStyle, ImageSource> = Property {
    name: "image",
    read: |style| &style.image,
    write: |style| &mut style.image,
    inherit: false,
    default: None,
    validate: |source| match source {
        ImageSource::Bitmap(bitmap) => (BITMAP.validate)(bitmap),
        ImageSource::Vector(image) => image.valid(),
    },
    equal: PartialEq::eq,
    affects: passes::MEASURE | passes::EXTRACT,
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
    /// Local affine about the arranged top-left, before translation and offset.
    pub const TRANSFORM: &'static Property<Self, Affine> = &TRANSFORM;
    /// Fade the composited subtree once. Independent of per-visual OPACITY.
    pub const GROUP_OPACITY: &'static Property<Self, f32> = &GROUP_OPACITY;
    /// Back to front after the solid background and before image and text content.
    pub const LAYERS: &'static Property<Self, Arc<[Layer]>> = &LAYERS;
    /// Local to the arranged box. Applies to this entity and its descendants.
    pub const SHAPE_CLIP: &'static Property<Self, Arc<Shape>> = &SHAPE_CLIP;

    /// A naturally sized leaf. Vectors fit inside the arranged box.
    /// This source takes precedence over BITMAP when both are set.
    pub const IMAGE: &'static Property<Self, ImageSource> = &IMAGE;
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

/// Placement relative to the nearest visual anchor, matching
/// the scene's visual hierarchy even through non-painting containers.
#[derive(Clone, Copy, Debug)]
pub struct PaintGeometry {
    pub clips_children: bool,
    /// Maps untransformed layout coordinates into the parent or window.
    pub mapping: Affine,
    pub source: Rect,
    pub source_clip: Rect,
    pub bounds: Rect,
    pub clip: Rect,
    pub translation: [f32; 2],
    pub parent: Option<Entity>,
    pub overlay: bool,
}

impl PaintGeometry {
    /// Convert a window point to box-local coordinates, including during capture.
    pub fn local(&self, point: [f32; 2]) -> Option<[f32; 2]> {
        let inverse = self.mapping.inverse();
        if !inverse.is_finite() {
            return None;
        }
        let local = inverse * syna_paint::Point::new(point[0].into(), point[1].into());
        Some([
            (local.x - self.source.x as f64) as f32,
            (local.y - self.source.y as f64) as f32,
        ])
    }

    /// Map an entity-local rectangle to its window-aligned bounding box.
    pub fn project(&self, mut rect: Rect) -> Rect {
        rect.x += self.source.x;
        rect.y += self.source.y;
        rect.transformed(self.mapping)
    }

    /// Reserve the lower bits for the visual roles of a single entity.
    pub fn order(&self, preorder: usize) -> u64 {
        (u64::from(self.overlay) << 63) | ((preorder as u64) << 32)
    }

    /// Apply a previously resolved parent placement to obtain window geometry.
    pub fn in_window(self, parent: Option<&Self>) -> Self {
        let mut absolute = self;
        absolute.mapping = parent.map_or(self.mapping, |parent| parent.mapping * self.mapping);
        absolute.bounds = self.source.transformed(absolute.mapping);
        absolute.clip = if self.source_clip.size.width > 0.
            && self.source_clip.size.height > 0.
            && absolute.mapping.inverse().is_finite()
        {
            self.source_clip.transformed(absolute.mapping)
        } else {
            Rect::default()
        };
        if let Some(parent) = parent {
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
        self.paint_geometry_with_transform(world, entity)
            .map(|(geometry, _)| geometry)
    }

    /// Extraction also needs the local transform before placement. Keep it
    /// out of the geometry retained for every input node.
    pub fn paint_geometry_with_transform(
        &self,
        world: &World,
        entity: Entity,
    ) -> Option<(PaintGeometry, Option<Affine>)> {
        let (bounds, mut clip) = self.geometry(entity)?;
        let mut translation = [0., 0.];
        let overlay_root = self.overlay_root(entity);
        let mut cursor = Some(entity);
        while let Some(node) = cursor {
            if node != entity
                && (self.clips_children(node)
                    || self.layout_transform(node).is_some()
                    || world.resolve(node, PaintStyle::BACKGROUND).is_some()
                    || world.resolve(node, PaintStyle::SHAPE_CLIP).is_some()
                    || world.resolve(node, PaintStyle::CLIP).is_some()
                    || world.resolve(node, PaintStyle::TRANSFORM).is_some()
                    || world.resolve(node, PaintStyle::GROUP_OPACITY).is_some())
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
        let authored = world
            .resolve(entity, PaintStyle::TRANSFORM)
            .map(|property| property.value);
        let local_transform = match (self.layout_transform(entity), authored) {
            (Some(outer), Some(inner)) => Some(outer * inner),
            (outer, inner) => outer.or(inner),
        };
        Some((
            PaintGeometry {
                clips_children: self.clips_children(entity),
                mapping: bounds.placement(local_transform.unwrap_or(Affine::IDENTITY), translation),
                source: bounds,
                source_clip: clip,
                bounds,
                clip,
                translation,
                parent: cursor,
                overlay: overlay_root.is_some(),
            },
            local_transform,
        ))
    }
}
