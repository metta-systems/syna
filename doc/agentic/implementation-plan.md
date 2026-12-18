# Host implementation plan

Continue with [phase 29](#29-resource-optimization). Use one [Markdown viewer and editor](adr/0025-markdown-demo.md) to exercise the toolkit across phases. Keep the counter and chat timeline as regression fixtures. [Completed milestones and measurements](plan/README.md) remain available separately.

## Working agreement

- Before each phase, write focused steps in [plan/](plan/README.md). Agree on unresolved public APIs, crate boundaries and policies with the user and record decisions in [ADRs](adr/README.md).
- Keep UI mechanisms portable. Prefer `core` and `alloc` where sufficient. Keep platform services in host adapters. [Vesper integration](future-plan.md) remains deferred.
- Follow the [validation procedure](plan/README.md#validation-across-phases). Compare incremental results with full rebuilds, test CPU and GPU rendering at multiple scales and preserve keyboard and accessibility behavior.
- Target 120 Hz (8.33 ms per frame). Report UI, GPU completion and presentation separately where measurable. Collect startup, memory and binary size baselines before adding new dependencies.

## 20. Rich painting

Completed under [ADR 0026](adr/0026-rich-painting.md). See the [fixture and measurements](plan/20-rich-painting.md#results).

Extend retained scene operations with rounded rectangles, borders, gradients, shadows, vector paths and shaped clips. Account for stroke and shadow extents in damage, culling and removal. Exercise bounded staging and recovery with large paths.

**Check** a document fixture with code panels, quote bars and clipped illustrations. Compare incremental and full redraws on both renderers after changing and removing each effect.

## 21. Transforms and compositing

Completed under [ADR 0027](adr/0027-transforms-and-compositing.md). See the [fixture and measurements](plan/21-transforms-and-compositing.md#verification).

Compose affine transforms through the hierarchy. Apply opacity to a group as a whole. Share transformed geometry across clipping, hit testing, caret placement and accessibility. Define behavior for singular transforms.

**Check** overlapping translucent children and a rotated, scaled illustration. Verify old and new damage, pointer targeting and accessible bounds after scrolling.

## 22. Layout containers

Completed under [ADR 0028](adr/0028-markdown-model.md) and [ADR 0029](adr/0029-independent-layouts.md). See the [reader and measurements](plan/22-layout-containers.md#verification).

Add grid, stack, absolute positioning and intrinsic sizing. Use these to compose a document outline, reading column and floating controls. Lay out a read-only Markdown fixture with headings, paragraphs, lists, links and fenced code. Track source ranges for later editing.

**Check** narrow and wide windows, long unbroken lines, nested lists and content changes. Compare incremental layout with a fresh layout and preserve the visible reading position.

## 23. Custom components

Completed under [ADR 0030](adr/0030-markdown-view.md). See the [editor walkthrough and performance limits](plan/23-custom-components.md#host-walkthrough).

Define how applications compose reusable components, own state, route commands and release bindings. Build the Markdown component using public APIs. Support styled inline spans, selectable text and keyboard-accessible links in view mode.

Add a Typora-like edit mode in the same document. Reveal syntax around the active edit, render surrounding content and map selections back to Markdown source. Reuse editor commands with document bindings. Handle edits that change block boundaries or affect distant references.

**Check** switching modes without edits preserves source bytes. Test cross-block selection, undo/redo, IME, focus, scroll anchoring and teardown. Compare edited output with a fresh parse.

## 24. Styling and themes

Completed under [ADR 0031](adr/0031-styling-and-themes.md). See the [host walkthrough and scaling limits](plan/24-styling-and-themes.md#host-walkthrough).

Introduce inherited style values, design tokens and interaction states. Define precedence with local overrides. Use document typography, code colors, focus indicators and selection colors as fixtures.

**Check** live theme changes preserve the draft and selection. Paint-only changes should skip layout. Font changes must remeasure affected text.

## 25. Declarative animations

Completed under [ADR 0032](adr/0032-declarative-motion.md). See the [walkthrough and frame pacing results](plan/25-declarative-animations.md#host-walkthrough).

Describe transitions, sequences, parallel tracks and easing. Define interruption and cancellation. Revisit displayed versus committed hit testing before moving sampling off the UI thread.

**Check** animate the outline and editing controls, reverse a transition midway, remove its owner and verify reduced motion and return to idle.

## 26. Developer tools

Completed with [26.1 diagnostics and measurements](plan/26.1-inspection.md) under [ADR 0033](adr/0033-inspection.md). See the [inspector walkthrough and profiling results](plan/26-developer-tools.md#host-walkthrough).

Inspect live entities, effective properties, dependency edges and layout bounds. Trace a keystroke from document mutation through invalidation to the painted region.

**Check** explain why a paragraph reflowed, detect stale subscriptions after unmounting and measure inspection overhead when disabled.

## 27. Framework accessibility

[Implementation and host measurements](plan/27-accessibility.md#host-results) · [ADR 0035](adr/0035-accessibility.md)

Implemented in Syna. Both examples compose ECS semantics and provider subtrees through `syna-a11y` and use the optional `syna-a11y-accesskit` backend. Native table checks passed. VoiceOver speech remains unverified.

**Check** two Markdown views in one window expose independent content, focus targets and actions without application-specific tree construction. Verify native table navigation and inspect the shared tree.

## 28. Localization

[Approaches and extraction results](localization-research.md) · [Implementation and host results](plan/28-localization.md#host-results) · [API and catalog guide](../../crates/syna-l10n/README.md)

Add translated interface strings, locale-sensitive formatting and right-to-left layout. Test mixed-direction documents, font fallback and missing-glyph diagnostics. Evaluate color emoji separately from monochrome coverage.

**Check** switch locale while editing. Verify reading order, caret navigation, link targeting, accessible names and unchanged Markdown source.

## 29. Resource optimization

Investigate the [large-document typing and memory costs](plan/27-accessibility.md#host-results) with accessibility enabled and disabled. Profile allocation churn, peak memory, retained caches, startup time and release binary size. Compare the counter, chat and large Markdown documents against earlier baselines. Optimize measured bottlenecks and record trade-offs.

**Check** replay typing, scrolling, mode switches and repeated open/close cycles. Report p50/p95/p99 times, memory after teardown, package size and remaining budget misses on the same host and build profile.
