//! Window keyboard policy. The editor itself never sees a virtual key.
use syna::edit::{Command, Edit, Movement, Operation};
use winit::keyboard::{Key, ModifiersState, NamedKey};

pub fn editor_key(
    key: &Key,
    text: Option<&str>,
    modifiers: ModifiersState,
    enter: Edit,
) -> Option<Operation> {
    use NamedKey::*;
    let extend = modifiers.shift_key();
    let shortcut = modifiers.super_key() || modifiers.control_key();
    let word = modifiers.alt_key() || modifiers.control_key();
    if let Key::Character(letter) = key
        && shortcut
        && !modifiers.alt_key()
    {
        return Some(match letter.to_ascii_lowercase().as_str() {
            "a" => Command::SelectAll,
            "c" => Command::Copy,
            "x" => Command::Cut,
            "v" => Command::Paste,
            "z" if !extend => Command::Undo,
            "z" | "y" => Command::Redo,
            _ => return None,
        });
    }
    let movement = |direction| Edit::Move { direction, extend };
    Some(Command::Custom(match key {
        Key::Named(Enter) => enter,
        Key::Named(Escape) => Edit::Cancel,
        Key::Named(Backspace) => Edit::Backspace,
        Key::Named(Delete) => return Some(Command::Delete),
        Key::Named(ArrowLeft) if modifiers.super_key() => movement(Movement::LineStart),
        Key::Named(ArrowRight) if modifiers.super_key() => movement(Movement::LineEnd),
        Key::Named(ArrowLeft) if word => movement(Movement::WordLeft),
        Key::Named(ArrowRight) if word => movement(Movement::WordRight),
        Key::Named(ArrowLeft) => movement(Movement::Left),
        Key::Named(ArrowRight) => movement(Movement::Right),
        Key::Named(ArrowUp) => movement(Movement::Up),
        Key::Named(ArrowDown) => movement(Movement::Down),
        Key::Named(Home) => movement(Movement::LineStart),
        Key::Named(End) => movement(Movement::LineEnd),
        _ => Edit::Insert(
            text.filter(|value| !value.is_empty() && !value.chars().any(char::is_control))?
                .into(),
        ),
    }))
}
