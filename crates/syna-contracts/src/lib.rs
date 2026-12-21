//! Portable component metadata. Descriptors describe the public interface,
//! independently of the component's internal representation and renderer.
#![no_std]
extern crate alloc;

use {
    alloc::{collections::BTreeMap, string::String, vec::Vec},
    core::ops::RangeInclusive,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Text,
    Number,
    Bool,
    Id,
    Tracks,
    Message,
    Handler,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Literal {
    Text(String),
    Number(f32),
    Bool(bool),
    Id(u64),
}

pub trait PropertyType {
    const KIND: Kind;
}

macro_rules! scalar {
    ($value:ty, $kind:ident) => {
        impl PropertyType for $value {
            const KIND: Kind = Kind::$kind;
        }

        impl From<$value> for Literal {
            fn from(value: $value) -> Self {
                Self::$kind(value)
            }
        }
    };
}

scalar!(String, Text);
scalar!(f32, Number);
scalar!(bool, Bool);
scalar!(u64, Id);

#[derive(Clone, Debug)]
pub struct Property {
    pub kind: Kind,
    pub required: bool,
    pub default: Option<Literal>,
    pub range: Option<RangeInclusive<f32>>,
}

impl Property {
    pub fn new(kind: Kind, required: bool) -> Self {
        Self {
            kind,
            required,
            default: None,
            range: None,
        }
    }
}

#[derive(Clone, Debug)]
pub struct Slot {
    pub count: RangeInclusive<usize>,
    /// An empty list accepts any registered child.
    pub allowed: &'static [&'static str],
}

#[derive(Clone, Debug)]
pub struct Descriptor {
    pub name: &'static str,
    pub inputs: BTreeMap<&'static str, Property>,
    pub outputs: BTreeMap<&'static str, Kind>,
    pub events: BTreeMap<&'static str, Vec<Kind>>,
    pub attached: BTreeMap<&'static str, Kind>,
    pub slots: BTreeMap<&'static str, Slot>,
    pub keyed: bool,
}

impl Descriptor {
    pub fn new(name: &'static str) -> Self {
        Self {
            name,
            inputs: BTreeMap::new(),
            outputs: BTreeMap::new(),
            events: BTreeMap::new(),
            attached: BTreeMap::new(),
            slots: BTreeMap::new(),
            keyed: false,
        }
    }

    pub fn keyed(mut self) -> Self {
        self.keyed = true;
        self
    }

    pub fn property(mut self, name: &'static str, kind: Kind, required: bool) -> Self {
        self.inputs.insert(name, Property::new(kind, required));
        self
    }

    pub fn input<T: PropertyType>(self, name: &'static str) -> Self {
        self.property(name, T::KIND, true)
    }

    pub fn optional<T: PropertyType + Into<Literal>>(
        mut self,
        name: &'static str,
        default: T,
    ) -> Self {
        let mut property = Property::new(T::KIND, false);
        property.default = Some(default.into());
        self.inputs.insert(name, property);
        self
    }

    pub fn range(mut self, name: &'static str, range: RangeInclusive<f32>) -> Self {
        let property = self
            .inputs
            .get_mut(name)
            .expect("declare input before its range");
        assert_eq!(property.kind, Kind::Number);
        property.range = Some(range);
        self
    }

    pub fn output<T: PropertyType>(mut self, name: &'static str) -> Self {
        self.outputs.insert(name, T::KIND);
        self
    }

    pub fn event<T: EventArgs>(mut self, name: &'static str) -> Self {
        self.events.insert(name, T::kinds());
        self
    }

    pub fn attached<T: PropertyType>(mut self, name: &'static str) -> Self {
        self.attached.insert(name, T::KIND);
        self
    }

    pub fn slot(
        mut self,
        name: &'static str,
        count: RangeInclusive<usize>,
        allowed: &'static [&'static str],
    ) -> Self {
        self.slots.insert(name, Slot { count, allowed });
        self
    }

    pub fn children(self) -> Self {
        self.slot("default", 0..=usize::MAX, &[])
    }
}

pub trait EventArgs {
    fn kinds() -> Vec<Kind>;
}

impl EventArgs for () {
    fn kinds() -> Vec<Kind> {
        Vec::new()
    }
}

impl<T: PropertyType> EventArgs for T {
    fn kinds() -> Vec<Kind> {
        alloc::vec![T::KIND]
    }
}

pub trait ComponentContract {
    fn describe() -> Descriptor;
}

/// Shared by the portable descriptor and the mounted component's source.
pub struct Output<T> {
    pub name: &'static str,
    marker: core::marker::PhantomData<fn() -> T>,
}

impl<T> Output<T> {
    pub const fn new(name: &'static str) -> Self {
        Self {
            name,
            marker: core::marker::PhantomData,
        }
    }
}

impl Descriptor {
    pub fn port<T: PropertyType>(self, output: Output<T>) -> Self {
        self.output::<T>(output.name)
    }
}
