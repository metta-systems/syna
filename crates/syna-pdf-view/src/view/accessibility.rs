use {
    super::{PdfAction, PdfView},
    std::collections::BTreeMap,
    syna_a11y::{Action, Node, NodeId, Request, Role, Subtree},
    syna_widgets::Ui,
};

const ROOT: NodeId = NodeId(1);

fn link_id(page: usize, index: usize) -> NodeId {
    NodeId((1 << 127) | ((page as u128) << 64) | index as u128)
}

impl PdfView {
    /// Visible page text in stream order. Local node keys are scoped to this mount.
    pub fn accessibility(&self) -> Subtree {
        let mut document = Node::new(Role::Document);
        document.read_only = true;
        document.set_bounds(self.bounds);
        document
            .actions
            .extend([Action::ScrollUp, Action::ScrollDown]);
        let mut nodes: Vec<(NodeId, Node)> = Vec::new();
        for page in self.visible() {
            let Some(index) = self.page_text(page) else {
                continue;
            };
            let mut lines = Vec::new();
            for glyph in &index.glyphs {
                let Some(rect) = self.surface(page, glyph.bounds).intersect(self.bounds) else {
                    continue;
                };
                let link = index
                    .links
                    .iter()
                    .position(|link| self.surface(page, link.bounds).intersect(rect).is_some());
                if let Some((_, end, bounds, previous)) = lines.last_mut()
                    && *previous == link
                    && !index.text[*end..glyph.bytes.start].contains('\n')
                {
                    *end = glyph.bytes.end;
                    *bounds = union(*bounds, rect);
                } else {
                    lines.push((glyph.bytes.start, glyph.bytes.end, rect, link));
                }
            }
            let mut emitted = BTreeMap::<usize, usize>::new();
            for (start, end, bounds, link) in lines {
                let value = index.text[start..end].trim();
                if value.is_empty() {
                    continue;
                }
                let (id, mut node) = if let Some(link) = link {
                    if let Some(&previous) = emitted.get(&link) {
                        let node = &mut nodes[previous].1;
                        let label = node.label.get_or_insert_default();
                        label.push(' ');
                        label.push_str(value);
                        node.bounds = Some(union(node.bounds.unwrap(), bounds));
                        continue;
                    }
                    emitted.insert(link, nodes.len());
                    let mut node = Node::new(Role::Link);
                    node.add_action(Action::Click);
                    node.set_label(value);
                    (link_id(page, link), node)
                } else {
                    let mut node = Node::new(Role::Label);
                    node.set_value(value);
                    (NodeId(((page as u128 + 1) << 64) | start as u128), node)
                };
                node.set_bounds(bounds);
                document.push_child(id);
                nodes.push((id, node));
            }
            for (number, link) in index.links.iter().enumerate() {
                if !emitted.contains_key(&number)
                    && let Some(bounds) = self.surface(page, link.bounds).intersect(self.bounds)
                {
                    let id = link_id(page, number);
                    let mut node = Node::new(Role::Link);
                    node.set_bounds(bounds);
                    node.add_action(Action::Click);
                    node.set_label(format!("Page {}", link.page + 1));
                    document.push_child(id);
                    nodes.push((id, node));
                }
            }
        }
        nodes.push((ROOT, document));
        Subtree {
            owner: self.root(),
            root: ROOT,
            nodes,
            revision: None,
            focus: None,
        }
    }

    pub fn accessible_request(&mut self, ui: &mut Ui, request: &Request) -> Result<bool, String> {
        if request.owner != self.root() {
            return Ok(false);
        }
        let key = request.target.0;
        if request.action == Action::Click && key >> 127 == 1 {
            let page = ((key & !(1 << 127)) >> 64) as usize;
            if self.visible().any(|visible| visible == page)
                && self
                    .page_text(page)
                    .and_then(|index| index.links.get(key as usize))
                    .and_then(|link| self.surface(page, link.bounds).intersect(self.bounds))
                    .is_some()
            {
                return self.follow_link(ui, page, key as usize);
            }
        }
        if request.target != ROOT {
            return Ok(false);
        }
        let sign = match request.action {
            Action::ScrollUp => -1.,
            Action::ScrollDown => 1.,
            _ => return Ok(false),
        };
        self.action(
            ui,
            PdfAction::Pan([0., sign * f64::from(self.bounds.size.height) * 0.9]),
        )
    }
}

fn union(first: syna_core::Rect, second: syna_core::Rect) -> syna_core::Rect {
    let x = first.x.min(second.x);
    let y = first.y.min(second.y);
    syna_core::Rect {
        x,
        y,
        size: syna_core::Size {
            width: (first.x + first.size.width).max(second.x + second.size.width) - x,
            height: (first.y + first.size.height).max(second.y + second.size.height) - y,
        },
    }
}
