use super::*;
use syna::commands::{self, Status};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MessageCommand {
    RemoveSaved,
    Edit,
}
pub type Operation = Command<MessageCommand>;
pub const ITEMS: [(Operation, &str); 4] = [
    (Command::Save, "Save"),
    (
        Command::Custom(MessageCommand::RemoveSaved),
        "Remove from saved",
    ),
    (Command::Delete, "Delete message"),
    (Command::Custom(MessageCommand::Edit), "Edit message  ·  F2"),
];

#[derive(Clone, Copy)]
pub struct Menu {
    pub root: Container,
    pub buttons: [Button; 4],
    pub serial: u64,
}

impl Chat {
    fn command_key(&self, at: Entity) -> Option<u64> {
        if at == self.list.root.0 {
            return self.list.selected();
        }
        self.ui.world.get::<MessageRow>(at).map(|row| row.key)
    }

    pub fn run_command(&mut self, operation: Operation) -> Status {
        let target = if let Some(menu) = self.menu {
            let Some(index) = ITEMS.iter().position(|(command, _)| *command == operation) else {
                return Status::Unhandled;
            };
            menu.buttons[index].0
        } else {
            self.list.root.0
        };
        let result = commands::dispatch(self, target, operation);
        if result == Status::Enabled {
            self.dismiss()
        }
        result
    }

    pub fn context_at(&mut self, [x, y]: [f32; 2]) {
        self.dismiss();
        let Some(key) = self.list.key_at([x, y - HEADER]) else {
            return;
        };
        let Some((_, entity)) = self.list.rows().find(|(id, _)| *id == key) else {
            return;
        };
        let Some((bounds, _)) = self.ui.layout.geometry(entity) else {
            return;
        };
        self.pending_menu = Some((key, [x - bounds.x, y - bounds.y]));
    }

    pub fn context_for(&mut self, key: u64) {
        if !self.list.contains(key) {
            return;
        }
        self.dismiss();
        self.list.apply(ListAction::Reveal(key));
        self.pending_menu = Some((key, [66., 26.]));
    }

    pub fn dismiss(&mut self) {
        self.pending_menu = None;
        if let Some(menu) = self.menu.take() {
            self.ui.change_focus(|input, world| {
                if input.scope() == Some(menu.root.0) {
                    input.pop_scope(world);
                }
            });
            self.ui.world.despawn(menu.root.0);
            self.list.apply(ListAction::Focus(true));
        }
    }

    pub(super) fn reconcile_menu(&mut self) {
        if self
            .menu
            .is_some_and(|menu| !self.ui.world.contains(menu.root.0))
        {
            self.dismiss()
        }
        let Some((key, [x, y])) = self.pending_menu.take() else {
            return;
        };
        let Some((_, owner)) = self.list.rows().find(|(id, _)| *id == key) else {
            return;
        };
        let root = Container(owner).child(
            &mut self.ui,
            Flex {
                padding: Insets::all(5.),
                gap: 2.,
                ..Default::default()
            },
        );
        self.ui
            .world
            .set(
                root.0,
                LayoutStyle::OVERLAY,
                Rect {
                    x,
                    y: y - 64.,
                    size: Size {
                        width: 218.,
                        height: 168.,
                    },
                },
            )
            .unwrap();
        fill(&mut self.ui, root.0, 0x08111eff);
        let buttons = ITEMS.map(|(command, name)| {
            let button = root.button(&mut self.ui, name);
            item(&mut self.ui, button.0, FlexItem::fixed(38.));
            let enabled = commands::status(self, button.0, &command) == Status::Enabled;
            self.ui
                .world
                .set(button.0, ButtonStyle::ENABLED, enabled)
                .unwrap();
            button
        });
        self.list.apply(ListAction::Focus(false));
        self.ui.change_focus(|input, world| {
            input.focus_entity(world, self.list.root.0);
            input.push_scope(world, root.0);
        });
        self.menu_serial += 1;
        self.menu = Some(Menu {
            root,
            buttons,
            serial: self.menu_serial,
        });
    }

    pub fn menu_pointer(&mut self, position: [f32; 2], change: PointerChange, at: Duration) {
        let Some(menu) = self.menu else { return };
        if matches!(change, PointerChange::Down(_)) {
            let [x, y] = position;
            let inside = self
                .ui
                .layout
                .geometry(menu.root.0)
                .is_some_and(|(bounds, _)| {
                    x >= bounds.x
                        && y >= bounds.y
                        && x < bounds.x + bounds.size.width
                        && y < bounds.y + bounds.size.height
                });
            if !inside {
                self.dismiss();
                return;
            }
        }
        let event = InputEvent {
            at,
            modifiers: Modifiers::default(),
            input: Input::Pointer {
                id: 0,
                position,
                change,
            },
        };
        if let Some(Action::Activate(button)) = self.ui.dispatch(&event)
            && let Some(index) = menu
                .buttons
                .iter()
                .position(|candidate| *candidate == button)
        {
            self.run_command(ITEMS[index].0);
        }
    }

    pub fn menu_step(&mut self, reverse: bool) {
        self.ui
            .change_focus(|input, world| input.traverse_focus(world, reverse));
    }
    pub fn menu_activate(&mut self) {
        if let Some(menu) = self.menu
            && let Some(index) = menu
                .buttons
                .iter()
                .position(|button| Some(button.0) == self.ui.input().focus())
        {
            self.run_command(ITEMS[index].0);
        }
    }
}

impl Responder<MessageCommand> for Chat {
    fn world(&self) -> &World {
        &self.ui.world
    }
    fn status(&self, at: Entity, command: &Operation) -> Status {
        let Some(key) = self.command_key(at) else {
            return Status::Unhandled;
        };
        let enabled = match command {
            Command::Save => !self.saved.contains(&key),
            Command::Custom(MessageCommand::RemoveSaved) => self.saved.contains(&key),
            Command::Custom(MessageCommand::Edit) => self.session.is_none(),
            Command::Delete => true,
            _ => return Status::Unhandled,
        };
        if enabled && self.list.contains(key) {
            Status::Enabled
        } else {
            Status::Disabled
        }
    }
    fn execute(&mut self, at: Entity, command: Operation) {
        let Some(key) = self.command_key(at) else {
            return;
        };
        match command {
            Command::Save => {
                self.saved.insert(key);
            }
            Command::Custom(MessageCommand::RemoveSaved) => {
                self.saved.remove(&key);
            }
            Command::Custom(MessageCommand::Edit) => {
                self.begin_edit(key);
                return;
            }
            Command::Delete => {
                if self.list.remove(key) {
                    self.saved.remove(&key);
                    self.overrides.remove(&key);
                    if self
                        .session
                        .as_ref()
                        .is_some_and(|session| session.key == key)
                    {
                        self.session = None
                    }
                    self.count -= 1;
                    self.ui
                        .world
                        .set(self.summary, Label::TEXT, summary(self.count))
                        .unwrap();
                }
                return;
            }
            _ => return,
        }
        self.activated = Some(key);
    }
}
