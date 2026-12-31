use {
    core::time::Duration,
    std::sync::Arc,
    syna_a11y::{Action, ActionData, Role, ScreenReader, TextPosition, TextSelection, Window},
    syna_edit::{Clipboard, Movement},
    syna_layout::{Rect, Size},
    syna_markdown_view::MarkdownView,
    syna_text::Text,
    syna_widgets::Ui,
};

struct NoClipboard;

impl Clipboard for NoClipboard {
    fn read(&mut self) -> Option<String> {
        None
    }

    fn write(&mut self, _: &str) -> bool {
        false
    }
}

#[test]
fn two_documents_share_a_window_without_sharing_focus_keys_or_actions() {
    let mut ui = Ui::default();
    ui.layout.set_text(
        Text::new([Arc::<[u8]>::from(dejavu::sans::regular())], 1024 * 1024).unwrap(),
        1.,
    );
    let root = ui.row();
    let mut first = MarkdownView::mount(&mut ui, root, "a👩‍💻b\n\n[one](https://one)".into());
    let mut second = MarkdownView::mount(&mut ui, root, "Other\n\n[two](https://two)".into());
    let button = root.button(&mut ui, "Save");
    let bounds = Rect {
        size: Size {
            width: 800.,
            height: 300.,
        },
        ..Default::default()
    };
    let viewport = Size {
        width: 300.,
        height: 300.,
    };
    let mut window = Window::default();
    let refresh =
        |ui: &mut Ui, window: &mut Window, first: &mut MarkdownView, second: &mut MarkdownView| {
            for view in [&mut *first, &mut *second] {
                view.resize(ui, viewport);
                view.update(ui).unwrap();
            }
            ui.update(bounds, Duration::ZERO).unwrap();
            ui.accessibility(
                window,
                "Documents",
                [first.accessibility(ui), second.accessibility(ui)],
            );
        };
    refresh(&mut ui, &mut window, &mut first, &mut second);
    assert_eq!(first.key(0), second.key(0));
    assert_eq!(window.nodes[&syna_a11y::ROOT].children.len(), 3);
    let document = &window.nodes[&window.nodes[&syna_a11y::ROOT].children[0]];
    let paragraph = &window.nodes[&document.children[0]];
    assert_eq!(paragraph.role, Role::Label);
    assert_eq!(paragraph.value.as_deref(), Some("a👩‍💻b"));
    assert_eq!(window.nodes[&paragraph.children[0]].role, Role::TextRun);
    let links: Vec<_> = window
        .nodes
        .iter()
        .filter(|(_, node)| node.role == Role::Link)
        .map(|(&id, _)| id)
        .collect();
    assert_eq!(links.len(), 2);
    let click = window
        .request(&ui.world, links[0], Action::Click, None)
        .unwrap();
    assert_eq!(click.owner, first.root());
    assert_eq!(
        first
            .accessible_request(&mut ui, click, &mut NoClipboard)
            .as_deref(),
        Some("https://one")
    );
    assert_eq!(ui.input().focus(), Some(first.root()));
    assert!(second.destination().is_none());
    assert!(!first.navigate_reading(&ui, Movement::Up));
    ui.system_accessibility.screen_reader = ScreenReader::Active;
    assert!(!second.navigate_reading(&ui, Movement::Up));
    assert!(first.navigate_reading(&ui, Movement::Up));
    assert!(first.reading_focused());
    ui.system_accessibility.screen_reader = ScreenReader::Inactive;
    assert!(!first.navigate_reading(&ui, Movement::Down));
    ui.set_screen_reader_override(Some(ScreenReader::Active));
    first.set_editing(&mut ui, true);
    assert!(!first.navigate_reading(&ui, Movement::Up));
    refresh(&mut ui, &mut window, &mut first, &mut second);
    let editor = window.focus();
    let run = window.nodes[&editor].child(0).unwrap();
    let other_run = *window
        .nodes
        .iter()
        .find(|(_, node)| node.role == Role::TextRun && node.value.as_deref() == Some("Other\n"))
        .unwrap()
        .0;
    let select = |node| {
        window.request(
            &ui.world,
            editor,
            Action::SetTextSelection,
            Some(ActionData::SetTextSelection(TextSelection {
                anchor: TextPosition {
                    node: run,
                    character_index: 1,
                },
                focus: TextPosition {
                    node,
                    character_index: 2,
                },
            })),
        )
    };
    assert!(select(other_run).is_none());
    let selection = select(run).unwrap();
    first.accessible_request(&mut ui, selection, &mut NoClipboard);
    let selected = first.selection();
    first.preedit(&mut ui, "אב".into(), None);
    let catalog = syna_l10n::Catalog::new(
        "he",
        "source = מקור",
        &[("Markdown source", None, "source")],
    )
    .unwrap();
    ui.world
        .set(
            first.root(),
            syna_widgets::Localization::CATALOG,
            Some(Arc::new(catalog)),
        )
        .unwrap();
    refresh(&mut ui, &mut window, &mut first, &mut second);
    assert!(first.composing());
    assert_eq!(first.selection(), selected);
    assert_eq!(window.focus(), editor);
    assert_eq!(ui.input().focus(), Some(first.root()));
    assert_eq!(window.nodes[&editor].label.as_deref(), Some("מקור"));
    assert!(
        window
            .nodes
            .values()
            .any(|node| node.label.as_deref() == Some("Markdown document"))
    );
    assert_eq!(second.source().to_string(), "Other\n\n[two](https://two)");
    first.commit_ime(&mut ui, "");
    refresh(&mut ui, &mut window, &mut first, &mut second);
    first.preedit(&mut ui, "´".into(), None);
    assert!(first.composing());
    assert!(second.focus(&mut ui));
    refresh(&mut ui, &mut window, &mut first, &mut second);
    assert!(!first.composing());
    assert_eq!(first.selection(), selected);
    assert!(first.document().source().starts_with("a👩‍💻b"));
    assert_eq!(ui.input().focus(), Some(second.root()));
    assert!(first.focus(&mut ui));
    refresh(&mut ui, &mut window, &mut first, &mut second);
    let replace = window
        .request(
            &ui.world,
            editor,
            Action::ReplaceSelectedText,
            Some(ActionData::Value("X".into())),
        )
        .unwrap();
    first.accessible_request(&mut ui, replace, &mut NoClipboard);
    assert!(first.source().to_string().starts_with("aXb"));
    assert_eq!(second.source().to_string(), "Other\n\n[two](https://two)");
    first.unmount(&mut ui);
    assert!(
        window
            .request(&ui.world, editor, Action::Focus, None)
            .is_none()
    );
    let mut replacement = MarkdownView::mount(&mut ui, root, "New".into());
    refresh(&mut ui, &mut window, &mut replacement, &mut second);
    assert!(
        window
            .request(&ui.world, links[0], Action::Click, None)
            .is_none()
    );
    assert_eq!(
        window
            .request(&ui.world, links[1], Action::Click, None)
            .unwrap()
            .owner,
        second.root()
    );
    let save = *window
        .nodes
        .iter()
        .find(|(_, node)| node.role == Role::Button)
        .unwrap()
        .0;
    let click = window
        .request(&ui.world, save, Action::Click, None)
        .unwrap();
    assert_eq!(
        ui.accessible_action(&click),
        Some(syna_widgets::Action::Activate(button))
    );
}

#[test]
fn lazy_reading_reveals_neighbors_pins_focus_and_retires_old_actions() {
    use syna_a11y::Materialization;
    let mut ui = Ui::default();
    ui.layout.set_text(
        Text::new([Arc::<[u8]>::from(dejavu::sans::regular())], 1024 * 1024).unwrap(),
        1.,
    );
    let root = ui.column();
    let mut view = MarkdownView::mount(
        &mut ui,
        root,
        (0..1000)
            .map(|index| format!("Paragraph {index}\n\n"))
            .collect(),
    );
    let size = Size {
        width: 320.,
        height: 180.,
    };
    view.resize(&mut ui, size);
    let mut window = Window::default();
    let refresh = |ui: &mut Ui, view: &mut MarkdownView, window: &mut Window| {
        view.update(ui).unwrap();
        ui.update(
            Rect {
                size,
                ..Default::default()
            },
            Duration::ZERO,
        )
        .unwrap();
        let tree = view.accessibility_update(ui, window);
        ui.accessibility(window, "Reader", [tree]);
    };
    refresh(&mut ui, &mut view, &mut window);
    assert!(window.nodes.len() < 40);
    let first = window
        .nodes
        .iter()
        .find(|(_, node)| node.value.as_deref() == Some("Paragraph 0"))
        .unwrap();
    let first = *first.0;
    let (&neighbor, label) = window
        .nodes
        .iter()
        .find(|(_, node)| node.role == Role::Label && node.bounds.is_none())
        .unwrap();
    assert_eq!(label.total, Some(1000));
    let request = window
        .request(&ui.world, neighbor, Action::Focus, None)
        .unwrap();
    view.accessible_request(&mut ui, request, &mut NoClipboard);
    refresh(&mut ui, &mut view, &mut window);
    assert_eq!(window.focus(), neighbor);
    assert!(window.nodes[&neighbor].bounds.is_some());
    view.scroll(20_000.);
    refresh(&mut ui, &mut view, &mut window);
    assert_eq!(window.focus(), neighbor);
    assert!(window.nodes[&neighbor].bounds.is_none());
    assert!(
        window
            .request(&ui.world, first, Action::Focus, None)
            .is_none()
    );
    let request = window
        .request(
            &ui.world,
            window
                .id(view.root(), view.accessibility(&ui).root)
                .unwrap(),
            Action::ScrollDown,
            None,
        )
        .unwrap();
    view.accessible_request(&mut ui, request, &mut NoClipboard);
    refresh(&mut ui, &mut view, &mut window);
    assert!(window.nodes[&window.focus()].bounds.is_some());
    assert!(
        window
            .request(&ui.world, neighbor, Action::Focus, None)
            .is_none()
    );
    window.materialization = Materialization::Complete;
    refresh(&mut ui, &mut view, &mut window);
    assert_eq!(
        window
            .nodes
            .values()
            .filter(|node| node.role == Role::Label)
            .count(),
        1000
    );
    window.materialization = Materialization::default();
    refresh(&mut ui, &mut view, &mut window);
    assert!(window.nodes.len() < 40);
}
