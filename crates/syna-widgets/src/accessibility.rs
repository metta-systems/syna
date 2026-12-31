//! Automatic ECS extraction with optional replacement subtrees for virtual content.
use {
    crate::{
        EditorView, Ui,
        list::{KeyedList, ListAction, ListSemantics},
    },
    alloc::{collections::BTreeMap, string::String, vec::Vec},
    syna_a11y::{
        AccessibilityPreferences, Action, Node, NodeId, ROOT, Request, Role, ScreenReader, Subtree,
        TextPosition, TextSelection, Window, byte_offset, character_count,
    },
    syna_core::{Entity, PaintGeometry, Rect},
    syna_edit::{Caret, Edit, Editor, Lines},
};

impl Ui {
    fn button_node(&self, owner: Entity, name: String) -> Node {
        use crate::form::{Selection, SelectionState};
        let Some(state) = self.world.get::<SelectionState>(owner) else {
            let mut node = Node::new(Role::Button);
            node.set_label(name);
            return node;
        };
        let mut node = Node::new(match state.kind {
            Selection::CheckBox | Selection::Chip => Role::CheckBox,
            Selection::Radio | Selection::RadioChip => Role::RadioButton,
            Selection::Tab => Role::Tab,
        });
        node.set_label(name);
        if state.kind == Selection::Tab {
            node.selected = Some(state.selected);
        } else {
            node.checked = Some(state.selected);
        }
        node
    }

    /// Resolve application or test overrides against the latest host snapshot.
    pub fn accessibility_preferences(&self) -> AccessibilityPreferences {
        let mut preferences = self.system_accessibility;
        if let Some(status) = self.screen_reader_override {
            preferences.screen_reader = status;
        }
        preferences
    }

    /// Pass None to resume host detection. Some(Unknown) explicitly suppresses it.
    pub fn set_screen_reader_override(&mut self, status: Option<ScreenReader>) {
        self.screen_reader_override = status;
    }

    pub fn accessible_bounds(&self, entity: Entity) -> Option<Rect> {
        if let Some(placement) = self.input().placement(entity) {
            return Some(placement.bounds.clipped_to(placement.clip));
        }
        let mut path = Vec::new();
        let mut cursor = Some(entity);
        while let Some(current) = cursor {
            let geometry = self.layout.paint_geometry(&self.world, current)?;
            cursor = geometry.parent;
            path.push(geometry);
        }
        let placement = path.into_iter().rev().fold(None, |parent, geometry| {
            Some(geometry.in_window(parent.as_ref()))
        })?;
        Some(placement.bounds.clipped_to(placement.clip))
    }

    fn tooltip_help(&self, owner: Entity, node: &Node) -> Option<String> {
        let help = self.world.resolve(owner, syna_core::Tooltip::TEXT)?.value;
        (!help.trim().is_empty()
            && node.label.as_ref() != Some(&help)
            && node.value.as_ref() != Some(&help))
        .then_some(help)
    }

    /// Name an application-defined control and suppress its decorative children.
    pub fn accessible_button(
        &self,
        owner: Entity,
        name: impl Into<String>,
        bounds: Option<Rect>,
    ) -> Subtree {
        let mut node = self.button_node(owner, name.into());
        node.tooltip = self.tooltip_help(owner, &node);
        if let Some(control) = self.world.get::<syna_input::Interactive>(owner) {
            node.disabled = !control.enabled;
            if control.enabled && control.focusable {
                node.add_action(Action::Focus);
            }
        }
        if !node.disabled {
            node.add_action(Action::Click);
        }
        node.bounds = bounds.or_else(|| self.accessible_bounds(owner));
        Subtree {
            revision: None,
            owner,
            root: ROOT,
            nodes: alloc::vec![(ROOT, node)],
            focus: (self.input().focus() == Some(owner)).then_some(ROOT),
        }
    }

    pub fn accessibility(
        &self,
        window: &mut Window,
        title: &str,
        providers: impl IntoIterator<Item = Subtree>,
    ) {
        self.accessibility_from(window, title, self.world.roots(), providers);
    }

    /// Project only the active roots of a retained surface.
    pub fn accessibility_from(
        &self,
        window: &mut Window,
        title: &str,
        roots: impl IntoIterator<Item = Entity>,
        providers: impl IntoIterator<Item = Subtree>,
    ) {
        self.accessibility_from_with_positions(window, title, roots, providers, |_| None);
    }

    /// Annotate mounted item roots with their zero-based model index and total.
    /// The caller can supply positions without mounting offscreen owners.
    pub fn accessibility_from_with_positions(
        &self,
        window: &mut Window,
        title: &str,
        roots: impl IntoIterator<Item = Entity>,
        providers: impl IntoIterator<Item = Subtree>,
        position: impl Fn(Entity) -> Option<(usize, usize)>,
    ) {
        let mut custom: BTreeMap<_, _> = providers
            .into_iter()
            .map(|tree| (tree.owner, tree))
            .collect();
        let mut pending: Vec<_> = roots.into_iter().collect();
        pending.reverse();
        let mut trees = Vec::new();
        while let Some(owner) = pending.pop() {
            if let Some(tree) = custom.remove(&owner) {
                trees.push(tree);
                continue;
            }
            let Some(state) = self
                .semantics(owner)
                .filter(|state| state.role != crate::Role::Group)
            else {
                pending.extend(self.world.children(owner).rev());
                continue;
            };
            let mut node = if state.role == crate::Role::Button {
                let mut node = self.button_node(owner, state.name.clone());
                node.disabled = !state.enabled;
                node.pressed = state.pressed;
                if state.enabled {
                    node.actions.extend([Action::Focus, Action::Click]);
                }
                node
            } else {
                if state.name.is_empty() {
                    continue;
                }
                let mut node = Node::new(Role::Label);
                node.set_value(&state.name);
                node
            };
            node.tooltip = self.tooltip_help(owner, &node);
            node.bounds = self.accessible_bounds(owner);
            trees.push(Subtree {
                revision: None,
                owner,
                root: ROOT,
                nodes: alloc::vec![(ROOT, node)],
                focus: state.focused.then_some(ROOT),
            });
        }
        // Explicit overlay mounts survive replacement of their visual ancestor.
        trees.extend(custom.into_values().filter(|tree| {
            self.world.contains(tree.owner)
                && self
                    .world
                    .resolve(tree.owner, syna_core::LayoutStyle::OVERLAY)
                    .is_some()
        }));
        for tree in &mut trees {
            if let Some((index, total)) = position(tree.owner)
                && let Some((_, node)) = tree.nodes.iter_mut().find(|(id, _)| *id == tree.root)
            {
                node.position = Some(index);
                node.total = Some(total);
                // The provider revision does not account for a reorder.
                tree.revision = None;
            }
        }
        window.compose(title, trees);
    }

    pub fn accessible_action(&mut self, request: &Request) -> Option<crate::Action> {
        let target = request.owner;
        if request.target != ROOT
            || !self.world.contains(target)
            || !self.semantics(target)?.enabled
        {
            return None;
        }
        match request.action {
            Action::Focus => {
                self.change_focus(|input, world| input.focus_entity(world, target));
                None
            }
            Action::Click => self.semantics(target)?.action,
            _ => None,
        }
    }

    /// Resolve a live popup command. Focus requests use the same dispatcher as keys.
    pub fn accessible_menu_action(
        &mut self,
        owner: Entity,
        buttons: &[crate::Button],
        request: Request,
    ) -> Option<usize> {
        if request.owner != owner || self.input().scope() != Some(owner) {
            return None;
        }
        let index = usize::try_from(request.target.0.checked_sub(1)?).ok()?;
        let button = buttons.get(index)?.0;
        if !self.semantics(button)?.enabled {
            return None;
        }
        match request.action {
            Action::Focus => {
                self.change_focus(|input, world| input.focus_entity(world, button));
                None
            }
            Action::Click => Some(index),
            _ => None,
        }
    }

    pub fn accessible_menu(
        &self,
        owner: Entity,
        name: &str,
        items: impl IntoIterator<Item = (Entity, String, bool)>,
    ) -> Subtree {
        let mut menu = Node::new(Role::Menu);
        menu.set_label(name);
        menu.bounds = self.accessible_bounds(owner);
        let mut nodes = Vec::new();
        let mut focus = ROOT;
        for (index, (entity, label, enabled)) in items.into_iter().enumerate() {
            let id = NodeId(index as u128 + 1);
            let mut item = Node::new(Role::MenuItem);
            item.set_label(label);
            item.bounds = self.accessible_bounds(entity);
            item.disabled = !enabled;
            if enabled {
                item.actions.extend([Action::Click, Action::Focus]);
            }
            if self.input().focus() == Some(entity) {
                focus = id;
            }
            menu.push_child(id);
            nodes.push((id, item));
        }
        nodes.push((ROOT, menu));
        Subtree {
            revision: None,
            owner,
            root: ROOT,
            nodes,
            focus: Some(focus),
        }
    }
}

pub struct ListEditor<'a> {
    pub key: u64,
    pub serial: u64,
    pub editor: &'a Editor,
    pub view: &'a EditorView,
    pub placement: PaintGeometry,
    pub local: Rect,
    pub name: String,
}

impl ListEditor<'_> {
    fn id(&self) -> NodeId {
        NodeId((1 << 127) | (u128::from(self.serial) << 56))
    }

    fn semantics(&self) -> EditorSemantics<'_> {
        EditorSemantics {
            editor: self.editor,
            view: self.view,
            placement: self.placement,
            local: self.local,
            name: &self.name,
            scroll_y: 0.,
        }
    }
}

/// Text runs and selection mapping shared by standalone and virtual editors.
pub struct EditorSemantics<'a> {
    pub editor: &'a Editor,
    pub view: &'a EditorView,
    pub placement: PaintGeometry,
    pub local: Rect,
    pub name: &'a str,
    pub scroll_y: f32,
}

impl EditorSemantics<'_> {
    pub fn subtree(&self, owner: Entity, focused: bool) -> Subtree {
        let mut nodes = Vec::new();
        self.append(ROOT, &mut nodes);
        Subtree {
            owner,
            root: ROOT,
            nodes,
            revision: None,
            focus: focused.then_some(ROOT),
        }
    }

    fn append(&self, id: NodeId, nodes: &mut Vec<(NodeId, Node)>) -> NodeId {
        let mut field = Node::new(if self.editor.lines() == Lines::Single {
            Role::TextInput
        } else {
            Role::MultilineTextInput
        });
        field.set_label(self.name);
        field.set_bounds(
            self.placement
                .project(self.local)
                .clipped_to(self.placement.clip),
        );
        let text = self.editor.display();
        field.set_value(text);
        field.actions.extend([
            Action::Focus,
            Action::SetValue,
            Action::SetTextSelection,
            Action::ReplaceSelectedText,
        ]);
        let lines = &self.view.shape.paragraph.lines;
        let mut top = self.local.y - self.scroll_y;
        for (index, line) in lines.iter().enumerate() {
            let run_id = NodeId(id.0 + 1 + index as u128);
            let mut run = Node::text_run(&text[line.range.clone()]);
            let mut rect = self.local;
            rect.y = top;
            rect.size.height = line.height;
            top += line.height;
            run.set_bounds(
                self.placement
                    .project(rect)
                    .clipped_to(self.placement.clip)
                    .clipped_to(self.placement.project(self.local)),
            );
            field.push_child(run_id);
            nodes.push((run_id, run));
        }
        let position = |caret: Caret| {
            let index = lines
                .partition_point(|line| line.range.start <= caret.byte)
                .saturating_sub(1);
            TextPosition {
                node: NodeId(id.0 + 1 + index as u128),
                character_index: character_count(&text[lines[index].range.start..caret.byte]),
            }
        };
        if !lines.is_empty()
            && let Some((anchor, focus)) = self.editor.display_selection()
        {
            field.selection = Some(TextSelection {
                anchor: position(anchor),
                focus: position(focus),
            });
        }
        nodes.push((id, field));
        id
    }

    /// The provider validates owner and target before decoding an edit.
    pub fn edit(&self, request: Request) -> Option<Edit> {
        let first_run = request.target.0.checked_add(1)?;
        request.into_edit(|position| {
            let index = usize::try_from(position.node.0.checked_sub(first_run)?).ok()?;
            let line = self.view.shape.paragraph.lines.get(index)?;
            let offset = byte_offset(
                self.editor.display().get(line.range.clone())?,
                position.character_index,
            )?;
            Some(Caret::at(line.range.start + offset))
        })
    }
}

pub enum ListRequest {
    List(ListAction),
    Edit(Edit),
    Context(u64),
}

impl KeyedList {
    pub fn accessibility(
        &self,
        ui: &Ui,
        state: ListSemantics,
        name: &str,
        singular: &str,
        plural: &str,
        editor: Option<ListEditor<'_>>,
    ) -> Subtree {
        use syna_l10n::tr;
        let describe = |message| {
            ui.translate(self.root.0, &message)
                .or_else(|_| message.english())
                .ok()
        };
        let total = state.total;
        let mut list = Node::new(Role::ListBox);
        list.position_description = describe(tr!("{total} {plural}."));
        list.set_label(name);
        list.item_name = Some(plural.into());
        list.total = Some(state.total);
        list.scroll = Some((state.offset, state.max_offset));
        list.bounds = ui.accessible_bounds(self.root.0);
        list.actions
            .extend([Action::Focus, Action::ScrollDown, Action::ScrollUp]);
        let mut nodes = Vec::new();
        let mut focus = state.focused.then_some(ROOT);
        for item in state.items {
            let Some(row) = self.mounted(item.key) else {
                continue;
            };
            if let Some(field) = &editor
                && field.key == item.key
            {
                let id = field.semantics().append(field.id(), &mut nodes);
                if state.focused {
                    focus = Some(id);
                }
                list.push_child(id);
                continue;
            }
            let id = NodeId(u128::from(item.key) + 1);
            let mut node = Node::new(Role::ListBoxOption);
            let position = item.index + 1;
            node.position_description = describe(if state.selected == Some(item.key) {
                tr!("{singular} {position} of {total}. Selected.")
            } else {
                tr!("{singular} {position} of {total}.")
            });
            node.item_name = Some(singular.into());
            node.total = Some(state.total);
            node.set_label(item.name);
            node.position = Some(item.index);
            node.selected = Some(state.selected == Some(item.key));
            node.bounds = ui.accessible_bounds(row);
            node.actions.extend([
                Action::Focus,
                Action::Click,
                Action::ScrollIntoView,
                Action::ShowContextMenu,
            ]);
            if state.focused && node.selected == Some(true) {
                focus = Some(id);
            }
            list.push_child(id);
            nodes.push((id, node));
        }
        nodes.push((ROOT, list));
        Subtree {
            revision: None,
            owner: self.root.0,
            root: ROOT,
            nodes,
            focus,
        }
    }

    pub fn accessible_request(
        &self,
        request: Request,
        editor: Option<ListEditor<'_>>,
    ) -> Option<ListRequest> {
        if request.owner != self.root.0 {
            return None;
        }
        if let Some(field) = editor
            && request.target == field.id()
        {
            if request.action == Action::Focus {
                return Some(ListRequest::List(ListAction::Focus(true)));
            }
            return field.semantics().edit(request).map(ListRequest::Edit);
        }
        if request.target == ROOT {
            return Some(ListRequest::List(match request.action {
                Action::Focus => ListAction::Focus(true),
                Action::ScrollDown => ListAction::PageDown,
                Action::ScrollUp => ListAction::PageUp,
                _ => return None,
            }));
        }
        let key = u64::try_from(request.target.0 - 1).ok()?;
        self.mounted(key)?;
        Some(ListRequest::List(match request.action {
            Action::Focus => ListAction::Select(key),
            Action::Click => ListAction::Activate(key),
            Action::ScrollIntoView => ListAction::Reveal(key),
            Action::ShowContextMenu => return Some(ListRequest::Context(key)),
            _ => return None,
        }))
    }
}

impl Ui {
    /// Project mounted slides only. Their IDs and positions refer to the full model.
    pub fn accessible_carousel(
        &self,
        owner: Entity,
        name: &str,
        count: usize,
        selected: usize,
        slides: impl IntoIterator<Item = (usize, Entity, String)>,
    ) -> Subtree {
        let mut list = Node::new(Role::ListBox);
        list.set_label(name);
        list.bounds = self.accessible_bounds(owner);
        list.add_action(Action::Focus);
        let mut nodes = Vec::new();
        let mut focus = None;
        for (index, entity, label) in slides {
            let Some(bounds) = self.accessible_bounds(entity) else {
                continue;
            };
            if bounds.size.width <= 0. || bounds.size.height <= 0. {
                continue;
            }
            let id = NodeId(index as u128 + 1);
            let mut item = Node::new(Role::ListBoxOption);
            item.bounds = Some(bounds);
            item.set_label(label);
            item.position = Some(index);
            item.total = Some(count);
            item.selected = Some(index == selected);
            item.actions
                .extend([Action::Click, Action::Focus, Action::ScrollIntoView]);
            if index == selected && self.input().focus() == Some(owner) {
                focus = Some(id);
            }
            list.push_child(id);
            nodes.push((id, item));
        }
        nodes.insert(0, (ROOT, list));
        Subtree {
            revision: None,
            owner,
            root: ROOT,
            nodes,
            focus,
        }
    }
}
