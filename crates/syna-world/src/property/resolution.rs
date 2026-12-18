use super::*;
use core::any::Any;

pub(super) struct Field<C: 'static, T: 'static> {
    pub descriptor: &'static Property<C, T>,
    pub theme: Option<T>,
}

impl<C: Component, T: Clone + 'static> Field<C, T> {
    fn fallback(&self) -> Option<Resolved<T>> {
        if let Some(value) = &self.theme {
            Some(Resolved {
                value: value.clone(),
                source: Source::Theme,
            })
        } else {
            self.descriptor.default.map(|make| Resolved {
                value: make(),
                source: Source::Default,
            })
        }
    }

    fn local<'a>(&self, component: Option<&'a C>) -> &'a Local<T> {
        component
            .map(self.descriptor.read)
            .unwrap_or(&Local::Inherit)
    }

    fn explicit(&self, entity: Entity, local: &Local<T>) -> Option<Resolved<T>> {
        match local {
            Local::Value(value) => Some(Resolved {
                value: value.clone(),
                source: Source::Local(entity),
            }),
            Local::Styled(value) => Some(Resolved {
                value: value.clone(),
                source: Source::Styled(entity),
            }),
            Local::Reset => self.fallback().map(|mut result| {
                result.source = Source::Reset {
                    entity,
                    themed: self.theme.is_some(),
                };
                result
            }),
            Local::Inherit => None,
        }
    }

    fn inherited(&self, world: &World, mut parent: Option<Entity>) -> Option<Resolved<T>> {
        if self.descriptor.inherit {
            while let Some(entity) = parent {
                let local = self.local(world.get(entity));
                if !matches!(local, Local::Inherit) {
                    return self.explicit(entity, local);
                }
                parent = world.parent(entity);
            }
        }
        self.fallback()
    }

    pub fn resolve(
        &self,
        world: &World,
        entity: Entity,
        component: Option<&C>,
    ) -> Option<Resolved<T>> {
        if component.is_none() && !self.descriptor.inherit && self.descriptor.default.is_none() {
            return None;
        }
        match self.local(component) {
            Local::Inherit if !self.descriptor.inherit => self.fallback(),
            Local::Inherit => self.inherited(world, world.parent(entity)),
            local => self.explicit(entity, local),
        }
    }

    // Every inheriting descendant shares this exact transition until an override.
    fn propagate(
        &self,
        world: &World,
        root: Entity,
        old: Option<Resolved<T>>,
        new: Option<Resolved<T>>,
        changes: &mut Changes,
    ) {
        let value_changed = match (&old, &new) {
            (Some(old), Some(new)) => !(self.descriptor.equal)(&old.value, &new.value),
            (None, None) => false,
            _ => true,
        };
        let previous = old.map(|result| result.source);
        let current = new.map(|result| result.source);
        if !value_changed && previous == current {
            return;
        }
        changes.pending.push(root);
        while let Some(entity) = changes.pending.pop() {
            changes.visited += 1;
            if entity != root && !matches!(self.local(world.get(entity)), Local::Inherit) {
                continue;
            }
            changes.events.push(PropertyChange {
                entity,
                property: self.descriptor.id(),
                previous,
                current,
                value_changed,
                affects: if value_changed {
                    self.descriptor.affects
                } else {
                    0
                },
            });
            if self.descriptor.inherit {
                changes.pending.extend(world.children(entity).rev());
            }
        }
    }

    pub fn theme_changes(&self, world: &World, next: &Self, changes: &mut Changes) {
        // A reset inside an overridden branch still depends on the theme.
        for (entity, component) in world.iter::<C>() {
            if matches!((self.descriptor.read)(component), Local::Reset) {
                self.propagate(
                    world,
                    entity,
                    self.explicit(entity, &Local::Reset),
                    next.explicit(entity, &Local::Reset),
                    changes,
                );
            }
        }
        if self.descriptor.inherit {
            for root in world.roots() {
                if matches!(self.local(world.get(root)), Local::Inherit) {
                    self.propagate(world, root, self.fallback(), next.fallback(), changes);
                } else {
                    changes.visited += 1;
                }
            }
        } else if self.descriptor.default.is_none() {
            for (entity, component) in world.iter::<C>() {
                if matches!((self.descriptor.read)(component), Local::Inherit) {
                    self.propagate(world, entity, self.fallback(), next.fallback(), changes);
                }
            }
        } else {
            for visit in world.traversal().preorder() {
                if matches!(self.local(world.get(visit.entity)), Local::Inherit) {
                    self.propagate(
                        world,
                        visit.entity,
                        self.fallback(),
                        next.fallback(),
                        changes,
                    );
                }
            }
        }
    }
}

impl<C: Component, T: Clone + 'static> Registered for Field<C, T> {
    #[cfg(feature = "inspect")]
    fn inspect(&self, world: &World, entity: Entity, visit: &mut dyn FnMut(FieldView<'_>)) {
        let component = world.get::<C>(entity);
        let property = self.id();
        let bound = world.bindings.writers.contains_key(&(entity, property));
        if component.is_none() && !self.descriptor.inherit && !bound {
            return;
        }
        let local = match self.local(component) {
            Local::Inherit => "inherit",
            Local::Reset => "reset",
            Local::Value(_) => "literal",
            Local::Styled(_) => "style",
        };
        let resolved = self.resolve(world, entity, component);
        visit(FieldView {
            component: core::any::type_name::<C>(),
            property,
            local,
            value: resolved.as_ref().map(|result| &result.value as &dyn Any),
            source: resolved.as_ref().map(|result| result.source),
            bound,
            affects: self.descriptor.affects,
        });
    }
    fn id(&self) -> PropertyId {
        self.descriptor.id()
    }

    fn valid(&self, component: &dyn Any) -> bool {
        match (self.descriptor.read)(component.downcast_ref().unwrap()) {
            Local::Value(value) | Local::Styled(value) => (self.descriptor.validate)(value),
            _ => true,
        }
    }

    fn edited(
        &self,
        world: &World,
        entity: Entity,
        previous: Option<&dyn Any>,
        changes: &mut Changes,
    ) {
        let old = previous.map(|component| component.downcast_ref::<C>().unwrap());
        self.propagate(
            world,
            entity,
            self.resolve(world, entity, old),
            self.resolve(world, entity, world.get(entity)),
            changes,
        );
    }

    fn moved(
        &self,
        world: &World,
        entity: Entity,
        old: Option<Entity>,
        new: Option<Entity>,
        changes: &mut Changes,
    ) {
        if self.descriptor.inherit && matches!(self.local(world.get(entity)), Local::Inherit) {
            self.propagate(
                world,
                entity,
                self.inherited(world, old),
                self.inherited(world, new),
                changes,
            );
        }
    }
}
