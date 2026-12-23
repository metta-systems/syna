use pele_rs::{Diagram, ErrorKind, Rail, drawing::Geometry, parse};

#[test]
fn aligned_services_use_their_own_ports_and_the_group_boundary() {
    let source = r#"architecture-beta
group cloud(cloud)[Cloud]
service api(server)[API] in cloud
service db(database)[Database] in cloud
junction hub
align column api db
api:B --> T:db
db{group}:R <-[sync]-> L:hub"#;
    let model = parse(source).unwrap();
    let Diagram::Architecture(chart) = &model.diagram else {
        panic!()
    };
    let group = chart.nodes[0].frame;
    let api = chart.nodes[1].frame;
    let db = chart.nodes[2].frame;
    assert_eq!(api.left, db.left);
    assert!(
        group.top < api.top && api.top < db.top && group.top + group.height > db.top + db.height
    );
    assert_eq!(chart.edges[1].endpoints, [0, 3]);
    assert_eq!(chart.edges[1].heads, [true, true]);
    let drawing = model.drawing();
    let connectors: Vec<_> = drawing
        .elements
        .iter()
        .filter_map(|element| match &element.geometry {
            Geometry::Path { points, .. } if element.class == "pele-edge" && points.len() == 6 => {
                Some(points)
            }
            _ => None,
        })
        .collect();
    assert!(connectors[0][0][1] > api.top + api.height);
    assert_eq!(connectors[0][5][1], db.top);
    assert_eq!(connectors[1][0][0], group.left + group.width);
}

#[test]
fn equivalent_grammars_produce_identical_tracks() {
    let examples = [
        "railroad-beta\nr = sequence(optional(terminal(\"-\")),oneOrMore(nonterminal(\"digit\")));",
        "railroad-ebnf-beta\nr ::= [ \"-\" ] digit+ ;",
        "railroad-abnf-beta\nr = [ \"-\" ] 1*digit ;",
        "railroad-peg-beta\nr <- \"-\"? digit+ ;",
    ];
    let reference = parse(examples[0]).unwrap().drawing();
    for source in examples {
        let drawing = parse(source).unwrap().drawing();
        assert_eq!(drawing, reference);
        for class in [
            "pele-return",
            "pele-bypass",
            "pele-terminal",
            "pele-nonterminal",
        ] {
            assert_eq!(
                drawing
                    .elements
                    .iter()
                    .filter(|element| element.class == class)
                    .count(),
                1
            );
        }
    }
}

#[test]
fn railroad_keeps_bounds_predicates_and_duplicate_rule_names() {
    let Diagram::Railroad(chart) = parse("railroad-abnf-beta\nr = 2*4DIGIT ;\nr = %x30-39 ;")
        .unwrap()
        .diagram
    else {
        panic!()
    };
    assert_eq!(chart.rules.len(), 2);
    assert!(matches!(
        chart.rules[0].1,
        Rail::Repeat {
            min: 2,
            max: Some(4),
            ..
        }
    ));
    assert_eq!(chart.rules[1].1, Rail::Terminal("%x30-39".into()));
    let Diagram::Railroad(chart) = parse("railroad-peg-beta\nname <- !keyword / . ;")
        .unwrap()
        .diagram
    else {
        panic!()
    };
    assert_eq!(
        chart.rules[0].1,
        Rail::Choice(vec![
            Rail::Special("!keyword".into()),
            Rail::Special(".".into())
        ])
    );
}

#[test]
fn c4_retains_nested_ownership_quoted_arguments_and_relationship_styles() {
    let source = r#"C4Deployment
Deployment_Node(host,"Machine","Linux"){
    Container_Boundary(app,"App"){
        Container(web,"Reader","Rust","Create, edit and save")
        ContainerDb(db,"Store","SQL")
    }
}
BiRel(web,db,"Reads, writes","TCP")
UpdateRelStyle(web,db,$offsetX="-14",$lineColor="red")
UpdateLayoutConfig($c4ShapeInRow="1",$c4BoundaryInRow="2")"#;
    let model = parse(source).unwrap();
    let Diagram::C4(chart) = &model.diagram else {
        panic!()
    };
    assert_eq!(chart.elements[2].parent, Some(1));
    assert_eq!(chart.elements[2].description, "Create, edit and save");
    assert_eq!(chart.relations[0].offset, [-14., 0.]);
    let drawing = model.drawing();
    let get = |id: &str| {
        drawing
            .elements
            .iter()
            .find(|element| element.id == id)
            .unwrap()
    };
    assert!(get("host").x < get("app").x && get("app").x < get("web").x);
    assert_eq!(get("web").x, get("db").x);
    assert!(get("web").y < get("db").y);
    assert_eq!(
        drawing
            .elements
            .iter()
            .filter(
                |element| element.class == "pele-arrow" && element.fill.unwrap().rgba == 0xff0000ff
            )
            .count(),
        2
    );
}

#[test]
fn nested_block_spans_columns_and_reuses_nodes_for_links() {
    let source = r#"block-beta
columns 3
block:pair:2
columns 2
a b
end
c
d:3
a-- "yes" -->c
classDef accent fill:#abc,stroke-width:3px;
class c accent
style c fill:#246;"#;
    let model = parse(source).unwrap();
    let Diagram::Block(chart) = &model.diagram else {
        panic!()
    };
    assert_eq!(chart.nodes.len(), 5);
    assert_eq!(chart.nodes[0].span, 2);
    assert_eq!(chart.nodes[1].parent, Some(0));
    assert_eq!(chart.links[0].label, "yes");
    let drawing = model.drawing();
    let get = |id: &str| {
        drawing
            .elements
            .iter()
            .find(|element| element.id == id)
            .unwrap()
    };
    assert_eq!(get("pair").y, get("c").y);
    assert!(get("d").y > get("c").y);
    let Geometry::Rect { width, .. } = get("d").geometry else {
        panic!()
    };
    let Geometry::Rect { width: last, .. } = get("c").geometry else {
        panic!()
    };
    assert_eq!(get("d").x + width, get("c").x + last);
    assert_eq!(get("c").fill.unwrap().rgba, 0x224466ff);
    assert_eq!(get("c").stroke_width, 3.);
}

#[test]
fn rejects_invalid_structure_and_bounds_grammar_recursion() {
    for source in [
        "architecture-beta\nservice a\na:R --> L:missing",
        "architecture-beta\nservice a\na:Q --> L:a",
        "block\nblock:unclosed\nA",
        "block\ncolumns 0",
        "block\na -->",
        "C4Context\nBoundary(a,\"A\") {",
        "C4Context\nRel(a,b,\"missing\")",
        "railroad-peg-beta\nA <- a** ;",
        "railroad-ebnf-beta\na = (b | ) ;",
    ] {
        assert!(parse(source).is_err(), "{source}");
    }
    let nested = format!(
        "railroad-ebnf-beta\na = {}b{} ;",
        "(".repeat(80),
        ")".repeat(80)
    );
    assert_eq!(parse(&nested).unwrap_err().kind, ErrorKind::Limit);
}
