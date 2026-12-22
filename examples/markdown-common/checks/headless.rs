#[test]
fn keyboard_replay() {
    let steps = syna::headless::parse(markdown_common::KEYBOARD).unwrap();
    syna::headless::verify(Reader::headless, &steps, None).unwrap();
}

#[cfg(test)]
mod tests {
    use {
        super::*,
        syna::headless::{Runner, Step, Target},
    };

    fn run(runner: &mut Runner<Hosted<Reader>>, commands: &str) {
        for step in syna::headless::parse(commands).unwrap() {
            runner.step(&step).unwrap();
        }
    }

    #[test]
    fn comparison_trace_checks_source_selection_and_scroll_anchor() {
        let steps = syna::headless::parse(markdown_common::COMPARISON).unwrap();
        let mut runner = Runner::new(Reader::headless());
        let mut match_offset = None;
        let mut checkpoints = 0;
        for step in steps {
            runner.step(&step).unwrap();
            let Step::Screenshot(file) = step else {
                continue;
            };
            checkpoints += 1;
            let reader = &runner.app().window.app;
            let view = &reader.view;
            let (anchor, focus) = view.selection();
            let expected =
                markdown_common::checkpoint(&file).expect("missing reference checkpoint");
            match file.as_str() {
                "find.png" => match_offset = Some(view.offset()),
                "table.png" => assert_eq!(view.offset(), match_offset.unwrap() + 100.),
                _ => {}
            }
            assert_eq!(view.source(), expected.source, "{file}");
            assert_eq!((anchor.byte, focus.byte), expected.selection, "{file}");
            let key = view.list().key_at([1., 0.]).unwrap();
            let top = view.list().row_top(key).unwrap();
            let block = view
                .document()
                .blocks
                .iter()
                .enumerate()
                .find(|(index, _)| view.key(*index) == key)
                .unwrap()
                .1;
            let expected_anchor = expected.first_block;
            assert_eq!(block.source.start, expected_anchor, "{file}");
            assert!(top <= 0., "{file}");
            if expected_anchor == 0 {
                assert_eq!(top, 0., "{file}");
            }
        }
        assert_eq!(checkpoints, 9);
    }

    #[test]
    fn find_selects_source_and_returns_focus_without_editing() {
        let mut runner = Runner::new(Hosted::new(Reader::with_gender(
            "# Title\n\nhello hello".into(),
            "female",
        )));
        run(
            &mut runner,
            r#"viewport 800 440; key "Ctrl+f"; expect-focus "Find in document"; text "hello"; key Enter"#,
        );
        let credit_visible = |runner: &Runner<Hosted<Reader>>| {
            runner.window().nodes.values().any(|node| {
                node.value
                    .as_deref()
                    .is_some_and(|text| text.contains("Last edited by"))
            })
        };
        assert!(!credit_visible(&runner));
        assert_eq!(runner.app().window.app.view.selection().1.byte, 14);
        run(&mut runner, "key Enter");
        assert_eq!(runner.app().window.app.view.selection().1.byte, 20);
        run(&mut runner, "key Enter; key Escape");
        assert!(credit_visible(&runner));
        let reader = &runner.app().window.app;
        assert_eq!(reader.view.selection().1.byte, 14);
        assert_eq!(reader.ui.input().focus(), Some(reader.view.root()));
        assert!(reader.find.is_none());
        assert_eq!(reader.view.document().source(), "# Title\n\nhello hello");
    }

    #[test]
    fn outline_cursor_survives_recycling_and_returns_to_document_when_hidden() {
        let source = (0..24)
            .map(|index| format!("# Heading {index}\n\nBody\n\n"))
            .collect();
        let mut runner = Runner::new(Hosted::new(Reader::with_gender(source, "female")));
        run(&mut runner, "viewport 800 320; key Shift+Tab");
        let original = Target::Id(runner.window().focus());
        assert_eq!(runner.app().window.app.outline_index(), Some(0));
        run(&mut runner, "key End; key ArrowUp");
        let app = &runner.app().window.app;
        assert_eq!(app.offset(), 0.);
        assert_eq!(app.outline_index(), Some(22));
        assert!(runner.resolve(&original).is_err());
        let focused = &runner.window().nodes[&runner.window().focus()];
        assert_eq!(focused.label.as_deref(), Some("Heading 22"));
        assert!(focused.bounds.is_some());
        run(&mut runner, "viewport 810 400; key Enter");
        assert!(runner.app().window.app.offset() > 0.);
        assert_eq!(
            runner.window().nodes[&runner.window().focus()]
                .value
                .as_deref(),
            Some("Heading 22")
        );
        run(&mut runner, "key Shift+Tab; viewport 500 320");
        assert_eq!(
            runner.app().window.app.ui.input().focus(),
            Some(runner.app().window.app.view.root())
        );
        run(&mut runner, "key Shift+Tab; expect-focus \"Back to top\"");
    }

    #[test]
    fn keyboard_focus_changes_pixels_and_enter_follows_the_link() {
        let mut runner = Runner::new(Reader::headless());
        run(&mut runner, "viewport 800 440; key Tab; key Enter");
        let window = runner.window();
        assert_eq!(
            window.nodes[&window.focus()].value.as_deref(),
            Some("Exposure notes")
        );
        let before = runner.capture().unwrap();
        run(&mut runner, "key Tab; expect-focus \"Use dark theme\"");
        let after = runner.capture().unwrap();
        let app = &runner.app().window.app;
        assert!(!app.dark);
        let bounds = app.ui.accessible_bounds(app.theme_button.0).unwrap();
        let pixel = 4 * (800 * (bounds.y as usize + 4) + bounds.x as usize + 4);
        assert_ne!(
            &before.image.data_as_u8_slice()[pixel..pixel + 4],
            &after.image.data_as_u8_slice()[pixel..pixel + 4]
        );
        runner.step(&Step::Key("Shift+Tab".into())).unwrap();
        run(&mut runner, "expect-focus \"observing log\"");
    }
}

#[test]
fn reading_mode_works_without_a_native_adapter() {
    let steps = syna::headless::parse(
        "viewport 540 360; key ArrowDown; expect-focus \"A night on the ridge\"",
    )
    .unwrap();
    syna::headless::verify(
        || {
            let mut reader = Reader::headless();
            reader
                .window
                .app
                .ui
                .set_screen_reader_override(Some(ScreenReader::Active));
            reader
        },
        &steps,
        None,
    )
    .unwrap();
}

#[test]
#[ignore = "release reader comparison"]
fn phase37_reader_frames() {
    use {core::hint::black_box, std::time::Instant};

    let mut startup = Vec::new();
    let mut resize = Vec::new();
    let mut palette = Vec::new();
    for _ in 0..31 {
        let start = Instant::now();
        let mut reader = Reader::with_gender(crate::SAMPLE.into(), markdown_common::EDITOR_GENDER);
        reader.resize(Size {
            width: 800.,
            height: 440.,
        });
        black_box(reader.frame().unwrap());
        startup.push(start.elapsed());

        let start = Instant::now();
        reader.resize(Size {
            width: 520.,
            height: 440.,
        });
        black_box(reader.frame().unwrap());
        resize.push(start.elapsed());

        let start = Instant::now();
        reader.switch_colors();
        black_box(reader.frame().unwrap());
        palette.push(start.elapsed());
    }
    for (name, mut samples) in [
        ("startup", startup),
        ("resize", resize),
        ("palette", palette),
    ] {
        samples.sort_unstable();
        eprintln!("{name} p50 {:?} p95 {:?}", samples[15], samples[29]);
    }
}
