use {
    crate::{Component, Local, Property, PropertyRegistry, Storage},
    alloc::{string::String, vec::Vec},
};

pub mod passes {
    pub const PLACEMENT: u32 = 1 << 7;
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
    pub spans: Local<Vec<syna_text::StyledRange>>,
    pub single_line: Local<bool>,
    pub decorations: Local<Decorations>,
    pub size: Local<f32>,
    /// Packed RGBA, with alpha in the low byte.
    pub color: Local<u32>,
}

impl Component for TextStyle {
    fn register_properties(registry: &mut PropertyRegistry<Self>) {
        registry.register(Self::SPANS);
        registry.register(Self::SINGLE_LINE);
        registry.register(Self::DECORATIONS);
        registry.register(Self::SIZE);
        registry.register(Self::COLOR);
    }
}

/// Local highlights, underlines and caret in the paragraph coordinate system.
#[derive(Debug, Default, Clone, PartialEq)]
pub struct Decorations {
    pub marks: Vec<(crate::Rect, u32)>,
    pub scroll: f32,
}

static DECORATIONS: Property<TextStyle, Decorations> = Property {
    name: "decorations",
    read: |style| &style.decorations,
    write: |style| &mut style.decorations,
    inherit: false,
    default: None,
    validate: |value| {
        value.scroll.is_finite()
            && value.scroll >= 0.
            && value.marks.iter().all(|(rect, _)| {
                rect.x.is_finite()
                    && rect.y.is_finite()
                    && rect.size.width.is_finite()
                    && rect.size.height.is_finite()
                    && rect.size.width >= 0.
                    && rect.size.height >= 0.
            })
    },
    equal: PartialEq::eq,
    affects: passes::EXTRACT,
};
static SINGLE_LINE: Property<TextStyle, bool> = Property {
    name: "single_line",
    read: |style| &style.single_line,
    write: |style| &mut style.single_line,
    inherit: false,
    default: Some(|| false),
    validate: |_| true,
    equal: PartialEq::eq,
    affects: passes::TEXT | passes::MEASURE,
};

impl TextStyle {
    pub const SPANS: &'static Property<Self, Vec<syna_text::StyledRange>> = &Property {
        name: "spans",
        read: |style| &style.spans,
        write: |style| &mut style.spans,
        inherit: false,
        default: None,
        validate: |spans| spans.iter().all(|span| span.range.start <= span.range.end),
        equal: PartialEq::eq,
        affects: passes::TEXT | passes::MEASURE | passes::PAINT,
    };
    pub const SINGLE_LINE: &'static Property<Self, bool> = &SINGLE_LINE;
    pub const DECORATIONS: &'static Property<Self, Decorations> = &DECORATIONS;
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
    pub const PLACEMENT: u32 = 1 << 7;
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
