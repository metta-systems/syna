use std::{sync::Arc, time::Duration};
use syna::{
    a11y::{Action, ActionData, Role, TextPosition, TextSelection, Window},
    edit::{Clipboard, Movement},
    prelude::{Rect, ScreenReader, Size, Ui},
    text::Text,
};
use syna_markdown_view::MarkdownView;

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
    assert_eq!(window.nodes[&syna::a11y::ROOT].children.len(), 3);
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
    let run = window.nodes[&editor].children[0];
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
    let catalog = syna::l10n::Catalog::new(
        "he",
        "source = מקור",
        &[("Markdown source", None, "source")],
    )
    .unwrap();
    ui.world
        .set(
            first.root(),
            syna::prelude::Localization::CATALOG,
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
        Some(syna::Action::Activate(button))
    );
}
