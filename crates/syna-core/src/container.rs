pub use syna_layout::{
    Arrangement, ChildQuery, Insets, Intrinsic, IntrinsicQuery, LayoutAlgorithm, Placement,
};
use {
    crate::{Constraints, Entity, Measurement, Rect, World},
    alloc::{sync::Arc, vec::Vec},
    core::any::Any,
};

use crate::{Component, Local, Property, PropertyRegistry, passes};

static OVERLAY: Property<LayoutStyle, crate::Rect> = Property {
    name: "overlay",
    read: |style| &style.overlay,
    write: |style| &mut style.overlay,
    default: None,
    inherit: false,
    validate: |rect| {
        rect.x.is_finite()
            && rect.y.is_finite()
            && rect.size.width.is_finite()
            && rect.size.width >= 0.
            && rect.size.height.is_finite()
            && rect.size.height >= 0.
    },
    equal: PartialEq::eq,
    affects: passes::MEASURE | passes::HIT_TEST | passes::EXTRACT,
};

/// Direction of horizontal UI flow, independent of the language of document text.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Direction {
    #[default]
    Ltr,
    Rtl,
}

impl LayoutStyle {
    pub const DIRECTION: &'static Property<Self, Direction> = &Property {
        name: "direction",
        read: |style| &style.direction,
        write: |style| &mut style.direction,
        default: Some(Direction::default),
        inherit: true,
        validate: |_| true,
        equal: PartialEq::eq,
        affects: passes::ARRANGE | passes::HIT_TEST | passes::SEMANTICS,
    };
    /// Position a child relative to its owner's layout origin, clamped to the window.
    /// The subtree escapes ancestor paint transforms, clipping and layout flow.
    pub const OVERLAY: &'static Property<Self, crate::Rect> = &OVERLAY;
    /// Select how this entity measures and arranges its direct children.
    pub const CONTAINER: &'static Property<Self, Algorithm> = &CONTAINER;
    /// Application limits for the designated window sizing root.
    pub const LIMITS: &'static Property<Self, Constraints> = &LIMITS;
    /// Logical height assigned to a variable-height viewport row.
    pub const ROW_HEIGHT: &'static Property<Self, f32> = &ROW_HEIGHT;
}

/// Each placement type has an independent ECS store and bindable property.
#[derive(Clone, Default)]
pub struct Attached<T: Placement>(pub Local<T>);

impl<T: Placement> Component for Attached<T> {
    fn register_properties(registry: &mut PropertyRegistry<Self>) {
        registry.register(Self::VALUE)
    }
}

impl<T: Placement> Attached<T> {
    pub const VALUE: &'static Property<Self, T> = &Property {
        name: "placement",
        read: |style| &style.0,
        write: |style| &mut style.0,
        default: Some(T::default),
        inherit: false,
        validate: T::valid,
        equal: PartialEq::eq,
        affects: passes::PLACEMENT,
    };
}

fn placements<T: Placement>(world: &World, children: &[Entity]) -> Vec<T> {
    children
        .iter()
        .map(|&child| world.resolve(child, Attached::<T>::VALUE).unwrap().value)
        .collect()
}

pub(crate) trait Erased: Any {
    fn equals(&self, other: &dyn Any) -> bool;
    fn valid(&self) -> bool;
    fn logical_horizontal(&self) -> bool;
    fn padding(&self) -> Insets;
    fn placement(&self) -> crate::PropertyId;
    fn intrinsic(&self, world: &World, children: &[Entity], metrics: &[Intrinsic]) -> Intrinsic;

    fn intrinsic_measure(
        &self,
        world: &World,
        children: &[Entity],
        request: IntrinsicQuery,
        query: &mut dyn FnMut(usize, ChildQuery) -> Measurement,
    ) -> Measurement;

    fn arrange(
        &self,
        world: &World,
        children: &[Entity],
        constraints: Constraints,
        measure: &mut dyn FnMut(usize, ChildQuery) -> Measurement,
    ) -> Arrangement;
}

impl<T: LayoutAlgorithm> Erased for T {
    fn equals(&self, other: &dyn Any) -> bool {
        other.downcast_ref::<T>() == Some(self)
    }

    fn valid(&self) -> bool {
        LayoutAlgorithm::valid(self)
    }

    fn logical_horizontal(&self) -> bool {
        T::LOGICAL_HORIZONTAL
    }

    fn padding(&self) -> Insets {
        LayoutAlgorithm::padding(self)
    }

    fn placement(&self) -> crate::PropertyId {
        Attached::<T::Item>::VALUE.id()
    }

    fn intrinsic(&self, world: &World, children: &[Entity], metrics: &[Intrinsic]) -> Intrinsic {
        LayoutAlgorithm::intrinsic(self, &placements(world, children), metrics)
    }

    fn intrinsic_measure(
        &self,
        world: &World,
        children: &[Entity],
        request: IntrinsicQuery,
        query: &mut dyn FnMut(usize, ChildQuery) -> Measurement,
    ) -> Measurement {
        LayoutAlgorithm::intrinsic_measure(self, request, &placements(world, children), query)
    }

    fn arrange(
        &self,
        world: &World,
        children: &[Entity],
        constraints: Constraints,
        measure: &mut dyn FnMut(usize, ChildQuery) -> Measurement,
    ) -> Arrangement {
        LayoutAlgorithm::arrange_with(self, constraints, &placements(world, children), measure)
    }
}

/// One active algorithm per container, with no central list of implementations.
#[derive(Clone)]
pub struct Algorithm(pub(crate) Arc<dyn Erased>);

impl Algorithm {
    pub fn get<T: LayoutAlgorithm>(&self) -> Option<&T> {
        (self.0.as_ref() as &dyn Any).downcast_ref()
    }
}

impl<T: LayoutAlgorithm> From<T> for Algorithm {
    fn from(value: T) -> Self {
        Self(Arc::new(value))
    }
}

impl PartialEq for Algorithm {
    fn eq(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.0, &other.0) || self.0.equals(other.0.as_ref())
    }
}

#[derive(Clone, Default)]
pub struct LayoutStyle {
    direction: Local<Direction>,
    container: Local<Algorithm>,
    overlay: Local<Rect>,
    limits: Local<Constraints>,
    row_height: Local<f32>,
}

impl Component for LayoutStyle {
    fn register_properties(registry: &mut PropertyRegistry<Self>) {
        registry.register(Self::DIRECTION);
        registry.register(Self::CONTAINER);
        registry.register(Self::OVERLAY);
        registry.register(Self::LIMITS);
        registry.register(Self::ROW_HEIGHT);
    }
}

static CONTAINER: Property<LayoutStyle, Algorithm> = Property {
    name: "container",
    read: |style| &style.container,
    write: |style| &mut style.container,
    default: None,
    inherit: false,
    validate: |value| value.0.valid() && value.0.padding().valid(),
    equal: PartialEq::eq,
    affects: passes::MEASURE,
};
static LIMITS: Property<LayoutStyle, Constraints> = Property {
    name: "limits",
    read: |style| &style.limits,
    write: |style| &mut style.limits,
    default: Some(Constraints::default),
    inherit: false,
    validate: Constraints::valid,
    equal: PartialEq::eq,
    affects: passes::MEASURE,
};
static ROW_HEIGHT: Property<LayoutStyle, f32> = Property {
    name: "row_height",
    read: |style| &style.row_height,
    write: |style| &mut style.row_height,
    default: Some(|| 0.),
    inherit: false,
    validate: |value| value.is_finite() && *value >= 0.,
    equal: PartialEq::eq,
    affects: passes::MEASURE,
};
