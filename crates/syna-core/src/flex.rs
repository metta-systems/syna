use crate::{Component, Local, Property, PropertyRegistry, passes};
pub use syna_layout::{Align, Axis, Flex, FlexItem, Insets, Justify};

#[derive(Default, Clone, Debug)]
pub struct LayoutStyle {
    container: Local<Flex>,
    item: Local<FlexItem>,
}
impl Component for LayoutStyle {
    fn register_properties(registry: &mut PropertyRegistry<Self>) {
        registry.register(Self::CONTAINER);
        registry.register(Self::ITEM);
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
impl LayoutStyle {
    pub const CONTAINER: &'static Property<Self, Flex> = &CONTAINER;
    pub const ITEM: &'static Property<Self, FlexItem> = &ITEM;
}
