use super::chat::{Chat, menu::ITEMS};
use accesskit::{
    Action, ActionData, Node, NodeId, Rect, Role, TextPosition, TextSelection, Tree, TreeUpdate,
};
use syna::{
    Command, ListAction,
    commands::{self, Status},
    edit::{Caret, Edit, UnicodeSegmentation},
};

const EDITOR_BASE: u64 = 1 << 62;
fn editor_id(serial: u64) -> NodeId {
    NodeId(EDITOR_BASE + (serial << 32))
}
const MENU_BASE: u64 = 1 << 63;
fn menu_id(serial: u64) -> u64 {
    MENU_BASE + serial * 8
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
    let input = chat.ui.input();
    if let Some(placement) = input.placement(chat.list.root.0) {
        list.set_bounds(screen(placement.bounds.clipped_to(placement.clip), scale));
    }
    for action in [Action::Focus, Action::ScrollDown, Action::ScrollUp] {
        list.add_action(action)
    }
    let mut nodes = vec![(WINDOW, root)];
    let mut focus = if state.focused { LIST } else { WINDOW };
    for item in state.items {
        let Some(row) = chat.list.mounted(item.key) else {
            continue;
        };
        let Some(row) = input.placement(row) else {
            continue;
        };
        if let Some(session) = &chat.session
            && session.key == item.key
            && let Some(bounds) = chat.editor_bounds()
        {
            let id = editor_id(session.serial);
            let mut field = Node::new(Role::MultilineTextInput);
            field.set_label(format!(
                "Edit message {} of {}",
                item.index + 1,
                state.total
            ));
            field.set_bounds(screen(bounds, scale));
            field.set_value(session.editor.display());
            for action in [
                Action::Focus,
                Action::SetValue,
                Action::SetTextSelection,
                Action::ReplaceSelectedText,
            ] {
                field.add_action(action);
            }
            let text = session.editor.display();
            let lines = &session.view.shape.paragraph.lines;
            let placement = chat.editor_placement().unwrap();
            let mut top = 0.;
            for (index, line) in lines.iter().enumerate() {
                let run_id = NodeId(id.0 + 1 + index as u64);
                let mut run = Node::new(Role::TextRun);
                let value = &text[line.range.clone()];
                run.set_value(value);
                let lengths = characters(value);
                run.set_character_lengths(lengths);
                let mut words = Vec::new();
                for word in value.split_word_bounds() {
                    let mut count = characters(word).len();
                    while count > 0 {
                        let take = count.min(255);
                        words.push(take as u8);
                        count -= take;
                    }
                }
                run.set_word_lengths(words);
                let mut rect = chat.editor_local_bounds().unwrap();
                rect.y = top;
                rect.size.height = line.height;
                top += line.height;
                run.set_bounds(screen(placement.project(rect), scale));
                field.push_child(run_id);
                nodes.push((run_id, run));
            }
            let position = |caret: Caret| {
                let index = lines
                    .partition_point(|line| line.range.start <= caret.byte)
                    .saturating_sub(1);
                let line = &lines[index];
                let character_index = characters(&text[line.range.start..caret.byte]).len();
                TextPosition {
                    node: NodeId(id.0 + 1 + index as u64),
                    character_index,
                }
            };
            if !lines.is_empty()
                && let Some((anchor, focus)) = session.editor.display_selection()
            {
                field.set_text_selection(TextSelection {
                    anchor: position(anchor),
                    focus: position(focus),
                });
            }
            if state.focused {
                focus = id
            }
            list.push_child(id);
            nodes.push((id, field));
            continue;
        }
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
        node.set_bounds(screen(row.bounds.clipped_to(row.clip), scale));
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
            input
                .placement(menu.root.0)
                .map(|p| p.bounds)
                .unwrap_or_default(),
            scale,
        ));
        nodes[0].1.push_child(NodeId(id));
        focus = NodeId(id);
        for (index, button) in menu.buttons.iter().enumerate() {
            let item_id = NodeId(id + 1 + index as u64);
            let (command, label) = ITEMS[index];
            let mut item = Node::new(Role::MenuItem);
            item.set_label(label);
            item.set_bounds(screen(
                input
                    .placement(button.0)
                    .map(|p| p.bounds)
                    .unwrap_or_default(),
                scale,
            ));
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

// AccessKit encodes each selectable length in one byte. Split only pathological
// clusters that exceed that limit, and still reject partial edits in the editor.
fn characters(text: &str) -> Vec<u8> {
    let mut lengths = Vec::new();
    for grapheme in text.graphemes(true) {
        if let Ok(length) = u8::try_from(grapheme.len()) {
            lengths.push(length)
        } else {
            lengths.extend(grapheme.chars().map(|value| value.len_utf8() as u8))
        }
    }
    lengths
}

pub fn request(chat: &mut Chat, target: NodeId, action: Action, data: Option<ActionData>) {
    if !(EDITOR_BASE..MENU_BASE).contains(&target.0) {
        handle(chat, target, action);
        return;
    }
    let Some(session) = &chat.session else { return };
    if chat.menu.is_some() || session.label.is_none() || target != editor_id(session.serial) {
        return;
    }
    let caret = |position: TextPosition| -> Option<Caret> {
        let index = position.node.0.checked_sub(target.0 + 1)?;
        let line = session
            .view
            .shape
            .paragraph
            .lines
            .get(usize::try_from(index).ok()?)?;
        let lengths = characters(&session.editor.display()[line.range.clone()]);
        let offset: usize = lengths
            .get(..position.character_index)?
            .iter()
            .map(|&len| usize::from(len))
            .sum();
        Some(Caret::at(line.range.start + offset))
    };
    let edit = match (action, data) {
        (Action::SetTextSelection, Some(ActionData::SetTextSelection(selection))) => {
            let (Some(anchor), Some(focus)) = (caret(selection.anchor), caret(selection.focus))
            else {
                return;
            };
            Edit::Select { anchor, focus }
        }
        (Action::SetValue, Some(ActionData::Value(text))) => Edit::SetValue(text.into()),
        (Action::ReplaceSelectedText, Some(ActionData::Value(text))) => Edit::Insert(text.into()),
        (Action::Focus, _) => {
            chat.action(ListAction::Focus(true));
            return;
        }
        _ => return,
    };
    chat.edit(Command::Custom(edit));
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
    } else if target.0 < EDITOR_BASE {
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
