# 0057 — Portable contract metadata

Accepted 2026-12-19 · [Phase 32.2](../plan/32.2-unified-composition.md) · [Component ownership](0052-component-contracts.md)

**1A.** Use [syna-contracts](../../../crates/syna-contracts/src/lib.rs) for typed metadata. This dependency-free `no_std` crate uses `alloc`. Widgets and layouts can describe their interfaces without depending on the parser, renderer or declarative runtime. The umbrella crate re-exports it as `syna::contracts`.

Putting metadata in the runtime would create a Cargo cycle through the controls it mounts. Putting it in the syntax crate would couple independent adapters to a markup language. A separate adapter crate per component adds packaging work. Check that the contract crate builds independently and that a layout outside the compiler can register its own slot rules.
