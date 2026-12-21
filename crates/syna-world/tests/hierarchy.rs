use {
    std::collections::HashMap,
    syna_world::{Entity, World},
};

/// Independent model for checking the linked forest. Recompute every range
/// from ordered child lists after each batch, without caching positions.
#[derive(Default)]
struct ReferenceForest {
    roots: Vec<Entity>,
    children: HashMap<Entity, Vec<Entity>>,
}

#[derive(Debug, PartialEq)]
struct Visit {
    entity: Entity,
    depth: usize,
    end: usize,
}

impl ReferenceForest {
    fn add(&mut self, entity: Entity, parent: Option<Entity>) {
        assert!(self.children.insert(entity, Vec::new()).is_none());
        self.siblings(parent).push(entity);
    }

    fn siblings(&mut self, parent: Option<Entity>) -> &mut Vec<Entity> {
        match parent {
            Some(parent) => self.children.get_mut(&parent).unwrap(),
            None => &mut self.roots,
        }
    }

    fn move_to(&mut self, entity: Entity, parent: Option<Entity>, position: usize) {
        let previous = self
            .children
            .iter()
            .find_map(|(&candidate, children)| children.contains(&entity).then_some(candidate));
        self.siblings(previous).retain(|&child| child != entity);
        self.siblings(parent).insert(position, entity);
    }

    fn preorder(&self) -> Vec<Visit> {
        enum Step {
            Enter(Entity, usize),
            Exit(usize),
        }
        let mut pending: Vec<_> = self
            .roots
            .iter()
            .rev()
            .map(|&root| Step::Enter(root, 0))
            .collect();
        let mut visits: Vec<Visit> = Vec::new();
        while let Some(step) = pending.pop() {
            match step {
                Step::Enter(entity, depth) => {
                    pending.push(Step::Exit(visits.len()));
                    visits.push(Visit {
                        entity,
                        depth,
                        end: 0,
                    });
                    pending.extend(
                        self.children[&entity]
                            .iter()
                            .rev()
                            .map(|&child| Step::Enter(child, depth + 1)),
                    );
                }
                Step::Exit(position) => visits[position].end = visits.len(),
            }
        }
        assert_eq!(visits.len(), self.children.len());
        visits
    }
}

#[test]
fn reference_ranges_follow_a_move_between_branches() {
    let mut world = World::new();
    let [root, left, first, moved, right, last] = core::array::from_fn(|_| world.spawn());
    let mut forest = ReferenceForest::default();
    forest.add(root, None);
    forest.add(left, Some(root));
    forest.add(first, Some(left));
    forest.add(moved, Some(left));
    forest.add(right, Some(root));
    forest.add(last, Some(right));

    let before = forest.preorder();
    assert_eq!(before[1].entity, left);
    assert_eq!(before[1].end, 4);
    forest.move_to(moved, Some(right), 0);
    let after = forest.preorder();
    assert_eq!(after[1].end, 3);
    assert_eq!(after[3].end, 6);
    assert_eq!(
        after.iter().map(|visit| visit.entity).collect::<Vec<_>>(),
        [root, left, first, right, moved, last]
    );
}

#[test]
fn reference_walk_handles_deep_and_wide_roots() {
    let mut world = World::new();
    let mut forest = ReferenceForest::default();
    let chain: Vec<_> = (0..10_000).map(|_| world.spawn()).collect();
    forest.add(chain[0], None);
    for pair in chain.windows(2) {
        forest.add(pair[1], Some(pair[0]));
    }
    for pair in chain.windows(2).rev() {
        world.attach(pair[0], pair[1]).unwrap();
    }
    let wide = world.spawn();
    forest.add(wide, None);
    for _ in 0..1_000 {
        let child = world.spawn();
        world.attach(wide, child).unwrap();
        forest.add(child, Some(wide));
    }
    let visits = forest.preorder();
    assert_eq!(visits[0].end, 10_000);
    assert_eq!(visits[9_999].depth, 9_999);
    assert_eq!(
        visits[10_000],
        Visit {
            entity: wide,
            depth: 0,
            end: 11_001
        }
    );
    assert!(visits[10_001..].iter().all(|visit| visit.depth == 1));
    forest.check(&world);
    assert!(world.despawn(chain[0]));
    assert!(world.roots().eq([wide]));
    assert_eq!(world.traversal().preorder().len(), 1_001);
}

impl ReferenceForest {
    fn check(&self, world: &World) {
        assert!(world.roots().eq(self.roots.iter().copied()));
        assert!(world.roots().rev().eq(self.roots.iter().rev().copied()));
        for &root in &self.roots {
            assert_eq!(world.parent(root), None);
        }
        for (&parent, children) in &self.children {
            assert!(world.children(parent).eq(children.iter().copied()));
            assert!(
                world
                    .children(parent)
                    .rev()
                    .eq(children.iter().rev().copied())
            );
            for &child in children {
                assert_eq!(world.parent(child), Some(parent));
            }
        }
        let expected = self.preorder();
        let traversal = world.traversal();
        assert_eq!(traversal.preorder().len(), expected.len());
        for (start, visit) in expected.iter().enumerate() {
            let actual = traversal.preorder()[start];
            assert_eq!((actual.entity, actual.depth), (visit.entity, visit.depth));
            assert_eq!(
                traversal.subtree_range(visit.entity),
                Some(start..visit.end)
            );
        }
        // Nodes with equal subtree ends finish deepest first.
        let mut finished = expected;
        finished.sort_by_key(|visit| (visit.end, core::cmp::Reverse(visit.depth)));
        assert!(
            traversal
                .postorder()
                .iter()
                .copied()
                .eq(finished.iter().map(|visit| visit.entity))
        );
    }
}

#[test]
fn batched_moves_match_ordered_child_lists() {
    let mut world = World::new();
    let mut model = ReferenceForest::default();
    let entities: Vec<_> = (0..64).map(|_| world.spawn()).collect();
    for &entity in &entities {
        model.add(entity, None);
    }
    let mut seed = 0x5eed_u64;
    let mut choose = |limit: usize| {
        seed ^= seed << 13;
        seed ^= seed >> 7;
        seed ^= seed << 17;
        seed as usize % limit
    };
    for batch in 0..250 {
        for _ in 0..=batch % 12 {
            let entity = entities[choose(entities.len())];
            let parent = (choose(4) != 0).then(|| entities[choose(entities.len())]);
            let preorder = model.preorder();
            let start = preorder
                .iter()
                .position(|visit| visit.entity == entity)
                .unwrap();
            if preorder[start..preorder[start].end]
                .iter()
                .any(|visit| Some(visit.entity) == parent)
            {
                assert_eq!(
                    world.reparent(entity, parent, None),
                    Err(syna_world::HierarchyError::Cycle)
                );
                continue;
            }
            let mut candidates = model.siblings(parent).clone();
            candidates.retain(|&child| child != entity);
            let position = choose(candidates.len() + 1);
            let before = candidates.get(position).copied();
            world.reparent(entity, parent, before).unwrap();
            model.move_to(entity, parent, position);
        }
        model.check(&world);
    }
}

#[test]
fn invalid_edits_preserve_traversal_and_moves_report_both_paths() {
    use syna_world::HierarchyError::*;
    let mut world = World::new();
    let [root, left, first, moved, right, last] = core::array::from_fn(|_| world.spawn());
    for (parent, child) in [
        (root, left),
        (left, first),
        (left, moved),
        (root, right),
        (right, last),
    ] {
        world.attach(parent, child).unwrap();
    }
    assert_eq!(world.traversal().subtree_range(left), Some(1..4));
    let before = world.traversal().preorder().to_vec();
    assert_eq!(world.attach(first, root), Err(Cycle));
    assert_eq!(world.attach(root, root), Err(Cycle));
    assert_eq!(
        world.reparent(moved, Some(right), Some(first)),
        Err(InvalidSibling)
    );
    assert_eq!(world.traversal().preorder(), before);
    let change = world.reparent(moved, Some(right), Some(last)).unwrap();
    assert_eq!(change.old_ancestors, [left, root]);
    assert_eq!(change.new_ancestors, [right, root]);
    assert_eq!(world.traversal().subtree_range(left), Some(1..3));
    assert_eq!(world.traversal().subtree_range(right), Some(3..6));
    world.attach(right, moved).unwrap();
    assert!(world.children(right).eq([last, moved]));
    world.reparent(moved, Some(right), Some(last)).unwrap();
    assert!(world.children(right).eq([moved, last]));
}

#[test]
fn detached_descendants_survive_and_stale_links_cannot_reach_replacements() {
    #[derive(Debug)]
    struct Flag;
    impl syna_world::Component for Flag {
        const STORAGE: syna_world::Storage = syna_world::Storage::Marker;
    }
    let mut world = World::new();
    let [root, owned, detached, leaf] = core::array::from_fn(|_| world.spawn());
    world.attach(root, owned).unwrap();
    world.attach(root, detached).unwrap();
    world.attach(detached, leaf).unwrap();
    world.insert(owned, Flag).unwrap();
    world.detach(detached).unwrap();
    assert!(world.despawn(root));
    assert!(!world.contains(owned));
    assert_eq!(world.iter::<Flag>().count(), 0);
    let replacement = world.spawn();
    world.spawn();
    let expected = world.traversal().preorder().to_vec();
    for stale in [root, owned] {
        assert!(world.attach(stale, replacement).is_err());
        assert!(world.attach(replacement, stale).is_err());
        assert!(world.reparent(replacement, None, Some(stale)).is_err());
        assert!(!world.despawn(stale));
        assert_eq!(world.traversal().subtree_range(stale), None);
        assert!(world.children(stale).next().is_none());
    }
    assert_eq!(world.traversal().preorder(), expected);
    assert_eq!(world.parent(leaf), Some(detached));
    assert_eq!(world.traversal().subtree_range(detached), Some(0..2));
}
