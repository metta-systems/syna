use crate::{Component, Local, Property, PropertyRegistry, passes};
pub use syna_layout::{Align, Axis, Flex, FlexItem, Insets, Justify};

#[derive(Default, Clone, Debug)]
pub struct LayoutStyle {
    container: Local<Flex>,
    item: Local<FlexItem>,
    overlay: Local<crate::Rect>,
}
impl Component for LayoutStyle {
    fn register_properties(registry: &mut PropertyRegistry<Self>) {
        registry.register(Self::CONTAINER);
        registry.register(Self::ITEM);
        registry.register(Self::OVERLAY);
    }
}
static CONTAINER: Property<LayoutStyle, Flex> = Property {
    name: "container",
    read: |style| &style.container,
    write: |style| &mut style.container,
    default: None,
    inherit: false,
    validate: Flex::valid,
    equal: PartialEq::eq,
    affects: passes::MEASURE,
};
static ITEM: Property<LayoutStyle, FlexItem> = Property {
    name: "item",
    read: |style| &style.item,
    write: |style| &mut style.item,
    default: Some(FlexItem::default),
    inherit: false,
    validate: FlexItem::valid,
    equal: PartialEq::eq,
    affects: passes::MEASURE,
};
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
impl LayoutStyle {
    /// Position a child relative to its owner's layout origin, clamped to the window.
    /// The subtree escapes ancestor paint transforms, clipping and layout flow.
    pub const OVERLAY: &'static Property<Self, crate::Rect> = &OVERLAY;
    pub const CONTAINER: &'static Property<Self, Flex> = &CONTAINER;
    pub const ITEM: &'static Property<Self, FlexItem> = &ITEM;
}
