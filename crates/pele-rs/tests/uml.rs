use pele_rs::{Diagram, ErrorKind, Marker, parse};

#[test]
fn state_regions_keep_separate_initial_and_final_states() {
    let source = r#"stateDiagram-v2
[*] --> Active
state Active {
    [*] --> On
    On --> [*]
    --
    [*] --> Off
    Off --> [*]
}
Active --> [*]"#;
    let model = parse(source).unwrap();
    let Diagram::State(graph) = &model.diagram else {
        panic!()
    };
    let scopes = |shape: &str| {
        graph
            .nodes
            .iter()
            .filter(|node| node.shape == shape)
            .map(|node| node.parent)
            .collect::<Vec<_>>()
    };
    let starts = scopes("initial");
    assert_eq!(starts.len(), 3);
    assert_eq!(starts.iter().filter(|scope| scope.is_none()).count(), 1);
    assert_ne!(starts[1], starts[2]);
    for scope in starts {
        assert!(scopes("final").contains(&scope));
    }
    assert_eq!(
        model
            .drawing()
            .elements
            .iter()
            .filter(|element| element.class == "pele-final-ring")
            .count(),
        3
    );
}

#[test]
fn state_notes_and_transition_labels_survive_inline_classes() {
    let source = r#"stateDiagram
state "Waiting for input" as idle
state decide <<choice>>
idle:::ready --> decide: if count > 0
note left of idle
    still waiting
end note
classDef ready fill:#abc"#;
    let Diagram::State(graph) = parse(source).unwrap().diagram else {
        panic!()
    };
    assert_eq!(graph.nodes[0].label, "Waiting for input");
    assert_eq!(graph.nodes[0].style.fill.unwrap().rgba, 0xaabbccff);
    assert_eq!(graph.nodes[1].shape, "diamond");
    assert_eq!(graph.edges[0].label, "if count > 0");
    assert_eq!(graph.nodes[2].properties["side"], "left");
}

#[test]
fn class_compartments_and_namespace_ownership_survive_forward_references() {
    let source = r#"classDiagram
Store "1" *-- "1..*" Item : contains
namespace Backend.Model {
    class Store~T~ {
        <<interface>>
        -List~T~ items
        +find(id) T
    }
    class Item
}
Item ..|> Record
Store : +size() int"#;
    let model = parse(source).unwrap();
    let Diagram::Class(graph) = &model.diagram else {
        panic!()
    };
    let store = &graph.nodes[0];
    assert_eq!(graph.nodes[store.parent.unwrap()].id, "Backend.Model");
    assert_eq!(store.fields, ["-List~T~ items"]);
    assert_eq!(store.methods, ["+find(id) T", "+size() int"]);
    assert_eq!(store.stereotypes, ["interface"]);
    assert_eq!(graph.edges[0].multiplicities, ["1", "1..*"]);
    assert_eq!(graph.edges[0].markers, [Marker::Composition, Marker::None]);
    assert!(graph.edges[1].dashed);
    assert_eq!(graph.edges[1].markers[1], Marker::Inheritance);
    let svg = model.render().svg;
    assert!(svg.contains("Store&lt;T&gt;") && svg.contains("1..*"));
}

#[test]
fn class_end_markers_stay_on_the_declared_side() {
    let Diagram::Class(graph) = parse("classDiagram\nA <|-- B\nC --o D\nE ()-- F\nG ..> H")
        .unwrap()
        .diagram
    else {
        panic!()
    };
    assert_eq!(graph.edges[0].markers[0], Marker::Inheritance);
    assert_eq!(graph.edges[1].markers[1], Marker::Aggregation);
    assert_eq!(graph.edges[2].markers[0], Marker::Interface);
    assert_eq!(graph.edges[3].markers[1], Marker::OpenArrow);
}

#[test]
fn usecase_keeps_actors_boundaries_roles_and_json_order() {
    let source = r#"usecase-beta
actor buyer("Buyer")@{ business: true } <<Customer>>
systemBoundary shop["Shop"]
  checkout("Checkout")
  pay[Pay]
end
json data@{ "2":"second", "1":"first", "items":[{"name":"Book"}] }
buyer --> checkout
checkout dep@..> : include pay
pay --> data
style dep stroke:#123"#;
    let model = parse(source).unwrap();
    let Diagram::UseCase(graph) = &model.diagram else {
        panic!()
    };
    assert_eq!(graph.nodes[0].stereotypes, ["Customer"]);
    assert_eq!(graph.nodes[2].parent, Some(1));
    assert_eq!(graph.nodes[3].shape, "usecase-rect");
    assert_eq!(graph.nodes[4].attributes[0].data_type, "2");
    assert_eq!(graph.nodes[4].attributes[2].name, r#"[{"name":"Book"}]"#);
    assert_eq!(graph.edges[1].label, "«include»");
    assert_eq!(graph.edges[1].style.stroke.unwrap().rgba, 0x112233ff);
    assert!(model.render().svg.contains("pele-actor-body"));
}

#[test]
fn agentflow_preserves_global_ownership_hidden_links_and_inert_connector_data() {
    let source = r#"agentflow-beta LR
connector api["API"]
api@{ protocol: "http", endpoint: "https://example.invalid" }
global
  guide["Guide"]@{ shape: refdoc }
end
flow writer["Writer"]
  edit["Edit"]@{ shape: tool, connectorRef: "api.edit" }
  edit -.- guide
end
writer@{ view: collapsed }
title --> edit
edit --x retry"#;
    let model = parse(source).unwrap();
    let Diagram::AgentFlow(graph) = &model.diagram else {
        panic!()
    };
    assert!(model.metadata.title.is_empty());
    assert_eq!(graph.nodes[0].properties["protocol"], "http");
    assert_eq!(graph.nodes[1].parent, None);
    assert_eq!(graph.nodes[3].shape, "subroutine");
    assert_eq!(graph.edges[0].properties["semantic"], "reference");
    assert_eq!(graph.nodes[graph.edges[1].source].id, "title");
    assert_eq!(graph.edges[2].properties["semantic"], "failure");
    let svg = model.render().svg;
    assert!(svg.contains("Writer") && !svg.contains("Edit") && !svg.contains("https://"));
}

#[test]
fn malformed_graphs_fail_before_layout() {
    for source in [
        "classDiagram\nnamespace n {\nclass Foo",
        "stateDiagram\n--",
        "stateDiagram-v2\nstate S {\nstate S {\n}\n}",
        "usecase-beta\nactor User\nUser ..> : include Login",
        "usecase-beta\njson payload@{\"items\":[1,]}",
        "agentflow-beta\nflow broken",
        "agentflow-beta\na@{shape: unknown}",
    ] {
        assert!(parse(source).is_err(), "{source}");
    }
    let missing =
        parse("agentflow-beta\na@{shape: tool, connectorRef: \"unknown.op\"}").unwrap_err();
    assert_eq!(missing.kind, ErrorKind::Semantic);
}
