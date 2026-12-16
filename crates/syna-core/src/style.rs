use crate::{Component, Local, Property, PropertyRegistry, Storage};

pub mod passes {
    pub const TEXT: u32 = 1;
    pub const MEASURE: u32 = 1 << 1;
    pub const ARRANGE: u32 = 1 << 2;
    pub const HIT_TEST: u32 = 1 << 3;
    pub const PAINT: u32 = 1 << 4;
    pub const SEMANTICS: u32 = 1 << 5;
    pub const EXTRACT: u32 = 1 << 6;
}

#[derive(Default, Debug, Clone)]
pub struct TextStyle {
    pub size: Local<f32>,
    /// Packed RGBA, with alpha in the low byte.
    pub color: Local<u32>,
}

impl Component for TextStyle {
    fn register_properties(registry: &mut PropertyRegistry<Self>) {
        registry.register(Self::SIZE);
        registry.register(Self::COLOR);
    }
}

impl TextStyle {
    pub const SIZE: &'static Property<Self, f32> = &FONT_SIZE;
    pub const COLOR: &'static Property<Self, u32> = &TEXT_COLOR;
}

static FONT_SIZE: Property<TextStyle, f32> = Property {
    name: "size",
    read: |style| &style.size,
    write: |style| &mut style.size,
    inherit: true,
    default: Some(|| 14.0),
    validate: |size| size.is_finite() && *size > 0.0,
    equal: PartialEq::eq,
    affects: passes::TEXT | passes::MEASURE | passes::PAINT,
};

static TEXT_COLOR: Property<TextStyle, u32> = Property {
    name: "color",
    read: |style| &style.color,
    write: |style| &mut style.color,
    inherit: true,
    default: Some(|| 0x000000ff),
    validate: |_| true,
    equal: PartialEq::eq,
    affects: passes::PAINT,
};

#[derive(Default, Debug, Clone)]
pub struct Tooltip(pub Local<String>);

impl Component for Tooltip {
    const STORAGE: Storage = Storage::Paged { page_size: 256 };
    fn register_properties(registry: &mut PropertyRegistry<Self>) {
        registry.register(Self::TEXT);
    }
}

impl Tooltip {
    pub const TEXT: &'static Property<Self, String> = &TOOLTIP_TEXT;
}

static TOOLTIP_TEXT: Property<Tooltip, String> = Property {
    name: "text",
    read: |tooltip| &tooltip.0,
    write: |tooltip| &mut tooltip.0,
    inherit: false,
    default: None,
    validate: |_| true,
    equal: PartialEq::eq,
    affects: 0,
};
