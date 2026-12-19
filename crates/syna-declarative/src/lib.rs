//! Validate a Syna description before applying it to an existing ECS hierarchy.
//! Use the runtime feature for file loading or include generated Rust expressions.
mod compile;
mod mount;
pub use mount::Screen;
pub use syna_syntax as syntax;

use std::collections::BTreeMap;
use syna::{animation::Frame, prelude::*};

/// Host-owned inputs. Register signals from the same UI that mounts the screen.
#[derive(Clone, Copy, Debug)]
pub enum Input {
    Text(Signal<String>),
    Bool(Signal<bool>),
    Number(Signal<f32>),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Type {
    Text,
    Bool,
    Number,
}

#[derive(Clone, Debug)]
pub enum Value {
    Text(String),
    Bool(bool),
    Number(f32),
    Binding(Input),
}
pub type Properties = BTreeMap<String, Value>;

/// Application-owned subtree. The caller places the root. The implementation
/// owns its descendants and may schedule work on the host's animation frame.
pub trait Instance {
    fn root(&self) -> Entity;
    fn update(&mut self, ui: &mut Ui, properties: &Properties, frame: &mut Frame);
    fn unmount(self: Box<Self>, ui: &mut Ui) {
        ui.world.despawn(self.root());
    }
}
type Factory = fn(&mut Ui, Container, &Properties) -> Box<dyn Instance>;
struct Registration {
    properties: BTreeMap<String, Type>,
    mount: Factory,
}
pub struct Registry<C> {
    inputs: BTreeMap<String, Input>,
    commands: BTreeMap<String, C>,
    components: BTreeMap<String, Registration>,
}
impl<C> Default for Registry<C> {
    fn default() -> Self {
        Self {
            inputs: BTreeMap::new(),
            commands: BTreeMap::new(),
            components: BTreeMap::new(),
        }
    }
}
impl<C> Registry<C> {
    pub fn input(&mut self, name: &str, input: Input) {
        self.inputs.insert(name.into(), input);
    }
    pub fn command(&mut self, name: &str, command: C) {
        self.commands.insert(name.into(), command);
    }
    /// Register a keyed leaf with required, typed inputs.
    pub fn register(&mut self, name: &str, properties: &[(&str, Type)], mount: Factory) {
        assert!(
            !matches!(
                name,
                "column" | "row" | "grid" | "text-field" | "button" | "label"
            ),
            "reserved control name"
        );
        let schema = properties
            .iter()
            .map(|(name, kind)| (name.to_string(), *kind))
            .collect();
        self.components.insert(
            name.into(),
            Registration {
                properties: schema,
                mount,
            },
        );
    }
}
pub mod template;
