use syna_riverpod::*;
use syna_world::World;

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
    let mut scope = ProviderScope::default();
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
    let mut left = ProviderScope::default();
    let mut right = ProviderScope::default();
    let first = left.begin(&mut world, result(1));
    let second = right.begin(&mut world, result(1));
    assert!(!right.complete(&mut world, first, Ok(4)));
    assert!(right.complete(&mut world, second, Ok(5)));
    assert_eq!(left.read(&mut world, result(1)), AsyncValue::Loading);
}
