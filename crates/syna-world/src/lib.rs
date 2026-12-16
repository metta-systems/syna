//! World-local entity identity and lifetime.

mod entity;
mod registry;
mod storage;

use std::{
    any::{Any, TypeId},
    collections::HashMap,
};

pub use entity::Entity;
use registry::Registry;
use storage::{ErasedStore, Store};

/// Storage chosen once per component type.
pub enum Storage {
    /// Dense values indexed by a flat table of entity slots.
    Sparse,
    /// Allocate index pages on demand. Page size must be positive.
    Paged { page_size: usize },
    /// A bit per slot for zero-sized components.
    Marker,
}

/// Opt a type into world storage. The first insertion creates its store.
pub trait Component: 'static {
    const STORAGE: Storage = Storage::Sparse;
}

/// Owns the entities in one independent world.
#[derive(Default)]
pub struct World {
    registry: Registry,
    stores: HashMap<TypeId, Box<dyn ErasedStore>>,
}

impl World {
    pub fn new() -> Self {
        Self::default()
    }

    /// Create an empty entity.
    ///
    /// # Panics
    ///
    /// Panics if all 32-bit slot indices are occupied or retired.
    pub fn spawn(&mut self) -> Entity {
        self.registry.spawn()
    }

    /// Check whether a handle issued by this world is still live.
    pub fn contains(&self, entity: Entity) -> bool {
        self.registry.contains(entity)
    }

    /// Destroy a live entity. Returns false for a stale handle.
    pub fn despawn(&mut self, entity: Entity) -> bool {
        let Some(components) = self.registry.components_mut(entity) else {
            return false;
        };
        while let Some(component) = components.pop() {
            self.stores.get_mut(&component).unwrap().detach(entity);
        }
        self.registry.despawn(entity)
    }

    fn store<T: Component>(&self) -> Option<&Store<T>> {
        let store = self.stores.get(&TypeId::of::<T>())?;
        (store.as_ref() as &dyn Any).downcast_ref()
    }

    /// Attach a component or return the value it replaced.
    /// A stale handle returns the supplied value as an error.
    ///
    /// # Panics
    ///
    /// Panics for a zero page size, a nonzero-sized marker or a full store.
    pub fn insert<T: Component>(&mut self, entity: Entity, value: T) -> Result<Option<T>, T> {
        let Some(components) = self.registry.components_mut(entity) else {
            return Err(value);
        };
        let component = TypeId::of::<T>();
        let store = self
            .stores
            .entry(component)
            .or_insert_with(|| Box::new(Store::<T>::new()));
        let store = (store.as_mut() as &mut dyn Any)
            .downcast_mut::<Store<T>>()
            .unwrap();
        let previous = store.insert(entity, value);
        if previous.is_none() {
            components.push(component);
        }
        Ok(previous)
    }

    /// Borrow a component from a live entity.
    pub fn get<T: Component>(&self, entity: Entity) -> Option<&T> {
        if !self.contains(entity) {
            return None;
        }
        self.store::<T>()?.get(entity)
    }

    /// Detach a component if present.
    pub fn remove<T: Component>(&mut self, entity: Entity) -> Option<T> {
        let components = self.registry.components_mut(entity)?;
        let component = TypeId::of::<T>();
        let store = self.stores.get_mut(&component)?;
        let store = (store.as_mut() as &mut dyn Any)
            .downcast_mut::<Store<T>>()
            .unwrap();
        let value = store.remove(entity)?;
        let position = components.iter().position(|id| *id == component).unwrap();
        components.swap_remove(position);
        Some(value)
    }

    /// Visit every entity with this component in storage order.
    pub fn iter<T: Component>(&self) -> impl Iterator<Item = (Entity, &T)> {
        self.store::<T>()
            .into_iter()
            .flat_map(|store| store.iter(&self.registry))
    }

    /// Visit entities with both components, starting from the smaller population.
    pub fn query_pair<First: Component, Second: Component>(
        &self,
    ) -> impl Iterator<Item = (Entity, &First, &Second)> {
        self.store::<First>()
            .zip(self.store::<Second>())
            .into_iter()
            .flat_map(|(first, second)| {
                let scan_first = first.len() <= second.len();
                let left = scan_first
                    .then_some(first)
                    .into_iter()
                    .flat_map(|store| store.iter(&self.registry))
                    .filter_map(move |(entity, value)| Some((entity, value, second.get(entity)?)));
                let right = (!scan_first)
                    .then_some(second)
                    .into_iter()
                    .flat_map(|store| store.iter(&self.registry))
                    .filter_map(move |(entity, value)| Some((entity, first.get(entity)?, value)));
                left.chain(right)
            })
    }
}
