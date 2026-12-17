use super::chat::HEADER;
use accesskit::{Action, Node, NodeId, Rect, Role, Tree, TreeUpdate};
use syna::{ListAction, ListSemantics};

const WINDOW: NodeId = NodeId(0);
const LIST: NodeId = NodeId(1);
// This demo's message keys are 0..100_000.
pub fn tree(state: ListSemantics, scale: f64) -> TreeUpdate {
    let mut root = Node::new(Role::Window);
    root.set_label("Field notes");
    root.push_child(LIST);
    let mut list = Node::new(Role::ListBox);
    list.set_label("Messages. Activate to toggle saved status.");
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
        let mut node = Node::new(Role::ListBoxOption);
        node.set_label(item.name);
        node.set_position_in_set(item.index);
        node.set_selected(state.selected == Some(item.key));
        let bounds = item.bounds;
        node.set_bounds(Rect {
            x0: 0.,
            x1: f64::from(bounds.size.width) * scale,
            y0: f64::from(HEADER + bounds.y) * scale,
            y1: f64::from(HEADER + bounds.y + bounds.size.height) * scale,
        });
        for action in [Action::Focus, Action::Click, Action::ScrollIntoView] {
            node.add_action(action)
        }
        if state.focused && state.selected == Some(item.key) {
            focus = id
        }
        list.push_child(id);
        nodes.push((id, node));
    }
    nodes.push((LIST, list));
    TreeUpdate {
        nodes,
        tree: Some(Tree::new(WINDOW)),
        focus,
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
