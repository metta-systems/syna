use super::*;
use core::any::{Any, TypeId};
use core::marker::PhantomData;
use std::collections::HashMap;

pub(super) trait Registered: Any {
    fn id(&self) -> PropertyId;
    fn valid(&self, component: &dyn Any) -> bool;
    fn edited(
        &self,
        world: &World,
        entity: Entity,
        previous: Option<&dyn Any>,
        changes: &mut Changes,
    );
    fn moved(
        &self,
        world: &World,
        entity: Entity,
        old: Option<Entity>,
        new: Option<Entity>,
        changes: &mut Changes,
    );
}

type Fields = Vec<Box<dyn Registered>>;

/// Collects field descriptors from a component on first use in a world.
pub struct PropertyRegistry<C> {
    fields: Fields,
    component: PhantomData<C>,
}

impl<C: Component> PropertyRegistry<C> {
    pub fn register<T: Clone + 'static>(&mut self, descriptor: &'static Property<C, T>) {
        assert!(
            !self
                .fields
                .iter()
                .any(|field| field.id() == descriptor.id()),
            "duplicate property name"
        );
        self.fields.push(Box::new(Field {
            descriptor,
            theme: None,
        }));
    }
}

#[derive(Default)]
pub(crate) struct Properties {
    fields: HashMap<TypeId, Fields>,
    pub(super) theme_count: usize,
}

impl Properties {
    pub(crate) fn register<C: Component>(&mut self) {
        self.fields.entry(TypeId::of::<C>()).or_insert_with(|| {
            let mut registry = PropertyRegistry {
                fields: Vec::new(),
                component: PhantomData,
            };
            C::register_properties(&mut registry);
            registry.fields
        });
    }

    pub(crate) fn valid<C: Component>(&self, component: &C) -> bool {
        self.fields[&TypeId::of::<C>()]
            .iter()
            .all(|field| field.valid(component))
    }

    pub(super) fn field<C: Component, T: 'static>(
        &self,
        descriptor: &'static Property<C, T>,
    ) -> Result<&Field<C, T>, PropertyError> {
        self.fields
            .get(&TypeId::of::<C>())
            .into_iter()
            .flatten()
            .filter_map(|field| (field.as_ref() as &dyn Any).downcast_ref::<Field<C, T>>())
            // Generic associated constants can have distinct addresses in different crates.
            .find(|field| field.descriptor.id() == descriptor.id())
            .ok_or(PropertyError::Unregistered)
    }

    pub(super) fn replace<C: Component, T: Clone + 'static>(&mut self, next: Field<C, T>) {
        let fields = self.fields.get_mut(&TypeId::of::<C>()).unwrap();
        let entry = fields
            .iter_mut()
            .find(|field| field.id() == next.id())
            .unwrap();
        *entry = Box::new(next);
    }
}

impl World {
    pub(crate) fn component_changed<C: Component>(&mut self, entity: Entity, previous: Option<&C>) {
        let fields = &self.properties.fields[&TypeId::of::<C>()];
        if fields.is_empty() {
            return;
        }
        let mut changes = core::mem::take(&mut self.changes);
        let start = changes.events.len();
        for field in fields {
            field.edited(
                self,
                entity,
                previous.map(|component| component as &dyn Any),
                &mut changes,
            );
        }
        self.bindings.changed(&changes.events[start..]);
        self.changes = changes;
    }

    pub(crate) fn inheritance_changed(
        &mut self,
        entity: Entity,
        old: Option<Entity>,
        new: Option<Entity>,
    ) {
        let mut changes = core::mem::take(&mut self.changes);
        let start = changes.events.len();
        self.bindings.moved(entity);
        for field in self.properties.fields.values().flatten() {
            field.moved(self, entity, old, new, &mut changes);
        }
        self.bindings.changed(&changes.events[start..]);
        self.changes = changes;
    }
}
