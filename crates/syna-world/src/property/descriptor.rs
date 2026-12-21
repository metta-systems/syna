use {
    crate::{Component, Entity},
    core::any::TypeId,
};

/// A field can follow its parent, supply a literal, or bypass inheritance.
#[derive(Clone, Debug, Default, PartialEq)]
pub enum Local<T> {
    #[default]
    Inherit,
    Value(T),
    /// Supplied by a component while no application override is present.
    Styled(T),
    Reset,
}

/// Identity is local to this process. Field names are unique within a component.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct PropertyId {
    pub(super) component: TypeId,
    pub name: &'static str,
}

pub struct Property<C, T> {
    pub name: &'static str,
    pub read: fn(&C) -> &Local<T>,
    pub write: fn(&mut C) -> &mut Local<T>,
    pub default: Option<fn() -> T>,
    pub inherit: bool,
    pub validate: fn(&T) -> bool,
    pub equal: fn(&T, &T) -> bool,
    /// Pass bits interpreted by the consumer of the change list.
    pub affects: u32,
}

impl<C: Component, T> Property<C, T> {
    pub fn id(&self) -> PropertyId {
        PropertyId {
            component: TypeId::of::<C>(),
            name: self.name,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Source {
    Default,
    Theme,
    /// The entity supplying the value, possibly an ancestor.
    Local(Entity),
    Styled(Entity),
    Reset {
        entity: Entity,
        themed: bool,
    },
}

#[derive(Clone, Debug, PartialEq)]
pub struct Resolved<T> {
    pub value: T,
    pub source: Source,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PropertyChange {
    pub entity: Entity,
    pub property: PropertyId,
    pub previous: Option<Source>,
    pub current: Option<Source>,
    pub value_changed: bool,
    pub affects: u32,
}

#[derive(Debug, PartialEq, Eq)]
pub enum PropertyError {
    MissingComponent,
    Stale,
    InvalidValue,
    Unregistered,
}
