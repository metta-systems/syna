use {
    crate::Screen,
    syna_components::Editable,
    syna_edit::{Edit, Lines},
    syna_host::{Event, HostContext, Key as HostKey, NamedKey, editor_key},
    syna_input::{Button as PointerButton, Event as InputEvent, Input, Key, PointerChange},
    syna_widgets::{Action, Ui},
};

impl<C> Screen<C> {
    /// Default portable input policy for a screen with text fields and buttons.
    /// Hosts with application-specific shortcuts can intercept them first.
    pub fn dispatch(
        &mut self,
        ui: &mut Ui,
        event: Event,
        host: &mut HostContext,
    ) -> Option<Action> {
        let focus = ui.input().focus();
        let action = match event {
            Event::Access(request) => {
                if self.field_ref(request.owner).is_some() {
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
                if change == PointerChange::Down(PointerButton::Primary)
                    && let Some(owner) = ui.input().focus()
                    && let Some(field) = self.services().get_mut::<dyn Editable>(ui, owner)
                {
                    field.point(ui, position, false, host.clipboard);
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
                if pressed
                    && let Some(owner) = focus
                    && let Some(field) = self.field_ref(owner)
                    && let Some(command) = editor_key(
                        &key,
                        text.as_deref(),
                        modifiers,
                        if field.editor().lines() == Lines::Multiple {
                            Edit::Newline
                        } else {
                            Edit::Commit
                        },
                    )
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
            Event::Focus(active) => ui.dispatch(&InputEvent {
                at: host.now,
                modifiers: Default::default(),
                input: Input::Focus(active),
            }),
            Event::Preedit(text, cursor) => {
                if let Some(owner) = focus {
                    self.services().preedit(ui, owner, &text, cursor);
                }
                None
            }
            Event::Commit(text) => {
                if let Some(owner) = focus {
                    self.services().commit_ime(ui, owner, &text);
                }
                None
            }
            Event::CancelIme => {
                if let Some(owner) = focus {
                    self.services().preedit(ui, owner, "", None);
                }
                None
            }
            _ => return None,
        };
        if focus != ui.input().focus() {
            self.services().cancel_unfocused(ui)
        }
        host.request_redraw();
        action.filter(|Action::Activate(button)| !self.dispatch_callback(ui, button.0, "click"))
    }
}
