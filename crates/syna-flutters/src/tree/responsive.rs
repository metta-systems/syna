//! Reconcile local builders between arrangement and geometry publication.
use super::*;

type Builder = Box<dyn Fn(&BuildContext, BoxConstraints) -> Widget>;

/// Build a child for a stable, parent-sized slot. The callback receives tight
/// bounds for the actual allocation, never speculative measurement requests.
/// A parent rebuild supplies a new callback even when the size is unchanged.
pub struct LayoutBuilder(Builder);

impl LayoutBuilder {
    pub fn new(build: impl Fn(&BuildContext, BoxConstraints) -> Widget + 'static) -> Self {
        Self(Box::new(build))
    }
}

impl From<LayoutBuilder> for Widget {
    fn from(builder: LayoutBuilder) -> Self {
        Widget::new::<LayoutBuilder>(Description::Responsive(builder))
    }
}

pub(super) struct Responsive {
    size: syna_core::Signal<Option<Size>>,
    last: Option<Size>,
    context: BuildContext,
    build: Builder,
}

impl Responsive {
    pub(super) fn new(
        ui: &mut Ui,
        owner: Entity,
        context: BuildContext,
        builder: LayoutBuilder,
    ) -> Self {
        Self {
            size: ui.observe_size(owner),
            last: None,
            context,
            build: builder.0,
        }
    }

    fn pending(&self, ui: &Ui) -> Option<Size> {
        ui.world
            .signal_value(self.size)
            .copied()
            .flatten()
            .filter(|size| Some(*size) != self.last)
    }
}

impl Store {
    fn resize_children(&mut self, ui: &mut Ui, children: &mut [Element]) -> bool {
        let mut changed = false;
        for element in children {
            if let Some(owner) = element.owner {
                changed |= self.allocate_scroll(ui, element, owner);
            }
            if let Some(owner) = element.owner
                && let Some(local) = self.builders.get_mut(&owner)
                && let Some(size) = local.pending(ui)
            {
                let widget = (local.build)(&local.context, BoxConstraints::tight(size));
                local.last = Some(size);
                self.reconcile(ui, Container(owner), &mut element.children, vec![widget]);
                changed = true;
                // Retained nested builders can use their last committed size.
                // New slots receive their first allocation in the follow-up.
            }
            #[cfg(feature = "providers")]
            let previous = self.enter_scope(element);
            changed |= self.resize_children(ui, &mut element.children);
            #[cfg(feature = "providers")]
            if let Some(previous) = previous {
                self.providers = previous;
            }
        }
        changed
    }
}

impl Tree {
    /// Use with Ui::update_frame_with_layout when driving a tree without Tree::frame.
    pub fn after_layout(&mut self, ui: &mut Ui) -> Result<bool, syna_core::UpdateError> {
        let pending = self
            .store
            .scrolls
            .iter()
            .any(|(&owner, state)| state.ready(ui, owner));
        let rebuilt = (pending
            || self
                .store
                .builders
                .values()
                .any(|local| local.pending(ui).is_some()))
            && self.store.resize_children(ui, &mut self.roots);
        if rebuilt {
            self.refresh_entity_count(ui);
        }
        self.clip_sections(ui);
        let changed = self.services().after_layout(ui)?;
        Ok(rebuilt || changed)
    }
}
