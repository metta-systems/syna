//! Validate a Syna description before applying it to an existing ECS hierarchy.
//! Use the runtime feature for file loading or include generated Rust expressions.
mod compile;
pub mod controls;
mod input;
mod layouts;
mod mount;
mod styles;

#[cfg(feature = "reload")]
pub use mount::ReloadReport;
pub use {
    layouts::LayoutComponent,
    mount::{FrameError, Screen},
    syna_contracts::{ComponentContract, Descriptor, Kind as Type},
    syna_syntax as syntax,
};

use {
    std::collections::BTreeMap,
    syna_animation::Frame,
    syna_components::Services,
    syna_core::{Algorithm, Attached, Entity, Label, LayoutStyle, PaintStyle, Signal},
    syna_extract::Transitions,
    syna_layout::{Align, Insets, LayoutAlgorithm, Rect, Size},
    syna_layout_absolute::{Absolute, AbsolutePlacement},
    syna_layout_flex::{Axis, Flex, FlexItem, Justify},
    syna_layout_grid::{Grid, GridPlacement, Track},
    syna_layout_stack::Stack,
    syna_widgets::{Action, Button, ButtonStyle, Container, LabelHandle, Ui},
};

/// Host-owned inputs. Register signals from the same UI that mounts the screen.
#[derive(Clone, Copy, Debug)]
pub enum Input {
    Text(Signal<String>),
    Bool(Signal<bool>),
    Number(Signal<f32>),
}

#[derive(Clone, Debug)]
pub enum Value {
    Text(String),
    Bool(bool),
    Number(f32),
    Binding(Input),
    Id(u64),
    Message(syntax::Expr),
    Tracks(Vec<Track>),
}

pub type Properties = BTreeMap<String, Value>;

/// Application-owned subtree. The caller places the root. The implementation
/// owns its descendants and may schedule work on the host's animation frame.
pub trait Instance: core::any::Any {
    fn root(&self) -> Entity;
    fn outputs(&self, _outputs: &mut Outputs) {}
    fn update(&mut self, ui: &mut Ui, properties: &Properties, frame: &mut Frame);

    fn unmount(self: Box<Self>, ui: &mut Ui) {
        ui.world.despawn(self.root());
    }
}

pub trait Component: ComponentContract + Instance + Sized + 'static {
    fn mount(ui: &mut Ui, parent: Container, properties: &Properties) -> Self;
}

type Factory = fn(&mut Ui, Container, &Properties) -> Box<dyn Instance>;

enum Renderer {
    Label,
    Button,
    Field,
    Layout(fn(&str, &template::Fields) -> Result<layouts::Layout, String>),
    Custom(Factory),
}

struct Registration {
    descriptor: Descriptor,
    renderer: Renderer,
    ty: core::any::TypeId,
}

pub struct Registry<C> {
    inputs: BTreeMap<String, Input>,
    commands: BTreeMap<String, C>,
    components: BTreeMap<String, Registration>,
    schema: template::Schema,
    collections: BTreeMap<String, Collection>,
}

impl<C> Default for Registry<C> {
    fn default() -> Self {
        let mut registry = Self::empty();
        registry.layout::<syna_layout_wrap::Wrap>();
        registry.layout::<syna_layout_fit::FittedBox>();
        registry.layout::<Grid>();
        registry.layout::<Stack>();
        registry.layout::<Absolute>();
        registry.layout::<Flex>();
        let mut row = Flex::describe();
        row.name = "row";
        registry.add::<Flex>(row, Renderer::Layout(layouts::build::<Flex>));
        registry.add::<Button>(Button::describe(), Renderer::Button);
        registry.add::<LabelHandle>(LabelHandle::describe(), Renderer::Label);
        registry.add::<syna_text_field::TextField>(
            syna_text_field::TextField::describe(),
            Renderer::Field,
        );
        registry
    }
}

impl<C> Registry<C> {
    pub fn empty() -> Self {
        Self {
            inputs: BTreeMap::new(),
            commands: BTreeMap::new(),
            components: BTreeMap::new(),
            schema: template::Schema::default(),
            collections: BTreeMap::new(),
        }
    }

    fn add<T: 'static>(&mut self, descriptor: Descriptor, renderer: Renderer) {
        let name = descriptor.name;
        assert!(
            !self.components.contains_key(name),
            "duplicate registration {name}"
        );
        self.components.insert(
            name.into(),
            Registration {
                descriptor,
                renderer,
                ty: core::any::TypeId::of::<T>(),
            },
        );
    }

    pub fn component<T: Component>(&mut self) {
        self.add::<T>(
            T::describe().keyed(),
            Renderer::Custom(|ui, parent, properties| Box::new(T::mount(ui, parent, properties))),
        );
    }

    pub fn layout<T: LayoutComponent>(&mut self) {
        self.add::<T>(T::describe(), Renderer::Layout(layouts::build::<T>));
    }

    pub fn input(&mut self, name: &str, input: Input) {
        self.inputs.insert(name.into(), input);
    }

    pub fn outputs(&mut self, port: &str, fields: &[(&str, Type)]) {
        self.schema.outputs(port, fields);
    }

    pub fn collection(&mut self, name: &str, fields: &[(&str, Type)]) {
        self.schema.collection(name, fields);
    }

    pub fn command(&mut self, name: &str, command: C) {
        self.typed_command(name, &[], command)
    }

    pub fn typed_command(&mut self, name: &str, arguments: &[Type], command: C) {
        self.schema.command(name, arguments);
        self.commands.insert(name.into(), command);
    }

    /// Compatibility shorthand for a leaf with required inputs.
    pub fn register(
        &mut self,
        name: &'static str,
        properties: &[(&'static str, Type)],
        mount: Factory,
    ) {
        let mut descriptor = Descriptor::new(name).keyed();
        for &(name, kind) in properties {
            descriptor = descriptor.property(name, kind, true);
        }
        self.add::<()>(descriptor, Renderer::Custom(mount));
    }
}

pub mod template;

/// Component types referenced from generated extension traits.
pub mod exports {
    pub use {
        syna_layout_absolute::Absolute,
        syna_layout_fit::FittedBox,
        syna_layout_flex::Flex,
        syna_layout_grid::Grid,
        syna_layout_stack::Stack,
        syna_layout_wrap::Wrap,
        syna_text_field::TextField,
        syna_widgets::{Button, LabelHandle},
    };
}

#[derive(Debug, PartialEq, Eq)]
pub enum LookupError {
    Missing,
    Ambiguous,
    WrongType,
}

/// A typed reference to a particular mounted entity. Look it up again after replacement.
#[derive(Debug)]
pub struct Handle<T> {
    pub entity: Entity,
    marker: core::marker::PhantomData<T>,
}

mod reactive;

pub use {
    reactive::{Collection, FlushStats, Outputs, Scalar},
    syna_contracts::Output,
};

mod native;
pub use native::{BoundDocument, NativeEvent};
