//! World-local entity identity and lifetime.
#![no_std]
extern crate alloc;

mod entity;
mod hierarchy;
mod property;
mod registry;
pub mod schedule;
mod storage;

use {
    alloc::{boxed::Box, vec::Vec},
    core::any::{Any, TypeId},
    hashbrown::HashMap,
};

pub use {
    entity::Entity,
    hierarchy::{HierarchyChange, HierarchyError, Traversal, Visit},
    property::{
        BindingError, Local, Property, PropertyChange, PropertyError, PropertyId, PropertyRegistry,
        ReadContext, Resolved, Source, Target,
    },
    syna_reactive::{Links, Node, Signal, Stats as BindingStats},
};
use {
    hierarchy::{Forest, TraversalCache},
    registry::Registry,
    storage::{ErasedStore, Store},
};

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

    fn register_properties(_registry: &mut PropertyRegistry<Self>)
    where
        Self: Sized,
    {
    }
}

/// Owns the entities in one independent world.
#[derive(Default)]
pub struct World {
    registry: Registry,
    forest: Forest,
    traversal: TraversalCache,
    stores: HashMap<TypeId, Box<dyn ErasedStore>>,
    properties: property::Properties,
    changes: property::Changes,
    bindings: property::Bindings,
    tree_edits: Option<Vec<TreeEdit>>,
}

/// Structural changes since the last layout update.
#[derive(Clone, Copy, Debug)]
pub enum TreeEdit {
    Spawn(Entity),
    Move {
        entity: Entity,
        old_parent: Option<Entity>,
        new_parent: Option<Entity>,
    },
    Remove {
        entity: Entity,
        parent: Option<Entity>,
    },
}

impl World {
    /// Start recording on first call. The initial layout reads the current forest.
    pub fn drain_tree_edits(&mut self) -> impl Iterator<Item = TreeEdit> + '_ {
        self.tree_edits.get_or_insert_with(Vec::new).drain(..)
    }

    pub fn new() -> Self {
        Self::default()
    }

    /// Create an empty entity at the end of the root list.
    ///
    /// # Panics
    ///
    /// Panics if all 32-bit slot indices are occupied or retired.
    pub fn spawn(&mut self) -> Entity {
        let entity = self.registry.spawn();
        self.forest.add_root(entity);
        if let Some(edits) = &mut self.tree_edits {
            edits.push(TreeEdit::Spawn(entity));
        }
        self.traversal.invalidate();
        entity
    }

    /// Check whether a handle issued by this world is still live.
    pub fn contains(&self, entity: Entity) -> bool {
        self.registry.contains(entity)
    }

    /// Destroy a logical subtree, children first. Returns false for a stale handle.
    pub fn despawn(&mut self, entity: Entity) -> bool {
        if !self.contains(entity) {
            return false;
        }
        self.traversal.invalidate();
        let mut current = entity;
        loop {
            while let Some(child) = self.forest.first_child(current) {
                current = child;
            }
            self.bindings.remove(current, None);
            let components = self.registry.components_mut(current).unwrap();
            while let Some(component) = components.pop() {
                self.stores.get_mut(&component).unwrap().detach(current);
            }
            let parent = self.forest.parent(current);
            if let Some(edits) = &mut self.tree_edits {
                edits.push(TreeEdit::Remove {
                    entity: current,
                    parent,
                });
            }
            self.forest.unlink(current);
            self.registry.despawn(current);
            if current == entity {
                return true;
            }
            current = parent.unwrap();
        }
    }

    fn store<T: Component>(&self) -> Option<&Store<T>> {
        let store = self.stores.get(&TypeId::of::<T>())?;
        (store.as_ref() as &dyn Any).downcast_ref()
    }

    /// Attach a component or return the value it replaced.
    /// A stale handle or invalid field returns the supplied value as an error.
    ///
    /// # Panics
    ///
    /// Panics for a zero page size, a nonzero-sized marker or a full store.
    pub fn insert<T: Component>(&mut self, entity: Entity, value: T) -> Result<Option<T>, T> {
        let previous = self.insert_component(entity, value)?;
        self.bindings.replace_component(entity, TypeId::of::<T>());
        Ok(previous)
    }

    fn insert_component<T: Component>(&mut self, entity: Entity, value: T) -> Result<Option<T>, T> {
        let Some(components) = self.registry.components_mut(entity) else {
            return Err(value);
        };
        self.properties.register::<T>();
        if !self.properties.valid(&value) {
            return Err(value);
        }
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
        self.component_changed(entity, previous.as_ref());
        Ok(previous)
    }

    /// World-local write counter. Includes replacements, removals and despawns.
    /// Equal replacements still count. Compare only within the same world.
    pub fn component_revision<T: Component>(&self) -> u64 {
        self.store::<T>().map_or(0, |store| store.revision)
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
        self.bindings.remove(entity, Some(component));
        self.component_changed(entity, Some(&value));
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

#[cfg(feature = "inspect")]
pub use property::FieldView;
