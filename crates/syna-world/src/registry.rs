use {
    alloc::vec::Vec,
    core::{any::TypeId, num::NonZeroU32},
};

use crate::Entity;

struct Slot {
    generation: NonZeroU32,
    occupied: bool,
    components: Vec<TypeId>,
}

#[derive(Default)]
pub(super) struct Registry {
    slots: Vec<Slot>,
    free: Vec<u32>,
}

impl Registry {
    pub(super) fn spawn(&mut self) -> Entity {
        let index = self.free.pop().unwrap_or_else(|| {
            let index = u32::try_from(self.slots.len()).expect("entity indices exhausted");
            self.slots.push(Slot {
                generation: NonZeroU32::MIN,
                occupied: false,
                components: Vec::new(),
            });
            index
        });
        let slot = &mut self.slots[index as usize];
        slot.occupied = true;
        Entity {
            index,
            generation: slot.generation,
        }
    }

    pub(super) fn contains(&self, entity: Entity) -> bool {
        self.slots
            .get(entity.index as usize)
            .is_some_and(|slot| slot.occupied && slot.generation == entity.generation)
    }

    pub(super) fn live_at(&self, index: usize) -> Option<Entity> {
        let slot = self.slots.get(index)?;
        slot.occupied.then_some(Entity {
            index: index as u32,
            generation: slot.generation,
        })
    }

    pub(super) fn components_mut(&mut self, entity: Entity) -> Option<&mut Vec<TypeId>> {
        let slot = self.slots.get_mut(entity.index as usize)?;
        (slot.occupied && slot.generation == entity.generation).then_some(&mut slot.components)
    }

    pub(super) fn despawn(&mut self, entity: Entity) -> bool {
        if !self.contains(entity) {
            return false;
        }

        let slot = &mut self.slots[entity.index as usize];
        slot.occupied = false;
        // Leave exhausted slots vacant forever to prevent stale handles reviving.
        if let Some(next) = slot.generation.checked_add(1) {
            slot.generation = next;
            self.free.push(entity.index);
        }
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn exhausted_slot_is_never_reused() {
        let mut registry = Registry::default();
        let original = registry.spawn();
        registry.slots[original.index as usize].generation = NonZeroU32::MAX;
        let last = registry.live_at(original.index as usize).unwrap();
        assert!(registry.despawn(last));
        assert!(!registry.contains(last));
        assert_ne!(registry.spawn().index, original.index);
        assert!(!registry.contains(original));
    }
}
