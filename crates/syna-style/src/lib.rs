//! Typed component styles. Parsing and visual-part ownership live in adapters.
#![no_std]
extern crate alloc;

mod states;

use {
    alloc::{sync::Arc, vec::Vec},
    states::{Group, History},
    syna_theme::Colors,
};
pub use {
    states::{NamedState, StateTransition},
    syna_animation::{Easing, Timing},
};

pub fn easing(name: &str) -> Option<Easing> {
    match name {
        "linear" => Some(Easing::Linear),
        "cubic-out" => Some(Easing::CubicOut),
        "ease-out" => Some(Easing::EaseOut),
        "ease-in-out" => Some(Easing::EaseInOut),
        _ => None,
    }
}

use syna_world::{Component, Entity, Local, Property, PropertyRegistry, World};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Color {
    Literal(u32),
    Control,
    Hover,
    Pressed,
    Disabled,
    Focus,
    OnControl,
    OnDisabled,
    Text,
    Surface,
}

impl Color {
    pub fn token(name: &str) -> Option<Self> {
        Some(match name {
            "control" => Self::Control,
            "hover" => Self::Hover,
            "pressed" => Self::Pressed,
            "disabled" => Self::Disabled,
            "focus" => Self::Focus,
            "on-control" => Self::OnControl,
            "on-disabled" => Self::OnDisabled,
            "text" => Self::Text,
            "surface" => Self::Surface,
            _ => return None,
        })
    }

    pub fn resolve(self, colors: &Colors) -> u32 {
        match self {
            Self::Literal(value) => value,
            Self::Control => colors.control,
            Self::Hover => colors.hover,
            Self::Pressed => colors.pressed,
            Self::Disabled => colors.disabled,
            Self::Focus => colors.focus,
            Self::OnControl => colors.on_control,
            Self::OnDisabled => colors.on_disabled,
            Self::Text => colors.text,
            Self::Surface => colors.surface,
        }
    }
}

#[derive(Default, Clone, Copy, Debug, PartialEq, Eq)]
pub struct State {
    pub disabled: bool,
    pub hovered: bool,
    pub active: bool,
    pub focused: bool,
}

#[derive(Default, Clone, Debug, PartialEq, Eq)]
pub struct Selector {
    pub component: Option<Arc<str>>,
    pub class: Option<Arc<str>>,
    pub state: State,
}

impl Selector {
    pub fn component(name: &str) -> Self {
        Self {
            component: Some(name.into()),
            ..Self::default()
        }
    }

    fn specificity(&self) -> (u8, bool) {
        let state = self.state;
        (
            u8::from(self.class.is_some())
                + u8::from(state.disabled)
                + u8::from(state.active)
                + u8::from(state.hovered)
                + u8::from(state.focused),
            self.component.is_some(),
        )
    }

    fn matches(&self, name: &str, classes: &str, state: State) -> bool {
        self.component.as_deref().is_none_or(|value| value == name)
            && self
                .class
                .as_deref()
                .is_none_or(|value| classes.split_ascii_whitespace().any(|class| class == value))
            && (!self.state.disabled || state.disabled)
            && (!self.state.active || state.active)
            && (!self.state.hovered || state.hovered)
            && (!self.state.focused || state.focused)
    }
}

/// Missing fields inherit the lower layer. Zero duration explicitly disables a transition.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Declarations {
    pub background: Option<Color>,
    pub color: Option<Color>,
    pub font_size: Option<f32>,
    pub opacity: Option<f32>,
    pub translate_y: Option<f32>,
    pub animate_background: Option<Timing>,
    pub animate_offset: Option<Timing>,
    pub animate_opacity: Option<Timing>,
}

impl Declarations {
    pub fn valid(&self) -> bool {
        self.font_size
            .is_none_or(|size| size.is_finite() && size > 0.)
            && self
                .opacity
                .is_none_or(|opacity| (0.0..=1.).contains(&opacity))
            && self.translate_y.is_none_or(f32::is_finite)
    }

    pub fn overlay(&mut self, other: Self) {
        macro_rules! fields {
            ($($field:ident),*) => {
                $(self.$field = other.$field.or(self.$field);)*
            }
        }
        fields!(
            background,
            color,
            font_size,
            opacity,
            translate_y,
            animate_background,
            animate_offset,
            animate_opacity
        );
    }

    pub fn no_motion() -> Self {
        Self {
            animate_background: Some(Timing::default()),
            animate_offset: Some(Timing::default()),
            animate_opacity: Some(Timing::default()),
            ..Self::default()
        }
    }
}

#[derive(Default, Clone, Debug, PartialEq)]
pub struct Sheet {
    rules: Arc<[(Selector, Declarations)]>,
    groups: Arc<[Group]>,
}

impl Sheet {
    pub fn new(mut rules: Vec<(Selector, Declarations)>) -> Self {
        // Stable ordering makes later declarations win ties, per property.
        rules.sort_by_key(|(selector, _)| selector.specificity());
        Self {
            rules: rules.into(),
            ..Self::default()
        }
    }

    /// Compose nested scopes once. Inner rules override only the fields they supply.
    pub fn scoped(&self, inner: &Self) -> Self {
        Self {
            rules: self
                .rules
                .iter()
                .chain(inner.rules.iter())
                .cloned()
                .collect(),
            groups: self
                .groups
                .iter()
                .chain(inner.groups.iter())
                .cloned()
                .collect(),
        }
    }

    pub fn resolve(&self, name: &str, classes: &str, state: State) -> Declarations {
        let mut result = self.base(name, classes, state);
        for group in self.groups.iter() {
            group.apply(None, name, classes, state, &mut result);
        }
        result
    }

    fn base(&self, name: &str, classes: &str, state: State) -> Declarations {
        let mut result = Declarations::default();
        for (selector, values) in self.rules.iter() {
            if selector.matches(name, classes, state) {
                result.overlay(*values)
            }
        }
        result
    }

    fn valid(&self) -> bool {
        self.rules.iter().all(|(_, values)| values.valid())
    }
}

/// Default feedback for all buttons, including newly mounted controls.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ButtonFeedback {
    pub press: Timing,
    pub release: Timing,
    pub enable: Timing,
    pub travel: f32,
}

impl Default for ButtonFeedback {
    fn default() -> Self {
        Self {
            press: Timing::millis(80),
            release: Timing::millis(120),
            enable: Timing::millis(150),
            travel: 2.,
        }
    }
}

macro_rules! properties {
    ($($constant:ident $field:ident $ty:ty, $inherit:expr, $validate:expr;)+) => {
        #[derive(Default, Clone)]
        pub struct Style {
            $($field: Local<$ty>,)+
        }

        impl Component for Style {
            fn register_properties(registry: &mut PropertyRegistry<Self>) {
                $(registry.register(Self::$constant);)+
            }
        }

        impl Style {
            $(
                pub const $constant: &'static Property<Self, $ty> = &Property {
                    name: stringify!($field),
                    read: |style| &style.$field,
                    write: |style| &mut style.$field,
                    inherit: $inherit,
                    default: None,
                    equal: PartialEq::eq,
                    validate: $validate,
                    affects: 0,
                };
            )+

            pub fn affects(id: syna_world::PropertyId) -> bool {
                false $(|| id == Self::$constant.id())+
            }
        }
    }
}

properties! {
    SHEET sheet Sheet, true, Sheet::valid;
    SCOPE scope Sheet, true, Sheet::valid;
    CLASS class Arc<str>, false, |_| true;
    LOCAL local Declarations, false, Declarations::valid;
    FEEDBACK feedback ButtonFeedback, true, |feedback| feedback.travel.is_finite();
}

impl Style {
    /// Resolve a theme sheet, the nearest component scope and local declarations.
    pub fn resolve(world: &World, entity: Entity, name: &str, state: State) -> Declarations {
        let classes = world.resolve(entity, Self::CLASS);
        let classes = classes.as_ref().map_or("", |value| value.value.as_ref());
        let mut result = Declarations::default();
        let sheets = [Self::SHEET, Self::SCOPE].map(|property| world.resolve(entity, property));
        for sheet in sheets.iter().flatten() {
            result.overlay(sheet.value.base(name, classes, state));
        }
        for (layer, sheet) in sheets.iter().enumerate() {
            if let Some(sheet) = sheet {
                for (index, group) in sheet.value.groups.iter().enumerate() {
                    let previous = world
                        .get::<History>(entity)
                        .and_then(|history| history.0[layer].as_ref()?.get(index));
                    group.apply(previous, name, classes, state, &mut result);
                }
            }
        }
        if let Some(local) = world.resolve(entity, Self::LOCAL) {
            result.overlay(local.value)
        }
        result
    }
}

/// Presentation timing supplied by styling when no explicit scene declaration exists.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct OpacityTiming(pub Timing);

impl Component for OpacityTiming {}
