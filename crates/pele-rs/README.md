# pele-rs

Native Rust port in progress of [Pele 1.13.0](https://github.com/obsidianmd/pele/tree/3a2f075ee0c3d914f0fad3545fc0f193693975ac).
The crate runs synchronously without a browser, JavaScript runtime, Syna or
third-party runtime dependencies. See [LICENSE](LICENSE) for upstream notices.

```rust
let model = pele_rs::parse("pie showData title Requests\n'Cached': 3\n'New': 1")?;
let image = model.render();
assert!(image.svg.contains("75%"));
# Ok::<(), pele_rs::Error>(())
```

## Current coverage

- `detect_type` recognizes all 33 Pele families. `detect_diagram` also
  returns Mermaid's name, such as `flowchart-v2` for `graph TD`.
- `supports` reports renderer availability. `parse` and `render` currently
  handle `info`, `pie`, `packet`, `kanban`, `journey`, `timeline`, `treeView`,
  `mindmap`, `ishikawa`, `radar`, `treemap`, `quadrantChart`, `xychart`,
  `venn`, `cynefin`, `eventmodeling`, `gitGraph`, `sankey`, `wardley`, `gantt`,
  `sequence`, `architecture`, `railroad`, `c4`, `block`, `flowchart`, `swimlane`,
  `requirement`, `er`, `state`, `class`, `usecase` and `agentflow`.
  Other diagrams return `UnsupportedDiagram`.
- The parser supports titles, accessible descriptions, comments, and a
  subset of block-style front matter including `config.pie.donutHole`,
  `textPosition`, `legendPosition` and packet row options. The limit is 50,000 UTF-16
  units. General YAML and directive configuration remain unported.
- `Model::drawing()` returns backend-independent geometry, text, classes
  and accessibility metadata. Export it with `Drawing::render()` or use
  [syna-mermaid](../syna-mermaid/README.md) to draw into a native scene.
  SVG exposes `--pele-*` color variables. The API remains provisional.
- The new layouts implement common syntax. Exact
  wrapping and placement, responsive fitting, icon packs, rich labels
  and full configuration support remain open.

## Layered diagrams

Flowcharts, swimlanes, requirements, ER, State, Class, Use Case and AgentFlow
diagrams expose a `LayeredGraph`.
Edge endpoints index the node list. A node's `parent` points to its enclosing
group. Swimlanes share ranks across groups. ER nodes include typed attributes,
keys and comments. The renderer leaves callbacks, remote images and edge
animations inactive.

```rust
let model = pele_rs::parse("graph LR; source -->|feeds| sink")?;
let pele_rs::Diagram::Flowchart(graph) = &model.diagram else { unreachable!() };
assert_eq!(graph.nodes[graph.edges[0].target].id, "sink");
assert_eq!(graph.edges[0].label, "feeds");
# Ok::<(), pele_rs::Error>(())
```

## Verification

Run `cargo test -p pele-rs` for standalone checks. To replay Pele's local
documentation examples, point `PELE_DIR` at a checkout.

```sh
PELE_DIR="$HOME/Projects/pele" cargo test -p pele-rs --test compat -- --include-ignored --nocapture
```

The corpus test checks family detection and SVG validity for 522 examples
across all 33 families at the pinned revision. A separate test checks 239
AgentFlow cases for parser acceptance and expected edges. Visual comparison
against Pele is a separate check. See the [port plan](../../doc/agentic/plan/pele.md)
for known differences by family.
