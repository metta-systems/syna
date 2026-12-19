use winit::keyboard::{Key, ModifiersState, NamedKey};

pub fn replay_key(name: &str) -> Result<(Key, ModifiersState), String> {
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
        "a" | "f" | "c" | "v" | "x" | "z" | "s" if modifiers.control_key() => {
            return Ok((Key::Character(key.into()), modifiers));
        }
        _ => return Err(format!("unsupported key {name}")),
    };
    Ok((Key::Named(key), modifiers))
}
