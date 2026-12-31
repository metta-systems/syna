//! The sidebar is one keyboard tab stop with individually addressable headings.
use super::{Entity, Reader};

impl Reader {
    pub(super) fn accessible_outline(&self) -> Vec<syna::a11y::Subtree> {
        let cursor = self.outline_index();
        self.outline
            .iter()
            .map(|&(index, entity)| {
                let title = &self.view.document().blocks[self.view.heading_blocks()[index]].text;
                let mut tree = self
                    .ui
                    .accessible_button(entity, title, self.displayed(entity));
                // The visual label delegates keyboard focus to the sidebar.
                tree.nodes[0].1.add_action(syna::a11y::Action::Focus);
                if cursor == Some(index) {
                    tree.focus = Some(tree.root);
                }
                tree
            })
            .collect()
    }

    pub(super) fn focus_accessible_control(&mut self, owner: Entity) {
        if let Some(&(index, _)) = self.outline.iter().find(|(_, entity)| *entity == owner) {
            let sidebar = self.sidebar.0;
            if self
                .ui
                .change_focus(|input, world| input.focus_entity(world, sidebar))
            {
                self.outline_cursor = Some(self.view.key(self.view.heading_blocks()[index]));
            }
        } else {
            self.ui
                .change_focus(|input, world| input.focus_entity(world, owner));
        }
    }
}
