# Phase 3 — Property descriptors and tracked mutation

[Plan](README.md) · [Ordered forest](02-ordered-forest.md) · [Property research](../property-system.md)

**Goal** — Change a container’s font size while preserving a label’s local override and reporting exactly which values changed.

## Implementation steps

1. Implement typed field descriptors in `property/descriptor`. Start with size and colour on one text style component. Describe validation, equality, defaults, inheritance and affected passes for each field.
2. Register descriptors in `property/registry`. Address instances by live entity and property ID. Keep local IDs out of persisted data and IPC. Exercise registration with a custom tooltip component.
3. Write a precedence table for `property/resolution` covering theme, inheritance, local value, explicit reset and absent component. Reserve a place for a phase 5 binding. Track both the effective value and its source.
4. Route field writes, whole-component edits, insertion and removal through tracked access. Compare old and new effective values. Separate availability and source changes from changes that require visual work.
5. Recompute inherited values after ancestor edits and reparenting. Stop at an override only where descendants cannot depend on the old source. Emit a change list that phase 4 can turn into queued work.

## Resolution rules

[ADR 0007](../adr/0007-typed-properties.md) records the decision. Use `World::set`, `clear`, `reset` and `edit` for tracked mutations. Read the value and source with `resolve`. Consume field transitions with `drain_property_changes`.

Resolve each field independently. A local colour can coexist with an inherited size. The first matching row wins.

| Condition | Effective value | Source to report |
| --- | --- | --- |
| Local literal or successful binding (phase 5) | Local result | Local field or binding |
| Explicit reset | Theme value, falling back to descriptor default | Reset and selected default |
| Inheritable field with an ancestor override or reset | Nearest such value along the logical parent chain | Ancestor and its source |
| No applicable override | Theme value, then descriptor default | Theme or descriptor |

An absent style component passes inheritance through. An absent optional component such as a tooltip makes its metadata unavailable. Clearing a local value or reset restores ordinary resolution.

### Counter walkthrough

With theme size 14, toolbar size 18 and sidebar size 16, use the following sequence as a reference for the headless example.

| Action | Label size | Expected work |
| --- | ---: | --- |
| Attach label to toolbar | 18 | Resolve inherited size |
| Write local size 18 | 18 | Report source change only |
| Change toolbar size to 20 | 18 | No label update |
| Move label to sidebar | 18 | Preserve override during structural invalidation |
| Clear local size | 16 | Shape, measure and paint |
| Reset size | 14 | Shape, measure and paint |
| Clear reset | 16 | Resume inheritance |
| Write NaN | 16 | Reject the write and preserve the source |

## Acceptance and measurements

- [x] Compare resolution and notifications against fresh ancestor walks over 200 edits.
- [x] Verify field-specific work, equal writes, custom equality and atomic rejection of invalid edits.
- [x] Observe tooltip insertion and removal without scheduling paint. Check equal values from different sources.
- [x] Measure inherited theme changes at five override densities.

## Host results

Run `cargo test -p syna-core --test properties` for the [acceptance checks](../../../crates/syna-core/tests/properties.rs). Run `cargo bench -p syna-core --bench properties` for the [theme benchmark](../../../crates/syna-core/benches/properties.rs). The [initial CSV](03-properties-host.csv) records seven-sample medians on macOS arm64 with Rust 1.100.0 in the optimised bench profile.

Each group has nine children. The theme alternates between sizes 15 and 16 while selected groups retain size 18. Counts below include the root and 100,000 descendants.

| Groups with overrides | Propagation visits | Changed values | Median time |
| ---: | ---: | ---: | ---: |
| 0% | 100,001 | 100,001 | 2.165 ms |
| 10% | 91,001 | 90,001 | 2.720 ms |
| 50% | 55,001 | 50,001 | 1.693 ms |
| 90% | 19,001 | 10,001 | 0.652 ms |
| 100% | 10,001 | 1 | 0.373 ms |

Propagation stops at each override. Timing also includes a separate scan of stored styles for explicit resets, which can depend on the theme even inside an overridden branch. Visit counts exclude that scan. The 10% case took longer than the case with no style components despite fewer visits. These figures cover resolution and event creation only. Layout and painting come later.
