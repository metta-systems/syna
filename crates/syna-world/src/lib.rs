//! World-local entity identity and lifetime.

mod entity;
mod registry;
mod storage;

pub use entity::Entity;
use registry::Registry;

/// Owns the entities in one independent world.
#[derive(Default)]
pub struct World {
    registry: Registry,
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
        self.registry.despawn(entity)
    }
}
