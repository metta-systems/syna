//! Flutter-style descriptions reconciled onto ordinary Syna owners.

#[cfg(feature = "providers")]
pub use syna_providers as providers;
use {
    core::any::{Any, TypeId},
    syna_core::Entity,
    syna_l10n::Message,
    syna_layout::{Align, Insets},
    syna_layout_flex::{Axis, Flex, FlexItem},
    syna_widgets::Ui,
};
pub use {
    syna_layout::Constraints as BoxConstraints,
    syna_layout_fit::{BoxFit, FittedBox},
    syna_layout_intrinsic::{IntrinsicHeight, IntrinsicWidth},
    syna_layout_sizing::{AspectRatio, FractionallySizedBox},
};

mod tree;

pub use tree::{Stats, Tree, responsive::LayoutBuilder, scroll::*};

mod input;
mod native;

pub use native::{Component, Layout};

#[cfg(feature = "providers")]
use syna_core::World;

#[derive(Clone)]
pub struct BuildContext {
    pub viewport: syna_layout::Size,
    catalog: Option<std::sync::Arc<syna_l10n::Catalog>>,
}

impl BuildContext {
    pub fn translate(&self, message: &Message) -> String {
        self.catalog
            .as_ref()
            .map_or_else(|| message.english(), |catalog| catalog.format(message))
            .expect("valid localized message")
    }
}

pub trait StatelessWidget: 'static {
    fn build(&self, context: &BuildContext) -> Widget;
}

pub trait StatefulWidget: Sized + 'static {
    type State: State<Self>;
    fn create_state(&self) -> Self::State;
}

pub trait State<W>: 'static {
    fn build(&mut self, widget: &W, context: &BuildContext) -> Widget;

    fn dispose(&mut self) {}
}

#[cfg(feature = "providers")]
pub trait ConsumerWidget: 'static {
    fn build(&self, context: &BuildContext, reference: &providers::ProviderRef) -> Widget;
}

struct Stored<W: StatefulWidget>(W::State);

impl<W: StatefulWidget> Drop for Stored<W> {
    fn drop(&mut self) {
        self.0.dispose()
    }
}

pub struct EventContext<'a> {
    state_changed: bool,
    provider_write: bool,
    states: Vec<&'a mut dyn Any>,
    focus: &'a mut Option<String>,
    navigation: &'a mut Option<tree::navigation::Navigation>,
    #[cfg(feature = "providers")]
    world: &'a mut World,
    #[cfg(feature = "providers")]
    providers: &'a mut providers::ProviderScope,
}

impl EventContext<'_> {
    /// Update the nearest state of this widget type on the dispatch path.
    pub fn set_state<W: StatefulWidget>(&mut self, update: impl FnOnce(&mut W::State)) {
        let state = self
            .states
            .iter_mut()
            .rev()
            .find_map(|value| value.downcast_mut::<Stored<W>>())
            .expect("no enclosing state");
        self.state_changed = true;
        update(&mut state.0)
    }

    pub fn focus_after_build(&mut self, key: impl Into<String>) {
        *self.focus = Some(key.into());
    }

    #[cfg(feature = "providers")]
    pub fn read<T: Clone + 'static>(&mut self, provider: providers::Provider<T>) -> T {
        self.providers.read(self.world, provider)
    }

    #[cfg(feature = "providers")]
    pub fn set<T: 'static>(&mut self, provider: providers::Provider<T>, value: T) {
        self.provider_write = true;
        self.providers.set(self.world, provider, value)
    }

    #[cfg(feature = "providers")]
    pub fn invalidate<T: 'static>(&mut self, provider: providers::Provider<T>) {
        self.provider_write = true;
        self.providers.invalidate(self.world, provider)
    }
}

type Tap = std::rc::Rc<dyn Fn(&mut EventContext)>;
type Change = Box<dyn Fn(&mut EventContext, String)>;
type Build = Box<dyn FnOnce(&BuildContext, &mut Option<Box<dyn Any>>) -> Widget>;
#[cfg(feature = "providers")]
type Consume = std::rc::Rc<dyn Fn(&BuildContext, &providers::ProviderRef) -> Widget>;

enum Description {
    Responsive(LayoutBuilder),
    Scroll(CustomScrollView),
    Image(syna_core::ImageSource),
    Surface(
        Box<Widget>,
        Option<(String, Tap)>,
        Option<std::sync::Arc<[syna_paint::Layer]>>,
    ),
    Build(Build),
    #[cfg(feature = "providers")]
    Consume(Consume),
    #[cfg(feature = "providers")]
    Scope(ProviderScope),
    Layout(syna_core::Algorithm, Vec<Widget>),
    Component(native::Mount),
    Text(String, f32, u32),
    Label(String),
    Button(String, Tap),
    Field(Message, String, Change),
}

/// Initializes overrides once for each mounted scope. Change its key to
/// replace the scope and dispose its local resources.
#[cfg(feature = "providers")]
pub struct ProviderScope {
    child: Box<Widget>,
    initialize: Vec<Initialize>,
}

#[cfg(feature = "providers")]
type Initialize = Box<dyn FnOnce(&providers::ProviderScope, &mut World)>;

#[cfg(feature = "providers")]
impl ProviderScope {
    pub fn new(child: impl Into<Widget>) -> Self {
        Self {
            child: Box::new(child.into()),
            initialize: Vec::new(),
        }
    }

    pub fn override_with<T: 'static>(mut self, provider: providers::Provider<T>, value: T) -> Self {
        self.initialize.push(Box::new(move |scope, world| {
            scope.override_with(world, provider, value)
        }));
        self
    }
}

#[cfg(feature = "providers")]
impl From<ProviderScope> for Widget {
    fn from(scope: ProviderScope) -> Self {
        Self::new::<ProviderScope>(Description::Scope(scope))
    }
}

pub struct Widget {
    kind: TypeId,
    key: Option<String>,
    description: Description,
    placement: Option<native::Placement>,
    flow: Option<syna_widgets::Flow>,
    activation: Option<Tap>,
    item: Option<FlexItem>,
    background: Option<u32>,
}

impl Widget {
    fn new<T: 'static>(description: Description) -> Self {
        Self {
            kind: TypeId::of::<T>(),
            key: None,
            description,
            placement: None,
            flow: None,
            activation: None,
            item: None,
            background: None,
        }
    }

    /// Plain label inheriting Syna text style and theme bindings.
    pub fn label(text: impl Into<String>) -> Self {
        Self::new::<syna_core::Label>(Description::Label(text.into()))
    }

    pub fn key(mut self, key: impl Into<String>) -> Self {
        self.key = Some(key.into());
        self
    }

    /// Route activation on the existing owner without changing its layout or semantics.
    pub fn on_activate(mut self, action: impl Fn(&mut EventContext) + 'static) -> Self {
        self.activation = Some(std::rc::Rc::new(action));
        self
    }

    pub fn flow(mut self, flow: syna_widgets::Flow) -> Self {
        self.flow = Some(flow);
        self
    }

    pub fn flex(mut self, item: FlexItem) -> Self {
        self.item = Some(item);
        self
    }

    pub fn background(mut self, color: u32) -> Self {
        self.background = Some(color);
        self
    }

    pub fn stateful<W: StatefulWidget>(widget: W) -> Self {
        Self::new::<Stored<W>>(Description::Build(Box::new(move |context, state| {
            let state = state.get_or_insert_with(|| Box::new(Stored::<W>(widget.create_state())));
            state
                .downcast_mut::<Stored<W>>()
                .unwrap()
                .0
                .build(&widget, context)
        })))
    }

    #[cfg(feature = "providers")]
    pub fn consumer<W: ConsumerWidget>(widget: W) -> Self {
        struct Consumer<W>(W);
        Self::new::<Consumer<W>>(Description::Consume(std::rc::Rc::new(
            move |context, reference| widget.build(context, reference),
        )))
    }
}

impl<W: StatelessWidget> From<W> for Widget {
    fn from(widget: W) -> Self {
        Self::new::<W>(Description::Build(Box::new(move |context, _| {
            widget.build(context)
        })))
    }
}

pub struct Image;

impl Image {
    /// Fit the image using its intrinsic source dimensions.
    pub fn fitted(source: impl Into<syna_core::ImageSource>, fit: BoxFit) -> Widget {
        let source = source.into();
        Layout::new(FittedBox::new(fit).source(source.size()))
            .child(Self::source(source))
            .into()
    }

    pub fn bitmap(bitmap: syna_core::Bitmap) -> Widget {
        Self::source(bitmap.into())
    }

    pub fn source(source: syna_core::ImageSource) -> Widget {
        Widget::new::<Self>(Description::Image(source))
    }
}

struct Surface;

impl Widget {
    pub fn on_tap(
        self,
        name: impl Into<String>,
        tap: impl Fn(&mut EventContext) + 'static,
    ) -> Widget {
        struct Target;
        Widget::new::<Target>(Description::Surface(
            Box::new(self),
            Some((name.into(), std::rc::Rc::new(tap))),
            None,
        ))
    }

    pub fn painted(self, layers: impl Into<std::sync::Arc<[syna_paint::Layer]>>) -> Widget {
        Widget::new::<Surface>(Description::Surface(
            Box::new(self),
            None,
            Some(layers.into()),
        ))
    }

    pub fn fixed(self, length: f32) -> Self {
        self.flex(FlexItem::fixed(length))
    }

    pub fn sized(self, width: f32, height: f32) -> Self {
        let size = syna_layout::Size { width, height };
        self.flex(FlexItem {
            min: size,
            max: size,
            ..Default::default()
        })
    }
}

pub struct Text(String, f32, u32);

impl Text {
    pub fn new(value: impl Into<String>) -> Self {
        Self(value.into(), 16., 0x323232ff)
    }

    pub fn color(mut self, color: u32) -> Self {
        self.2 = color;
        self
    }

    pub fn size(mut self, size: f32) -> Self {
        self.1 = size;
        self
    }
}

impl From<Text> for Widget {
    fn from(text: Text) -> Self {
        Self::new::<Text>(Description::Text(text.0, text.1, text.2))
    }
}

pub struct Button(String);

impl Button {
    pub fn new(label: impl Into<String>) -> Self {
        Self(label.into())
    }

    pub fn on_tap(self, tap: impl Fn(&mut EventContext) + 'static) -> Widget {
        Widget::new::<Self>(Description::Button(self.0, std::rc::Rc::new(tap)))
    }
}

pub struct TextField(Message, String);

impl TextField {
    pub fn new(name: Message, initial: impl Into<String>) -> Self {
        Self(name, initial.into())
    }

    pub fn on_changed(self, change: impl Fn(&mut EventContext, String) + 'static) -> Widget {
        Widget::new::<Self>(Description::Field(self.0, self.1, Box::new(change)))
    }
}

pub struct Expanded(Widget);

impl Expanded {
    pub fn new(child: impl Into<Widget>) -> Self {
        Self(child.into().flex(FlexItem::weighted(1.)))
    }
}

impl From<Expanded> for Widget {
    fn from(value: Expanded) -> Self {
        value.0
    }
}

macro_rules! flex_builder {
    ($name:ident, $axis:ident) => {
        #[derive(Default)]
        pub struct $name(Flex, Vec<Widget>);

        impl $name {
            pub fn new() -> Self {
                Self::default()
            }

            pub fn child(mut self, widget: impl Into<Widget>) -> Self {
                self.1.push(widget.into());
                self
            }

            pub fn padding(mut self, insets: Insets) -> Self {
                self.0.padding = insets;
                self
            }

            pub fn gap(mut self, gap: f32) -> Self {
                self.0.gap = gap;
                self
            }

            pub fn align(mut self, align: Align) -> Self {
                self.0.align = align;
                self
            }
        }

        impl From<$name> for Widget {
            fn from(mut value: $name) -> Self {
                value.0.axis = Axis::$axis;
                Self::new::<$name>(Description::Layout(value.0.into(), value.1))
            }
        }
    };
}

flex_builder!(Row, Row);
flex_builder!(Column, Column);

#[macro_export]
macro_rules! row {
    ($($child:expr),* $(,)?) => {
        $crate::Row::new()
            $(.child($child))*
    }
}

#[macro_export]
macro_rules! column {
    ($($child:expr),* $(,)?) => {
        $crate::Column::new()
            $(.child($child))*
    }
}
