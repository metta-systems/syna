//! Platform-independent state for Syna's retained UI.
#![no_std]
extern crate alloc;

use alloc::{borrow::ToOwned, string::String};

mod container;

pub use container::*;

mod paint;

pub use {
    paint::{Background, Bitmap, ImageSource, PaintGeometry, PaintStyle},
    syna_paint as painting,
};

mod layout;

#[cfg(feature = "inspect")]
pub use layout::{LayoutEvent, LayoutTrace};
pub use {
    layout::{
        FrameStats, GeometryDelta, LabelOutput, Layout, QueryStats, UpdateError, VirtualList,
    },
    syna_layout::{Constraints, Measurement, Rect, Size, WindowSize},
    syna_text::ParagraphLocale,
    syna_world::schedule::{NonConvergent, Scheduler},
};

mod style;

pub use style::{Decorations, TextStyle, Tooltip, passes};

pub use syna_world::{
    BindingError, BindingStats, Component, Entity, HierarchyChange, HierarchyError, Links, Local,
    Node, Property, PropertyChange, PropertyError, PropertyId, PropertyRegistry, ReadContext,
    Resolved, Signal, Source, Storage, Target, Traversal, Visit, World,
};

/// Text retained between updates of a label.
#[derive(Debug, Clone, Default)]
pub struct Label {
    text: Local<String>,
    locale: Local<ParagraphLocale>,
}

impl Component for Label {
    fn register_properties(registry: &mut PropertyRegistry<Self>) {
        registry.register(Self::TEXT);
        registry.register(Self::LOCALE);
    }
}

static LABEL_TEXT: Property<Label, String> = Property {
    name: "text",
    read: |label| &label.text,
    write: |label| &mut label.text,
    default: None,
    inherit: false,
    validate: |_| true,
    equal: PartialEq::eq,
    affects: passes::TEXT | passes::MEASURE | passes::PAINT | passes::SEMANTICS,
};

impl Label {
    pub const LOCALE: &'static Property<Self, ParagraphLocale> = &Property {
        name: "paragraph locale",
        read: |label| &label.locale,
        write: |label| &mut label.locale,
        default: None,
        inherit: false,
        validate: |_| true,
        equal: PartialEq::eq,
        affects: passes::TEXT | passes::MEASURE | passes::PAINT,
    };
    pub const TEXT: &'static Property<Self, String> = &LABEL_TEXT;

    pub fn new(text: impl Into<String>) -> Self {
        Self {
            text: Local::Value(text.into()),
            ..Default::default()
        }
    }

    pub fn text(&self) -> &str {
        match &self.text {
            Local::Value(text) | Local::Styled(text) => text,
            _ => "",
        }
    }

    /// Returns true only when the displayed text changes.
    pub fn set_text(&mut self, text: &str) -> bool {
        if self.text() == text {
            return false;
        }
        self.text = Local::Value(text.to_owned());
        true
    }
}
