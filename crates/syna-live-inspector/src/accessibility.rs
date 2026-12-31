//! Inspect the same filtered hierarchy used by AccessKit's macOS adapter.
use {
    super::{Browser, INK, LEFT, MINT, MUTED, Pick, ROW, SELECT, Size, Surface, TOP, area},
    accesskit::{Action, Role},
    accesskit_consumer::{FilterResult, NodeRef, common_filter},
};

fn collect<'a>(node: NodeRef<'a>, depth: usize, rows: &mut Vec<(usize, NodeRef<'a>)>) {
    rows.push((depth, node));
    for child in node.filtered_children(&common_filter) {
        collect(child, depth + 1, rows);
    }
}

fn details(node: NodeRef<'_>, columns: usize) -> Vec<String> {
    let mut lines = vec![];
    if let Some(bounds) = node.bounding_box() {
        lines.push(format!(
            "Bounds   {:.0}, {:.0}    {:.0} × {:.0} px",
            bounds.x0,
            bounds.y0,
            bounds.width(),
            bounds.height()
        ));
    } else {
        lines.push("Bounds   unset".into());
    }
    if let Some(checked) = node.data().toggled() {
        lines.push(format!("Checked   {checked:?}"));
    }
    if let Some(selected) = node.data().is_selected() {
        lines.push(format!("Selected   {selected}"));
    }
    let actions = [
        Action::Focus,
        Action::Click,
        Action::ScrollIntoView,
        Action::ScrollUp,
        Action::ScrollDown,
        Action::SetTextSelection,
        Action::ReplaceSelectedText,
        Action::SetValue,
    ]
    .into_iter()
    .filter(|&action| node.supports_action(action, &common_filter))
    .map(|action| format!("{action:?}"))
    .collect::<Vec<_>>();
    if !actions.is_empty() {
        lines.push(format!("Actions   {}", actions.join(", ")));
    }
    if let Some(level) = node.data().level() {
        lines.push(format!("Level   {level}"));
    }
    if node.supports_text_ranges() {
        if let (Some(anchor), Some(focus)) =
            (node.text_selection_anchor(), node.text_selection_focus())
        {
            lines.push(format!(
                "Selection (UTF-16)   {} → {}",
                anchor.to_global_utf16_index(),
                focus.to_global_utf16_index()
            ));
        }
        lines.push(format!(
            "Text runs   {}",
            node.filtered_children(|child| {
                if child.role() == Role::TextRun || child.id() == node.id() {
                    FilterResult::Include
                } else {
                    FilterResult::ExcludeNode
                }
            })
            .count()
        ));
    }
    for (name, value) in [
        ("Label", node.label()),
        ("Description", node.description()),
        ("URL", node.data().url().map(str::to_owned)),
        ("Value", node.value()),
    ] {
        if let Some(value) = value {
            lines.push(format!("{name}   {value}"));
        }
    }
    let mut wrapped = Vec::new();
    for field in lines {
        for line in field.split('\n') {
            let mut start = 0;
            for (offset, _) in line.char_indices().step_by(columns.max(1)).skip(1) {
                wrapped.push(line[start..offset].to_owned());
                start = offset;
            }
            wrapped.push(line[start..].to_owned());
        }
    }
    wrapped
}

impl Browser {
    pub(super) fn paint_accessibility(&mut self, canvas: &mut Surface, size: Size, rows: usize) {
        let left = LEFT + 16.;
        let width = size.width - LEFT - 32.;
        let Some(tree) = &self.accessibility else {
            canvas.label(
                area(left, 16., width, ROW),
                "No accessibility snapshot",
                MUTED,
            );
            return;
        };
        let state = tree.state();
        let mut nodes = Vec::new();
        collect(state.root(), 0, &mut nodes);
        let selected = nodes
            .iter()
            .find(|(_, node)| Some(node.id()) == self.accessible)
            .map_or_else(|| state.focus_in_tree(), |(_, node)| *node);
        if self.accessible != Some(selected.id()) {
            self.detail_start = 0;
            self.tree_start = nodes
                .iter()
                .position(|(_, node)| node.id() == selected.id())
                .unwrap_or_default()
                .saturating_sub(rows / 2);
            self.accessible = Some(selected.id());
        }
        self.tree_start = self.tree_start.min(nodes.len().saturating_sub(rows));
        for (index, (depth, node)) in nodes.iter().skip(self.tree_start).take(rows).enumerate() {
            let region = area(6., TOP + index as f32 * ROW, LEFT - 12., ROW);
            let active = node.id() == selected.id();
            if active {
                canvas.fill(region, SELECT);
            }
            if node.is_focused_in_tree() {
                canvas.fill(area(6., region.y + 3., 3., ROW - 6.), MINT);
            }
            let indent = 14. + (*depth).min(9) as f32 * 12.;
            let preview = node
                .label()
                .or_else(|| {
                    node.raw_value()
                        .map(|value| value.chars().take(32).collect())
                })
                .unwrap_or_default();
            canvas.label(
                area(indent, region.y + 4., LEFT - indent - 8., ROW),
                format!(
                    "{:?}   {}",
                    node.role(),
                    preview.lines().next().unwrap_or_default()
                ),
                if active { MINT } else { INK },
            );
            canvas.targets.push((region, Pick::Accessible(node.id())));
        }
        canvas.label(
            area(left, 16., width, ROW),
            format!("{:?}    {:?}", selected.role(), selected.id()),
            MINT,
        );
        canvas.label(
            area(left, 50., width, ROW),
            format!(
                "{} nodes     Focus {:?}     Window {}",
                nodes.len(),
                state.focus_id_in_tree(),
                if state.is_host_focused() {
                    "active"
                } else {
                    "inactive"
                }
            ),
            MUTED,
        );
        let lines = details(selected, (width / 9.) as usize);
        self.detail_start = self.detail_start.min(lines.len().saturating_sub(rows));
        for (index, line) in lines
            .into_iter()
            .skip(self.detail_start)
            .take(rows)
            .enumerate()
        {
            canvas.label(area(left, TOP + index as f32 * ROW, width, ROW), line, INK);
        }
        canvas.label(
            area(left, size.height - 27., width, ROW),
            "AccessKit filtered tree    /    W world    /    A accessibility    /    Esc close",
            MUTED,
        );
    }
}
