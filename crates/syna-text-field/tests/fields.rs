use {
    core::time::Duration,
    std::sync::Arc,
    syna_a11y::{self as a11y, Action, ActionData, TextPosition, TextSelection, Window},
    syna_commands::Command,
    syna_core::Attached,
    syna_edit::{Edit, Lines, Outcome},
    syna_host_headless::MemoryClipboard,
    syna_inspect::Graph,
    syna_l10n::{Catalog, tr},
    syna_layout::{Rect, Size},
    syna_layout_absolute::{Absolute, AbsolutePlacement},
    syna_text::Text,
    syna_text_field::{MountedField, TextField},
    syna_theme::Theme,
    syna_widgets::{Container, Localization, Ui},
};

const SIZE: Size = Size {
    width: 140.,
    height: 52.,
};

fn setup() -> (Ui, Container) {
    let mut ui = Ui::default();
    ui.layout.set_text(
        Text::new([Arc::<[u8]>::from(dejavu::sans::regular())], 1024 * 1024).unwrap(),
        1.,
    );
    let parent = ui.container(Absolute::default());
    (ui, parent)
}

fn mount(ui: &mut Ui, parent: Container, top: f32, lines: Lines) -> MountedField {
    let field = TextField::mount(ui, parent, tr!("Notes"), "seed", lines, SIZE).unwrap();
    ui.world
        .set(
            field.root(),
            Attached::<AbsolutePlacement>::VALUE,
            AbsolutePlacement {
                top: Some(top),
                width: Some(SIZE.width),
                height: Some(SIZE.height),
                ..Default::default()
            },
        )
        .unwrap();
    field
}

fn commit(ui: &mut Ui, window: &mut Window, fields: &mut [&mut MountedField]) {
    for field in &mut *fields {
        field.update(ui, SIZE);
    }
    ui.update(
        Rect {
            size: Size {
                width: 300.,
                height: 180.,
            },
            ..Default::default()
        },
        Duration::ZERO,
    )
    .unwrap();
    ui.accessibility(
        window,
        "Form",
        fields.iter().map(|field| field.accessibility(ui).unwrap()),
    );
}

#[test]
fn removal_preserves_other_editor_and_rejects_delayed_actions() {
    for first_removed in [true, false] {
        let (mut ui, parent) = setup();
        let mut window = Window::default();
        let mut clipboard = MemoryClipboard::default();
        let first = mount(&mut ui, parent, 0., Lines::Multiple);
        let second = mount(&mut ui, parent, 70., Lines::Multiple);
        let (mut removed, mut survivor) = if first_removed {
            (first, second)
        } else {
            (second, first)
        };
        commit(&mut ui, &mut window, &mut [&mut removed, &mut survivor]);
        assert!(removed.focus(&mut ui));
        removed.command(
            &mut ui,
            Command::Custom(Edit::Insert("!".into())),
            &mut clipboard,
        );
        assert_eq!(removed.editor().text(), "seed!");
        assert_eq!(survivor.editor().text(), "seed");
        assert!(survivor.focus(&mut ui));
        survivor.command(
            &mut ui,
            Command::Custom(Edit::Insert(" β".into())),
            &mut clipboard,
        );
        survivor.command(&mut ui, Command::SelectAll, &mut clipboard);
        let selection = survivor.editor().selection();
        commit(&mut ui, &mut window, &mut [&mut removed, &mut survivor]);
        let survivor_id = window.focus();
        let old = window.id(removed.root(), a11y::ROOT).unwrap();
        let delayed = window
            .request(
                &ui.world,
                old,
                Action::SetValue,
                Some(ActionData::Value("stale".into())),
            )
            .unwrap();
        let graph = Graph::capture(&ui.world);
        removed.unmount(&mut ui);
        assert!(!graph.stale(&ui.world).is_empty());
        assert!(Graph::capture(&ui.world).stale(&ui.world).is_empty());
        ui.world.set(parent.0, Theme::TEXT, 0xff22bbff).unwrap();
        let catalog = Catalog::new("es", "notes = Notas", &[("Notes", None, "notes")]).unwrap();
        ui.world
            .set(parent.0, Localization::CATALOG, Some(Arc::new(catalog)))
            .unwrap();
        commit(&mut ui, &mut window, &mut [&mut survivor]);
        assert_eq!(window.focus(), survivor_id);
        assert_eq!(window.nodes[&survivor_id].label.as_deref(), Some("Notas"));
        assert!(survivor.focused(&ui));
        assert_eq!(survivor.editor().text(), "seed β");
        assert_eq!(survivor.editor().selection(), selection);
        let label = ui.world.children(survivor.root()).next().unwrap();
        assert_eq!(ui.layout.label(label).unwrap().color, 0xff22bbff);
        assert_eq!(ui.binding_evaluations(), 1);
        let mut replacement = mount(
            &mut ui,
            parent,
            if first_removed { 0. } else { 70. },
            Lines::Single,
        );
        ui.world
            .set(replacement.root(), Theme::TEXT, 0x112233ff)
            .unwrap();
        commit(&mut ui, &mut window, &mut [&mut survivor, &mut replacement]);
        let replacement_label = ui.world.children(replacement.root()).next().unwrap();
        assert_eq!(
            ui.layout.label(replacement_label).unwrap().color,
            0x112233ff
        );
        assert_eq!(ui.layout.label(label).unwrap().color, 0xff22bbff);
        assert_eq!(window.focus(), survivor_id);
        assert!(
            window
                .request(&ui.world, old, Action::Focus, None)
                .is_none()
        );
        assert!(!replacement.accessible_request(&mut ui, delayed, &mut clipboard));
        assert_eq!(replacement.editor().text(), "seed");
        assert_eq!(
            survivor.command(&mut ui, Command::Undo, &mut clipboard),
            Outcome::Changed
        );
        assert_eq!(survivor.editor().text(), "seed");
    }
}

#[test]
fn wrapped_lines_reveal_the_caret_and_scroll_without_moving_selection() {
    let (mut ui, parent) = setup();
    let mut window = Window::default();
    let mut clipboard = MemoryClipboard::default();
    let mut field = mount(&mut ui, parent, 0., Lines::Multiple);
    commit(&mut ui, &mut window, &mut [&mut field]);
    assert!(field.focus(&mut ui));
    field.command(
        &mut ui,
        Command::Custom(Edit::SetValue("a long line of words ".repeat(20))),
        &mut clipboard,
    );
    field.command(&mut ui, Command::Custom(Edit::Newline), &mut clipboard);
    commit(&mut ui, &mut window, &mut [&mut field]);
    let offset = field.scroll_offset()[1];
    assert!(offset > 0.);
    let caret = field.caret(&ui).unwrap();
    assert!(caret.y >= 0. && caret.y + caret.size.height <= SIZE.height + 0.01);
    let id = window.focus();
    let selection = field.editor().selection();
    assert!(window.nodes[&id].children.len() > 3);
    let up = window
        .request(&ui.world, id, Action::ScrollUp, None)
        .unwrap();
    assert!(field.accessible_request(&mut ui, up, &mut clipboard));
    commit(&mut ui, &mut window, &mut [&mut field]);
    assert!(field.scroll_offset()[1] < offset);
    assert_eq!(field.editor().selection(), selection);
    field.command(
        &mut ui,
        Command::Custom(Edit::Insert("x".into())),
        &mut clipboard,
    );
    commit(&mut ui, &mut window, &mut [&mut field]);
    assert!(field.caret(&ui).is_some());
    field.scroll(-f32::MAX);
    commit(&mut ui, &mut window, &mut [&mut field]);
    assert!(field.point(&mut ui, [1., 1.], false, &mut clipboard));
    assert_eq!(field.editor().selection().1.byte, 0);
}

#[test]
fn single_line_ime_clipboard_and_accessible_graphemes() {
    let (mut ui, parent) = setup();
    let mut window = Window::default();
    let mut clipboard = MemoryClipboard::default();
    let mut field = mount(&mut ui, parent, 0., Lines::Single);
    commit(&mut ui, &mut window, &mut [&mut field]);
    assert!(field.focus(&mut ui));
    field.command(&mut ui, Command::SelectAll, &mut clipboard);
    field.preedit(&mut ui, "仮", Some((3, 3)));
    assert_eq!(field.editor().text(), "seed");
    assert_eq!(field.editor().display(), "仮");
    field.commit_ime(&mut ui, "a👩‍💻b\nlong long long long long");
    commit(&mut ui, &mut window, &mut [&mut field]);
    assert!(field.scroll_offset()[0] > 0.);
    assert!(!field.editor().text().contains('\n'));
    let id = window.focus();
    let run = window.nodes[&id].children[0];
    let position = |character_index| TextPosition {
        node: run,
        character_index,
    };
    let select = window
        .request(
            &ui.world,
            id,
            Action::SetTextSelection,
            Some(ActionData::SetTextSelection(TextSelection {
                anchor: position(1),
                focus: position(2),
            })),
        )
        .unwrap();
    assert!(field.accessible_request(&mut ui, select, &mut clipboard));
    assert_eq!(field.editor().selection().1.byte, "a👩‍💻".len());
    field.command(&mut ui, Command::Copy, &mut clipboard);
    let replace = window
        .request(
            &ui.world,
            id,
            Action::ReplaceSelectedText,
            Some(ActionData::Value("ok".into())),
        )
        .unwrap();
    assert!(field.accessible_request(&mut ui, replace, &mut clipboard));
    field.command(&mut ui, Command::Paste, &mut clipboard);
    assert!(field.editor().text().starts_with("aok👩‍💻b"));
}

#[test]
fn caret_tracks_the_theme_and_blinks_only_for_idle_insertion() {
    use syna_core::TextStyle;
    let (mut ui, parent) = setup();
    let mut field = mount(&mut ui, parent, 0., Lines::Multiple);
    let mut window = Window::default();
    commit(&mut ui, &mut window, &mut [&mut field]);
    assert!(field.focus(&mut ui));
    let label = ui.world.children(field.root()).next().unwrap();
    let marks = |ui: &Ui| {
        ui.world
            .resolve(label, TextStyle::DECORATIONS)
            .unwrap()
            .value
            .marks
    };
    let tick = |ui: &mut Ui, field: &mut MountedField, millis| {
        field.update(ui, SIZE);
        ui.update(
            Rect {
                size: Size {
                    width: 300.,
                    height: 180.,
                },
                ..Default::default()
            },
            Duration::from_millis(millis),
        )
        .unwrap()
    };
    assert_eq!(tick(&mut ui, &mut field, 0).next_deadline, None);
    assert_eq!(marks(&ui)[0].0.size.width, 2.);
    assert_eq!(
        marks(&ui)[0].1,
        ui.world.resolve(label, Theme::TEXT).unwrap().value
    );
    ui.world.set_theme(Theme::TEXT, Some(0xfffcf5ff)).unwrap();
    ui.blink_caret = true;
    assert_eq!(
        tick(&mut ui, &mut field, 10).next_deadline,
        Some(Duration::from_millis(510))
    );
    assert_eq!(marks(&ui)[0].1, 0xfffcf5ff);
    let caret = field.caret(&ui);
    let hidden = tick(&mut ui, &mut field, 510);
    assert_eq!(hidden.measured, 0);
    assert!(marks(&ui).is_empty());
    assert_eq!(field.caret(&ui), caret);
    let mut clipboard = MemoryClipboard::default();
    field.command(
        &mut ui,
        Command::Custom(Edit::Insert("X".into())),
        &mut clipboard,
    );
    assert_eq!(
        tick(&mut ui, &mut field, 650).next_deadline,
        Some(Duration::from_millis(1150))
    );
    assert_eq!(marks(&ui).len(), 1);
    tick(&mut ui, &mut field, 1150);
    assert!(marks(&ui).is_empty());
    ui.reduced_motion = true;
    assert_eq!(tick(&mut ui, &mut field, 1160).next_deadline, None);
    assert_eq!(marks(&ui).len(), 1);
    ui.reduced_motion = false;
    field.command(&mut ui, Command::SelectAll, &mut clipboard);
    assert_eq!(tick(&mut ui, &mut field, 1200).next_deadline, None);
    assert!(marks(&ui).len() > 1);
}

#[test]
fn multiline_color_clusters_survive_ime_copy_delete_and_paste() {
    use syna_edit::Clipboard;
    let (mut ui, parent) = setup();
    ui.layout.set_text(
        Text::new(
            [
                Arc::<[u8]>::from(dejavu::sans::regular()),
                include_bytes!("../../syna-text/tests/fonts/noto-emoji-subset.ttf")
                    .as_slice()
                    .into(),
            ],
            1024 * 1024,
        )
        .unwrap(),
        1.5,
    );
    let mut field = mount(&mut ui, parent, 0., Lines::Multiple);
    let mut window = Window::default();
    let mut clipboard = MemoryClipboard::default();
    commit(&mut ui, &mut window, &mut [&mut field]);
    assert!(field.focus(&mut ui));
    field.command(&mut ui, Command::SelectAll, &mut clipboard);
    let prefix = "Клуб ❤️\nمرحبا ";
    let mut value = prefix.to_owned();
    for cluster in ["🇺🇦", "1️⃣", "👍🏽", "👩‍💻"] {
        value.push_str(cluster);
    }
    field.commit_ime(&mut ui, &value);
    commit(&mut ui, &mut window, &mut [&mut field]);
    field.command(&mut ui, Command::SelectAll, &mut clipboard);
    field.command(&mut ui, Command::Copy, &mut clipboard);
    assert_eq!(clipboard.read().as_deref(), Some(value.as_str()));
    field.command(&mut ui, Command::Paste, &mut clipboard);
    for cluster in ["👩‍💻", "👍🏽", "1️⃣", "🇺🇦"] {
        value.truncate(value.len() - cluster.len());
        field.command(&mut ui, Command::Custom(Edit::Backspace), &mut clipboard);
        commit(&mut ui, &mut window, &mut [&mut field]);
        assert_eq!(field.editor().text(), value);
        assert!(field.caret(&ui).is_some());
    }
    assert_eq!(value, prefix);
}
