use {
    std::sync::Arc,
    syna_text::{Caret, Movement, Text},
};

fn stack() -> Text {
    Text::new(
        [
            Arc::from(dejavu::sans::regular()),
            include_bytes!("fonts/noto-emoji-subset.ttf")
                .as_slice()
                .into(),
        ],
        128 * 1024,
    )
    .unwrap()
}

#[test]
fn presentation_and_bitmap_ink_follow_whole_clusters() {
    let mut engine = stack();
    for scale in [1., 1.5, 2.] {
        for s in [
            "❤️",
            "😀",
            "👍🏽",
            "👩‍💻",
            "🇺🇦",
            "1️⃣",
            "🚀",
            "🎉",
            "🌍",
            "🦀",
            "😊",
        ] {
            let shape = engine.shaped(s, 16., scale, 200.);
            let p = &shape.paragraph;
            assert_eq!(p.missing, 0, "{s}");
            let run = &p.lines[0].runs[0];
            assert_eq!(run.font, 1, "{s}");
            assert_eq!(run.glyphs.len(), 1, "{s}");
            let ink = run.ink.unwrap();
            assert_eq!(p.ink, Some(ink));
            assert!((ink.size.width - p.size.width).abs() < 1.);
            assert!((ink.size.height - p.size.height).abs() < 1.);
            assert_eq!(
                shape
                    .navigate(Caret::at(0), Caret::at(0), Movement::Right, false)
                    .byte,
                s.len(),
                "{s}"
            );
            for i in 0..10 {
                let hit = shape.hit(p.size.width * (i as f32) / 10., 3.);
                assert!(hit.byte == 0 || hit.byte == s.len(), "{s}");
            }
        }
        let plain = engine.paragraph("❤︎ 1 e\u{301}", 16., scale, 200.);
        assert!(plain.lines[0].runs.iter().all(|run| run.font == 0));
    }
}

#[test]
fn mixed_scripts_reflow_and_fallback_are_stable() {
    let mut engine = stack();
    let text = "Клуб 🦀 Arabic مرحبا 👩‍💻";
    for width in [340., 54., 340.] {
        let p = engine.paragraph(text, 16., 1., width);
        assert_eq!(p.missing, 0);
        assert!(p.lines.iter().flat_map(|l| &l.runs).any(|run| run.rtl));
        assert_eq!(p, stack().paragraph(text, 16., 1., width));
        let cached = engine.paragraph(text, 16., 1., width);
        assert!(Arc::ptr_eq(&cached, &p));
    }
    let mut plain = Text::new([dejavu::sans::regular().into()], 0).unwrap();
    assert_eq!(plain.paragraph("🦀", 16., 1., 100.).missing, 1);
}

#[test]
fn code_without_a_dedicated_monospace_face_keeps_the_rest_of_the_line() {
    use syna_text::{FaceStyle, StyledRange};
    let text = "Meet at the north entrance. Bring map.gpx.";
    let mut engine = Text::new([dejavu::sans::regular().into()], 0).unwrap();
    let code = text.find("map").unwrap();
    let p = engine
        .styled(
            text,
            16.,
            1.,
            600.,
            &[StyledRange {
                range: code..code + 7,
                style: FaceStyle::Monospace,
            }],
        )
        .paragraph;
    assert_eq!(p.lines.len(), 1);
    assert_eq!(p.lines[0].range, 0..text.len());
    assert_eq!(p.size, engine.paragraph(text, 16., 1., 600.).size);
}
