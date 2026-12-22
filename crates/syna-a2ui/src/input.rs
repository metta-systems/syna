use {
    super::*,
    syna::host::{Event, HostContext, Key as HostKey, NamedKey},
};

impl Surface {
    /// Handle one event on the surface selected by the host.
    pub fn event(
        &mut self,
        ui: &mut Ui,
        event: Event,
        host: &mut HostContext,
    ) -> Result<Option<Dispatch>> {
        let owner = match &event {
            Event::Access(request) => Some(request.owner),
            _ => ui.input().focus(),
        };
        match &event {
            Event::Scroll(scroll) => {
                use syna::host::Scroll;
                let delta = match scroll {
                    Scroll::Pixels(delta) => *delta,
                    Scroll::Lines(lines) => lines.map(|value| value * 40.),
                };
                for (address, list) in self.lists.iter_mut().rev() {
                    let Some(owner) = self.screen.entity(&refs(address)) else {
                        continue;
                    };
                    if self.pointer.is_some_and(|[x, y]| {
                        !ui.accessible_bounds(owner).is_some_and(|bounds| {
                            x >= bounds.x
                                && x < bounds.x + bounds.size.width
                                && y >= bounds.y
                                && y < bounds.y + bounds.size.height
                        })
                    }) {
                        continue;
                    }
                    if list.scroll(ui, Container(owner), delta) {
                        host.request_redraw();
                        break;
                    }
                }
                return Ok(None);
            }
            Event::Pointer {
                position, change, ..
            } => {
                self.pointer = Some(*position);
                if *change == PointerChange::Down(PointerButton::Primary) {
                    self.drag = self
                        .plan
                        .routes
                        .iter()
                        .filter(|(_, route)| matches!(route, Route::Track(..)))
                        .filter_map(|(address, _)| self.screen.entity(&refs(address)))
                        .find(|entity| ui.input().contains_point(*entity, *position));
                }
                if let Some(entity) = self.drag
                    && let Some(Route::Track(pointer, slider)) = self.route(ui, entity)
                    && let Some(placement) = ui.input().placement(entity)
                    && let Some([offset, _]) = placement.local(*position)
                {
                    let mut next = self.model.clone();
                    pointer.set(
                        &mut next,
                        json!(slider.at(f64::from(offset / placement.bounds.size.width.max(1.)))),
                    )?;
                    self.publish(ui, next)?;
                }
                if matches!(change, PointerChange::Up(_) | PointerChange::Cancel) {
                    self.drag = None
                }
            }
            Event::Key {
                key: HostKey::Named(key @ (NamedKey::ArrowLeft | NamedKey::ArrowRight)),
                pressed: true,
                ..
            } => {
                if let Some(owner) = owner
                    && let Some(Route::Track(pointer, slider)) = self.route(ui, owner)
                {
                    let mut next = self.model.clone();
                    let current = pointer.read(&next).as_f64().ok_or("missing slider value")?;
                    pointer.set(
                        &mut next,
                        json!(slider.step(current, *key == NamedKey::ArrowRight)),
                    )?;
                    self.publish(ui, next)?;
                    host.request_redraw();
                    return Ok(None);
                }
            }
            Event::Focus(false) => self.drag = None,
            _ => {}
        }
        let action = self.screen.dispatch(ui, event, host);
        if let Some(owner) = owner
            && let Some(field) = self.screen.field_ref(owner)
            && let Some((address, (pointer, old))) = self
                .plan
                .fields
                .iter()
                .find(|(address, _)| self.screen.entity(&refs(address)) == Some(owner))
            && field.editor().text() != old
        {
            let mut next = self.model.clone();
            let text = field.editor().text().to_owned();
            let address = address.clone();
            let old = old.clone();
            let result = pointer
                .set(&mut next, json!(text))
                .and_then(|_| self.publish(ui, next));
            if let Err(error) = result {
                self.screen
                    .field(&refs(&address))
                    .unwrap()
                    .set_text(ui, &old);
                return Err(error);
            }
        }
        if let Some(Action::Activate(button)) = action {
            return self.activate(ui, button.0);
        }
        Ok(None)
    }
}
