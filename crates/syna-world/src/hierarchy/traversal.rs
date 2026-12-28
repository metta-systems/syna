use {
    alloc::vec::Vec,
    core::{cell::OnceCell, ops::Range},
};

use {super::Forest, crate::Entity};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Visit {
    pub entity: Entity,
    pub depth: usize,
    /// Exclusive end of this subtree in preorder.
    pub subtree_end: usize,
}

#[derive(Default)]
pub struct Traversal {
    preorder: Vec<Visit>,
    postorder: Vec<Entity>,
    positions: Vec<usize>,
}

impl Traversal {
    pub fn preorder(&self) -> &[Visit] {
        &self.preorder
    }

    /// Descendants precede parents and siblings keep their original order.
    pub fn postorder(&self) -> &[Entity] {
        &self.postorder
    }

    pub fn subtree_range(&self, entity: Entity) -> Option<Range<usize>> {
        let start = *self.positions.get(entity.index as usize)?;
        let visit = self.preorder.get(start)?;
        (visit.entity == entity).then_some(start..visit.subtree_end)
    }

    fn build(forest: &Forest) -> Self {
        let mut traversal = Self::default();
        let mut next = forest.siblings(None).next();
        let mut depth = 0;
        while let Some(mut entity) = next {
            let index = entity.index as usize;
            if index >= traversal.positions.len() {
                traversal.positions.resize(index + 1, usize::MAX);
            }
            traversal.positions[index] = traversal.preorder.len();
            traversal.preorder.push(Visit {
                entity,
                depth,
                subtree_end: 0,
            });
            if let Some(child) = forest.first_child(entity) {
                next = Some(child);
                depth += 1;
                continue;
            }
            // Close each completed branch before entering its next sibling.
            loop {
                let position = traversal.positions[entity.index as usize];
                traversal.preorder[position].subtree_end = traversal.preorder.len();
                traversal.postorder.push(entity);
                next = forest.next(entity);
                if next.is_some() {
                    break;
                }
                let Some(parent) = forest.parent(entity) else {
                    break;
                };
                entity = parent;
                depth -= 1;
            }
        }
        traversal
    }
}

#[derive(Default)]
pub(crate) struct TraversalCache(OnceCell<Traversal>);

impl TraversalCache {
    pub(crate) fn invalidate(&mut self) {
        self.0.take();
    }

    pub(super) fn get(&self, forest: &Forest) -> &Traversal {
        self.0.get_or_init(|| Traversal::build(forest))
    }
}
