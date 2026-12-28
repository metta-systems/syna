mod bindings;

pub use bindings::*;

mod descriptor;
mod registry;
mod resolution;

#[cfg(feature = "inspect")]
pub use registry::FieldView;
pub(crate) use registry::Properties;
use {
    crate::{Component, Entity, World},
    alloc::vec::Vec,
    registry::Registered,
    resolution::Field,
};
pub use {descriptor::*, registry::PropertyRegistry};

#[derive(Default)]
pub(crate) struct Changes {
    events: Vec<PropertyChange>,
    pending: Vec<Entity>,
    visited: usize,
}

impl World {
    /// Resolve a live entity's field, retaining the origin of inherited values.
    pub fn resolve<C: Component, T: Clone + 'static>(
        &self,
        entity: Entity,
        property: &'static Property<C, T>,
    ) -> Option<Resolved<T>> {
        if !self.contains(entity) {
            return None;
        }
        let fallback = Field {
            descriptor: property,
            theme: None,
        };
        // The registry only adds theme overrides to a descriptor on reads.
        // Most host worlds have none, so avoid a type lookup for each field.
        let field = if self.properties.theme_count == 0 {
            &fallback
        } else {
            self.properties.field(property).unwrap_or(&fallback)
        };
        field.resolve(self, entity, self.get(entity))
    }

    /// Commit a whole-component edit only if every registered field validates.
    pub fn edit<C: Component + Clone>(
        &mut self,
        entity: Entity,
        edit: impl FnOnce(&mut C),
    ) -> Result<(), PropertyError> {
        if !self.contains(entity) {
            return Err(PropertyError::Stale);
        }
        let mut component = self
            .get::<C>(entity)
            .ok_or(PropertyError::MissingComponent)?
            .clone();
        edit(&mut component);
        let start = self.changes.events.len();
        self.insert_component(entity, component)
            .map_err(|_| PropertyError::InvalidValue)?;
        for event in &self.changes.events[start..] {
            if event.entity == entity {
                self.bindings.replace((entity, event.property));
            }
        }
        Ok(())
    }

    fn write_local<C: Component + Default + Clone, T: 'static>(
        &mut self,
        entity: Entity,
        property: &'static Property<C, T>,
        local: Local<T>,
    ) -> Result<(), PropertyError> {
        if !self.contains(entity) {
            return Err(PropertyError::Stale);
        }
        self.properties.register::<C>();
        let property = self.properties.field(property)?.descriptor;
        let current = self.get::<C>(entity);
        if current.is_none() && matches!(local, Local::Inherit) {
            self.bindings.replace((entity, property.id()));
            return Ok(());
        }
        let mut component = current.cloned().unwrap_or_default();
        *(property.write)(&mut component) = local;
        self.insert_component(entity, component)
            .map_err(|_| PropertyError::InvalidValue)?;
        self.bindings.replace((entity, property.id()));
        Ok(())
    }

    /// Publish a component style without displacing a literal, reset or binding.
    /// After an override is cleared the next styling pass supplies the current value.
    pub fn set_style<C: Component + Clone + Default, T: 'static>(
        &mut self,
        entity: Entity,
        property: &'static Property<C, T>,
        value: T,
    ) -> Result<(), PropertyError> {
        if !self.contains(entity) {
            return Err(PropertyError::Stale);
        }
        self.properties.register::<C>();
        let property = self.properties.field(property)?.descriptor;
        if self.bindings.writers.contains_key(&(entity, property.id())) {
            return Ok(());
        }
        if let Some(component) = self.get::<C>(entity) {
            match (property.read)(component) {
                Local::Value(_) | Local::Reset => return Ok(()),
                Local::Styled(old) if (property.equal)(old, &value) => return Ok(()),
                _ => {}
            }
        }
        self.write_local(entity, property, Local::Styled(value))
    }

    pub fn set<C: Component + Default + Clone, T: 'static>(
        &mut self,
        entity: Entity,
        property: &'static Property<C, T>,
        value: T,
    ) -> Result<(), PropertyError> {
        self.write_local(entity, property, Local::Value(value))
    }

    /// Bypass inheritance and follow the theme or descriptor default.
    pub fn reset<C: Component + Default + Clone, T: 'static>(
        &mut self,
        entity: Entity,
        property: &'static Property<C, T>,
    ) -> Result<(), PropertyError> {
        self.write_local(entity, property, Local::Reset)
    }

    /// Remove a literal or reset and resume normal resolution.
    pub fn clear<C: Component + Default + Clone, T: 'static>(
        &mut self,
        entity: Entity,
        property: &'static Property<C, T>,
    ) -> Result<(), PropertyError> {
        self.write_local(entity, property, Local::Inherit)
    }

    /// Set a theme override, or remove it with None. Returns propagation visits.
    pub fn set_theme<C: Component, T: Clone + 'static>(
        &mut self,
        property: &'static Property<C, T>,
        theme: Option<T>,
    ) -> Result<usize, PropertyError> {
        self.properties.register::<C>();
        let current = self.properties.field(property)?;
        let property = current.descriptor;
        if theme
            .as_ref()
            .is_some_and(|value| !(property.validate)(value))
        {
            return Err(PropertyError::InvalidValue);
        }

        match (&current.theme, &theme) {
            (None, None) => return Ok(0),
            (Some(old), Some(new)) if (property.equal)(old, new) => return Ok(0),
            _ => {}
        }
        let next = Field {
            descriptor: property,
            theme,
        };
        let mut changes = core::mem::take(&mut self.changes);
        let start = changes.events.len();
        changes.visited = 0;
        current.theme_changes(self, &next, &mut changes);
        let visits = changes.visited;
        self.bindings.changed(&changes.events[start..]);
        self.changes = changes;
        let removed = usize::from(current.theme.is_some());
        self.properties.theme_count += usize::from(next.theme.is_some());
        self.properties.theme_count -= removed;
        self.properties.replace(next);
        Ok(visits)
    }

    /// Inspect pending transitions without consuming the layout driver's work.
    pub fn pending_property_changes(&self) -> &[PropertyChange] {
        &self.changes.events
    }

    /// Drain committed transitions, including source-only changes. A queued
    /// entity may have despawned since the write. Check liveness before use.
    pub fn drain_property_changes(&mut self) -> impl Iterator<Item = PropertyChange> + '_ {
        self.changes.events.drain(..)
    }
}
