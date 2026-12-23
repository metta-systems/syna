use {
    std::{env, fs, path::PathBuf, sync::Arc},
    syna_mermaid::{
        Sheet,
        pele::{self, drawing::Drawing},
        snapshot,
    },
    syna_scene::{Paint, Scene},
    syna_text::Text,
};

fn fonts() -> Text {
    Text::new(
        [Arc::from(
            include_bytes!("../../../examples/common/fonts/DejaVuSans.ttf").as_slice(),
        )],
        4 * 1024 * 1024,
    )
    .unwrap()
}

fn raster(drawing: &Drawing, text: &mut Text, sheet: &Sheet, scale: f32) -> Vec<u8> {
    let mut scene = Scene::default();
    scene.apply(&snapshot(drawing, text, sheet, 1)).unwrap();
    assert!(
        scene
            .items()
            .iter()
            .all(|item| !matches!(item.visual.paint, Paint::Image { .. }))
    );
    let image = syna_render::cpu_frame_scaled(
        &scene,
        (drawing.width as f32 * scale).ceil() as u16,
        (drawing.height as f32 * scale).ceil() as u16,
        scale,
    );
    let bytes = image.data_as_u8_slice();
    assert!(bytes.as_chunks::<4>().0.iter().any(|pixel| pixel[3] > 0));
    bytes.to_vec()
}

#[test]
fn css_recolors_the_same_ring_without_shaping_again() {
    let drawing = pele::parse("---\nconfig:\n  pie:\n    donutHole: 0.5\n---\npie\n'one':1")
        .unwrap()
        .drawing();
    let mut text = fonts();
    let sheet = Sheet::from_css(".pele {--pele-series-1: #ff0000;}").unwrap();
    let pixels = raster(&drawing, &mut text, &sheet, 1.);
    let pixel = |x: usize, y: usize| {
        let offset = (y * drawing.width as usize + x) * 4;
        &pixels[offset..offset + 4]
    };
    assert_eq!(pixel(128, 128)[3], 0);
    assert_eq!(pixel(128, 40), [255, 0, 0, 255]);
    let stats = text.stats();
    let sheet = Sheet::from_css(
        ".pele-pie {--accent: blue;} .pele-slice {fill:var(--accent); stroke:none;}",
    )
    .unwrap();
    let recolored = raster(&drawing, &mut text, &sheet, 1.);
    assert_eq!(stats.shapes, text.stats().shapes);
    assert_ne!(pixels, recolored);
    assert!(Sheet::from_css(".pele {unknown: 1px}").is_err());
}

#[test]
fn native_labels_and_shapes_at_fractional_zoom() {
    let mut text = fonts();
    for source in [
        "info",
        "pie\n'a':3\n'b':1",
        "journey\nTask: 4: A",
        "timeline TD\nToday: Go",
        "kanban\nTodo\n  Done",
        "packet\n+32: \"Data\"",
        "mindmap\nroot((Map))\n child",
        "treeView-beta\n src/\n  lib.rs",
        "ishikawa-beta\nproblem\ncause",
    ] {
        let drawing = pele::parse(source).unwrap().drawing();
        let exported = drawing.render();
        assert_eq!(
            (drawing.width, drawing.height),
            (exported.width, exported.height)
        );
        raster(&drawing, &mut text, &Sheet::default(), 1.25);
    }
}

#[test]
#[ignore = "requires PELE_DIR pointing at an upstream Pele checkout"]
fn upstream_native() {
    let directory = PathBuf::from(env::var_os("PELE_DIR").unwrap()).join("tests/corpus");
    let mut text = fonts();
    let mut count = 0;
    for family in [
        "pie",
        "info",
        "kanban",
        "packet",
        "timeline",
        "journey",
        "mindmap",
        "treeview",
        "ishikawa",
        "radar",
        "treemap",
        "quadrant",
        "xychart",
        "venn",
        "cynefin",
        "eventmodeling",
        "git",
        "sankey",
        "wardley",
        "gantt",
        "sequence",
        "architecture",
        "railroad",
        "block",
        "c4",
        "flowchart",
        "swimlane",
        "er",
        "requirement",
        "class",
        "state",
        "usecase",
        "agentflow",
    ] {
        let sources: Vec<String> = serde_json::from_slice(
            &fs::read(directory.join(format!("{family}-docs.json"))).unwrap(),
        )
        .unwrap();
        for source in sources {
            let drawing = pele::parse(&source).unwrap().drawing();
            raster(&drawing, &mut text, &Sheet::default(), 1.);
            count += 1;
        }
    }
    assert_eq!(count, 522);
}

#[test]
#[ignore = "requires an offscreen wgpu adapter"]
fn fractional_gpu_matches_cpu_in_the_sector_interior() {
    let drawing = pele::parse("pie\n'a':3\n'b':1").unwrap().drawing();
    let mut scene = Scene::default();
    scene
        .apply(&snapshot(&drawing, &mut fonts(), &Sheet::default(), 1))
        .unwrap();
    let scale = 1.25;
    let width = (drawing.width as f32 * scale).ceil() as u32;
    let height = (drawing.height as f32 * scale).ceil() as u32;
    let mut gpu = syna_wgpu::Gpu::offscreen(width, height).unwrap();
    gpu.draw_scaled(&scene, None, scale).unwrap();
    let result = gpu.readback().unwrap();
    let cpu = syna_render::cpu_frame_scaled(&scene, width as u16, height as u16, scale);
    for (x, y) in [(200, 160), (120, 120)] {
        let offset = ((y * width + x) * 4) as usize;
        assert_eq!(
            &result[offset..offset + 4],
            &cpu.data_as_u8_slice()[offset..offset + 4]
        );
        assert_eq!(result[offset + 3], 255);
    }
}

#[test]
fn recoloring_a_venn_set_preserves_intersection_transparency() {
    let drawing = pele::parse("venn-beta\nset A\nset B\nunion A,B")
        .unwrap()
        .drawing();
    let sheet = Sheet::from_css(".pele {--pele-series-1: red;}").unwrap();
    let snapshot = snapshot(&drawing, &mut fonts(), &sheet, 1);
    let mut scene = Scene::default();
    scene.apply(&snapshot).unwrap();
    assert!(
        scene
            .items()
            .iter()
            .any(|item| item.visual.color == 0xff000033)
    );
    assert!(drawing.render().svg.contains("fill-opacity=\"0.2000\""));
}

#[test]
#[ignore = "requires an offscreen wgpu adapter"]
fn fractional_gpu_matches_chart_coverage() {
    let mut gpu = syna_wgpu::Gpu::offscreen(16, 16).unwrap();
    let mut text = fonts();
    let scale = 1.25;
    for source in [
        "radar-beta\naxis A,B,C,D\ncurve x{1,2,3,4}",
        "treemap-beta\n\"Parent\"\n  \"Big\": 3\n  \"Small\": 1",
        "quadrantChart\nPoint: [0.3,0.6]",
        "xychart\nx-axis [April, May, June]\nbar [1,3,2]\nline [2,1,3]",
        "venn-beta\nset A\nset B\nunion A,B[\"both\"]",
        "cynefin-beta\nclear\n  \"Fix\"\nclear --> chaotic",
        "eventmodeling\ntf 01 ui Cart\ntf 02 cmd Add\ntf 03 evt Added",
        "gitGraph\ncommit\nbranch next\ncommit\ncheckout main\nmerge next",
        "sankey\nA,B,3\nA,C,2\nC,D,2",
        "wardley-beta\nanchor User [0.8,0.3]\ncomponent App [0.5,0.5]\nUser -> App",
        "gantt\nOne: a, 2024-01-01, 3d\nTwo: after a, 4d",
        "sequenceDiagram\nAlice->>+Bob: Request\nBob-->>-Alice: Result",
        "architecture-beta\nservice web(server)[Web]\nservice db(database)[Database]\nweb:R --> L:db",
        "railroad-ebnf-beta\nr = [ a ] ( b | c )+ ;",
        "C4Context\nBoundary(team, \"Team\") {\nPerson(a, \"User\")\nSystem(b, \"App\")\n}\nRel(a,b,\"Uses\")",
        "stateDiagram-v2\n[*] --> Review\nstate Review {\n[*] --> Checking\nChecking --> [*]\n}\nReview --> [*]",
        "classDiagram\nclass Person {\n+String name\n+pay()\n}\nPerson \"1\" *-- \"*\" Order : owns",
        "usecase-beta\ndirection LR\nactor User\nsystemBoundary Shop\nBuy(Buy)\nend\nUser --> Buy",
        "agentflow-beta LR\nflow editor[Editor]\nread@{ shape: input } --> write@{ shape: tool }\nend",
        "flowchart LR\nsubgraph Front\nA([Start]) --> B{Ready?}\nend\nB -->|Yes| C[(Save)]\nB -. Retry .-> A",
        "swimlane-beta LR\nsubgraph Customer\na-->b\nend\nsubgraph Shop\nc\nend\nb-->c",
        "requirementDiagram\nrequirement secure {\nid: 1\nrisk: high\n}\nelement login {\ntype: service\n}\nlogin - satisfies -> secure",
        "erDiagram\nCAR {\nint id PK\n}\nCAR ||--o{ TRIP : makes",
        "block\ncolumns 3\nblock:pair:2\na b\nend\nc\nb --> c",
    ] {
        let drawing = pele::parse(source).unwrap().drawing();
        let mut scene = Scene::default();
        scene
            .apply(&snapshot(&drawing, &mut text, &Sheet::default(), 1))
            .unwrap();
        let width = (drawing.width as f32 * scale).ceil() as u16;
        let height = (drawing.height as f32 * scale).ceil() as u16;
        gpu.resize(width.into(), height.into());
        gpu.draw_scaled(&scene, None, scale).unwrap();
        let pixels = gpu.readback().unwrap();
        let cpu = syna_render::cpu_frame_scaled(&scene, width, height, scale);
        let reference = cpu.data_as_u8_slice();
        assert_eq!(pixels.len(), reference.len());
        // Compare coverage rather than RGB because the backends differ in
        // premultiplication and edge antialiasing.
        let mut coverage = 0u64;
        let mut error = 0u64;
        for (native, expected) in pixels
            .iter()
            .skip(3)
            .step_by(4)
            .zip(reference.iter().skip(3).step_by(4))
        {
            coverage += u64::from(*expected);
            error += u64::from(native.abs_diff(*expected));
        }
        let ratio = error as f64 / coverage as f64;
        eprintln!("{} coverage error {ratio:.4}", drawing.family);
        assert!(ratio < 0.10, "{} coverage error {ratio}", drawing.family);
    }
}

#[test]
fn repository_dependency_charts_draw_natively() {
    let mut text = fonts();
    let mut count = 0;
    for fence in include_str!("../../../doc/crates.md")
        .split("```mermaid")
        .skip(1)
    {
        let source = fence.split_once("```").unwrap().0;
        let drawing = pele::parse(source).unwrap().drawing();
        raster(&drawing, &mut text, &Sheet::default(), 1.);
        count += 1;
    }
    assert_eq!(count, 12);
}
