//! Exercise the Unix adapter before D-Bus transport, including on other desktops.
use {
    super::Bridge,
    accesskit::{ActionHandler, ActionRequest, TreeUpdate},
    accesskit_atspi_common::{
        Adapter, AdapterCallback, AppContext, Event, FullNodeId, InterfaceSet, PlatformNode, Role,
        State,
    },
    std::{
        sync::{Arc, mpsc},
        time::Duration,
    },
    syna_a11y::ScreenReader,
    syna_layout::{Rect, Size},
    syna_markdown_view::MarkdownView,
    syna_text::Text,
    syna_widgets::{ButtonStyle, Ui, form::Selection},
};

struct ActionSender(mpsc::Sender<ActionRequest>);

impl ActionHandler for ActionSender {
    fn do_action(&mut self, request: ActionRequest) {
        self.0.send(request).unwrap();
    }
}

struct NoEvents;

impl AdapterCallback for NoEvents {
    fn register_interfaces(&self, _: &Adapter, _: FullNodeId, _: InterfaceSet) {}
    fn unregister_interfaces(&self, _: &Adapter, _: FullNodeId, _: InterfaceSet) {}
    fn emit_event(&self, _: &Adapter, _: Event) {}
}

fn adapter(update: TreeUpdate) -> (Adapter, mpsc::Receiver<ActionRequest>) {
    let (sender, receiver) = mpsc::channel();
    let adapter = Adapter::new(
        &AppContext::new(None),
        NoEvents,
        update,
        true,
        Default::default(),
        ActionSender(sender),
    );
    (adapter, receiver)
}

fn children(adapter: &Adapter, node: &PlatformNode) -> Vec<PlatformNode> {
    node.map_children(|id| adapter.platform_node(id)).unwrap()
}

fn find(adapter: &Adapter, role: Role) -> PlatformNode {
    let mut pending = vec![adapter.platform_node(adapter.root_id())];
    while let Some(node) = pending.pop() {
        if node.role().unwrap() == role {
            return node;
        }
        pending.extend(children(adapter, &node));
    }
    panic!("missing {role:?}");
}

const VIEWPORT: Size = Size {
    width: 720.,
    height: 480.,
};

fn layout(ui: &mut Ui) {
    ui.update(
        Rect {
            size: VIEWPORT,
            ..Default::default()
        },
        Duration::ZERO,
    )
    .unwrap();
}

fn publish(ui: &mut Ui, bridge: &mut Bridge, view: &mut MarkdownView) -> TreeUpdate {
    view.update(ui).unwrap();
    layout(ui);
    let provider = view.accessibility_update(ui, &bridge.window);
    ui.accessibility(&mut bridge.window, "Reader", [provider]);
    bridge.update_for::<false>(1.)
}

struct NoClipboard;

impl syna_edit::Clipboard for NoClipboard {
    fn read(&mut self) -> Option<String> {
        panic!("unexpected clipboard read")
    }

    fn write(&mut self, _: &str) -> bool {
        panic!("unexpected clipboard write")
    }
}

#[test]
fn table_focus_and_unicode_selection_round_trip() {
    let mut ui = Ui::default();
    ui.layout.set_text(
        Text::new([Arc::<[u8]>::from(dejavu::sans::regular())], 1024 * 1024).unwrap(),
        1.,
    );
    let root = ui.column();
    let source = "Aאב 🦀 e\u{301}Z\n\n| Target | Direction |\n| --- | --- |\n| Vega | Overhead |";
    let mut view = MarkdownView::mount(&mut ui, root, source.into());
    view.resize(&mut ui, VIEWPORT);
    let mut bridge = Bridge::default();
    let (mut adapter, requests) = adapter(publish(&mut ui, &mut bridge, &mut view));
    let table = find(&adapter, Role::Table);
    let rows = children(&adapter, &table);
    assert_eq!(rows.len(), 2);
    for (row, expected) in rows
        .iter()
        .zip([["Target", "Direction"], ["Vega", "Overhead"]])
    {
        assert_eq!(row.role().unwrap(), Role::TableRow);
        let cells = children(&adapter, row);
        assert_eq!(cells.len(), 2);
        for (cell, text) in cells.iter().zip(expected) {
            assert_eq!(
                cell.role().unwrap(),
                if row.id() == rows[0].id() {
                    Role::ColumnHeader
                } else {
                    Role::TableCell
                }
            );
            assert_eq!(children(&adapter, cell)[0].name().unwrap(), text);
        }
    }
    let apply =
        |ui: &mut Ui, bridge: &mut Bridge, view: &mut MarkdownView, adapter: &mut Adapter| {
            let action = requests.try_recv().unwrap();
            let request = bridge
                .request(&ui.world, action.target_node, action.action, action.data)
                .unwrap();
            view.accessible_request(ui, request, &mut NoClipboard);
            adapter.update(publish(ui, bridge, view));
        };
    let cell = children(&adapter, &rows[1]).pop().unwrap();
    assert!(cell.grab_focus().unwrap());
    apply(&mut ui, &mut bridge, &mut view, &mut adapter);
    assert!(
        children(&adapter, &cell)[0]
            .state()
            .contains(State::Focused)
    );

    view.set_editing(&mut ui, true);
    adapter.update(publish(&mut ui, &mut bridge, &mut view));
    assert!(table.state().contains(State::Defunct));
    let editor = find(&adapter, Role::Entry);
    assert!(editor.state().contains(State::Editable));
    assert_eq!(
        editor.character_count().unwrap(),
        source.chars().count() as i32
    );
    assert_eq!(editor.text(1, 8).unwrap(), "אב 🦀 e\u{301}");
    assert!(editor.set_selection(0, 1, 8).unwrap());
    apply(&mut ui, &mut bridge, &mut view, &mut adapter);
    assert_eq!(editor.selection(0).unwrap(), (1, 8));
    let (anchor, focus) = view.selection();
    assert_eq!(&source[anchor.byte..focus.byte], "אב 🦀 e\u{301}");
    assert!(editor.set_caret_offset(5).unwrap());
    apply(&mut ui, &mut bridge, &mut view, &mut adapter);
    assert_eq!(editor.caret_offset().unwrap(), 5);
    assert_eq!(editor.n_selections().unwrap(), 0);
}

#[test]
fn choice_states_and_actions_survive_reader_overrides() {
    let mut ui = Ui::default();
    let parent = ui.column();
    let check = Selection::CheckBox.button(&mut ui, parent, "Blink caret", false);
    Selection::Radio.button(&mut ui, parent, "Option", true);
    let tab = Selection::Tab.button(&mut ui, parent, "Overview", false);
    let mut bridge = Bridge::default();
    let publish = |ui: &mut Ui, bridge: &mut Bridge| {
        layout(ui);
        ui.accessibility(&mut bridge.window, "Choices", []);
        bridge.update_for::<false>(1.)
    };
    let (mut adapter, requests) = adapter(publish(&mut ui, &mut bridge));
    let checkbox = find(&adapter, Role::CheckBox);
    let header = find(&adapter, Role::PageTab);
    assert!(
        find(&adapter, Role::RadioButton)
            .state()
            .contains(State::Checked)
    );
    assert!(!header.state().contains(State::Selected));
    assert!(!checkbox.state().contains(State::Checked));
    assert!(checkbox.do_action(0).unwrap());
    let action = requests.try_recv().unwrap();
    let request = bridge
        .request(&ui.world, action.target_node, action.action, action.data)
        .unwrap();
    assert_eq!(
        ui.accessible_action(&request),
        Some(syna_widgets::Action::Activate(check))
    );
    Selection::CheckBox.apply(&mut ui, check, "Blink caret", true);
    Selection::Tab.apply(&mut ui, tab, "Overview", true);
    for status in [
        Some(ScreenReader::Active),
        Some(ScreenReader::Inactive),
        None,
    ] {
        ui.set_screen_reader_override(status);
        adapter.update(publish(&mut ui, &mut bridge));
        assert_eq!(
            ui.accessibility_preferences().screen_reader,
            status.unwrap_or(ScreenReader::Unknown)
        );
        assert!(checkbox.state().contains(State::Checked));
        assert!(header.state().contains(State::Selected));
    }
}

#[test]
fn recycled_list_reports_one_based_positions_and_full_total() {
    use syna_widgets::list::{KeyedList, ListAction};
    let mut ui = Ui::default();
    let mut list = KeyedList::new(&mut ui);
    let mut bridge = Bridge::default();
    list.replace((0..100_000).map(|key| (key, 20.)));
    list.resize(VIEWPORT, |_| 20.);
    list.apply(ListAction::Focus(true));
    let mut publish = |action| {
        list.apply(action);
        list.reconcile(&mut ui, |ui, _| ui.column());
        layout(&mut ui);
        let state = list.semantics(|key| format!("Entry {key}"));
        let tree = list.accessibility(&ui, state, "Entries", "Entry", "entries", None);
        ui.accessibility(&mut bridge.window, "List", [tree]);
        bridge.update_for::<false>(1.)
    };
    let (mut adapter, _requests) = adapter(publish(ListAction::First));
    let list = find(&adapter, Role::ListBox);
    let focused = |adapter: &Adapter, position: &str| {
        let items = children(adapter, &list);
        let item = items
            .into_iter()
            .find(|item| item.state().contains(State::Focused))
            .unwrap();
        assert_eq!(item.role().unwrap(), Role::ListItem);
        let attributes = item.attributes().unwrap();
        assert_eq!(attributes["posinset"], position);
        assert_eq!(attributes["setsize"], "100000");
        item
    };
    let first = focused(&adapter, "1");
    adapter.update(publish(ListAction::Last));
    assert!(first.state().contains(State::Defunct));
    let last = focused(&adapter, "100000");
    adapter.update(publish(ListAction::First));
    assert!(last.state().contains(State::Defunct));
    focused(&adapter, "1");
}

#[test]
fn menu_exposes_disabled_state_and_restores_focus_on_dismissal() {
    let mut ui = Ui::default();
    let trigger = ui.column().button(&mut ui, "Actions");
    let menu = ui.column();
    let buttons = ["Save", "Remove"].map(|name| menu.button(&mut ui, name));
    ui.world
        .set(buttons[1].0, ButtonStyle::ENABLED, false)
        .unwrap();
    layout(&mut ui);
    ui.change_focus(|input, world| {
        assert!(input.focus_entity(world, trigger.0));
        assert!(input.push_scope(world, menu.0));
        assert!(input.focus_entity(world, buttons[0].0));
    });
    let items = buttons.iter().map(|button| {
        let state = ui.semantics(button.0).unwrap();
        (button.0, state.name.to_string(), state.enabled)
    });
    let provider = ui.accessible_menu(menu.0, "Actions", items);
    let mut bridge = Bridge::default();
    ui.accessibility(&mut bridge.window, "Test", [provider]);
    let (mut adapter, requests) = adapter(bridge.update_for::<false>(1.));
    let items = children(&adapter, &find(&adapter, Role::Menu));
    assert_eq!(items.len(), 2);
    assert_eq!(items[0].role().unwrap(), Role::MenuItem);
    assert!(items[0].state().contains(State::Focused));
    assert!(!items[1].state().contains(State::Enabled));
    assert!(!items[1].supports_action().unwrap());
    assert!(items[0].do_action(0).unwrap());
    let action = requests.try_recv().unwrap();
    let request = bridge
        .request(&ui.world, action.target_node, action.action, action.data)
        .unwrap();
    assert_eq!(
        ui.accessible_menu_action(menu.0, &buttons, request),
        Some(0)
    );
    ui.change_focus(|input, world| input.pop_scope(world));
    ui.world.despawn(menu.0);
    layout(&mut ui);
    ui.accessibility(&mut bridge.window, "Test", []);
    adapter.update(bridge.update_for::<false>(1.));
    assert!(items[0].state().contains(State::Defunct));
    assert!(
        find(&adapter, Role::Button)
            .state()
            .contains(State::Focused)
    );
}
