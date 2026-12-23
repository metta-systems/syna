use {
    pele_rs::{Diagram, ErrorKind, detect_diagram, detect_type, parse, render, supports},
    roxmltree::Document,
    std::{env, fs, path::PathBuf},
};

#[test]
fn distinguishes_mermaid_aliases_and_boundaries() {
    for (source, family, mermaid) in [
        ("graph TD", "flowchart", "flowchart-v2"),
        ("flowchart-elk LR", "flowchart", "flowchart-elk"),
        ("C4Deployment", "c4", "c4"),
        ("RAILROAD-PEG-beta", "railroad", "railroadPeg"),
        ("cynefin-beta:", "cynefin", "cynefin"),
        ("Ishikawa-beta", "ishikawa", "ishikawa"),
    ] {
        let detected = detect_diagram(source).unwrap();
        assert_eq!(
            (detected.diagram_type, detected.mermaid_type),
            (family, mermaid)
        );
    }
    for source in [
        "agentflow-beta2",
        "swimlane-beta_",
        "usecase-beta:",
        "cynefin-betaX",
        "ishikawax",
        "PIE",
        "",
    ] {
        assert_eq!(detect_type(source), None);
    }
    assert!(!supports("not-a-diagram"));
    assert_eq!(
        render("not-a-diagram").unwrap_err().kind,
        ErrorKind::UnsupportedDiagram
    );
}

#[test]
fn preserves_source_lines_and_metadata() {
    let source = "  ---\r\n  title: 'Version'\r\n  ---\r\n%% comment\r%%{init: {}}%%\ninfo\nshowInfo\naccTitle: A & B\naccDescr {\n first\n second\n}";
    let rendered = render(source).unwrap();
    let document = Document::parse(&rendered.svg).unwrap();
    let text = |tag| {
        document
            .descendants()
            .find(|node| node.has_tag_name(tag))
            .unwrap()
            .text()
            .unwrap()
    };
    assert_eq!(text("title"), "A & B");
    assert_eq!(text("desc"), "first\nsecond");
    assert_eq!(text("text"), "Version");
    assert_eq!(parse(&format!("{source}\nbad")).unwrap_err().line, 13);
}

#[test]
fn duplicate_sections_keep_first_value_but_validate_all_values() {
    let source = "pie showData title Totals\n'A' : 1 %% comment\n'B': 3.0\n'A': 2";
    let model = parse(source).unwrap();
    let Diagram::Pie {
        sections,
        show_data,
    } = &model.diagram
    else {
        panic!()
    };
    assert!(show_data);
    assert_eq!(sections.len(), 2);
    assert_eq!(sections[0].value, 1.);
    let rendered = model.render();
    assert_eq!(rendered, render(source).unwrap());
    assert!(rendered.svg.contains("A [1]"));
    assert!(rendered.svg.contains("75%"));
    assert_eq!(
        parse(&format!("{source}\n'A': -1")).unwrap_err().kind,
        ErrorKind::Semantic
    );
    for invalid in ["+1", "1e2", "01", "2.", "NaN", ".1", "1.2.3"] {
        assert_eq!(
            parse(&format!("pie\n'a':{invalid}")).unwrap_err().kind,
            ErrorKind::Syntax
        );
    }
}

#[test]
fn escapes_labels_and_draws_a_complete_ring() {
    let rendered =
        render("---\nconfig:\n  pie:\n    donutHole: 0.5\n---\npie\n'<script> & \"%%': 1").unwrap();
    let document = Document::parse(&rendered.svg).unwrap();
    assert!(
        !document
            .descendants()
            .any(|node| node.has_tag_name("script"))
    );
    let path = document
        .descendants()
        .find(|node| node.has_tag_name("path"))
        .unwrap();
    assert_eq!(path.attribute("data-id"), Some("<script> & \"%%"));
    assert_eq!(path.attribute("d").unwrap().matches("A60,60").count(), 2);
    assert!(render("pie\n'none': 0").unwrap().svg.contains("<circle"));
}

#[test]
fn source_limit_counts_utf16_units() {
    assert_eq!(
        parse(&"🦀".repeat(25_001)).unwrap_err().kind,
        ErrorKind::Limit
    );
}

#[test]
#[ignore = "requires PELE_DIR pointing at an upstream Pele checkout"]
fn upstream_docs() {
    let corpus = PathBuf::from(env::var_os("PELE_DIR").unwrap()).join("tests/corpus");
    let mut families = 0;
    let mut detected = 0;
    let mut rendered = 0;
    for entry in fs::read_dir(corpus).unwrap() {
        let path = entry.unwrap().path();
        let Some(name) = path
            .file_name()
            .unwrap()
            .to_str()
            .unwrap()
            .strip_suffix("-docs.json")
        else {
            continue;
        };
        let family = match name {
            "git" => "gitGraph",
            "quadrant" => "quadrantChart",
            "treeview" => "treeView",
            other => other,
        };
        let examples: Vec<String> = serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
        families += 1;
        for source in examples {
            assert_eq!(detect_type(&source), Some(family), "{source}");
            detected += 1;
            if supports(&source) {
                let output =
                    render(&source).unwrap_or_else(|error| panic!("{family}: {error}\n{source}"));
                Document::parse(&output.svg).unwrap();
                rendered += 1;
            }
        }
    }
    assert_eq!(families, 33);
    assert_eq!(rendered, 522);
    eprintln!("{detected} detected, {rendered} rendered");
}

#[test]
fn packet_contiguity_row_splitting_and_bit_order() {
    let source = "---\nconfig:\n  packet:\n    bitsPerRow: 8\n    bitOrder: descending\n---\npacket-beta\n+4: \"A\"\n4-11: \"B\"";
    let model = parse(source).unwrap();
    let Diagram::Packet(packet) = &model.diagram else {
        panic!()
    };
    assert_eq!(packet.bits_per_row, 8);
    assert_eq!(packet.fields[1].end, 11);
    let drawing = model.drawing();
    let fields: Vec<_> = drawing
        .elements
        .iter()
        .filter(|element| element.class == "pele-packet-fields")
        .collect();
    assert_eq!(fields.len(), 3);
    assert!(fields[0].x > fields[1].x);
    assert!(fields[2].y > fields[1].y);
    for range in ["+0", "1-2", "0-3: \"A\"\n4-2"] {
        assert_eq!(
            parse(&format!("packet\n{range}: \"B\"")).unwrap_err().kind,
            ErrorKind::Semantic
        );
    }
    assert_eq!(
        parse("packet\n0-4294967295: \"large\"").unwrap_err().kind,
        ErrorKind::Limit
    );
}

#[test]
fn sections_continuations_and_actor_lists() {
    let model = parse("timeline TD\nsection S\n2001 : first : second\n : third").unwrap();
    let Diagram::Timeline { vertical, periods } = model.diagram else {
        panic!()
    };
    assert!(vertical);
    assert_eq!(periods[0].events, ["first", "second", "third"]);
    assert_eq!(periods[0].section, "S");
    assert_eq!(parse("timeline\n : missing").unwrap_err().line, 2);
    let model = parse("journey\nsection Morning\nTea: 5: Cat, Me").unwrap();
    let Diagram::Journey(tasks) = model.diagram else {
        panic!()
    };
    assert_eq!(tasks[0].actors, ["Cat", "Me"]);
    assert_eq!(tasks[0].score, 5.);
    assert_eq!(tasks[0].section, "Morning");
}

#[test]
fn kanban_preserves_card_identity_and_metadata() {
    let model = parse(
        "kanban\na[Next]\n  b[Check]@{assigned: 'Ada', priority: High, ticket: TASK-3}\nc[Done]",
    )
    .unwrap();
    let Diagram::Kanban(columns) = model.diagram else {
        panic!()
    };
    assert_eq!(columns.len(), 2);
    let card = &columns[0].cards[0];
    assert_eq!(card.id, "b");
    assert_eq!(card.assigned, "Ada");
    assert_eq!(card.ticket, "TASK-3");
    assert_eq!(card.priority, "High");
}

#[test]
fn hierarchy_uses_each_familys_root_rules() {
    let Diagram::TreeView(nodes) =
        parse("treeView-beta\n├── src/\n│   └── lib.rs :::highlight ## entry\n└── README")
            .unwrap()
            .diagram
    else {
        panic!()
    };
    assert_eq!(nodes[1].parent, Some(0));
    assert_eq!(nodes[1].description, "entry");
    assert_eq!(nodes[1].class, "highlight");
    assert_eq!(nodes[2].parent, None);
    let Diagram::Mindmap(nodes) = parse("mindmap\nRoot\n    A\n        B\n      C")
        .unwrap()
        .diagram
    else {
        panic!()
    };
    assert_eq!(nodes[3].parent, Some(1));
    assert_eq!(
        parse("mindmap\nRoot\nOther").unwrap_err().kind,
        ErrorKind::Semantic
    );
    let Diagram::Ishikawa(nodes) = parse("ishikawa-beta\n  Effect\nCause\n  Why\nOther")
        .unwrap()
        .diagram
    else {
        panic!()
    };
    assert_eq!(nodes[2].parent, Some(1));
    assert_eq!(nodes[3].parent, Some(0));
}

#[test]
#[ignore = "requires PELE_DIR pointing at an upstream Pele checkout"]
fn upstream_agentflow_reference() {
    let path = PathBuf::from(env::var_os("PELE_DIR").unwrap())
        .join("tests/corpus/agentflow-reference.json");
    let fixtures: Vec<serde_json::Value> =
        serde_json::from_slice(&fs::read(path).unwrap()).unwrap();
    let mut accepted = 0;
    let mut rejected = 0;
    for (index, fixture) in fixtures.iter().enumerate() {
        let source = fixture["src"].as_str().unwrap();
        match (parse(source), fixture.get("model")) {
            (Ok(model), Some(reference)) => {
                let Diagram::AgentFlow(graph) = &model.diagram else {
                    panic!()
                };
                let edges = reference["edges"].as_array().unwrap();
                assert_eq!(graph.edges.len(), edges.len(), "fixture {index}");
                for (edge, expected) in graph.edges.iter().zip(edges) {
                    assert_eq!(
                        graph.nodes[edge.source].id, expected["start"],
                        "fixture {index}"
                    );
                    assert_eq!(
                        graph.nodes[edge.target].id, expected["end"],
                        "fixture {index}"
                    );
                    assert_eq!(edge.label, expected["text"], "fixture {index}");
                    if let Some(semantic) = expected["edgeSemantic"].as_str() {
                        assert_eq!(edge.properties["semantic"], semantic, "fixture {index}");
                    }
                }
                accepted += 1;
                Document::parse(&model.render().svg).unwrap();
            }
            (Err(_), None) => rejected += 1,
            (Err(error), Some(_)) => eprintln!("rejected valid #{index} {error}"),
            (Ok(_), None) => eprintln!("accepted invalid #{index}"),
        }
    }
    eprintln!("AgentFlow reference: {accepted} valid accepted, {rejected} invalid rejected");
    assert_eq!(fixtures.len(), 239);
    assert_eq!((accepted, rejected), (175, 64));
}
