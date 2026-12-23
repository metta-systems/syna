//! Yaru theme tokens, Ubuntu typography and optional icon and Flutter integrations.
use {
    syna_core::World,
    syna_style::{Color, Declarations, Selector, Sheet, State},
    syna_theme::Colors,
};

#[cfg(feature = "flutters")]
mod flutters;
#[cfg(feature = "flutters")]
pub use flutters::*;
#[cfg(any(feature = "icons", feature = "svg"))]
mod icons;
#[cfg(feature = "icons")]
pub use icons::Icons;

mod resources;

pub use resources::*;

pub const LIGHT: Colors = Colors {
    surface: 0xf7f7f7ff,
    panel: 0xffffffff,
    text: 0x262626ff,
    control: 0xb83c0aff,
    hover: 0xca450eff,
    pressed: 0x963208ff,
    focus: 0xe95420ff,
    accent: 0xe95420ff,
    subtle: 0xe9e9e9ff,
    tint: 0xd7d7d7ff,
    disabled: 0xe4e4e4ff,
    on_disabled: 0x797979ff,
    on_control: 0xffffffff,
    selection: 0xffc7afff,
    ..Colors::LIGHT
};

pub fn light(world: &mut World) {
    LIGHT.apply(world).unwrap();
}

/// Neutral toolbar buttons with a contrasting suggested action.
/// Install on a subtree with Style::SCOPE or globally with Style::SHEET.
pub fn toolbar(colors: Colors) -> Sheet {
    let mut rules = Vec::new();
    for (class, normal, hover, pressed, text) in [
        (None, colors.subtle, colors.tint, 0xc5c5c5ff, colors.text),
        (
            Some("suggested-action"),
            colors.control,
            colors.hover,
            colors.pressed,
            colors.on_control,
        ),
        (
            Some("destructive-action"),
            0xc01c28ff,
            0xd22936ff,
            0xa51d2dff,
            colors.on_control,
        ),
    ] {
        for (state, background, foreground) in [
            (State::default(), normal, text),
            (
                State {
                    hovered: true,
                    ..Default::default()
                },
                hover,
                text,
            ),
            (
                State {
                    active: true,
                    ..Default::default()
                },
                pressed,
                text,
            ),
            (
                State {
                    disabled: true,
                    ..Default::default()
                },
                colors.disabled,
                colors.on_disabled,
            ),
        ] {
            rules.push((
                Selector {
                    class: class.map(Into::into),
                    state,
                    ..Selector::component("button")
                },
                Declarations {
                    background: Some(Color::Literal(background)),
                    color: Some(Color::Literal(foreground)),
                    ..Default::default()
                },
            ));
        }
    }
    Sheet::new(rules)
}

#[test]
fn toolbar_distinguishes_actions_and_disables_every_variant() {
    let sheet = toolbar(LIGHT);
    let background = |class, state| {
        sheet
            .resolve("button", class, state)
            .background
            .unwrap()
            .resolve(&LIGHT)
    };
    assert_eq!(background("", State::default()), LIGHT.subtle);
    assert_eq!(
        background("suggested-action", State::default()),
        LIGHT.control
    );
    assert_ne!(
        background("destructive-action", State::default()),
        LIGHT.control
    );
    for class in ["", "suggested-action", "destructive-action"] {
        assert_eq!(
            background(
                class,
                State {
                    disabled: true,
                    ..Default::default()
                }
            ),
            LIGHT.disabled
        );
    }
}
