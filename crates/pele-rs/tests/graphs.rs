use {
    pele_rs::{
        Diagram, ErrorKind, Marker,
        drawing::{Drawing, Geometry},
        parse,
    },
    roxmltree::Document,
};

fn bounds(drawing: &Drawing, id: &str) -> [f64; 4] {
    let element = drawing
        .elements
        .iter()
        .find(|element| element.id == id)
        .unwrap();
    let Geometry::Rect { width, height, .. } = element.geometry else {
        panic!("expected box {id}")
    };
    [element.x, element.y, width, height]
}

#[test]
fn repository_charts_preserve_dependencies_groups_and_class_colors() {
    let mut diagrams = 0;
    for fence in include_str!("../../../doc/crates.md")
        .split("```mermaid")
        .skip(1)
    {
        let source = fence.split_once("```").unwrap().0;
        let model = parse(source).unwrap();
        let Diagram::Flowchart(graph) = &model.diagram else {
            panic!()
        };
        let output = model.render();
        let svg = Document::parse(&output.svg).unwrap();
        let mut edges = 0;
        let mut nodes = 0;
        for line in source.lines().map(str::trim) {
            if let Some((id, _)) = line.trim_start_matches("subgraph ").split_once("[\"") {
                let node = graph.nodes.iter().find(|node| node.id == id).unwrap();
                assert!(
                    svg.descendants()
                        .any(|tag| tag.attribute("data-id") == Some(id)),
                    "{id}"
                );
                if line.ends_with(":::local") {
                    assert_eq!(node.style.fill.unwrap().rgba, 0xe0f2feff);
                }
                if line.ends_with(":::reference") {
                    assert_eq!(node.style.fill.unwrap().rgba, 0xf8fafcff);
                }
                nodes += 1;
            }
            if line.contains("-->") || line.contains(".->") {
                let mut words = line.split_whitespace();
                let edge = &graph.edges[edges];
                assert_eq!(graph.nodes[edge.source].id, words.next().unwrap());
                assert_eq!(graph.nodes[edge.target].id, words.next_back().unwrap());
                assert_eq!(edge.dashed, line.contains(".->"));
                assert_eq!(edge.label, if line.contains(" dev ") { "dev" } else { "" });
                edges += 1;
            }
        }
        assert_eq!((nodes, edges), (graph.nodes.len(), graph.edges.len()));
        diagrams += 1;
    }
    assert_eq!(diagrams, 12);
}

#[test]
fn nested_direction_and_collapsed_group_keep_external_connections() {
    let model = parse(
        "flowchart LR\nsubgraph G [Group]\ndirection BT\na --> b\nend\nstart --> G --> finish",
    )
    .unwrap();
    let drawing = model.drawing();
    let [left, top, width, height] = bounds(&drawing, "G");
    let [x, y, child_width, child_height] = bounds(&drawing, "a");
    assert!(
        x > left && y > top && x + child_width < left + width && y + child_height < top + height
    );
    assert!(bounds(&drawing, "b")[1] < y);
    assert!(bounds(&drawing, "start")[0] < left && bounds(&drawing, "finish")[0] > left + width);
    let collapsed = parse(
        "flowchart LR\nstart --> G\nsubgraph G\na --> b\nend\nG --> finish\nG@{view: collapsed}",
    )
    .unwrap()
    .drawing();
    assert!(
        !collapsed
            .elements
            .iter()
            .any(|element| matches!(element.id.as_str(), "a" | "b"))
    );
    assert_eq!(
        collapsed
            .elements
            .iter()
            .filter(|element| element.class == "pele-arrow")
            .count(),
        2
    );
}

#[test]
fn flowchart_expands_fanout_preserves_back_edges_and_escapes_text() {
    let model = parse(
        r##"graph TD
a & b -->|ok| c & d
c e1@-. retry .-> a
e1@{ curve: linear }
d--oc
c --> c
a["#quot;#9829; <script>"]:::green
classDef green fill:#abc
click a call callback() "tip""##,
    )
    .unwrap();
    let Diagram::Flowchart(graph) = &model.diagram else {
        panic!()
    };
    assert_eq!(graph.edges.len(), 7);
    assert!(graph.edges[..4].iter().all(|edge| edge.label == "ok"));
    assert_eq!(graph.edges[4].properties["curve"], "linear");
    assert!(graph.edges[4].dashed);
    assert_eq!(graph.edges[5].markers[1], Marker::Circle);
    let svg = model.render().svg;
    assert!(svg.contains("♥") && svg.contains("&lt;script&gt;"));
    assert!(!svg.contains("callback"));
    assert_eq!(model.drawing(), model.drawing());
}

#[test]
fn lanes_share_ranks_and_loose_nodes_have_an_unnamed_lane() {
    let model=parse("swimlane-beta LR\nsubgraph Buyer\na\nb\nend\nsubgraph Seller\nc\nend\na --> b & c\nc --> d").unwrap();
    let Diagram::Swimlane(graph) = &model.diagram else {
        panic!()
    };
    let loose = graph.nodes.iter().find(|node| node.id == "d").unwrap();
    assert!(graph.nodes[loose.parent.unwrap()].label.is_empty());
    let drawing = model.drawing();
    let buyer = bounds(&drawing, "Buyer");
    let seller = bounds(&drawing, "Seller");
    assert_eq!(buyer[2], seller[2]);
    assert!(seller[1] >= buyer[1] + buyer[3]);
    assert_eq!(bounds(&drawing, "b")[0], bounds(&drawing, "c")[0]);
    assert!(bounds(&drawing, "d")[0] > bounds(&drawing, "c")[0]);
}

#[test]
fn requirement_reverse_reference_and_containment_keep_their_semantics() {
    let model = parse(
        r#"requirementDiagram
r <- verifies - suite
requirement r {
id: 1.2
risk: high
}
element suite {
type: test
docRef: specs/a
}
r - contains -> suite"#,
    )
    .unwrap();
    let Diagram::Requirement(graph) = model.diagram else {
        panic!()
    };
    assert_eq!(graph.nodes[0].properties["id"], "1.2");
    assert_eq!(graph.nodes[1].properties["docref"], "specs/a");
    assert_eq!((graph.edges[0].source, graph.edges[0].target), (1, 0));
    assert!(graph.edges[0].dashed);
    assert_eq!(graph.edges[1].markers, [Marker::Parent, Marker::None]);
}

#[test]
fn er_words_and_symbols_agree_and_preserve_attributes() {
    let model = parse(
        r#"erDiagram
p["Person"] {
string? name UK "Display name"
int id PK, FK
}
p ||--o{ CAR : owns
p only one to zero or more CAR : owns
CAR many(0) optionally to 0+ DRIVER : allows"#,
    )
    .unwrap();
    let Diagram::Er(graph) = &model.diagram else {
        panic!()
    };
    assert_eq!(graph.edges[0], graph.edges[1]);
    assert_eq!(
        graph.edges[0].markers,
        [Marker::OnlyOne, Marker::ZeroOrMore]
    );
    assert!(graph.edges[2].dashed);
    assert_eq!(graph.nodes[0].label, "Person");
    assert_eq!(graph.nodes[0].attributes[1].keys, ["PK", "FK"]);
    assert_eq!(graph.nodes[0].attributes[0].comment, "Display name");
    assert!(model.render().svg.contains("string?"));
}

#[test]
fn rejects_broken_graphs_and_excessive_expansion() {
    for source in [
        "graph LR\nA -->",
        "flowchart TD\na -->|open b",
        "swimlane-beta\nsubgraph A\na",
        "erDiagram\nA ||--??? B : x",
        "requirementDiagram\na - contains -> missing",
        "requirementDiagram\nrequirement r {\nrisk: unknown\n}",
    ] {
        assert!(parse(source).is_err(), "{source}");
    }
    let names = (0..65)
        .map(|index| format!("node{index}"))
        .collect::<Vec<_>>()
        .join(" & ");
    assert_eq!(
        parse(&format!("graph LR\n{names} --> {names}"))
            .unwrap_err()
            .kind,
        ErrorKind::Limit
    );
}

#[test]
fn routes_long_links_around_intermediate_ranks_and_separates_ports() {
    let drawing = parse("graph LR; a --> b --> c; a skip@--> c;")
        .unwrap()
        .drawing();
    let [left, top, width, height] = bounds(&drawing, "b");
    let path = drawing
        .elements
        .iter()
        .find(|element| element.id == "skip")
        .unwrap();
    let Geometry::Path { points, .. } = &path.geometry else {
        panic!()
    };
    for pair in points.windows(2) {
        let [start, end] = [pair[0], pair[1]];
        assert!(start[0] == end[0] || start[1] == end[1]);
        assert!(
            start[0].max(end[0]) + path.x <= left
                || start[0].min(end[0]) + path.x >= left + width
                || start[1].max(end[1]) + path.y <= top
                || start[1].min(end[1]) + path.y >= top + height
        );
    }
    let [_, origin, _, height] = bounds(&drawing, "a");
    assert_ne!(points[0][1] + path.y, origin + height / 2.);
}

#[test]
fn double_ended_arrows_preserve_both_markers_and_stroke() {
    for (syntax, marker) in [
        ("o--o", Marker::Circle),
        ("x==x", Marker::Cross),
        ("<-.->", Marker::Arrow),
    ] {
        let Diagram::Flowchart(graph) = parse(&format!("graph LR\nA {syntax} B")).unwrap().diagram
        else {
            panic!()
        };
        assert_eq!(graph.edges[0].markers, [marker; 2]);
        assert_eq!(graph.edges[0].dashed, syntax.contains('.'));
        assert_eq!(
            graph.edges[0].style.stroke_width,
            syntax.contains('=').then_some(3.)
        );
    }
}
