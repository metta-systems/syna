use super::*;

impl Tree {
    /// Refresh committed provider changes without invoking the root builder.
    pub fn refresh_consumers(&mut self, ui: &mut Ui) -> usize {
        let focused = ui.input().focus();
        self.store.stats.descriptions = 0;
        let mut count = 0;
        self.store
            .refresh_children(ui, self.parent, &mut self.roots, &mut count);
        if count > 0 {
            self.refresh_entity_count(ui);
            self.store.stats.subscriptions = self.roots.iter().map(Element::live_watches).sum();
            if let Some(previous) = focused
                && !ui.world.contains(previous)
                && self.store.focus.is_none()
            {
                self.store.return_focus = Some(previous);
            }
        }
        count
    }
}

impl Element {
    fn live_watches(&self) -> usize {
        usize::from(self.subscription.is_some())
            + self.children.iter().map(Self::live_watches).sum::<usize>()
    }
}

impl Store {
    pub(super) fn enter_scope(&mut self, element: &Element) -> Option<providers::ProviderScope> {
        let scope = element
            .state
            .as_ref()?
            .downcast_ref::<providers::ProviderScope>()?;
        Some(core::mem::replace(&mut self.providers, scope.clone()))
    }

    fn refresh_children(
        &mut self,
        ui: &mut Ui,
        parent: Container,
        children: &mut [Element],
        count: &mut usize,
    ) {
        let mut replaced = false;
        for element in children.iter_mut() {
            if element
                .subscription
                .as_mut()
                .is_some_and(|watch| watch.refresh(&mut ui.world))
            {
                let old = element.entity();
                let widget = element.consumer.take().unwrap();
                let placement = self.scrolls.contains_key(&parent.0).then(|| {
                    (
                        ui.world
                            .resolve(
                                old,
                                Attached::<syna_layout_absolute::AbsolutePlacement>::VALUE,
                            )
                            .map(|property| property.value),
                        self.positions.get(&old).copied(),
                    )
                });
                self.update(ui, parent, element, widget);
                let current = element.entity();
                if current != old {
                    replaced = true;
                    if let Some((Some(slot), position)) = placement {
                        ui.world
                            .set(
                                current,
                                Attached::<syna_layout_absolute::AbsolutePlacement>::VALUE,
                                slot,
                            )
                            .unwrap();
                        if let Some(position) = position {
                            self.positions.insert(current, position);
                        }
                        self.scrolls
                            .get_mut(&parent.0)
                            .unwrap()
                            .replace_clip_owner(old, current);
                    }
                }
                *count += 1;
            } else {
                let previous = self.enter_scope(element);
                let container = element.owner.map_or(parent, Container);
                self.refresh_children(ui, container, &mut element.children, count);
                if let Some(previous) = previous {
                    self.providers = previous;
                }
            }
        }
        if replaced && children.len() > 1 {
            let mut before = None;
            for child in children.iter().rev() {
                ui.world
                    .reparent(child.entity(), Some(parent.0), before)
                    .unwrap();
                before = Some(child.entity());
            }
        }
    }
}
