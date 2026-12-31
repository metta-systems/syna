use {
    core::time::Duration,
    std::sync::Arc,
    syna_commands::Command,
    syna_edit::{Caret, Clipboard, Edit, Lines, Operation, Selection},
    syna_layout::{Rect, Size},
    syna_markdown_view::MarkdownView,
    syna_text::Text,
    syna_text_field::TextField,
    syna_widgets::Ui,
};

#[derive(Default)]
struct LocalClipboard {
    text: Option<String>,
    failing: bool,
}

impl Clipboard for LocalClipboard {
    fn read(&mut self) -> Option<String> {
        self.text.clone()
    }

    fn write(&mut self, text: &str) -> bool {
        if self.failing {
            return false;
        }
        self.text = Some(text.into());
        true
    }
}

#[test]
fn rope_document_and_multiline_field_follow_the_same_edit_trace() {
    let mut ui = Ui::default();
    ui.layout.set_text(
        Text::new([Arc::<[u8]>::from(dejavu::sans::regular())], 1024 * 1024).unwrap(),
        1.,
    );
    let root = ui.row();
    let mut document = MarkdownView::mount(&mut ui, root, String::new());
    let size = Size {
        width: 360.,
        height: 240.,
    };
    document.resize(&mut ui, size);
    document.update(&mut ui).unwrap();
    ui.update(
        Rect {
            size,
            ..Default::default()
        },
        Duration::ZERO,
    )
    .unwrap();
    document.set_editing(&mut ui, true);
    let mut field = TextField::new(&mut ui, "", Lines::Multiple, 16., size.width).unwrap();
    let mut field_clipboard = LocalClipboard::default();
    let mut document_clipboard = LocalClipboard::default();

    let mut run = |operation: Operation, failing: bool, expected: &str| {
        field_clipboard.failing = failing;
        document_clipboard.failing = failing;
        field.command(&mut ui, operation.clone(), &mut field_clipboard);
        document.command(&mut ui, operation, &mut document_clipboard);
        assert_eq!(field.editor().text(), expected);
        assert_eq!(document.source(), expected);
        assert_eq!(field.editor().selection(), document.selection());
        assert_eq!(field_clipboard.text, document_clipboard.text);
        let (anchor, focus) = document.selection();
        assert!((Selection { anchor, focus }).valid(expected));
    };
    let original = "a👩‍💻b";
    run(
        Command::Custom(Edit::Insert(original.into())),
        false,
        original,
    );
    run(
        Command::Custom(Edit::Select {
            anchor: Caret::at(original.len() - 1),
            focus: Caret::at(1),
        }),
        false,
        original,
    );
    run(Command::Cut, true, original);
    run(Command::Cut, false, "ab");
    run(Command::Paste, false, original);
    run(Command::Custom(Edit::Backspace), false, "ab");
    run(Command::Custom(Edit::Newline), false, "a\nb");
    run(Command::Delete, false, "a\n");
    run(Command::Undo, false, "a\nb");
    run(Command::Redo, false, "a\n");
    run(Command::SelectAll, false, "a\n");
    run(Command::Custom(Edit::Insert("👩💻".into())), false, "👩💻");
    let middle = Caret::at("👩".len());
    run(
        Command::Custom(Edit::Select {
            anchor: middle,
            focus: middle,
        }),
        false,
        "👩💻",
    );
    run(
        Command::Custom(Edit::Insert("\u{200d}".into())),
        false,
        "👩‍💻",
    );
    run(
        Command::Custom(Edit::Select {
            anchor: middle,
            focus: middle,
        }),
        false,
        "👩‍💻",
    );
    run(Command::Custom(Edit::Backspace), false, "");
    run(Command::Undo, false, "👩‍💻");
    run(Command::SelectAll, false, "👩‍💻");
    let selection = document.selection();
    for preedit in ["に", "にほん", "日本"] {
        let cursor = Some((preedit.len(), preedit.len()));
        field.preedit(&mut ui, preedit, cursor);
        document.preedit(&mut ui, preedit.into(), cursor);
        field.reflow(&mut ui, 16., 40.);
        document.resize(&mut ui, Size { width: 40., ..size });
        document.update(&mut ui).unwrap();
        assert_eq!(field.editor().display(), preedit);
        assert_eq!(document.document().source(), preedit);
        assert_eq!(field.editor().text(), "👩‍💻");
        assert_eq!(document.source(), "👩‍💻");
        assert_eq!(
            field.editor().display_selection(),
            Some(document.display_selection())
        );
    }
    field.preedit(&mut ui, "", None);
    document.preedit(&mut ui, String::new(), None);
    assert_eq!(field.editor().display(), "👩‍💻");
    assert_eq!(document.document().source(), "👩‍💻");
    assert_eq!(field.editor().selection(), selection);
    assert_eq!(document.selection(), selection);
    field.preedit(&mut ui, "日本", Some((3, 3)));
    document.preedit(&mut ui, "日本".into(), Some((3, 3)));
    assert_eq!(field.editor().display(), "日本");
    assert_eq!(document.document().source(), "日本");
    assert_eq!(document.source(), "👩‍💻");
    assert_eq!(
        field.editor().display_selection(),
        Some(document.display_selection())
    );
    field.commit_ime(&mut ui, "日本");
    document.commit_ime(&mut ui, "日本");
    assert_eq!(document.source(), "日本");
    assert_eq!(field.editor().text(), "日本");
    for operation in [Command::Undo, Command::Redo] {
        field.command(&mut ui, operation.clone(), &mut field_clipboard);
        document.command(&mut ui, operation, &mut document_clipboard);
        assert_eq!(document.source(), field.editor().text());
        assert_eq!(document.selection(), field.editor().selection());
    }
}
