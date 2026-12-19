use super::*;
use syna::{
    commands::Status,
    edit::{Command::Custom, Editor, Lines},
};

fn start() -> Chat {
    let mut chat = Chat::new(100_000);
    chat.ui.reduced_motion = true;
    chat.resize(Size {
        width: 420.,
        height: 600.,
    });
    chat.frame(Duration::ZERO);
    key_pressed(
        &mut chat,
        &Key::Named(NamedKey::F2),
        false,
        Modifiers::default(),
    );
    chat.frame(Duration::ZERO);
    chat
}
fn insert(chat: &mut Chat, text: &str) {
    edit_key(
        chat,
        &Key::Character(text.into()),
        Some(text),
        Modifiers::default(),
    );
}
fn enter(chat: &mut Chat, modifiers: Modifiers) {
    edit_key(chat, &Key::Named(NamedKey::Enter), Some("\r"), modifiers);
}

#[test]
fn application_selects_enter_binding_independently_of_line_policy() {
    let mut chat = start();
    chat.edit(Command::SelectAll);
    insert(&mut chat, "first");
    enter(
        &mut chat,
        Modifiers {
            shift: true,
            ..Default::default()
        },
    );
    insert(&mut chat, "second");
    let document_enter = keys::editor_key(
        &Key::Named(NamedKey::Enter),
        Some("\r"),
        Modifiers::default(),
        Edit::Newline,
    )
    .unwrap();
    assert_eq!(
        Editor::new("", Lines::Single).status(&document_enter),
        Status::Disabled
    );
    chat.edit(document_enter);
    assert_eq!(
        chat.session.as_ref().unwrap().field.editor().text(),
        "first\nsecond\n"
    );
    enter(&mut chat, Modifiers::default());
    chat.frame(Duration::ZERO);
    assert!(chat.session.is_none());
    assert!(chat.semantics().items[0].name.contains("first\nsecond\n"));
}

#[test]
fn ime_and_recycling_preserve_the_draft_and_cancel_restores_original() {
    let mut chat = start();
    let original = chat.semantics().items[0].name.clone();
    let first = chat.session.as_ref().unwrap().label.unwrap();
    chat.edit(Command::SelectAll);
    ime(&mut chat, Ime::Preedit("か".into(), Some((3, 3))));
    enter(&mut chat, Modifiers::default());
    assert!(chat.session.is_some());
    ime(&mut chat, Ime::Preedit("".into(), None));
    ime(&mut chat, Ime::Commit("仮".into()));
    assert_eq!(chat.session.as_ref().unwrap().field.editor().text(), "仮");
    chat.frame(Duration::ZERO);
    chat.action(ListAction::Scroll(2500.));
    chat.frame(Duration::ZERO);
    assert!(!chat.ui.world.contains(first));
    assert!(chat.session.as_ref().unwrap().label.is_none());
    chat.action(ListAction::Scroll(-2500.));
    chat.frame(Duration::ZERO);
    let session = chat.session.as_ref().unwrap();
    assert_ne!(session.label, Some(first));
    assert_eq!(session.field.editor().selection().1.byte, 3);
    assert_eq!(
        chat.ui
            .layout
            .label(session.label.unwrap())
            .unwrap()
            .accessible_name,
        "仮"
    );
    chat.edit(Custom(Edit::Cancel));
    chat.frame(Duration::ZERO);
    assert_eq!(chat.semantics().items[0].name, original);
}

#[test]
fn shaping_matches_painted_mixed_text_after_reflow_and_pointer_selection() {
    let mut chat = start();
    chat.edit(Command::SelectAll);
    insert(
        &mut chat,
        "hello שלום مرحبا wrap across lines e\u{301} and continue here",
    );
    chat.resize(Size {
        width: 340.,
        height: 600.,
    });
    chat.frame(Duration::ZERO);
    let session = chat.session.as_ref().unwrap();
    let painted = chat
        .ui
        .layout
        .label(session.label.unwrap())
        .unwrap()
        .paragraph
        .as_ref()
        .unwrap();
    assert_eq!(painted, &session.field.view().shape.paragraph);
    assert!(painted.lines.len() > 1);
    let bounds = chat.editor_bounds().unwrap();
    let start = [bounds.x + 1., bounds.y + 4.];
    chat.edit_pointer(start, Some(true), false);
    chat.edit_pointer([bounds.x + 60., bounds.y + 4.], None, false);
    chat.edit_pointer(start, Some(false), false);
    chat.frame(Duration::ZERO);
    let session = chat.session.as_ref().unwrap();
    assert_ne!(
        session.field.editor().selection().0,
        session.field.editor().selection().1
    );
    assert!(session.field.view().decorations.marks.len() > 1);
    chat.edit(Command::SelectAll);
    chat.edit(Command::Delete);
    chat.frame(Duration::ZERO);
    assert_eq!(chat.session.as_ref().unwrap().field.editor().text(), "");
    assert!(chat.caret_bounds().unwrap().size.height > 0.);
}

#[test]
fn accessible_runs_round_trip_graphemes_and_reject_old_sessions() {
    use accesskit::{Action, ActionData, Role, TextPosition, TextSelection};
    let mut chat = start();
    let first = accessibility::tree(&mut chat, 1.).focus;
    let value = "e\u{301} שלום\nnext";
    accessibility::request(
        &mut chat,
        first,
        Action::SetValue,
        Some(ActionData::Value(value.into())),
    );
    chat.frame(Duration::ZERO);
    let tree = accessibility::tree(&mut chat, 1.5);
    let node = |id| {
        &tree
            .nodes
            .iter()
            .find(|(target, _)| *target == id)
            .unwrap()
            .1
    };
    let field = node(first);
    assert_eq!(field.role(), Role::MultilineTextInput);
    assert_eq!(field.value(), Some(value));
    assert_eq!(field.children().len(), 2);
    assert_eq!(field.text_selection().unwrap().focus.character_index, 4);
    let run = field.children()[0];
    assert_eq!(node(run).character_lengths()[0], 3);
    let position = |index| TextPosition {
        node: run,
        character_index: index,
    };
    let selection = TextSelection {
        anchor: position(0),
        focus: position(1),
    };
    accessibility::request(
        &mut chat,
        first,
        Action::SetTextSelection,
        Some(ActionData::SetTextSelection(selection)),
    );
    accessibility::request(
        &mut chat,
        first,
        Action::ReplaceSelectedText,
        Some(ActionData::Value("OK".into())),
    );
    chat.frame(Duration::ZERO);
    assert_eq!(
        chat.session.as_ref().unwrap().field.editor().text(),
        "OK שלום\nnext"
    );
    chat.edit(Custom(Edit::Cancel));
    key_pressed(
        &mut chat,
        &Key::Named(NamedKey::F2),
        false,
        Modifiers::default(),
    );
    chat.frame(Duration::ZERO);
    accessibility::request(
        &mut chat,
        first,
        Action::SetValue,
        Some(ActionData::Value("stale".into())),
    );
    assert_ne!(
        chat.session.as_ref().unwrap().field.editor().text(),
        "stale"
    );
}

#[test]
fn single_line_stays_unwrapped_with_a_visible_caret() {
    use syna::{prelude::*, widgets::EditorView};
    let mut chat = start();
    let editor = Editor::new("an extremely long line\nwith a pasted break", Lines::Single);
    let view = EditorView::new(&mut chat.ui.layout, &editor, 16., 90.).unwrap();
    assert_eq!(view.shape.paragraph.lines.len(), 1);
    assert!(view.decorations.scroll > 0.);
    assert!(view.caret.x + view.caret.size.width <= 90.);
    let label = chat.session.as_ref().unwrap().label.unwrap();
    view.present(&mut chat.ui, LabelHandle(label), &editor);
    chat.frame(Duration::ZERO);
    let painted = chat
        .ui
        .layout
        .label(label)
        .unwrap()
        .paragraph
        .as_ref()
        .unwrap();
    assert_eq!(painted, &view.shape.paragraph);
}

#[test]
fn deletion_and_remount_keep_edits_scoped_to_one_key() {
    let mut chat = start();
    chat.edit(Custom(Edit::SetValue("my revision".into())));
    chat.edit(Custom(Edit::Commit));
    chat.action(ListAction::Select(8));
    chat.frame(Duration::ZERO);
    assert!(
        !chat
            .semantics()
            .items
            .iter()
            .find(|row| row.key == 8)
            .unwrap()
            .name
            .contains("my revision")
    );
    chat.action(ListAction::First);
    chat.frame(Duration::ZERO);
    assert!(chat.semantics().items[0].name.contains("my revision"));
    chat.context_for(0);
    chat.frame(Duration::ZERO);
    chat.run_command(Command::Custom(chat::menu::MessageCommand::Edit));
    chat.frame(Duration::ZERO);
    assert_eq!(
        chat.session.as_ref().unwrap().field.editor().text(),
        "my revision"
    );
    chat.context_for(0);
    chat.frame(Duration::ZERO);
    chat.run_command(Command::Delete);
    chat.frame(Duration::ZERO);
    assert!(chat.session.is_none());
    assert_eq!(chat.list.selected(), Some(1));
}

#[test]
fn visual_navigation_and_focus_loss_preserve_graphemes() {
    let mut chat = start();
    chat.edit(Custom(Edit::SetValue("A👩‍💻".into())));
    edit_key(
        &mut chat,
        &Key::Named(NamedKey::ArrowLeft),
        None,
        Modifiers {
            shift: true,
            ..Default::default()
        },
    );
    let (anchor, focus) = chat.session.as_ref().unwrap().field.editor().selection();
    assert_eq!(anchor.byte, "A👩‍💻".len());
    assert_eq!(focus.byte, 1);
    ime(&mut chat, Ime::Preedit("か".into(), Some((3, 3))));
    chat.window_focus(false, Duration::ZERO);
    chat.frame(Duration::ZERO);
    assert_eq!(
        chat.session.as_ref().unwrap().field.editor().display(),
        "A👩‍💻"
    );
    chat.window_focus(true, Duration::ZERO);
    edit_key(
        &mut chat,
        &Key::Named(NamedKey::Backspace),
        None,
        Modifiers::default(),
    );
    assert_eq!(chat.session.as_ref().unwrap().field.editor().text(), "A");
}

#[test]
fn empty_and_trailing_lines_have_an_accessible_caret() {
    let mut chat = start();
    for value in ["", "first\n", "first\n\n"] {
        chat.edit(Custom(Edit::SetValue(value.into())));
        chat.frame(Duration::ZERO);
        let tree = accessibility::tree(&mut chat, 1.);
        let (_, field) = tree.nodes.iter().find(|(id, _)| *id == tree.focus).unwrap();
        assert_eq!(field.value(), Some(value));
        let caret = field.text_selection().unwrap().focus;
        assert_eq!(Some(&caret.node), field.children().last());
        assert_eq!(caret.character_index, 0);
        assert!(chat.caret_bounds().unwrap().size.height > 0.);
    }
}

#[test]
fn check_mark_emoji_has_ink_in_the_painted_message() {
    let mut chat = start();
    chat.edit(Command::SelectAll);
    insert(&mut chat, "✅");
    chat.frame(Duration::ZERO);
    let session = chat.session.as_ref().unwrap();
    let label = chat.ui.layout.label(session.label.unwrap()).unwrap();
    assert_eq!(label.accessible_name, "✅");
    let paragraph = label.paragraph.as_ref().unwrap();
    assert_eq!(paragraph.missing, 0);
    assert!(paragraph.ink.is_some());
    assert_eq!(paragraph, &session.field.view().shape.paragraph);
}

#[test]
fn transformed_editor_projects_runs_caret_and_selection_after_scrolling() {
    use syna::{core::PaintStyle, paint::Affine};
    let mut chat = start();
    let root = chat.list.root.0;
    let original = chat.editor_bounds().unwrap();
    let original_caret = chat.caret_bounds().unwrap();
    let transform = Affine::scale_non_uniform(0.75, 0.8);
    chat.ui
        .world
        .set(root, PaintStyle::TRANSFORM, transform)
        .unwrap();
    chat.action(ListAction::Scroll(8.));
    chat.frame(Duration::ZERO);
    let bounds = chat.editor_bounds().unwrap();
    let caret = chat.caret_bounds().unwrap();
    let check = |actual: f32, expected: f32| {
        assert!((actual - expected).abs() < 0.01, "{actual} vs {expected}")
    };
    let project_y = |y: f32| chat::HEADER + (y - chat::HEADER - 8.) * 0.8;
    check(bounds.x, original.x * 0.75);
    check(bounds.y, project_y(original.y));
    check(caret.x, original_caret.x * 0.75);
    check(caret.y, project_y(original_caret.y));
    check(caret.size.height, original_caret.size.height * 0.8);
    let tree = accessibility::tree(&mut chat, 1.5);
    let field = &tree
        .nodes
        .iter()
        .find(|(id, _)| *id == tree.focus)
        .unwrap()
        .1;
    let line = &tree
        .nodes
        .iter()
        .find(|(id, _)| *id == field.children()[0])
        .unwrap()
        .1;
    check(field.bounds().unwrap().x0 as f32, bounds.x * 1.5);
    check(line.bounds().unwrap().y0 as f32, bounds.y * 1.5);
    chat.edit_pointer([bounds.x + 1., bounds.y + 2.], Some(true), false);
    assert_eq!(
        chat.session
            .as_ref()
            .unwrap()
            .field
            .editor()
            .selection()
            .1
            .byte,
        0
    );
    chat.edit_pointer([bounds.x + 36., bounds.y + 2.], None, false);
    let selection = chat.session.as_ref().unwrap().field.editor().selection();
    assert_ne!(selection.0, selection.1);
    chat.ui
        .world
        .set(root, PaintStyle::TRANSFORM, Affine::scale(0.))
        .unwrap();
    chat.frame(Duration::ZERO);
    assert!(chat.caret_bounds().is_none());
    chat.ui.world.clear(root, PaintStyle::TRANSFORM).unwrap();
    chat.frame(Duration::ZERO);
    assert_eq!(
        chat.session.as_ref().unwrap().field.editor().selection(),
        selection
    );
    assert!(chat.caret_bounds().is_some());
}
