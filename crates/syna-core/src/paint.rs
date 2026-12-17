use crate::{Component, Local, Property, PropertyRegistry, Rect, passes};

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
