use super::*;
use syna::headless::{Event, Frame, HeadlessApp, MemoryClipboard};
use winit::keyboard::{Key, ModifiersState, NamedKey};

impl Chat {
    pub fn headless() -> Self {
        let mut chat = Self::new(1_000);
        chat.clipboard = Box::<MemoryClipboard>::default();
        chat.window_focus(true, Duration::ZERO);
        chat
    }
}

impl HeadlessApp for Chat {
    fn ui(&self) -> &Ui {
        &self.ui
    }
    fn semantics(&self, window: &mut syna::a11y::Window) {
        let (title, providers) = self.providers();
        self.ui.accessibility(window, &title, providers);
    }
    fn input(&mut self, event: Event<'_>, at: Duration) -> Result<(), String> {
        match event {
            Event::Semantic(request) => self.dispatch_access(request),
            Event::Scroll(amount) => self.action(ListAction::Scroll(amount)),
            Event::Tap(position) => {
                if self.menu.is_some() {
                    for change in [
                        PointerChange::Down(PointerButton::Primary),
                        PointerChange::Up(PointerButton::Primary),
                    ] {
                        self.menu_pointer(position, change, at);
                    }
                } else {
                    for down in [true, false] {
                        self.pointer(position[0], position[1], down);
                    }
                }
            }
            Event::Text(text) => {
                if self.session.is_none() || self.menu.is_some() {
                    return Err("no active chat editor".into());
                }
                self.compose(text, None, true);
            }
            Event::Key(name) => {
                use NamedKey::*;
                let (modifiers, key) = if let Some(key) = name.strip_prefix("Shift+") {
                    (ModifiersState::SHIFT, key)
                } else if let Some(key) = name.strip_prefix("Ctrl+") {
                    (ModifiersState::CONTROL, key)
                } else {
                    (ModifiersState::empty(), name)
                };
                let key = match key {
                    "Tab" => Tab,
                    "Enter" => Enter,
                    "Space" => Space,
                    "Escape" => Escape,
                    "ArrowUp" => ArrowUp,
                    "ArrowDown" => ArrowDown,
                    "ArrowLeft" => ArrowLeft,
                    "ArrowRight" => ArrowRight,
                    "PageUp" => PageUp,
                    "PageDown" => PageDown,
                    "Home" => Home,
                    "End" => End,
                    "Delete" => Delete,
                    "Backspace" => Backspace,
                    "ContextMenu" => ContextMenu,
                    "F2" => F2,
                    "F5" => F5,
                    "a" | "c" | "v" | "x" | "z" | "s" if modifiers.control_key() => {
                        crate::key_pressed(self, &Key::Character(key.into()), false, modifiers);
                        return Ok(());
                    }
                    _ => return Err(format!("unsupported chat key {name}")),
                };
                crate::key_pressed(self, &Key::Named(key), false, modifiers);
            }
        }
        Ok(())
    }
    fn frame(&mut self, size: Size, at: Duration) -> Frame<'_> {
        self.resize(size);
        let transaction = self.frame(at);
        Frame {
            transaction,
            extractor: &mut self.extractor,
            next_deadline: self.deadline,
        }
    }
}

#[test]
fn replay_chat_script_on_fresh_instances() {
    let steps = syna::headless::parse(include_str!("../../chat.kdl")).unwrap();
    syna::headless::verify(Chat::headless, &steps, None).unwrap();
}

#[test]
fn looping_avatars_fail_idle_check_without_waiting() {
    use syna::headless::{Runner, Step};
    let mut runner = Runner::new(Chat::headless());
    runner
        .step(&Step::Viewport {
            size: Size {
                width: 640.,
                height: 760.,
            },
            scale: 1.,
        })
        .unwrap();
    assert!(
        runner
            .step(&Step::ExpectIdle)
            .unwrap_err()
            .contains("expected idle")
    );
    assert_eq!(runner.now(), Duration::ZERO);
}
