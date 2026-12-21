use {
    syna_host::{Key, Modifiers, NamedKey},
    winit::keyboard,
};

pub fn modifiers(state: keyboard::ModifiersState) -> Modifiers {
    Modifiers {
        shift: state.shift_key(),
        alt: state.alt_key(),
        control: state.control_key(),
        meta: state.super_key(),
    }
}

pub fn logical_key(key: &keyboard::Key) -> Key {
    macro_rules! named_keys {
        ($($name:ident),*) => {
            match key {
                $(keyboard::Key::Named(keyboard::NamedKey::$name) => Key::Named(NamedKey::$name),)*
                keyboard::Key::Character(text) => Key::Character(text.to_string()),
                _ => Key::Other,
            }
        }
    }

    named_keys!(
        Tab,
        Space,
        Enter,
        Escape,
        Backspace,
        Delete,
        ArrowUp,
        ArrowDown,
        ArrowLeft,
        ArrowRight,
        PageUp,
        PageDown,
        Home,
        End,
        ContextMenu,
        F1,
        F2,
        F3,
        F4,
        F5,
        F6,
        F7,
        F8,
        F9,
        F10,
        F11,
        F12
    )
}
