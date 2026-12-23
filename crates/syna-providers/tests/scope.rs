use {syna_providers::*, syna_world::World};

#[provider]
fn result(_reference: &ProviderRef, id: u32) -> AsyncValue<u32> {
    AsyncValue::Data(id)
}

#[provider]
fn ready(reference: &ProviderRef, id: u32) -> bool {
    matches!(reference.watch(result(id)), AsyncValue::Data(_))
}

#[test]
fn retry_is_local_and_late_completion_cannot_replace_new_data() {
    let mut world = World::default();
    let scope = ProviderScope::default();
    let (initial, subscription) = scope.observe(&mut world, |reference| {
        reference.read(result(2));
        reference.watch(ready(1))
    });
    let subscription = subscription.unwrap();
    assert!(initial);
    world.commit().unwrap();
    scope.invalidate(&mut world, result(2));
    world.commit().unwrap();
    assert!(!subscription.changed(&world));
    let old = scope.begin(&mut world, result(1));
    world.commit().unwrap();
    assert!(subscription.changed(&world));
    assert!(!scope.read(&mut world, ready(1)));
    let new = scope.begin(&mut world, result(1));
    assert!(scope.complete(&mut world, new, Ok(42)));
    assert!(!scope.complete(&mut world, old, Err("stale".into())));
    assert_eq!(scope.read(&mut world, result(1)), AsyncValue::Data(42));
    subscription.dispose(&mut world);
    scope.dispose(&mut world);
    assert_eq!(world.binding_stats().nodes, 0);
}

#[test]
fn same_key_and_generation_in_different_scopes_cannot_cross_publish() {
    let mut world = World::default();
    let left = ProviderScope::default();
    let right = ProviderScope::default();
    let first = left.begin(&mut world, result(1));
    let second = right.begin(&mut world, result(1));
    assert!(!right.complete(&mut world, first, Ok(4)));
    assert!(right.complete(&mut world, second, Ok(5)));
    assert_eq!(left.read(&mut world, result(1)), AsyncValue::Loading);
}

#[provider]
fn number(_reference: &ProviderRef, id: u32) -> u32 {
    id
}

#[provider]
fn total(reference: &ProviderRef) -> u32 {
    reference.watch(number(1)) + reference.watch(number(2))
}

#[test]
fn late_overrides_isolate_descendants_and_removal_restores_parent_edges() {
    let mut world = World::default();
    let root = ProviderScope::default();
    let left = root.child();
    let right = root.child();
    let nested = left.child();
    let observe = |scope: &ProviderScope, world: &mut World| {
        let (value, watch) = scope.observe(world, |reference| reference.watch(total()));
        (value, watch.unwrap())
    };
    let (value, first) = observe(&nested, &mut world);
    let (_, sibling) = observe(&right, &mut world);
    assert_eq!(value, 3);
    world.commit().unwrap();
    left.override_with(&mut world, number(1), 10);
    world.commit().unwrap();
    assert!(first.changed(&world));
    assert!(!sibling.changed(&world));
    let (value, second) = observe(&nested, &mut world);
    first.dispose(&mut world);
    assert_eq!(value, 12);
    root.set(&mut world, number(1), 20);
    world.commit().unwrap();
    assert!(!second.changed(&world));
    assert!(sibling.changed(&world));
    nested.set(&mut world, number(1), 30);
    assert_eq!(left.read(&mut world, total()), 32);
    assert_eq!(right.read(&mut world, total()), 22);
    nested.set(&mut world, number(2), 4);
    assert_eq!(root.read(&mut world, total()), 24);
    left.invalidate(&mut world, number(1));
    assert_eq!(nested.read(&mut world, total()), 5);
    assert!(left.remove_override(&mut world, number(1)));
    assert_eq!(nested.read(&mut world, total()), 24);
    let (_, third) = observe(&nested, &mut world);
    second.dispose(&mut world);
    world.commit().unwrap();
    root.set(&mut world, number(1), 40);
    world.commit().unwrap();
    assert!(third.changed(&world));
    left.dispose(&mut world);
    assert!(!third.changed(&world));
    root.dispose(&mut world);
    assert_eq!(
        (world.binding_stats().nodes, world.binding_stats().edges),
        (0, 0)
    );
}

thread_local! {
    static CREATED:core::cell::Cell<usize>=const{core::cell::Cell::new(0)};
    static RELEASED:core::cell::Cell<usize>=const{core::cell::Cell::new(0)};
}

#[provider]
fn resource(reference: &ProviderRef) -> u32 {
    CREATED.set(CREATED.get() + 1);
    reference.on_dispose(|| RELEASED.set(RELEASED.get() + 1));
    reference.watch(number(1))
}

#[provider]
fn branch(reference: &ProviderRef, weight: u32) -> u32 {
    reference.watch(resource()) * weight
}

#[provider(keep_alive)]
fn durable(_reference: &ProviderRef) -> u32 {
    0
}

#[test]
fn diamond_and_sibling_consumers_share_work_and_dispose_once() {
    CREATED.set(0);
    RELEASED.set(0);
    let mut world = World::default();
    let root = ProviderScope::default();
    let child = root.child();
    let observe = |scope: &ProviderScope, world: &mut World| {
        let (value, watch) = scope.observe(world, |reference| {
            reference.watch(branch(2)) + reference.watch(branch(3))
        });
        (value, watch.unwrap())
    };
    let (value, first) = observe(&child, &mut world);
    assert_eq!(value, 5);
    let (_, second) = observe(&root, &mut world);
    first.dispose(&mut world);
    assert_eq!((CREATED.get(), RELEASED.get()), (1, 0));
    root.set(&mut world, number(1), 2);
    let (value, third) = observe(&root, &mut world);
    assert_eq!(value, 10);
    assert_eq!((CREATED.get(), RELEASED.get()), (2, 1));
    second.dispose(&mut world);
    third.dispose(&mut world);
    assert_eq!(RELEASED.get(), 2);
    assert_eq!(root.entry_count(), 0);
    let (_, subscription) = root.observe(&mut world, |reference| reference.watch(durable()));
    root.set(&mut world, durable(), 42);
    subscription.unwrap().dispose(&mut world);
    assert_eq!(root.read(&mut world, durable()), 42);
    assert_eq!(world.binding_stats().nodes, 0);
}

#[provider]
fn conditional(reference: &ProviderRef) -> u32 {
    let id = reference.watch(number(0));
    reference.watch(number(id + 1))
}

#[test]
fn equal_projection_switches_dependencies_without_rebuilding() {
    let mut world = World::default();
    let root = ProviderScope::default();
    let (_, subscription) = root.observe(&mut world, |reference| {
        reference.select(conditional(), |value| *value > 5)
    });
    let mut watch = subscription.unwrap();
    world.commit().unwrap();
    root.set(&mut world, number(0), 1);
    world.commit().unwrap();
    assert!(!watch.changed(&world));
    assert!(!watch.refresh(&mut world));
    world.commit().unwrap();
    root.set(&mut world, number(1), 10);
    world.commit().unwrap();
    assert!(!watch.refresh(&mut world));
    root.set(&mut world, number(2), 10);
    world.commit().unwrap();
    assert!(watch.refresh(&mut world));
    watch.dispose(&mut world);
    assert_eq!(world.binding_stats().nodes, 0);
}

#[test]
fn pending_work_expires_on_last_unwatch_or_scope_exit() {
    let mut world = World::default();
    let root = ProviderScope::default();
    let child = root.child();
    let (_, watch) = child.observe(&mut world, |reference| reference.watch(result(1)));
    let ticket = child.begin(&mut world, result(1));
    watch.unwrap().dispose(&mut world);
    assert!(ticket.is_cancelled());
    assert!(!child.complete(&mut world, ticket, Ok(8)));
    child.override_with(&mut world, result(1), AsyncValue::Loading);
    let next = child.begin(&mut world, result(1));
    child.dispose(&mut world);
    assert!(next.is_cancelled());
    assert!(!child.complete(&mut world, next, Ok(9)));
    assert_eq!(root.read(&mut world, result(1)), AsyncValue::Data(1));
}

#[test]
#[should_panic(expected = "cyclic provider dependency")]
fn cycles_stop_before_recursing() {
    #[provider]
    fn recursive(reference: &ProviderRef) -> usize {
        reference.watch(recursive())
    }
    ProviderScope::default().read(&mut World::default(), recursive());
}

#[test]
#[ignore = "release workload for family retention and evaluation costs"]
fn profile_provider_families() {
    use std::time::Instant;

    for count in [1_000, 10_000, 100_000] {
        let mut world = World::default();
        let scope = ProviderScope::default();
        let mut mounted = std::collections::VecDeque::new();
        let mut cold = Vec::new();
        let mut warm = Vec::new();
        for index in 0..count {
            let start = Instant::now();
            let (_, subscription) =
                scope.observe(&mut world, |reference| reference.watch(branch(index)));
            cold.push(start.elapsed());
            let start = Instant::now();
            assert_eq!(scope.read(&mut world, branch(index)), index);
            warm.push(start.elapsed());
            mounted.push_back(subscription.unwrap());
            if mounted.len() > 32 {
                mounted.pop_front().unwrap().dispose(&mut world);
            }
        }
        world.commit().unwrap();
        assert_eq!(scope.entry_count(), 34);
        println!(
            "{count} keys: {} retained, {} nodes, {} edges",
            scope.entry_count(),
            world.binding_stats().nodes,
            world.binding_stats().edges
        );
        for (name, mut samples) in [("mount", cold), ("read", warm)] {
            samples.sort_unstable();
            println!(
                "{name} p50 {:?} p95 {:?}",
                samples[samples.len() / 2],
                samples[samples.len() * 95 / 100]
            );
        }
        for watch in mounted {
            watch.dispose(&mut world);
        }
        assert_eq!(scope.entry_count(), 0);
        assert_eq!(world.binding_stats().nodes, 0);
    }
}

#[test]
fn parent_writes_supersede_a_childs_cached_derived_result() {
    let mut world = World::default();
    let root = ProviderScope::default();
    let child = root.child();
    child.override_with(&mut world, number(1), 5);
    let (value, watch) = child.observe(&mut world, |reference| reference.watch(total()));
    assert_eq!(value, 7);
    root.set(&mut world, total(), 90);
    assert_eq!(child.read(&mut world, total()), 90);
    watch.unwrap().dispose(&mut world);
}

#[test]
fn untracked_snapshots_stay_local_without_edges_to_the_source() {
    #[provider]
    fn snapshot(reference: &ProviderRef) -> u32 {
        reference.read(number(1))
    }
    let mut world = World::default();
    let root = ProviderScope::default();
    let child = root.child();
    child.override_with(&mut world, number(1), 10);
    let (local, watch) = child.observe(&mut world, |reference| reference.watch(snapshot()));
    assert_eq!(local, 10);
    assert_eq!(root.read(&mut world, snapshot()), 1);
    world.commit().unwrap();
    child.set(&mut world, number(1), 20);
    world.commit().unwrap();
    assert!(!watch.as_ref().unwrap().changed(&world));
    watch.unwrap().dispose(&mut world);
    child.dispose(&mut world);
    assert_eq!(world.binding_stats().nodes, 0);
}

#[test]
fn unchanged_selection_keeps_the_new_branch_resource_alive() {
    #[provider]
    fn switch(reference: &ProviderRef) -> u32 {
        if reference.watch(number(0)) == 0 {
            1
        } else {
            reference.watch(resource())
        }
    }

    CREATED.set(0);
    RELEASED.set(0);
    let mut world = World::default();
    let scope = ProviderScope::default();
    let (_, subscription) = scope.observe(&mut world, |reference| {
        reference.select(switch(), |value| *value)
    });
    let mut watch = subscription.unwrap();
    world.commit().unwrap();
    scope.set(&mut world, number(0), 1);
    world.commit().unwrap();
    assert!(!watch.changed(&world));
    assert!(!watch.refresh(&mut world));
    assert_eq!(CREATED.get() - RELEASED.get(), 1);
    watch.dispose(&mut world);
    assert_eq!(RELEASED.get(), CREATED.get());
}
