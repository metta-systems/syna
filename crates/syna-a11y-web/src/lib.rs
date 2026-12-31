//! Browser projection of the retained semantic window. IDs stay local to each canvas.
pub use syna_a11y::Window;
use {
    serde::Deserialize,
    serde_json::json,
    syna_a11y::{Action, ActionData, NodeId, Request, Role, TextPosition, TextSelection},
    syna_core::World,
    syna_edit::UnicodeSegmentation,
};

#[cfg(target_arch = "wasm32")]
mod dom {
    use {wasm_bindgen::prelude::*, web_sys::HtmlCanvasElement};
    #[wasm_bindgen(module = "/src/projection.js")]
    extern "C" {
        pub fn project(canvas: &HtmlCanvasElement, batch: &str);
        pub fn clear(canvas: &HtmlCanvasElement);
    }
}
#[cfg(target_arch = "wasm32")]
pub use dom::*;

// Never expose the u128 IDs as lossy JavaScript numbers.
fn key(id: NodeId) -> String {
    id.0.to_string()
}

fn runs(window: &Window, field: NodeId) -> impl Iterator<Item = (NodeId, &str)> {
    let node = &window.nodes[&field];
    let count = node
        .lines
        .as_ref()
        .map_or(node.children.len(), |lines| lines.count());
    (0..count).filter_map(move |index| {
        if let Some(lines) = &node.lines {
            return Some((lines.id(index), lines.line(index)));
        }
        let id = node.children[index];
        let run = window.nodes.get(&id)?;
        (run.role == Role::TextRun).then_some((id, run.text_value()?))
    })
}

fn offset(window: &Window, field: NodeId, position: TextPosition) -> Option<usize> {
    let mut start = 0;
    for (id, text) in runs(window, field) {
        if id == position.node {
            let byte = syna_a11y::byte_offset(text, position.character_index)?;
            return Some(start + text[..byte].encode_utf16().count());
        }
        start += text.encode_utf16().count();
    }
    None
}

fn position(window: &Window, field: NodeId, mut offset: usize) -> Option<TextPosition> {
    for (node, text) in runs(window, field) {
        let mut character_index = 0;
        for grapheme in text.graphemes(true) {
            if offset == 0 {
                break;
            }
            offset = offset.checked_sub(grapheme.encode_utf16().count())?;
            character_index += 1;
        }
        if offset == 0 {
            return Some(TextPosition {
                node,
                character_index,
            });
        }
    }
    None
}

fn project_node(window: &Window, id: NodeId) -> Option<serde_json::Value> {
    let node = window.nodes.get(&id)?;
    if node.role == Role::TextRun {
        return None;
    }
    let selection = node.selection.and_then(|selection| {
        Some([
            offset(window, id, selection.anchor)?,
            offset(window, id, selection.focus)?,
        ])
    });
    let children: Vec<_> = node
        .children
        .iter()
        .filter(|child| {
            window
                .nodes
                .get(child)
                .is_some_and(|node| node.role != Role::TextRun)
        })
        .copied()
        .map(key)
        .collect();
    let bounds = node
        .bounds
        .map(|area| [area.x, area.y, area.size.width, area.size.height]);
    let run_text: String = if node.text_value().is_none() {
        runs(window, id).map(|(_, text)| text).collect()
    } else {
        String::new()
    };
    Some(json!({
        "id": key(id),
        "role": format!("{:?}", node.role),
        "label": node.label,
        "tooltip": node.tooltip,
        "value": node.text_value().unwrap_or(&run_text),
        "bounds": bounds,
        "children": children,
        "disabled": node.disabled,
        "readOnly": node.read_only,
        "focusable": node.actions.contains(&Action::Focus),
        "click": node.actions.contains(&Action::Click),
        "checked": node.checked,
        "selected": node.selected,
        "level": node.level,
        "position": node.position,
        "total": node.total,
        "rowCount": node.row_count,
        "columnCount": node.column_count,
        "row": node.row_index,
        "column": node.column_index,
        "span": node.column_span,
        "selection": selection
    }))
}

/// Serialize only the current composition's changes. Native fields own their text runs.
pub fn batch(window: &Window) -> String {
    let (changed, removed) = window.changes();
    let nodes: Vec<_> = changed
        .iter()
        .filter_map(|&id| project_node(window, id))
        .collect();
    let removed: Vec<_> = removed.iter().copied().map(key).collect();
    json!({"focus": key(window.focus()), "nodes": nodes, "removed": removed}).to_string()
}

#[derive(Deserialize)]
struct Input {
    id: String,
    action: String,
    value: Option<String>,
    selection: Option<[usize; 2]>,
}

pub enum InputEvent {
    Access(Request),
    Preedit(String),
    Commit(String),
    Cancel,
}

/// Resolve against live owners and advertised actions before forwarding input.
pub fn input(window: &Window, world: &World, payload: &str) -> Option<InputEvent> {
    let input: Input = serde_json::from_str(payload).ok()?;
    let id = NodeId(input.id.parse().ok()?);
    let node = window.nodes.get(&id)?;
    let (action, data) = match input.action.as_str() {
        "focus" => (Action::Focus, None),
        "click" => (Action::Click, None),
        _ if node.read_only => return None,
        "select" => {
            let [anchor, focus] = input.selection?;
            (
                Action::SetTextSelection,
                Some(ActionData::SetTextSelection(TextSelection {
                    anchor: position(window, id, anchor)?,
                    focus: position(window, id, focus)?,
                })),
            )
        }
        "replace" => (
            Action::ReplaceSelectedText,
            Some(ActionData::Value(input.value?.into())),
        ),
        "value" => (
            Action::SetValue,
            Some(ActionData::Value(input.value?.into())),
        ),
        "preedit" | "commit" | "cancel" => {
            window.request(world, id, Action::ReplaceSelectedText, None)?;
            if window.focus() != id {
                return None;
            }
            return Some(match input.action.as_str() {
                "preedit" => InputEvent::Preedit(input.value?),
                "commit" => InputEvent::Commit(input.value?),
                _ => InputEvent::Cancel,
            });
        }
        _ => return None,
    };
    window
        .request(world, id, action, data)
        .map(InputEvent::Access)
}

#[cfg(test)]
mod tests {
    use {
        super::*,
        syna_a11y::{Node, ROOT, Subtree},
    };

    #[test]
    fn choice_updates_distinguish_false_from_absent_state() {
        let mut world = World::new();
        let owner = world.spawn();
        let mut window = Window::default();
        for (role, checked, selected) in [
            (Role::CheckBox, Some(false), None),
            (Role::CheckBox, Some(true), None),
            (Role::RadioButton, Some(false), None),
            (Role::Tab, None, Some(true)),
            (Role::Button, None, None),
        ] {
            let mut node = Node::new(role);
            node.checked = checked;
            node.selected = selected;
            window.compose(
                "Choices",
                [Subtree {
                    owner,
                    root: ROOT,
                    revision: None,
                    focus: Some(ROOT),
                    nodes: vec![(ROOT, node)],
                }],
            );
            let delta: serde_json::Value = serde_json::from_str(&batch(&window)).unwrap();
            let control = delta["nodes"]
                .as_array()
                .unwrap()
                .iter()
                .find(|node| node["id"] == delta["focus"])
                .unwrap();
            assert_eq!(control["role"], format!("{role:?}"));
            assert_eq!(control["checked"], json!(checked));
            assert_eq!(control["selected"], json!(selected));
        }
    }

    #[test]
    fn selection_crosses_runs_without_splitting_graphemes_or_reviving_retired_fields() {
        let mut world = World::new();
        let mut window = Window::default();
        let owner = world.spawn();
        let mut node = Node::new(Role::MultilineTextInput);
        node.children = vec![NodeId(1), NodeId(2)];
        node.add_action(Action::SetTextSelection);
        window.compose(
            "Test",
            [Subtree {
                owner,
                root: ROOT,
                revision: None,
                focus: Some(ROOT),
                nodes: vec![
                    (ROOT, node),
                    (NodeId(1), Node::text_run("a😀\n")),
                    (NodeId(2), Node::text_run("e\u{301}")),
                ],
            }],
        );
        let id = window.focus();
        let delta: serde_json::Value = serde_json::from_str(&batch(&window)).unwrap();
        assert_eq!(delta["nodes"].as_array().unwrap().len(), 2);
        let field = project_node(&window, id).unwrap();
        assert_eq!(field["value"], "a😀\ne\u{301}");
        assert_eq!(field["children"], json!([]));
        for index in [0, 1, 3, 4, 6] {
            assert_eq!(
                offset(&window, id, position(&window, id, index).unwrap()),
                Some(index)
            );
        }
        for index in [2, 5, 7] {
            assert!(position(&window, id, index).is_none());
        }
        let selection = json!({"id":key(id),"action":"select","selection":[6,1]}).to_string();
        assert!(input(&window, &world, &selection).is_some());
        window.compose("Test", []);
        assert!(input(&window, &world, &selection).is_none());
    }
}
