# 0058 — Trait registration on real components

Accepted 2026-12-19 · [Phase 32.2](../plan/32.2-unified-composition.md) · [Component capabilities](../plan/32.4-component-capabilities.md)

**2A.** Implement `ComponentContract::describe` on the component or layout type and build a descriptor. The runtime adapter supplies mounting and updates. Register [Avatar](../../../examples/declarative/src/main.rs) with `component::<Avatar>()` and [Panel](../../../examples/declarative/src/composition.rs) with `layout::<Panel>()`.

A derive that infers the public interface from fields would require redundant storage when a property is computed, held in ECS or consumed during construction. Do not introduce dummy structs to carry attributes. Consider a derive separately only if a real representation naturally declares the same fields. Verify mounting, updates and disposal against the actual component.
