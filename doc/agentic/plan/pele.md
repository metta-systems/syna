# Pele port and Mermaid integration

[ADR 0096](../adr/0096-pele.md) · [Crate and corpus commands](../../../crates/pele-rs/README.md)

All 33 Pele 1.13.0 families have initial SVG and native renderers.
[Native drawing guide](../../../crates/syna-mermaid/README.md).

## Batch 1 results

The two original families and seven batch 1 families use shared drawing
commands. SVG export retains classes and color variables. The native
adapter emits a dedicated Syna scene snapshot with vector layers and
shaped glyphs. The CSS adapter accepts class rules, scoped color variables,
fill, stroke, font size and radius.

- All 522 documentation examples matched their expected family.
  The 53 supported examples produced well-formed SVG and nonempty CPU frames.
- All nine families ran at 1.25× CPU zoom. Offscreen Metal matched CPU
  pixels at two sector interiors at 1.25×. CSS recoloring reused shaped text.
- Focused tests cover field splits, bit order, bounds, card metadata, event
  continuations, actors and each tree's parent selection.
- Open checks include upstream visual and grammar parity, rich text,
  icon resolution, full YAML and theme support, automatic fit, font-driven
  box reflow and GPU coverage beyond pie. Tree and chart layouts currently
  approximate upstream spacing. Nested fishbone causes use variable-length
  stubs. The native snapshot has no Markdown or accessibility adapter yet.

## Batch 2 results

Radar, Treemap, Quadrant, XYChart, Venn and Cynefin share the drawing path.
All 33 new documentation examples passed SVG XML parsing and native CPU
rasterization, bringing the totals to 86 rendered and 522 detected.

- Tests cover radar references and closed curves, nested tile totals and
  area ratios, quadrant coordinate inversion and style precedence, negative
  bars, quoted categories, Venn intersection area and Cynefin transitions.
- Native CSS recoloring retains each element's opacity. Both output paths
  honor custom stroke widths. Pele's radar and Cynefin cubic curves use
  shared sampled paths.
- At 1.25× zoom, one fixture per family passed the offscreen Metal check.
  Summed absolute alpha differences relative to summed CPU alpha were
  5.13% for Radar, 2.29% for Treemap, 0.08% for Quadrant, 0.01% for XYChart,
  4.09% for Venn and 0.18% for Cynefin. The test threshold is 10%.
- Open checks include upstream visual parity, dense label placement, full
  configuration and style syntax, and the complete upstream grammar suite.
  This version limits Venn diagrams to 64 sets and 512 regions. Treemap
  formatting covers the documentation cases and falls back to decimal
  output for other format strings.

## Batch 3 results

The corpus added 123 examples across EventModeling (12), GitGraph (35),
Sankey (8), Wardley (19), Gantt (11) and Sequence (38). All 209 supported
examples produced well-formed SVG and nonempty native CPU frames.
Detection still covers all 522 examples.

- Regression tests cover event resets and forward data references, branch
  order and merge ancestry, proportional ribbon widths, pipeline positions,
  scheduling with custom weekends, sequence activations and invalid cycles.
- At 1.25× zoom, one fixture per family passed the offscreen Metal check.
  Summed absolute alpha differences relative to summed CPU alpha were
  0.29% for EventModeling, 0.37% for GitGraph, 0.01% for Sankey, 0.17% for
  Wardley, 0.08% for Gantt and 0.05% for Sequence. This compares Syna's
  backends. Visual parity with upstream Pele remains unverified.
- Gantt uses UTC and the Unix epoch for an omitted initial date. Date
  formats and tick customization are partial. Sequence stores participant
  links as inert metadata and uses boxes for specialized non-actor types.
  Wardley annotation placement, GitGraph generated IDs and label rotation,
  and Sankey gradients still differ from upstream.

## Batch 4 results

Architecture (6), Railroad (14), C4 (6) and Block (30) add 56 documentation
examples. All 265 supported examples produced well-formed SVG and nonempty
native CPU frames. Detection covers all 522 examples.

- Architecture tests check column alignment, group bounds, service ports
  and bidirectional links. Built-in icons are approximate. External icon
  packs use abbreviated text. Complex alignment and routing can differ
  from Pele.
- Railroad tests compare equivalent constructor, EBNF, ABNF and PEG rules
  and check predicates, repetition bounds and malformed grammar. The port
  bounds nesting at 48 and renders long sequences on one line.
- Block and C4 measure nested groups before placing parents. Tests check
  column spans, child positions, link identity, quoted arguments and style
  overrides. Connectors can cross unrelated elements. C4 shapes and Block
  arrow outlines are approximate. Block ignores stroke dash patterns.
- At 1.25× zoom, representative Metal and CPU frames differed by 0.08% in
  alpha coverage for Architecture and Railroad. The nested C4 and Block
  samples each rounded to 0.00%. Exact visual and grammar parity with
  upstream Pele remains unchecked.

## Batch 5 results

Flowchart (114), Swimlane (13), Requirement (9) and ER (25) add 161
documentation examples. All 426 supported examples produced well-formed SVG
and nonempty CPU frames. Detection covers all 522 examples.

- The four families share a layered layout. It ranks siblings inside each
  group, orders nodes using alternating sweeps and distributes connections
  along box sides. Swimlanes share ranks across lanes. A cycle keeps its
  original arrow direction.
- The 12 diagrams in [the crate guide](../../crates.md) rendered through
  both paths. Tests compare all 93 node and group declarations and 92
  edges against source, including class colors and dotted development links.
- Focused cases check nested directions, collapsed groups, back edges,
  separate ports, long links, lane alignment, reversed requirements,
  ER cardinalities and malformed input. Limits include 2,048 source nodes,
  4,096 edges and 32 nested groups.
- At 1.25× zoom the Metal and CPU samples differed in alpha coverage by
  0.02% for Requirement and 0.01% for ER. Flowchart and Swimlane rounded
  to 0.00%.
- Dense graphs can still have overlapping connectors and labels. The
  router uses box ports and a bounded set of detours. Some modern shapes
  are approximate. Rich labels, icon packs, external images, interactive
  callbacks, edge animation and full upstream grammar and visual parity
  remain outside the verified coverage.

## Batch 6 results

State (22), Class (38), Use Case (24) and AgentFlow (12) added 96
documentation examples. All 522 examples matched their expected family,
produced well-formed SVG and passed native CPU rendering checks.

- Seven regression tests cover concurrent state regions, class members,
  namespaces, multiplicities, use case boundaries, JSON row order,
  AgentFlow connectors, collapsed links and malformed input.
- The separate AgentFlow reference suite accepted 175 valid cases and
  rejected 64 invalid cases. Edge counts, endpoints, labels and semantics
  matched the supplied expectations.
- At 1.25× zoom the Metal and CPU samples differed in alpha coverage by
  0.01% for Use Case. The other three samples rounded to 0.00%.
- Note placement, concurrent region boundaries and dense connector routing
  can differ from Pele. Actor variants share a stick figure. AgentFlow
  properties use strings and connector metadata stays inert. Full grammar
  coverage and visual parity with upstream remain unverified.

## Shared rendering milestone

1. Move geometry and label placement out of the two SVG emitters. Keep
   ordered drawing operations, semantic classes, object IDs, text and
   accessibility metadata independent of both output targets.
2. Export SVG from those operations. Preserve Pele's CSS hooks and default
   values so standalone exports remain themeable. Escape text and attributes.
3. Draw the same geometry directly in Syna through `syna-mermaid`. Use
   retained paths, fills, strokes and shaped glyphs. Keep SVG parsing and
   rasterization out of this path. Preserve the standalone Rust library.
4. Extend `syna-style-css` to handle diagram styles. Its current color
   tokens are fixed and it lacks fill and stroke declarations. Cover
   `--pele-*` defaults and overrides, series colors, fonts, radius, class
   selectors and element styles. Keep unknown declarations diagnostic.
5. **Check** compare SVG and native bounds, arcs, label baselines, paint
   order and accessibility text. Exercise light and dark themes, a custom
   series color and two independently styled diagrams. Verify recoloring
   avoids layout and font changes remeasure labels. Check CPU and GPU output
   at fractional zoom. Keep all existing CSS adapter tests passing.

## Family batches

Port simpler families first. Later batches contain fewer families because
they require larger parsers and shared graph layout algorithms. Each name
below is the exact detector family returned by the library.

| Batch | Families | Main work |
|---|---|---|
| 1 | `packet`, `kanban`, `journey`, `timeline`, `treeView`, `mindmap`, `ishikawa` | Rows, cards, branches and labels |
| 2 | `radar`, `treemap`, `quadrantChart`, `xychart`, `venn`, `cynefin` | Scales, regions, axes and legends |
| 3 | `eventmodeling`, `gitGraph`, `sankey`, `wardley`, `gantt`, `sequence` | Lanes, weighted links, time and events |
| 4 | `architecture`, `railroad`, `c4`, `block` | Specialized placement, grouping and routing |
| 5 | `flowchart`, `swimlane`, `requirement`, `er` | Port layered and compound layout, ports and edge labels |
| 6 | `state`, `class`, `usecase`, `agentflow` | Nested graphs, compartments and complex relationships |

**Check each batch** against the matching local Pele documentation and
compatibility fixtures. Test malformed input, limits, model semantics and
both outputs. Track any skipped cases and visual differences. Include
the repository dependency diagrams in the flowchart checks.

## Markdown integration

`syna-markdown` identifies fenced blocks whose first language token is
`mermaid`, ignoring case. The shared view parses diagrams during row measurement
and caches drawings and failures by row key. Editing uses the code projection
for every diagram. The active block reveals the original delimiters.
Invalid diagrams stay visible as code. Switching modes reparses Markdown
when the document contains diagrams.

`syna_mermaid::Embedded` keeps ordered vector layers and positioned text
inside a dedicated container. The view fits diagrams to the content width,
maps theme colors to Pele CSS variables and uses the accessible title
and description, falling back to the title or source. Selection retains
source offsets. Wide diagrams can still have small labels on narrow screens.

The shared reader check edits a flowchart label and verifies that native
layers disappear and return across mode changes. The component tests cover
resize, theme switching, unchanged frames, accessibility metadata, a
language-only change and malformed input. Light and dark CPU previews of the
sample exposed a gap between split connectors and the decision diamond.
The router now projects those endpoints onto the sloped outline.

Run `cargo test -p syna-markdown-view --test mermaid retained_frames -- --ignored --nocapture`
for initial layout and 1,000 retained UI updates including extraction.
The test excludes rasterization, presentation and initial Markdown parsing.
Across five debug runs of the two-node fixture, median first-frame time was
4.38 ms and the median of the retained-frame means was 68 µs. No unchanged
frame emitted a scene transaction. All nine readers passed the shared edit
check. Native screen-reader speech and large-diagram performance remain
unverified.
