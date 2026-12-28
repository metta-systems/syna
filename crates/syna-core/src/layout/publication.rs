use {
    super::{Entity, Layout, World},
    alloc::vec::Vec,
    core::ops::Range,
};

/// Ordered, disjoint spans of the current preorder and retired handles.
/// Shared by scene extraction and hit testing.
#[derive(Default)]
pub struct GeometryDelta {
    pub ranges: Vec<Range<usize>>,
    pub removed: Vec<Entity>,
}

impl GeometryDelta {
    pub fn covers_all(&self, len: usize) -> bool {
        matches!(self.ranges.as_slice(), [range] if *range == (0..len))
    }
}

#[derive(Default)]
pub(super) struct Publication {
    base: u64,
    order: Vec<Entity>,
    delta: GeometryDelta,
}

impl Layout {
    /// Consumers that missed a geometry revision must rebuild from scratch.
    pub fn geometry_changes_since(&self, revision: u64) -> Option<&GeometryDelta> {
        (revision != 0 && revision == self.publication.base).then_some(&self.publication.delta)
    }
}

impl Publication {
    pub(super) fn record(
        &mut self,
        base: u64,
        world: &World,
        structural: bool,
        roots: impl Iterator<Item = Entity>,
        removed: Vec<Entity>,
    ) {
        self.base = base;
        self.delta.removed = removed;
        let ranges = &mut self.delta.ranges;
        ranges.clear();
        let tree = world.traversal();
        if structural || base == 0 {
            // Moving a branch shifts sibling order even when their boxes stay put.
            for (index, visit) in tree.preorder().iter().enumerate() {
                if self.order.get(index) != Some(&visit.entity) {
                    append(ranges, index..index + 1);
                }
            }
            self.order.clear();
            self.order
                .extend(tree.preorder().iter().map(|visit| visit.entity));
        }
        if base == 0 {
            return;
        }
        // A reparented branch can also keep its original preorder position.
        for root in roots {
            if let Some(range) = tree.subtree_range(root) {
                append(ranges, range);
            }
        }
        ranges.sort_unstable_by_key(|range| range.start);
        ranges.dedup_by(|next, previous| {
            if next.start > previous.end {
                return false;
            }
            previous.end = previous.end.max(next.end);
            true
        });
    }
}

// Coalesce runs as we go so a full resize doesn't allocate a range per row.
fn append(ranges: &mut Vec<Range<usize>>, range: Range<usize>) {
    if let Some(last) = ranges.last_mut()
        && last.start <= range.start
        && range.start <= last.end
    {
        last.end = last.end.max(range.end);
    } else {
        ranges.push(range);
    }
}
