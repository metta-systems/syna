//! Portable accessibility. A provider owns local keys, a window owns their lifetimes.
#![no_std]
extern crate alloc;

mod lazy;

pub use lazy::{LazyLines, LazyProvider, Materialization};
use {
    alloc::{boxed::Box, collections::BTreeMap, string::String, vec::Vec},
    syna_core::{Entity, Rect, World},
    syna_edit::{Caret, Edit, UnicodeSegmentation},
};

/// Screen reader status is independent of whether a client requested the tree.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ScreenReader {
    #[default]
    Unknown,
    Inactive,
    Active,
}

impl ScreenReader {
    pub const fn is_active(self) -> bool {
        matches!(self, Self::Active)
    }
}

/// Portable per-window preferences available even without a native adapter.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct AccessibilityPreferences {
    pub screen_reader: ScreenReader,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct NodeId(pub u128);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Role {
    Window,
    Group,
    GenericContainer,
    Button,
    CheckBox,
    RadioButton,
    Tab,
    Label,
    ListBox,
    ListBoxOption,
    Menu,
    MenuItem,
    MultilineTextInput,
    TextInput,
    TextRun,
    Document,
    Heading,
    Code,
    ListItem,
    Link,
    Table,
    Row,
    ColumnHeader,
    Cell,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Action {
    Focus,
    Click,
    ScrollUp,
    ScrollDown,
    ScrollIntoView,
    ShowContextMenu,
    SetValue,
    SetTextSelection,
    ReplaceSelectedText,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TextPosition {
    pub node: NodeId,
    pub character_index: usize,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TextSelection {
    pub anchor: TextPosition,
    pub focus: TextPosition,
}

#[derive(Debug)]
pub enum ActionData {
    Value(Box<str>),
    SetTextSelection(TextSelection),
}

#[derive(Debug)]
pub struct Request {
    pub owner: Entity,
    pub target: NodeId,
    pub action: Action,
    pub data: Option<ActionData>,
}

impl Request {
    /// Decode a routed text action after checking the owner, target and allowed
    /// actions. Each component maps its own run IDs to source carets.
    pub fn into_edit(self, caret: impl Fn(TextPosition) -> Option<Caret>) -> Option<Edit> {
        match (self.action, self.data) {
            (Action::SetTextSelection, Some(ActionData::SetTextSelection(selection))) => {
                Some(Edit::Select {
                    anchor: caret(selection.anchor)?,
                    focus: caret(selection.focus)?,
                })
            }
            (Action::SetValue, Some(ActionData::Value(text))) => Some(Edit::SetValue(text.into())),
            (Action::ReplaceSelectedText, Some(ActionData::Value(text))) => {
                Some(Edit::Insert(text.into()))
            }
            _ => None,
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Node {
    pub role: Role,
    /// Optional logical children for a single-node text provider. Publish
    /// the root with revision None. Window maps the line keys for each mount.
    pub lines: Option<Box<LazyLines>>,
    pub label: Option<String>,
    pub tooltip: Option<String>,
    pub value: Option<String>,
    pub url: Option<String>,
    pub bounds: Option<Rect>,
    pub children: Vec<NodeId>,
    pub actions: Vec<Action>,
    pub disabled: bool,
    pub pressed: bool,
    pub read_only: bool,
    /// Persistent checked state for checkboxes and radio buttons.
    pub checked: Option<bool>,
    pub selected: Option<bool>,
    pub level: Option<usize>,
    pub row_index: Option<usize>,
    pub column_span: Option<usize>,
    pub column_index: Option<usize>,
    pub row_count: Option<usize>,
    pub column_count: Option<usize>,
    pub selection: Option<TextSelection>,
    pub position: Option<usize>,
    pub total: Option<usize>,
    /// Localized prefix for clients that cannot report virtual set positions.
    pub position_description: Option<String>,
    pub item_name: Option<String>,
    pub scroll: Option<(f64, f64)>,
}

impl Node {
    pub fn new(role: Role) -> Self {
        Self {
            role,
            lines: None,
            label: None,
            tooltip: None,
            value: None,
            url: None,
            bounds: None,
            children: Vec::new(),
            actions: Vec::new(),
            disabled: false,
            pressed: false,
            read_only: false,
            checked: None,
            selected: None,
            level: None,
            row_index: None,
            column_span: None,
            column_index: None,
            row_count: None,
            column_count: None,
            selection: None,
            position: None,
            total: None,
            position_description: None,
            item_name: None,
            scroll: None,
        }
    }

    /// Text of either a conventional control or a compact text provider.
    pub fn text_value(&self) -> Option<&str> {
        self.lines
            .as_ref()
            .map(|lines| lines.source())
            .or(self.value.as_deref())
    }

    pub fn child(&self, index: usize) -> Option<NodeId> {
        match &self.lines {
            Some(lines) => (index < lines.count()).then(|| lines.id(index)),
            None => self.children.get(index).copied(),
        }
    }

    pub fn set_label(&mut self, label: impl Into<String>) {
        self.label = Some(label.into());
    }

    pub fn set_value(&mut self, value: impl Into<String>) {
        self.value = Some(value.into());
    }

    pub fn add_action(&mut self, action: Action) {
        self.actions.push(action);
    }

    pub fn set_bounds(&mut self, bounds: Rect) {
        self.bounds = Some(bounds);
    }

    pub fn push_child(&mut self, id: NodeId) {
        self.children.push(id);
    }

    pub fn text_run(text: &str) -> Self {
        let mut node = Self::new(Role::TextRun);
        node.set_value(text);
        node
    }
}

pub fn character_count(text: &str) -> usize {
    text.graphemes(true).count()
}

pub fn byte_offset(text: &str, index: usize) -> Option<usize> {
    text.grapheme_indices(true)
        .map(|(offset, _)| offset)
        .chain(core::iter::once(text.len()))
        .nth(index)
}

/// With a stable revision, supply visible geometry, selection state and changed labels and text values.
/// The child graph, labels, actions and roles stay fixed. Omitted nodes lose
/// bounds and retain their text. Change the revision for structural changes.
pub struct Subtree {
    pub revision: Option<u64>,
    pub owner: Entity,
    pub root: NodeId,
    pub nodes: Vec<(NodeId, Node)>,
    pub focus: Option<NodeId>,
}

#[derive(Default)]
struct Mount {
    revision: Option<u64>,
    members: Vec<NodeId>,
    visible: Vec<NodeId>,
}

#[derive(Default)]
pub struct Window {
    pub materialization: Materialization,
    mounts: BTreeMap<Entity, Mount>,
    changed: Vec<NodeId>,
    removed: Vec<NodeId>,
    sequence: u64,
    next: u64,
    ids: BTreeMap<(Entity, NodeId), NodeId>,
    targets: BTreeMap<NodeId, (Entity, NodeId)>,
    pub nodes: BTreeMap<NodeId, Node>,
    focus: Option<NodeId>,
}

pub const ROOT: NodeId = NodeId(0);

impl Window {
    pub fn focus(&self) -> NodeId {
        self.focus.unwrap_or(ROOT)
    }

    pub fn id(&self, owner: Entity, key: NodeId) -> Option<NodeId> {
        self.ids.get(&(owner, key)).copied().or_else(|| {
            let mount = self.mounts.get(&owner)?;
            let [root] = mount.members.as_slice() else {
                return None;
            };
            self.nodes.get(root)?.lines.as_ref()?.map(key)
        })
    }

    /// Drop content on deactivation without recycling any outstanding IDs.
    pub fn clear(&mut self) {
        self.mounts.clear();
        self.changed.clear();
        self.removed.clear();
        self.sequence += 1;
        self.ids.clear();
        self.targets.clear();
        self.nodes.clear();
        self.focus = None;
    }

    pub fn revision(&self, owner: Entity) -> Option<u64> {
        self.mounts.get(&owner)?.revision
    }

    pub fn sequence(&self) -> u64 {
        self.sequence
    }

    pub fn changes(&self) -> (&[NodeId], &[NodeId]) {
        (&self.changed, &self.removed)
    }

    fn retire(&mut self, id: NodeId) {
        let key = self.targets.remove(&id).unwrap();
        self.ids.remove(&key);
        self.nodes.remove(&id);
        self.removed.push(id);
    }

    /// Order is the logical reading order. Retire absent keys permanently.
    pub fn compose(&mut self, title: &str, trees: impl IntoIterator<Item = Subtree>) {
        self.sequence += 1;
        self.changed.clear();
        self.removed.clear();
        let mut previous = core::mem::take(&mut self.mounts);
        self.focus = None;
        let mut window = Node::new(Role::Window);
        window.set_label(title);
        for mut tree in trees {
            let owner = tree.owner;
            let mut mount = previous.remove(&owner).unwrap_or_default();
            let single = tree.nodes.len() == 1;
            for (key, node) in &mut tree.nodes {
                if let Some(lines) = &mut node.lines {
                    assert!(
                        single
                            && *key == tree.root
                            && tree.revision.is_none()
                            && node.children.is_empty()
                            && lines.map(*key).is_none()
                    );
                    let previous = self
                        .ids
                        .get(&(owner, *key))
                        .and_then(|id| self.nodes.get(id))
                        .and_then(|node| node.lines.as_deref());
                    lines.attach(previous, &mut self.next);
                }
            }
            if tree.revision.is_some() && mount.revision == tree.revision {
                // Offscreen nodes retain their reading order and text but lose geometry.
                for id in mount.visible.drain(..) {
                    self.nodes.get_mut(&id).unwrap().bounds = None;
                    self.changed.push(id);
                }
                for (key, node) in tree.nodes {
                    let id = self.ids[&(owner, key)];
                    let stored = self.nodes.get_mut(&id).unwrap();
                    if node.bounds.is_some() {
                        stored.bounds = node.bounds;
                        mount.visible.push(id);
                        self.changed.push(id);
                    }
                    if node.selected.is_some() && stored.selected != node.selected {
                        stored.selected = node.selected;
                        self.changed.push(id);
                    }
                    if node.label.is_some() && stored.label != node.label {
                        stored.label = node.label;
                        self.changed.push(id);
                    }
                    if node.value.is_some() && stored.value != node.value {
                        stored.value = node.value;
                        self.changed.push(id);
                    }
                    if let Some(mut selection) = node.selection {
                        selection.anchor.node = self.ids[&(owner, selection.anchor.node)];
                        selection.focus.node = self.ids[&(owner, selection.focus.node)];
                        if stored.selection != Some(selection) {
                            stored.selection = Some(selection);
                            self.changed.push(id);
                        }
                    }
                }
            } else {
                mount.revision = tree.revision;
                mount.visible.clear();
                let old = core::mem::take(&mut mount.members);
                for id in &old {
                    self.nodes.remove(id);
                }
                mount.members.reserve_exact(tree.nodes.len());
                self.changed.reserve(tree.nodes.len());
                for &(key, _) in &tree.nodes {
                    let address = (owner, key);
                    let id = *self.ids.entry(address).or_insert_with(|| {
                        self.next = self
                            .next
                            .checked_add(1)
                            .expect("semantic identity exhausted");
                        NodeId(self.next.into())
                    });
                    self.targets.insert(id, address);
                    mount.members.push(id);
                }
                let map = |key| self.ids[&(owner, key)];
                let mut incoming = tree.nodes;
                for (key, node) in &mut incoming {
                    let id = map(*key);
                    *key = id;
                    for child in &mut node.children {
                        *child = map(*child);
                    }
                    if let Some(selection) = &mut node.selection {
                        let position = |key| {
                            node.lines
                                .as_ref()
                                .and_then(|lines| lines.map(key))
                                .unwrap_or_else(|| map(key))
                        };
                        selection.anchor.node = position(selection.anchor.node);
                        selection.focus.node = position(selection.focus.node);
                    }
                    if node.bounds.is_some() {
                        mount.visible.push(id);
                    }
                    self.changed.push(id);
                }
                // Bulk collection packs B-tree leaves more densely than
                // sequential inserts. Keep other providers in place for small updates.
                if incoming.len() > self.nodes.len().max(64) {
                    let count = incoming.len();
                    let mut packed: BTreeMap<_, _> = incoming.into_iter().collect();
                    assert_eq!(packed.len(), count, "duplicate semantic key");
                    packed.extend(core::mem::take(&mut self.nodes));
                    self.nodes = packed;
                } else {
                    for (id, node) in incoming {
                        assert!(
                            self.nodes.insert(id, node).is_none(),
                            "duplicate semantic key"
                        );
                    }
                }
                for id in old {
                    if !self.nodes.contains_key(&id) {
                        self.retire(id);
                    }
                }
            }
            window.push_child(self.ids[&(owner, tree.root)]);
            if let Some(key) = tree.focus {
                self.focus = self.id(owner, key);
            }
            assert!(
                self.mounts.insert(owner, mount).is_none(),
                "duplicate provider"
            );
        }
        for mount in previous.into_values() {
            for id in mount.members {
                self.retire(id);
            }
        }
        self.nodes.insert(ROOT, window);
        self.changed.push(ROOT);
        self.changed.sort_unstable();
        self.changed.dedup();
    }

    pub fn request(
        &self,
        world: &World,
        id: NodeId,
        action: Action,
        mut data: Option<ActionData>,
    ) -> Option<Request> {
        let &(owner, target) = self.targets.get(&id)?;
        let node = self.nodes.get(&id)?;
        if !world.contains(owner) || node.disabled || !node.actions.contains(&action) {
            return None;
        }
        if let Some(ActionData::SetTextSelection(selection)) = &mut data {
            for position in [&mut selection.anchor, &mut selection.focus] {
                if let Some(lines) = &node.lines {
                    let index = lines.index(position.node)?;
                    byte_offset(lines.line(index), position.character_index)?;
                    position.node = lines.local_id(index);
                    continue;
                }
                let &(source, key) = self.targets.get(&position.node)?;
                let run = self.nodes.get(&position.node)?;
                if source != owner
                    || run.role != Role::TextRun
                    || byte_offset(run.value.as_deref()?, position.character_index).is_none()
                {
                    return None;
                }
                position.node = key;
            }
        }
        Some(Request {
            owner,
            target,
            action,
            data,
        })
    }
}
