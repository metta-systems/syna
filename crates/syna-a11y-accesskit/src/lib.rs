//! Translate a Syna window snapshot and submit changes to AccessKit.
pub use accesskit_winit::Event;
use {
    accesskit::{
        Action, ActionData, Node, NodeId, Role, TextPosition, TextSelection, TreeInfo, TreeUpdate,
    },
    accesskit_winit::WindowEvent,
};

extern crate alloc;

use {
    alloc::collections::BTreeMap,
    syna_a11y as model,
    syna_core::{Entity, World},
    syna_edit::UnicodeSegmentation,
};

pub fn screen(rect: syna_core::Rect, scale: f64) -> accesskit::Rect {
    accesskit::Rect {
        x0: f64::from(rect.x) * scale,
        y0: f64::from(rect.y) * scale,
        x1: f64::from(rect.x + rect.size.width) * scale,
        y1: f64::from(rect.y + rect.size.height) * scale,
    }
}

macro_rules! actions {
    ($($name:ident),*) => {
        fn action(value: model::Action) -> Action {
            match value {
                $(model::Action::$name => Action::$name,)*
            }
        }

        fn portable(value: Action) -> Option<model::Action> {
            Some(match value {
                $(Action::$name => model::Action::$name,)*
                _ => return None
            })
        }
    }
}

actions!(
    Focus,
    Click,
    ScrollUp,
    ScrollDown,
    ScrollIntoView,
    ShowContextMenu,
    SetValue,
    SetTextSelection,
    ReplaceSelectedText
);

const HOST_IS_MACOS: bool = cfg!(target_os = "macos");

fn role<const MACOS: bool>(value: model::Role) -> Role {
    use model::Role as Portable;
    // The pinned macOS adapter enumerates only Grid items as AXRows and
    // announces mounted ListBox counts instead of the full virtual set.
    match value {
        Portable::Table if MACOS => Role::Grid,
        Portable::Row if MACOS => Role::TreeItem,
        Portable::ListBox if MACOS => Role::Group,
        Portable::ListBoxOption if MACOS => Role::Button,
        Portable::Window => Role::Window,
        Portable::Group => Role::Group,
        Portable::GenericContainer => Role::GenericContainer,
        Portable::Button => Role::Button,
        Portable::CheckBox => Role::CheckBox,
        Portable::RadioButton => Role::RadioButton,
        Portable::Tab => Role::Tab,
        Portable::Label => Role::Label,
        Portable::ListBox => Role::ListBox,
        Portable::ListBoxOption => Role::ListBoxOption,
        Portable::Menu => Role::Menu,
        Portable::MenuItem => Role::MenuItem,
        Portable::MultilineTextInput => Role::MultilineTextInput,
        Portable::TextInput => Role::TextInput,
        Portable::TextRun => Role::TextRun,
        Portable::Document => Role::Document,
        Portable::Heading => Role::Heading,
        Portable::Code => Role::Code,
        Portable::ListItem => Role::ListItem,
        Portable::Link => Role::Link,
        Portable::Table => Role::Table,
        Portable::Row => Role::Row,
        Portable::ColumnHeader => Role::ColumnHeader,
        Portable::Cell => Role::Cell,
    }
}

// AccessKit stores byte lengths as u8. Split oversized clusters for transport
// and translate positions through byte offsets to reject partial clusters.
fn lengths(text: &str) -> Vec<u8> {
    // CRLF is the only multi-byte grapheme in ASCII.
    if text.is_ascii() && !text.as_bytes().contains(&b'\r') {
        return vec![1; text.len()];
    }
    let mut result = Vec::new();
    for cluster in text.graphemes(true) {
        if let Ok(length) = u8::try_from(cluster.len()) {
            result.push(length);
        } else {
            result.extend(cluster.chars().map(|value| value.len_utf8() as u8));
        }
    }
    result
}

fn segment(node: &mut Node, text: &str) {
    let characters = lengths(text);
    let mut starts = Vec::new();
    let mut bytes = 0;
    let mut character = 0;
    for (offset, word) in text.split_word_bound_indices() {
        if word.trim().is_empty() {
            continue;
        }
        while bytes < offset {
            bytes += characters[character] as usize;
            character += 1;
        }
        // AccessKit 0.25 encodes run-local starts as u8. Never wrap a long line.
        let Ok(start) = u8::try_from(character) else {
            break;
        };
        if bytes == offset {
            starts.push(start);
        }
    }
    node.set_character_lengths(characters);
    node.set_word_starts(starts);
}

// AccessKit derives line boundaries and global UTF-16 indices from text runs.
// Stream virtual children into the outgoing update without retaining a second tree.
fn emit_lines(
    nodes: &mut Vec<(NodeId, Node)>,
    lines: &model::LazyLines,
    scale: f64,
    incremental: bool,
) {
    let delta = if incremental { lines.changes() } else { None };
    nodes.reserve(delta.map_or(lines.count(), |indices| indices.len()));
    let emit = |index| {
        let text = lines.line(index);
        let mut run = Node::new(Role::TextRun);
        run.set_value(text);
        segment(&mut run, text);
        if let Some(bounds) = lines.bounds(index) {
            run.set_bounds(screen(bounds, scale));
        }
        nodes.push((NodeId(lines.id(index).0 as u64), run));
    };
    if let Some(indices) = delta {
        indices.iter().copied().for_each(emit);
    } else {
        (0..lines.count()).for_each(emit);
    }
}

fn translate<const MACOS: bool>(
    source: &model::Node,
    window: &model::Window,
    scale: f64,
    cached: Option<&Node>,
) -> Node {
    let mut node = Node::new(role::<MACOS>(source.role));
    if let Some(label) = &source.label {
        node.set_label(label.as_str());
        if MACOS && let Some(prefix) = &source.position_description {
            node.set_label(format!("{prefix} {label}"));
        }
    }
    if let Some(help) = &source.tooltip {
        node.set_tooltip(help.as_str());
    }
    if let Some(text) = &source.value {
        node.set_value(text.as_str());
        if source.role == model::Role::TextRun {
            if let Some(old) = cached
                .filter(|old| old.role() == Role::TextRun && old.value() == Some(text.as_str()))
            {
                node.set_character_lengths(old.character_lengths());
                node.set_word_starts(old.word_starts());
            } else {
                segment(&mut node, text);
            }
        }
    }
    if let Some(url) = &source.url {
        node.set_url(url.as_str());
    }
    if let Some(rect) = source.bounds {
        node.set_bounds(screen(rect, scale));
    }
    if let Some(lines) = &source.lines {
        node.set_value(lines.source());
        node.set_children(
            (0..lines.count())
                .map(|index| NodeId(lines.id(index).0 as u64))
                .collect::<Vec<_>>(),
        );
    }
    for child in &source.children {
        node.push_child(NodeId(child.0 as u64));
    }
    for &command in &source.actions {
        node.add_action(action(command));
    }
    if source.disabled {
        node.set_disabled();
    }
    if source.read_only {
        node.set_read_only();
    }
    if let Some(checked) = source.checked {
        node.set_toggled(checked.into());
    }
    if let Some(selected) = source.selected {
        node.set_selected(selected);
    }
    if let Some(level) = source.level {
        node.set_level(level);
    }
    if let Some(index) = source.row_index {
        node.set_row_index(index);
    }
    if let Some(span) = source.column_span {
        node.set_column_span(span);
    }
    if let Some(index) = source.column_index {
        node.set_column_index(index);
    }
    if let Some(count) = source.row_count {
        node.set_row_count(count);
    }
    if let Some(count) = source.column_count {
        node.set_column_count(count);
    }
    if let Some(position) = source.position {
        node.set_position_in_set(position);
    }
    if let Some(total) = source.total {
        node.set_size_of_set(total);
    }
    if let Some((offset, max)) = source.scroll {
        node.set_scroll_y(offset * scale);
        node.set_scroll_y_min(0.);
        node.set_scroll_y_max(max * scale);
    }
    if let Some(selection) = source.selection {
        let convert = |position: model::TextPosition| {
            let text = if let Some(lines) = &source.lines {
                lines.line(lines.index(position.node).unwrap())
            } else {
                window.nodes[&position.node]
                    .value
                    .as_deref()
                    .unwrap_or_default()
            };
            let end = model::byte_offset(text, position.character_index).unwrap_or(text.len());
            TextPosition {
                node: NodeId(position.node.0 as u64),
                character_index: lengths(&text[..end]).len(),
            }
        };
        node.set_text_selection(TextSelection {
            anchor: convert(selection.anchor),
            focus: convert(selection.focus),
        });
    }
    node
}

/// One per window. Both the inspector and native adapter read this projection.
#[derive(Default)]
pub struct Bridge {
    pub window: model::Window,
    projected: BTreeMap<NodeId, Node>,
    scale: f64,
    sequence: u64,
}

impl Bridge {
    pub fn snapshot(&self) -> TreeUpdate {
        let mut nodes = Vec::new();
        if !self.projected.is_empty() {
            nodes.reserve_exact(self.window.nodes.len());
            for (&key, source) in &self.window.nodes {
                let id = NodeId(key.0 as u64);
                let node = self.projected.get(&id).cloned().unwrap_or_else(|| {
                    translate::<HOST_IS_MACOS>(source, &self.window, self.scale, None)
                });
                nodes.push((id, node));
                if let Some(lines) = &source.lines {
                    emit_lines(&mut nodes, lines, self.scale, false);
                }
            }
        }
        TreeUpdate {
            tree_id: accesskit::TreeId::ROOT,
            nodes,
            tree: Some(TreeInfo::new(NodeId(0))),
            focus: NodeId(self.window.focus().0 as u64),
        }
    }

    pub fn update(&mut self, scale: f64) -> TreeUpdate {
        self.update_for::<HOST_IS_MACOS>(scale)
    }

    fn update_for<const MACOS: bool>(&mut self, scale: f64) -> TreeUpdate {
        let initial = self.projected.is_empty();
        let incremental =
            !initial && scale == self.scale && self.sequence + 1 == self.window.sequence();
        self.scale = scale;
        self.sequence = self.window.sequence();
        let (changed, removed) = self.window.changes();
        let keys = if incremental {
            for id in removed {
                self.projected.remove(&NodeId(id.0 as u64));
            }
            changed
        } else {
            self.projected.clear();
            &self.window.nodes.keys().copied().collect::<Vec<_>>()
        };
        let mut nodes = Vec::with_capacity(keys.len());
        for &key in keys {
            let source = &self.window.nodes[&key];
            let id = NodeId(key.0 as u64);
            if let Some(lines) = &source.lines {
                if !incremental || lines.changes().is_none() {
                    // Leave room for the editor and its siblings after the runs.
                    nodes.reserve_exact(lines.count() + keys.len());
                }
                emit_lines(&mut nodes, lines, scale, incremental);
            }
            let cached = self.projected.get(&id);
            let node = translate::<MACOS>(source, &self.window, scale, cached);
            if cached != Some(&node) {
                // Offscreen text is already retained in the portable tree. Send
                // it to the platform, but only cache geometry-bearing copies.
                if self.window.nodes.len() > 1024
                    && source.bounds.is_none()
                    && (source.role == model::Role::TextRun
                        || (source.role == model::Role::Label && !source.children.is_empty()))
                {
                    self.projected.remove(&id);
                } else {
                    self.projected.insert(id, node.clone());
                }
                nodes.push((id, node));
            }
        }
        TreeUpdate {
            tree_id: accesskit::TreeId::ROOT,
            nodes,
            tree: initial.then(|| TreeInfo::new(NodeId(0))),
            focus: NodeId(self.window.focus().0 as u64),
        }
    }

    /// Release cached content while preserving the window identity counter.
    pub fn clear(&mut self) {
        self.window.clear();
        self.reset();
    }

    /// Force a full platform snapshot at the next update.
    pub fn reset(&mut self) {
        self.projected.clear();
    }

    pub fn geometry(
        &mut self,
        changes: impl IntoIterator<Item = (Entity, syna_core::Rect)>,
    ) -> TreeUpdate {
        let mut nodes = Vec::new();
        for (owner, rect) in changes {
            let Some(key) = self.window.id(owner, model::ROOT) else {
                continue;
            };
            let id = NodeId(key.0 as u64);
            if self.projected.is_empty() {
                break;
            }
            let node = self.projected.entry(id).or_insert_with(|| {
                translate::<HOST_IS_MACOS>(&self.window.nodes[&key], &self.window, self.scale, None)
            });
            self.window.nodes.get_mut(&key).unwrap().bounds = Some(rect);
            let physical = screen(rect, self.scale);
            if node.bounds() != Some(physical) {
                node.set_bounds(physical);
                nodes.push((id, node.clone()));
            }
        }
        TreeUpdate {
            tree_id: accesskit::TreeId::ROOT,
            nodes,
            tree: None,
            focus: NodeId(self.window.focus().0 as u64),
        }
    }

    pub fn request(
        &self,
        world: &World,
        target: NodeId,
        command: Action,
        data: Option<ActionData>,
    ) -> Option<model::Request> {
        let position = |value: TextPosition| {
            if self.projected.is_empty() {
                return None;
            }
            let key = model::NodeId(value.node.0.into());
            let text = if let Some(lines) = &self
                .window
                .nodes
                .get(&model::NodeId(target.0.into()))?
                .lines
            {
                lines.line(lines.index(key)?)
            } else {
                let run = self.window.nodes.get(&key)?;
                if run.role != model::Role::TextRun {
                    return None;
                }
                run.value.as_deref()?
            };
            let uncached;
            let characters = if let Some(cached) = self.projected.get(&value.node) {
                cached.character_lengths()
            } else {
                uncached = lengths(text);
                &uncached
            };
            let bytes: usize = characters
                .get(..value.character_index)?
                .iter()
                .map(|&len| usize::from(len))
                .sum();
            let index = model::character_count(text.get(..bytes)?);
            if model::byte_offset(text, index) != Some(bytes) {
                return None;
            }
            Some(model::TextPosition {
                node: model::NodeId(value.node.0.into()),
                character_index: index,
            })
        };
        let data = match data {
            Some(ActionData::SetTextSelection(selection)) => {
                Some(model::ActionData::SetTextSelection(model::TextSelection {
                    anchor: position(selection.anchor)?,
                    focus: position(selection.focus)?,
                }))
            }
            Some(ActionData::Value(text)) => Some(model::ActionData::Value(text)),
            None => None,
            _ => return None,
        };
        self.window.request(
            world,
            model::NodeId(target.0.into()),
            portable(command)?,
            data,
        )
    }
}

pub use accesskit::{ActionRequest, TreeUpdate as Update};

use winit::{
    event_loop::{ActiveEventLoop, EventLoopProxy},
    window::{Window, WindowId},
};

/// Read native signals independently of AccessKit tree activation.
pub fn system_preferences() -> model::AccessibilityPreferences {
    #[cfg(target_os = "macos")]
    let screen_reader = if objc2_app_kit::NSWorkspace::sharedWorkspace().isVoiceOverEnabled() {
        model::ScreenReader::Active
    } else {
        model::ScreenReader::Inactive
    };
    #[cfg(not(target_os = "macos"))]
    let screen_reader = model::ScreenReader::Unknown;
    model::AccessibilityPreferences { screen_reader }
}

/// Attach before showing the window. Forward native events and the proxy's Event.
pub struct Adapter {
    id: WindowId,
    native: accesskit_winit::Adapter,
    active: bool,
}

pub enum Response {
    Refresh,
    Request(model::Request),
    Ignore,
}

impl Adapter {
    pub fn attach<T: From<Event> + Send + 'static>(
        events: &ActiveEventLoop,
        window: &Window,
        proxy: EventLoopProxy<T>,
        system: &mut model::AccessibilityPreferences,
    ) -> Self {
        *system = system_preferences();
        Self {
            id: window.id(),
            native: accesskit_winit::Adapter::with_event_loop_proxy(events, window, proxy),
            active: false,
        }
    }

    pub fn process_event(
        &mut self,
        window: &Window,
        event: &winit::event::WindowEvent,
        system: &mut model::AccessibilityPreferences,
    ) {
        use winit::event::WindowEvent as NativeEvent;
        if window.id() == self.id {
            if matches!(
                event,
                NativeEvent::Focused(true) | NativeEvent::KeyboardInput { .. }
            ) {
                *system = system_preferences();
            }
            self.native.process_event(window, event);
        }
    }

    pub fn active(&self) -> bool {
        self.active
    }

    pub fn update_if_active(&mut self, build: impl FnOnce() -> Update) {
        self.native.update_if_active(|| {
            self.active = true;
            build()
        });
    }

    pub fn event(&mut self, event: Event, bridge: &mut Bridge, world: &World) -> Response {
        if event.window_id != self.id {
            return Response::Ignore;
        }
        match event.window_event {
            WindowEvent::InitialTreeRequested => {
                bridge.reset();
                Response::Refresh
            }
            WindowEvent::AccessibilityDeactivated => {
                self.active = false;
                bridge.clear();
                Response::Ignore
            }
            WindowEvent::ActionRequested(request)
                if self.active && request.target_tree == accesskit::TreeId::ROOT =>
            {
                bridge
                    .request(world, request.target_node, request.action, request.data)
                    .map_or(Response::Ignore, Response::Request)
            }
            _ => Response::Ignore,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn word_starts_use_character_indices_and_never_wrap() {
        let mut run = Node::new(Role::TextRun);
        segment(&mut run, "e\u{301}  👩‍💻 word");
        assert_eq!(run.character_lengths(), &[3, 1, 1, 11, 1, 1, 1, 1, 1]);
        assert_eq!(run.word_starts(), &[0, 3, 5]);

        segment(&mut run, &format!("{} a b", "x".repeat(254)));
        assert_eq!(run.character_lengths().len(), 258);
        assert_eq!(run.word_starts(), &[0, 255]);
    }
}

#[cfg(test)]
mod atspi_tests;
