use pele_rs::{Diagram, ErrorKind, Interaction, drawing::Geometry, parse};

#[test]
fn reset_breaks_implicit_chain_and_data_can_be_declared_later() {
    let source = "eventmodeling\ntf 01 ui Cart\ntf 02 cmd Add [[fields]]\nrf 03 evt Store.Added\ntf 04 rmo Summary ->> 03 ->> 01\ndata fields {\n price: number\n}";
    let Diagram::EventModeling(chart) = parse(source).unwrap().diagram else {
        panic!()
    };
    assert_eq!(chart.frames[1].sources, [0]);
    assert!(chart.frames[1].data.contains("price"));
    assert!(chart.frames[2].sources.is_empty());
    assert_eq!(chart.frames[3].sources, [0, 2]);
}

#[test]
fn branch_order_preserves_merge_and_cherry_pick_ancestry() {
    let source = r#"gitGraph TB:
commit id:"root%%0" %% trailing comment
branch feature order:2
commit id:"work"
checkout main
commit id:"base"
merge feature id:"joined" tag:"v1"
branch release order:1
commit id:"ready"
cherry-pick id:"joined" parent:"work""#;
    let Diagram::GitGraph(chart) = parse(source).unwrap().diagram else {
        panic!()
    };
    assert_eq!(chart.commits[0].id, "root%%0");
    assert_eq!(chart.branches, ["main", "release", "feature"]);
    assert_eq!(chart.commits[3].parents, [2, 1]);
    assert_eq!(chart.commits[5].parents, [4, 3]);
}

#[test]
fn sankey_conserves_flow_and_scales_ribbons() {
    let model =
        parse("sankey-beta\n\"Oil, gas\",Plant,6\nSun,Plant,3\nPlant,A,5\nPlant,B,4").unwrap();
    let Diagram::Sankey(chart) = &model.diagram else {
        panic!()
    };
    assert_eq!(chart.nodes[0].name, "Oil, gas");
    assert_eq!(chart.nodes[1].layer, 1);
    assert_eq!(chart.nodes[1].value, 9.);
    let widths: Vec<_> = model
        .drawing()
        .elements
        .iter()
        .filter(|element| element.class == "pele-link")
        .map(|element| {
            let Geometry::Path {
                points,
                closed: true,
            } = &element.geometry
            else {
                panic!()
            };
            points.last().unwrap()[1] - points[0][1]
        })
        .collect();
    assert_eq!(widths.len(), 4);
    assert!((widths[0] / widths[1] - 2.).abs() < 1e-8);
    assert!((widths[0] + widths[1] - widths[2] - widths[3]).abs() < 1e-8);
}

#[test]
fn pipeline_inherits_visibility_and_keeps_evolution_target() {
    let source = "wardley-beta\nanchor User [90, 20]\ncomponent DB [0.4,0.6] (buy)\nUser +'data'> DB\nevolve DB 0.9\npipeline DB {\n component SQL [0.7]\n}";
    let Diagram::Wardley(chart) = parse(source).unwrap().diagram else {
        panic!()
    };
    assert_eq!(chart.nodes[0].position, [0.2, 0.9]);
    assert_eq!(chart.nodes[1].evolve, Some(0.9));
    assert_eq!(chart.nodes[2].position, [0.7, 0.4]);
    assert_eq!(chart.nodes[2].pipeline, Some(1));
}

#[test]
fn gantt_resolves_forward_end_and_friday_weekends() {
    let source = "gantt\nexcludes weekends\nweekend friday\nA : a, 2024-01-04, 1d\nB : b, after a, 1d\nC : c, after a b, until later\nLater : milestone, later, 2024-01-11, 0d";
    let Diagram::Gantt(chart) = parse(source).unwrap().diagram else {
        panic!()
    };
    let day = 86_400_000;
    let tasks = chart.tasks;
    assert_eq!(tasks[0].end - tasks[0].start, 3 * day);
    assert_eq!(tasks[2].start, tasks[0].start + 4 * day);
    assert_eq!(tasks[2].end, tasks[3].start);
    assert_eq!(tasks[3].start - tasks[0].start, 7 * day);
    assert!(parse("gantt\nBad : a, 2024-02-30, 1d").is_err());
}

#[test]
fn sequence_tracks_activation_within_frame() {
    let source = r#"sequenceDiagram
autonumber
participant A@{ "type": "boundary", "alias":"Old" } as Alice
loop Repeat
A->>+B: Hi #9829;
B-->>-A: Yes
end"#;
    let Diagram::Sequence(chart) = parse(source).unwrap().diagram else {
        panic!()
    };
    assert_eq!(chart.participants[0].label, "Alice");
    assert_eq!(chart.activations, [(1, 2, 3, 0)]);
    assert!(matches!(
        chart.interactions[0],
        Interaction::Frame { end: 3, .. }
    ));
    assert!(
        matches!(&chart.interactions[1],Interaction::Message{label,number:Some(1),..} if label=="Hi ♥")
    );
}

#[test]
fn rejects_cycles_and_invalid_state_transitions() {
    for source in [
        "sankey\nA,B,1\nB,A,1",
        "gantt\nA : a, after b, 1d\nB : b, after a, 1d",
        "sequenceDiagram\ndeactivate A",
        "gitGraph\ncommit\nmerge main",
        "eventmodeling\ntf 01 ui Cart\ntf 01 cmd Add",
    ] {
        assert_eq!(
            parse(source).unwrap_err().kind,
            ErrorKind::Semantic,
            "{source}"
        );
    }
}
