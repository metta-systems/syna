use {
    super::*,
    syna_edit::Edit,
    syna_host::{Event, HostContext, Key as HostKey, NamedKey, editor_key},
    syna_input::{Button as PointerButton, Event as InputEvent, Input, Key, PointerChange},
    syna_widgets::Action,
};

impl Tree {
    fn invoke(
        &mut self,
        ui: &mut Ui,
        entity: Entity,
        value: Option<String>,
        explicit: bool,
    ) -> bool {
        if !ui.world.contains(entity) {
            return false;
        }
        let mut states = Vec::new();
        if !self
            .roots
            .iter_mut()
            .any(|root| root.path(entity, &mut states))
        {
            return false;
        }
        #[cfg(feature = "providers")]
        let mut providers = states
            .iter()
            .rev()
            .find_map(|state| state.downcast_ref::<providers::ProviderScope>())
            .unwrap_or(&self.store.providers)
            .clone();
        let mut context = EventContext {
            state_changed: false,
            provider_write: false,
            states,
            navigation: &mut self.store.navigation,
            focus: &mut self.store.focus,
            #[cfg(feature = "providers")]
            world: &mut ui.world,
            #[cfg(feature = "providers")]
            providers: &mut providers,
        };
        if let Some(value) = value {
            let Some((_, change)) = self.store.fields.get(&entity) else {
                return false;
            };
            change(&mut context, value);
        } else {
            let Some(tap) = self.store.taps.get(&entity) else {
                return false;
            };
            tap(&mut context);
        }
        explicit || context.state_changed || !context.provider_write
    }

    pub fn activate(&mut self, ui: &mut Ui, entity: Entity) -> bool {
        self.invoke(ui, entity, None, true)
    }

    /// True requests a full rebuild. Provider writes refresh consumers in frame().
    pub fn event(&mut self, ui: &mut Ui, event: Event, host: &mut HostContext) -> bool {
        if let Event::Key {
            key: HostKey::Named(key @ (NamedKey::PageDown | NamedKey::PageUp)),
            pressed: true,
            ..
        } = &event
        {
            let changed = self.page(ui, *key == NamedKey::PageDown);
            if changed {
                host.request_redraw()
            }
            return changed;
        }
        if let Event::Key {
            key: HostKey::Named(key),
            pressed: true,
            ..
        } = &event
            && self.carousel_key(ui, *key, host.now)
        {
            host.request_redraw();
            return true;
        }
        let focus = ui.input().focus();
        let field = match &event {
            Event::Access(request) => Some(request.owner),
            _ => focus,
        }
        .filter(|entity| self.store.fields.contains_key(entity));
        let before = field.map(|entity| self.store.fields[&entity].0.editor().text().to_owned());
        let ime = focus.filter(|owner| {
            matches!(
                &event,
                Event::Preedit(..) | Event::CancelIme | Event::Commit(_)
            ) && self.active(ui, *owner)
                && self
                    .services()
                    .get::<dyn syna_components::ImeTarget>(ui, *owner)
                    .is_some_and(|target| target.accepts_ime())
        });
        let composing = matches!(&event, Event::Preedit(..) | Event::CancelIme);
        let action = match event {
            Event::Scroll(scroll) => {
                use syna_host::Scroll;
                let delta = match scroll {
                    Scroll::Pixels(delta) => delta,
                    Scroll::Lines(delta) => delta.map(|value| value * 44.),
                };
                let changed = self.wheel(ui, delta, host.now);
                if changed {
                    host.request_redraw()
                }
                return changed;
            }
            Event::Access(request) => {
                if !self.active(ui, request.owner) {
                    return false;
                }
                if self.carousel_access(ui, &request, host.now) {
                    host.request_redraw();
                    return true;
                }
                if field.is_some() || self.store.components.contains_key(&request.owner) {
                    self.services()
                        .accessible_request(ui, request, host.clipboard);
                    None
                } else {
                    ui.accessible_action(&request)
                }
            }
            Event::Pointer {
                id,
                kind,
                position,
                change,
                modifiers,
            } => {
                self.store.pointer = Some(position);
                if self.carousel_pointer(ui, id, change, position, host.now) {
                    host.request_redraw();
                    return true;
                }
                let action = ui.dispatch(&InputEvent {
                    at: host.now,
                    modifiers,
                    input: Input::Pointer {
                        id,
                        kind,
                        position,
                        change,
                    },
                });
                if change == PointerChange::Down(PointerButton::Primary) {
                    for (field, _) in self.store.fields.values_mut() {
                        if !core::iter::successors(Some(field.root()), |entity| {
                            ui.world.parent(*entity)
                        })
                        .any(|id| id == self.parent.0)
                        {
                            continue;
                        }
                        if field.point(ui, position, false, host.clipboard) {
                            break;
                        }
                    }
                }
                action
            }
            Event::Key {
                key,
                text,
                pressed,
                repeat,
                modifiers,
            } => {
                if let Some(owner) = field
                    && pressed
                    && let Some(command) =
                        editor_key(&key, text.as_deref(), modifiers, Edit::Commit)
                {
                    self.services().dispatch(ui, owner, command, host.clipboard);
                    None
                } else {
                    let key = match key {
                        HostKey::Named(NamedKey::Tab) => Key::Tab,
                        HostKey::Named(NamedKey::Space) => Key::Space,
                        HostKey::Named(NamedKey::Enter) => Key::Enter,
                        HostKey::Named(NamedKey::Escape) => Key::Escape,
                        HostKey::Character(letter) => Key::Character(letter),
                        _ => Key::Other,
                    };
                    ui.dispatch(&InputEvent {
                        at: host.now,
                        modifiers,
                        input: Input::Key {
                            key,
                            pressed,
                            repeat,
                        },
                    })
                }
            }
            Event::Focus(active) => {
                if !active {
                    self.store.drag = None;
                }
                ui.dispatch(&InputEvent {
                    at: host.now,
                    modifiers: Default::default(),
                    input: Input::Focus(active),
                })
            }
            Event::Preedit(text, cursor) => {
                if let Some(owner) = ime {
                    self.services().preedit(ui, owner, &text, cursor);
                }
                None
            }
            Event::CancelIme => {
                if let Some(owner) = ime {
                    self.services().preedit(ui, owner, "", None);
                }
                None
            }
            Event::Commit(text) => {
                if let Some(owner) = ime {
                    self.services().commit_ime(ui, owner, &text);
                }
                None
            }
            _ => return false,
        };
        host.request_redraw();
        if let Some(Action::Activate(button)) = action {
            return self.invoke(ui, button.0, None, false);
        }
        if let Some(entity) = field {
            let value = self.store.fields[&entity].0.editor().text();
            if before.as_deref() != Some(value) {
                return self.invoke(ui, entity, Some(value.into()), false);
            }
        }
        composing
    }
}
