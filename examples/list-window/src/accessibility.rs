use super::chat::HEADER;
use super::chat::{Chat, menu::ITEMS};
use accesskit::{Action, Node, NodeId, Rect, Role, Tree, TreeUpdate};
use syna::{
    ListAction,
    commands::{self, Status},
};

const MENU_BASE: u64 = 1 << 63;
fn menu_id(serial: u64) -> u64 {
    MENU_BASE + serial * 4
}
fn screen(rect: syna::Rect, scale: f64) -> Rect {
    Rect {
        x0: f64::from(rect.x) * scale,
        y0: f64::from(rect.y) * scale,
        x1: f64::from(rect.x + rect.size.width) * scale,
        y1: f64::from(rect.y + rect.size.height) * scale,
    }
}

const WINDOW: NodeId = NodeId(0);
const LIST: NodeId = NodeId(1);
// This demo's message keys are 0..100_000.
pub fn tree(chat: &Chat, scale: f64) -> TreeUpdate {
    let state = chat.semantics();
    let mut root = Node::new(Role::Window);
    root.set_label("Field notes");
    root.push_child(LIST);
    // accesskit_macos 0.22.2 builds AXRows from mounted children and ignores
    // set size and position. Avoid a second, viewport-relative VoiceOver count.
    let mut list = if cfg!(target_os = "macos") {
        let mut group = Node::new(Role::Group);
        group.set_label(format!(
            "{} messages. Activate to toggle saved status.",
            state.total
        ));
        group
    } else {
        let mut list = Node::new(Role::ListBox);
        list.set_label("Messages. Activate to toggle saved status.");
        list
    };
    list.set_size_of_set(state.total);
    list.set_scroll_y(state.offset * scale);
    list.set_scroll_y_min(0.);
    list.set_scroll_y_max(state.max_offset * scale);
    list.set_bounds(Rect {
        x0: 0.,
        y0: f64::from(HEADER) * scale,
        x1: f64::from(state.viewport.width) * scale,
        y1: f64::from(HEADER + state.viewport.height) * scale,
    });
    for action in [Action::Focus, Action::ScrollDown, Action::ScrollUp] {
        list.add_action(action)
    }
    let mut nodes = vec![(WINDOW, root)];
    let mut focus = if state.focused { LIST } else { WINDOW };
    for item in state.items {
        let id = NodeId(item.key + 2);
        let selected = state.selected == Some(item.key);
        let mut node = if cfg!(target_os = "macos") {
            let mut button = Node::new(Role::Button);
            let selection = if selected { "Selected. " } else { "" };
            button.set_label(format!(
                "Message {} of {}. {selection}{}",
                item.index + 1,
                state.total,
                item.name
            ));
            button
        } else {
            let mut option = Node::new(Role::ListBoxOption);
            option.set_label(item.name);
            option
        };
        node.set_position_in_set(item.index);
        node.set_selected(selected);
        let bounds = item.bounds;
        node.set_bounds(Rect {
            x0: 0.,
            x1: f64::from(bounds.size.width) * scale,
            y0: f64::from(HEADER + bounds.y) * scale,
            y1: f64::from(HEADER + bounds.y + bounds.size.height) * scale,
        });
        for action in [
            Action::Focus,
            Action::Click,
            Action::ScrollIntoView,
            Action::ShowContextMenu,
        ] {
            node.add_action(action)
        }
        if state.focused && selected {
            focus = id
        }
        list.push_child(id);
        nodes.push((id, node));
    }
    nodes.push((LIST, list));
    if let Some(menu) = chat.menu {
        let id = menu_id(menu.serial);
        let mut popup = Node::new(Role::Menu);
        popup.set_label("Message actions");
        popup.set_bounds(screen(
            chat.ui.layout.geometry(menu.root.0).unwrap().0,
            scale,
        ));
        nodes[0].1.push_child(NodeId(id));
        focus = NodeId(id);
        for (index, button) in menu.buttons.iter().enumerate() {
            let item_id = NodeId(id + 1 + index as u64);
            let (command, label) = ITEMS[index];
            let mut item = Node::new(Role::MenuItem);
            item.set_label(label);
            item.set_bounds(screen(chat.ui.layout.geometry(button.0).unwrap().0, scale));
            if commands::status(chat, button.0, &command) == Status::Enabled {
                item.add_action(Action::Focus);
                item.add_action(Action::Click);
            } else {
                item.set_disabled()
            }
            if chat.ui.input().focus() == Some(button.0) {
                focus = item_id
            }
            popup.push_child(item_id);
            nodes.push((item_id, item));
        }
        nodes.push((NodeId(id), popup));
    }
    TreeUpdate {
        nodes,
        tree: Some(Tree::new(WINDOW)),
        focus,
    }
}

pub fn handle(chat: &mut Chat, target: NodeId, action: Action) {
    if let Some(menu) = chat.menu {
        let Some(index) = target.0.checked_sub(menu_id(menu.serial) + 1) else {
            return;
        };
        if index >= menu.buttons.len() as u64 {
            return;
        }
        let button = menu.buttons[index as usize];
        let command = ITEMS[index as usize].0;
        match action {
            Action::Click => {
                chat.run_command(command);
            }
            Action::Focus => {
                chat.ui
                    .change_focus(|input, world| input.focus_entity(world, button.0));
            }
            _ => {}
        }
    } else if target.0 < MENU_BASE {
        if action == Action::ShowContextMenu && target.0 >= 2 {
            chat.context_for(target.0 - 2);
        } else if let Some(action) = route(target, action) {
            chat.action(action)
        }
    }
}

pub fn route(target: NodeId, action: Action) -> Option<ListAction> {
    match (target, action) {
        (LIST, Action::Focus) => Some(ListAction::Focus(true)),
        (LIST, Action::ScrollDown) => Some(ListAction::PageDown),
        (LIST, Action::ScrollUp) => Some(ListAction::PageUp),
        (NodeId(key), action) if key >= 2 => match action {
            Action::Focus => Some(ListAction::Select(key - 2)),
            Action::Click => Some(ListAction::Activate(key - 2)),
            Action::ScrollIntoView => Some(ListAction::Reveal(key - 2)),
            _ => None,
        },
        _ => None,
    }
}
