use {
    super::*,
    syna::{
        headless::{Event, Frame, HeadlessApp},
        input::{Button, Input, Key, Modifiers, PointerChange},
    },
};

impl HeadlessApp for WidgetCounter {
    fn ui(&self) -> &Ui {
        &self.ui
    }

    fn input(&mut self, event: Event<'_>, at: Duration) -> Result<(), String> {
        let mut dispatch = |input, shift| {
            self.input(&InputEvent {
                at,
                input,
                modifiers: Modifiers {
                    shift,
                    ..Default::default()
                },
            })
        };
        match event {
            Event::Pointer {
                id,
                kind,
                position,
                change,
            } => {
                dispatch(
                    Input::Pointer {
                        id,
                        kind,
                        position,
                        change,
                    },
                    false,
                );
            }
            Event::Tap(position) => {
                for change in [
                    PointerChange::Move,
                    PointerChange::Down(Button::Primary),
                    PointerChange::Up(Button::Primary),
                ] {
                    dispatch(
                        Input::Pointer {
                            kind: Default::default(),
                            id: 0,
                            position,
                            change,
                        },
                        false,
                    );
                }
            }
            Event::Key(name) => {
                let key = match name {
                    "Tab" | "Shift+Tab" => Key::Tab,
                    "Enter" => Key::Enter,
                    "Space" => Key::Space,
                    "Escape" => Key::Escape,
                    _ => return Err(format!("unsupported counter key {name}")),
                };
                for pressed in [true, false] {
                    dispatch(
                        Input::Key {
                            key: key.clone(),
                            pressed,
                            repeat: false,
                        },
                        name == "Shift+Tab",
                    );
                }
            }
            Event::Semantic(request) => {
                let action = self.ui.accessible_action(&request);
                self.apply_action(action);
            }
            _ => return Err(format!("unsupported counter event {event:?}")),
        }
        Ok(())
    }

    fn frame(&mut self, size: Size, at: Duration) -> Frame<'_> {
        let (stats, transaction) = self.update_at(size.width, size.height, at);
        Frame {
            transaction,
            extractor: &mut self.extractor,
            next_deadline: stats.next_deadline,
        }
    }
}

#[test]
fn replay_counter_script_on_fresh_instances() {
    let steps = syna::headless::parse(include_str!("../../counter.kdl")).unwrap();
    syna::headless::verify(WidgetCounter::default, &steps, None).unwrap();
}
