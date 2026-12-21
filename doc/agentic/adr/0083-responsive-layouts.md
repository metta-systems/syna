# ADR 0083 — Responsive runs and pane sizing

Accepted 2026-12-21 for [37.4](../plan/37-native-layouts.md#374--responsive-layouts).

**1A.** Keep [Wrap](../../../crates/syna-layout-wrap/src/lib.rs) and
[OverflowBar](../../../crates/syna-layout-overflow/src/lib.rs) independent under
[ADR 0029](0029-independent-layouts.md). Wrap starts another run when the next
child exceeds the limit. OverflowBar switches the whole group to a column.
Both use logical coordinates and the existing ECS direction policy. Neither
needs per-child configuration, so the placement type is `()`.

Share axes, alignment, loose measurement and run placement in
[syna-layout-common](../../../crates/syna-layout-common/src/lib.rs).
Flex re-exports its existing axis and justification types. Its weighted,
multi-pass measurement remains specific to Flex. Combining the algorithms
would couple consumers to policies they do not use.

**3A.** Exercise the algorithms in App Center through the generic adapter from
[ADR 0082](0082-flutter-native-components.md). Apply the [reader parity rule](0048-markdown-applications.md)
to the resizable pane. F8 toggles the demonstration in every Markdown application.
The [divider policy](../../../examples/markdown-common/src/divider.rs) shares
logical pixel limits and drag offsets. ECS writes placements directly,
Flutter binds positions to a signal, and Syna and Slint declare the pane
and handle in markup. Each reader knows its local width before arrangement.

**2A.** Start with allocated size. [Ui::observe_size](../../../crates/syna-widgets/src/lib.rs)
returns one shared `Signal<Option<Size>>` per entity. It reads as `None` until
arrangement, then reports the parent slot before clipping. Syna retires it
on the UI update following despawn. Keep subscriptions within the owner's
lifetime. Bind descendants of a stable slot so their output cannot feed back
into the size being observed.

Use the existing after-layout hook and permit one follow-up before publishing
input geometry. A newly allocated nested observer can request the next frame.
No callback mutates the ECS during measurement. The [Flutter adapter](../../../crates/syna-flutters/src/tree/responsive.rs)
presents the assigned size as tight bounds and reconciles the selected child
by key. A new description also replaces the callback. A separate measurement
protocol would be required to expose loose and unbounded probes accurately.
Defer that until an application needs to select content during measurement.
