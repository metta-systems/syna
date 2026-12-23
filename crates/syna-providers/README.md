# Syna providers

Use `syna-providers` with a Syna World. Each provider function declares a
typed key. Its arguments identify a family member. A scope and all of its
children belong to one World.

```rust
use syna_providers::{ProviderRef, ProviderScope, provider};
use syna_world::World;

#[provider(keep_alive)]
fn quantity(_reference: &ProviderRef, _product: u32) -> u32 {
    0
}

#[provider]
fn in_cart(reference: &ProviderRef, product: u32) -> bool {
    reference.watch(quantity(product)) > 0
}

let mut world = World::default();
let root = ProviderScope::default();
let preview = root.child();
preview.override_with(&mut world, quantity(42), 1);

let (visible, watch) = preview.observe(&mut world, |reference| {
    reference.select(in_cart(42), |present| *present)
});
let mut watch = watch.unwrap();
assert!(visible);
world.commit().unwrap();

preview.set(&mut world, quantity(42), 2);
world.commit().unwrap();
assert!(!watch.refresh(&mut world));

preview.remove_override(&mut world, quantity(42));
world.commit().unwrap();
assert!(watch.refresh(&mut world));
watch.dispose(&mut world);
root.dispose(&mut world);
```

## Reads and lifetimes

- `read` takes a snapshot without subscribing. Use `watch` to track changes.
  At a consumer boundary, `select` compares the projected value. A projection
  inside a derived provider still records its transitive inputs.
- After committing the World, call `refresh` on each subscription. If it returns
  true, observe again and then dispose the old subscription. This order keeps
  shared resources alive during replacement. Dispose the final subscription on
  unmount. Disposing an entire scope releases its descendants too.
- Transient caches expire when their last listener leaves. A standalone read
  without an observer does not retain a transient result. Use
  `#[provider(keep_alive)]` for durable state and `reference.on_dispose(...)`
  to release resources on cache replacement or eviction.
- `set` writes to the nearest explicit owner, falling back to the root.
  `override_with` establishes a local boundary until `remove_override`.
  `invalidate` resets the owner's value while preserving that boundary.
- For `AsyncValue<T>`, call `begin` and return the request to the same scope
  with `complete`. Check `request.is_cancelled()` to stop obsolete work.
  Completion rejects stale results. The application owns the executor.

## Flutter adapter

Use `syna_flutters::ProviderScope::new(child).override_with(provider, value)`
to initialize overrides at mount. Keep the widget key stable to retain local
state. Use a new key to replace the scope. Events use the nearest mounted scope.
`Tree::frame` handles commits and consumer refresh. For manual integration,
commit the World and call `tree.refresh_consumers(&mut ui)` before layout.

See [App Center](../../examples/app-center/src/screens.rs) for route-local
screenshots and a projected install action. [Scope tests](tests/scope.rs)
exercise the same provider runtime without Flutter.
