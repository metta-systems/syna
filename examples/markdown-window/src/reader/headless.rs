use super::*;
use syna::headless::{Event, Frame, HeadlessApp, MemoryClipboard};
use winit::keyboard::{Key, ModifiersState, NamedKey};

impl Reader {
    pub fn headless() -> Self {
        let mut reader = Self::with_gender(crate::SAMPLE.to_owned(), "female");
        reader.clipboard = Box::<MemoryClipboard>::default();
        reader
    }
}

impl HeadlessApp for Reader {
    fn ui(&self) -> &Ui {
        &self.ui
    }
    fn semantics(&self, window: &mut syna::a11y::Window) {
        let (title, providers) = self.providers(window);
        self.ui.accessibility(window, &title, providers);
    }
    fn input(&mut self, event: Event<'_>, _: Duration) -> Result<(), String> {
        match event {
            Event::Key(name) => {
                let (key, modifiers) = crate::replay_key::replay_key(name)?;
                if key == Key::Named(NamedKey::F5) {
                    self.switch_language();
                } else {
                    self.key(&key, None, modifiers, false);
                }
            }
            Event::Text(text) if self.text_input_focused() => self.key(
                &Key::Character(text.into()),
                Some(text),
                ModifiersState::empty(),
                false,
            ),
            Event::Text(_) => return Err("no focused Markdown editor".into()),
            Event::Semantic(request) => self.dispatch_access(request),
            Event::Scroll(amount) => self.scroll(amount as f32),
            Event::Tap(point) => {
                if self.click(point) {
                    self.activate();
                }
            }
        }
        Ok(())
    }
    fn frame(&mut self, size: Size, at: Duration) -> Frame<'_> {
        self.resize(size);
        let (transaction, stats) = self.frame_at(at, true);
        Frame {
            transaction,
            extractor: &mut self.extractor,
            next_deadline: stats.next_deadline,
        }
    }
}

#[test]
fn keyboard_replay() {
    let steps = syna::headless::parse(include_str!("../../keyboard.kdl")).unwrap();
    syna::headless::verify(Reader::headless, &steps, None).unwrap();
}

#[cfg(test)]
mod tests {
    use super::*;
    use syna::headless::{Runner, Step, Target};

    fn run(runner: &mut Runner<Reader>, commands: &str) {
        for step in syna::headless::parse(commands).unwrap() {
            runner.step(&step).unwrap();
        }
    }

    #[test]
    fn find_selects_source_and_returns_focus_without_editing() {
        let mut runner = Runner::new(Reader::with_gender(
            "# Title\n\nhello hello".into(),
            "female",
        ));
        run(
            &mut runner,
            r#"viewport 800 440; key "Ctrl+f"; expect-focus "Find in document"; text "hello"; key Enter"#,
        );
        let credit_visible = |runner: &Runner<Reader>| {
            runner.window().nodes.values().any(|node| {
                node.value
                    .as_deref()
                    .is_some_and(|text| text.contains("Last edited by"))
            })
        };
        assert!(!credit_visible(&runner));
        assert_eq!(runner.app().view.selection().1.byte, 14);
        run(&mut runner, "key Enter");
        assert_eq!(runner.app().view.selection().1.byte, 20);
        run(&mut runner, "key Enter; key Escape");
        assert!(credit_visible(&runner));
        let reader = runner.app();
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
        let mut runner = Runner::new(Reader::with_gender(source, "female"));
        run(&mut runner, "viewport 800 320; key Shift+Tab");
        let original = Target::Id(runner.window().focus());
        assert_eq!(runner.app().outline_index(), Some(0));
        run(&mut runner, "key End; key ArrowUp");
        let app = runner.app();
        assert_eq!(app.offset(), 0.);
        assert_eq!(app.outline_index(), Some(22));
        assert!(runner.resolve(&original).is_err());
        let focused = &runner.window().nodes[&runner.window().focus()];
        assert_eq!(focused.label.as_deref(), Some("Heading 22"));
        assert!(focused.bounds.is_some());
        run(&mut runner, "viewport 810 400; key Enter");
        assert!(runner.app().offset() > 0.);
        assert_eq!(
            runner.window().nodes[&runner.window().focus()]
                .value
                .as_deref(),
            Some("Heading 22")
        );
        run(&mut runner, "key Shift+Tab; viewport 500 320");
        assert_eq!(
            runner.app().ui.input().focus(),
            Some(runner.app().view.root())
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
        let app = runner.app();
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
                .ui
                .set_screen_reader_override(Some(ScreenReader::Active));
            reader
        },
        &steps,
        None,
    )
    .unwrap();
}
