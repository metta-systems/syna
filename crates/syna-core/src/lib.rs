//! Platform-independent state for Syna's retained UI.

mod style;
pub use style::{TextStyle, Tooltip, passes};

pub use syna_world::{
    Component, Entity, HierarchyChange, HierarchyError, Local, Property, PropertyChange,
    PropertyError, PropertyId, PropertyRegistry, Resolved, Source, Storage, Traversal, Visit,
    World,
};

/// Text retained between updates of a label.
#[derive(Debug)]
pub struct Label {
    text: String,
}

impl Component for Label {}

impl Label {
    pub fn new(text: impl Into<String>) -> Self {
        Self { text: text.into() }
    }

    pub fn text(&self) -> &str {
        &self.text
    }

    /// Returns true only when the displayed text changes.
    pub fn set_text(&mut self, text: &str) -> bool {
        if self.text == text {
            return false;
        }
        text.clone_into(&mut self.text);
        true
    }
}
