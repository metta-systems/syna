mod forest;
mod traversal;

pub use traversal::{Traversal, Visit};
pub(crate) use {forest::Forest, traversal::TraversalCache};

use {
    crate::{Entity, World},
    alloc::vec::Vec,
};

#[derive(Debug, PartialEq, Eq)]
pub enum HierarchyError {
    Stale(Entity),
    Cycle,
    InvalidSibling,
}

/// Paths run from the immediate parent to the root, excluding the moved entity.
#[derive(Debug, PartialEq, Eq)]
pub struct HierarchyChange {
    pub entity: Entity,
    pub old_ancestors: Vec<Entity>,
    pub new_ancestors: Vec<Entity>,
}

impl World {
    pub fn roots(&self) -> impl DoubleEndedIterator<Item = Entity> {
        self.forest.siblings(None)
    }

    /// A root or stale entity has no parent.
    pub fn parent(&self, entity: Entity) -> Option<Entity> {
        self.contains(entity)
            .then(|| self.forest.parent(entity))
            .flatten()
    }

    /// A stale handle yields no children.
    pub fn children(&self, entity: Entity) -> impl DoubleEndedIterator<Item = Entity> {
        self.contains(entity)
            .then_some(entity)
            .into_iter()
            .flat_map(|parent| self.forest.siblings(Some(parent)))
    }

    /// Append the subtree to the parent's children, moving it if already attached.
    pub fn attach(
        &mut self,
        parent: Entity,
        child: Entity,
    ) -> Result<HierarchyChange, HierarchyError> {
        self.reparent(child, Some(parent), None)
    }

    /// Make the subtree an independent root, preserving its descendants.
    pub fn detach(&mut self, entity: Entity) -> Result<HierarchyChange, HierarchyError> {
        self.reparent(entity, None, None)
    }

    /// Move or reorder a subtree. A missing parent selects the root list.
    /// A missing sibling appends to the destination list.
    pub fn reparent(
        &mut self,
        entity: Entity,
        parent: Option<Entity>,
        before: Option<Entity>,
    ) -> Result<HierarchyChange, HierarchyError> {
        for handle in [Some(entity), parent, before].into_iter().flatten() {
            if !self.contains(handle) {
                return Err(HierarchyError::Stale(handle));
            }
        }
        if before.is_some_and(|sibling| sibling == entity || self.forest.parent(sibling) != parent)
        {
            return Err(HierarchyError::InvalidSibling);
        }
        let ancestors = |start| core::iter::successors(start, |&node| self.forest.parent(node));
        let mut new_ancestors = Vec::new();
        for ancestor in ancestors(parent) {
            if ancestor == entity {
                return Err(HierarchyError::Cycle);
            }
            new_ancestors.push(ancestor);
        }
        let old_parent = self.forest.parent(entity);
        let change = HierarchyChange {
            entity,
            old_ancestors: ancestors(old_parent).collect(),
            new_ancestors,
        };
        if old_parent != parent || self.forest.next(entity) != before {
            self.forest.unlink(entity);
            self.forest.link(entity, parent, before);
            if let Some(edits) = &mut self.tree_edits {
                edits.push(crate::TreeEdit::Move {
                    entity,
                    old_parent,
                    new_parent: parent,
                });
            }
            self.traversal.invalidate();
            if old_parent != parent {
                self.inheritance_changed(entity, old_parent, parent);
            }
        }
        Ok(change)
    }

    /// The first read after a batch of structural edits rebuilds the index.
    pub fn traversal(&self) -> &Traversal {
        self.traversal.get(&self.forest)
    }
}
