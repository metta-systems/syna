//! Typed commands routed from the control that owns the action up its logical tree.
//!
//! Applications supply an enum for their own operations, including typed payloads.
//! ```
//! use syna_commands::Command;
//! enum Mail { MoveToFolder(u64) }
//! let move_message = Command::Custom(Mail::MoveToFolder(42));
//! let delete: Command<Mail> = Command::Delete;
//! ```
#![no_std]

use {
    core::convert::Infallible,
    syna_world::{Entity, World},
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Command<Custom = Infallible> {
    Save,
    Delete,
    Copy,
    Cut,
    Paste,
    SelectAll,
    Undo,
    Redo,
    Custom(Custom),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Status {
    Unhandled,
    Disabled,
    Enabled,
}

/// Only an unhandled command continues to the parent.
pub trait Responder<Custom = Infallible> {
    fn world(&self) -> &World;
    fn status(&self, at: Entity, command: &Command<Custom>) -> Status;
    fn execute(&mut self, at: Entity, command: Command<Custom>);
}

fn resolve<Custom>(
    app: &impl Responder<Custom>,
    target: Entity,
    command: &Command<Custom>,
) -> (Status, Option<Entity>) {
    let world = app.world();
    if world.contains(target) {
        for entity in core::iter::successors(Some(target), |&node| world.parent(node)) {
            match app.status(entity, command) {
                Status::Unhandled => continue,
                Status::Disabled => return (Status::Disabled, None),
                Status::Enabled => return (Status::Enabled, Some(entity)),
            }
        }
    }
    (Status::Unhandled, None)
}

/// Query availability for presentation. Never cache the responder for execution.
pub fn status<Custom>(
    app: &impl Responder<Custom>,
    target: Entity,
    command: &Command<Custom>,
) -> Status {
    resolve(app, target, command).0
}

/// Revalidate against the current tree and execute at most once.
pub fn dispatch<Custom>(
    app: &mut impl Responder<Custom>,
    target: Entity,
    command: Command<Custom>,
) -> Status {
    let (status, handler) = resolve(app, target, &command);
    if let Some(handler) = handler {
        app.execute(handler, command);
    }
    status
}

#[cfg(test)]
mod tests {
    use super::*;

    struct App {
        world: World,
        child: Entity,
        blocked: bool,
        result: Option<(Entity, Command<u32>)>,
    }

    impl Responder<u32> for App {
        fn world(&self) -> &World {
            &self.world
        }

        fn status(&self, at: Entity, _: &Command<u32>) -> Status {
            if at != self.child {
                Status::Enabled
            } else if self.blocked {
                Status::Disabled
            } else {
                Status::Unhandled
            }
        }

        fn execute(&mut self, at: Entity, command: Command<u32>) {
            self.result = Some((at, command));
        }
    }

    #[test]
    fn rechecks_disabled_and_stale_targets_before_fallback() {
        let mut world = World::default();
        let parent = world.spawn();
        let child = world.spawn();
        world.attach(parent, child).unwrap();
        let mut app = App {
            world,
            child,
            blocked: false,
            result: None,
        };
        assert_eq!(status(&app, child, &Command::Save), Status::Enabled);
        app.blocked = true;
        assert_eq!(dispatch(&mut app, child, Command::Save), Status::Disabled);
        assert_eq!(app.result, None);
        app.blocked = false;
        dispatch(&mut app, child, Command::Custom(7));
        assert_eq!(app.result.take(), Some((parent, Command::Custom(7))));
        app.world.despawn(child);
        assert_eq!(
            dispatch(&mut app, child, Command::Delete),
            Status::Unhandled
        );
        assert_eq!(app.result, None);
    }
}
