use pele_rs::{
    Diagram, ErrorKind,
    drawing::{Drawing, Geometry},
    parse,
};

fn rectangles(drawing: &Drawing, class: &str) -> Vec<[f64; 4]> {
    drawing
        .elements
        .iter()
        .filter(|element| element.class == class)
        .map(|element| {
            let Geometry::Rect { width, height, .. } = element.geometry else {
                panic!("expected a rectangle")
            };
            [element.x, element.y, width, height]
        })
        .collect()
}

#[test]
fn radar_resolves_reordered_references_and_clips_at_the_axis_limits() {
    let model=parse("radar-beta\naxis a, b, c\ncurve score{c:5, a:10, b:-2}\nmax 10\nticks 100\ngraticule polygon").unwrap();
    let Diagram::Radar(chart) = &model.diagram else {
        panic!()
    };
    assert_eq!(chart.curves[0].values, [10., -2., 5.]);
    let drawing = model.drawing();
    assert_eq!(
        drawing
            .elements
            .iter()
            .filter(|element| element.class == "pele-graticule")
            .count(),
        32
    );
    let curve = drawing
        .elements
        .iter()
        .find(|element| element.id == "score")
        .unwrap();
    let Geometry::Path {
        points,
        closed: true,
    } = &curve.geometry
    else {
        panic!()
    };
    assert_eq!(points[1][1] - points[0][1], 165.);
    assert!(
        ((points[2][0] - points[1][0]).hypot(points[2][1] - points[1][1]) - 82.5).abs() < 0.001
    );
    assert_eq!(
        parse("radar-beta\naxis a,b\ncurve x{a:1}")
            .unwrap_err()
            .kind,
        ErrorKind::Semantic
    );
}

#[test]
fn nested_squarification_uses_leaf_totals_and_keeps_children_inside() {
    let model=parse("treemap-beta\n\"Parent\":::hot\n  \"Small\": 10\n  \"Big\": 30\n\"Zero\":0\nclassDef hot fill:#f96;").unwrap();
    let Diagram::Treemap(chart) = &model.diagram else {
        panic!()
    };
    assert_eq!(chart.tiles[0].value, 40.);
    let drawing = model.drawing();
    let parent = drawing
        .elements
        .iter()
        .find(|element| element.id == "Parent")
        .unwrap();
    assert_eq!(parent.fill.unwrap().rgba, 0xff9966ff);
    let leaves = rectangles(&drawing, "pele-leaves");
    assert_eq!(leaves.len(), 2);
    let [large, small] = leaves.as_slice() else {
        panic!()
    };
    let area = |bounds: &[f64; 4]| bounds[2] * bounds[3];
    assert!((area(large) / area(small) - 3.).abs() < 0.1);
    assert!(large[0] + large[2] <= small[0]);
    assert!(large[1] > parent.y && small[1] > parent.y);
}

#[test]
fn quadrant_flips_y_and_inline_styles_override_later_class_definitions() {
    let model=parse("quadrantChart\nA:::hot: [0,1] radius: 9\nB: [1,0]\nclassDef hot color: #abc, radius: 3, stroke-width: 4px").unwrap();
    let drawing = model.drawing();
    let points: Vec<_> = drawing
        .elements
        .iter()
        .filter(|element| element.class.starts_with("pele-point") && !element.id.is_empty())
        .collect();
    assert_eq!(points.len(), 2);
    assert!(points[0].x < points[1].x && points[0].y < points[1].y);
    assert_eq!(points[0].geometry, Geometry::Circle { radius: 9. });
    assert_eq!(points[0].fill.unwrap().rgba, 0xaabbccff);
    assert_eq!(points[0].stroke_width, 4.);
}

#[test]
fn horizontal_bars_straddle_zero_and_quoted_categories_retain_commas() {
    let model=parse("xychart-beta horizontal\nx-axis [\"A, B\", C]\ny-axis -5 --> 5\nbar [-4,2]\nline [1 \"start\",2]").unwrap();
    let Diagram::XyChart(chart) = &model.diagram else {
        panic!()
    };
    assert_eq!(chart.categories, ["A, B", "C"]);
    let drawing = model.drawing();
    let bars: Vec<_> = drawing
        .elements
        .iter()
        .filter(|element| matches!(element.geometry, Geometry::Rect { .. }))
        .collect();
    let Geometry::Rect { width, .. } = bars[0].geometry else {
        panic!()
    };
    assert!((bars[0].x + width - bars[1].x).abs() < 0.001);
    assert!(drawing.render().svg.contains(">start</text>"));
    assert!(parse("xychart\nbar [NaN]").is_err());
    assert!(parse("xychart\nline [1e400]").is_err());
}

#[test]
fn venn_weighted_sets_have_requested_area_ratio_and_overlap() {
    let drawing = parse("venn-beta\nset A:20\nset B:12\nunion A,B[\"both\"]:3")
        .unwrap()
        .drawing();
    let circles: Vec<_> = drawing
        .elements
        .iter()
        .filter_map(|element| {
            if let Geometry::Circle { radius } = element.geometry {
                Some((element.x, radius))
            } else {
                None
            }
        })
        .collect();
    let [(left, first), (right, second)] = circles[..] else {
        panic!()
    };
    assert!(((first / second).powi(2) - 20. / 12.).abs() < 1e-8);
    // Numerically integrate vertical slices independently of the lens solver.
    let mut area = 0.;
    let step = first / 5000.;
    for index in 0..10000 {
        let x = left - first + (f64::from(index) + 0.5) * step;
        let half = (first.powi(2) - (x - left).powi(2))
            .min(second.powi(2) - (x - right).powi(2))
            .max(0.)
            .sqrt();
        area += 2. * half * step;
    }
    assert!((area / (core::f64::consts::PI * first * first) - 3. / 20.).abs() < 1e-4);
    let label = drawing
        .elements
        .iter()
        .find(|element| element.id == "A,B")
        .unwrap();
    assert!(label.x > right - second && label.x < left + first);
    assert_eq!(parse("venn-beta\nset A\nunion A,B").unwrap_err().line, 3);
}

#[test]
fn cynefin_replaces_repeated_domains_and_drops_self_transitions() {
    let model=parse("cynefin-beta\nclear\n \"old\"\nclear\n \"new\"\nclear --> clear\nclear --> chaotic : \"crisis\"").unwrap();
    let Diagram::Cynefin(chart) = &model.diagram else {
        panic!()
    };
    assert_eq!(chart.items[2], ["new"]);
    assert_eq!(chart.transitions.len(), 1);
    assert_eq!(chart.transitions[0].label, "crisis");
    let drawing = model.drawing();
    assert_eq!(
        drawing
            .elements
            .iter()
            .filter(|element| element.class == "pele-cynefin-domain")
            .count(),
        5
    );
    assert_eq!(drawing, model.drawing());
}

#[test]
fn circular_radar_accepts_multiline_entries_and_interpolates_between_axes() {
    let drawing = parse("radar-beta\naxis one, two, three\ncurve score{\n1,\n2,\n3\n}")
        .unwrap()
        .drawing();
    let curve = drawing
        .elements
        .iter()
        .find(|element| element.class == "pele-curve")
        .unwrap();
    let Geometry::Path {
        points,
        closed: true,
    } = &curve.geometry
    else {
        panic!()
    };
    assert!(points.len() > 3);
    assert_eq!(points.first(), points.last());
    assert!(parse("radar-beta\naxis one two").is_err());
}
