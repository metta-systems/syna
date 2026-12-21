extern crate alloc;

mod accessibility;
mod chat;
#[path = "../../common/keys.rs"]
mod keys;
mod landscape;
mod replay;

#[cfg(test)]
use core::time::Duration;
#[cfg(test)]
use syna::{PointerButton, PointerChange};
use {
    chat::Chat,
    syna::{
        Command, ListAction, Size,
        edit::Edit,
        host::{Key, Modifiers, NamedKey},
    },
};

fn keyboard(key: &Key, repeat: bool) -> Option<ListAction> {
    use NamedKey::*;
    let Key::Named(key) = key else { return None };
    Some(match key {
        ArrowUp => ListAction::Previous,
        ArrowDown => ListAction::Next,
        PageUp => ListAction::PageUp,
        PageDown => ListAction::PageDown,
        Home => ListAction::First,
        End => ListAction::Last,
        Tab => ListAction::Focus(true),
        Enter | Space if !repeat => ListAction::ActivateSelection,
        _ => return None,
    })
}

fn key_pressed(chat: &mut Chat, key: &Key, repeat: bool, modifiers: Modifiers) {
    use NamedKey::*;
    if *key == Key::Named(F5) {
        if !repeat {
            chat.switch_language();
        }
        return;
    }
    if chat.session.is_some() && chat.menu.is_none() {
        edit_key(chat, key, None, modifiers);
        return;
    }
    if !repeat {
        match key {
            Key::Named(F2) if chat.menu.is_none() => {
                chat.run_command(Command::Custom(chat::menu::MessageCommand::Edit));
                return;
            }
            Key::Character(letter)
                if (modifiers.meta || modifiers.control) && letter.eq_ignore_ascii_case("s") =>
            {
                let command = if modifiers.shift {
                    Command::Custom(chat::menu::MessageCommand::RemoveSaved)
                } else {
                    Command::Save
                };
                chat.run_command(command);
                return;
            }
            Key::Named(Delete) => {
                chat.run_command(Command::Delete);
                return;
            }
            Key::Named(ContextMenu) | Key::Named(F10)
                if *key == Key::Named(ContextMenu) || modifiers.shift =>
            {
                if chat.menu.is_none()
                    && let Some(key) = chat.list.selected()
                {
                    chat.context_for(key)
                }
                return;
            }
            _ => {}
        }
    }
    if chat.menu.is_some() {
        match key {
            Key::Named(Escape) => chat.dismiss(),
            Key::Named(ArrowUp) => chat.menu_step(true),
            Key::Named(ArrowDown) => chat.menu_step(false),
            Key::Named(Tab) => chat.menu_step(modifiers.shift),
            Key::Named(Enter | Space) if !repeat => chat.menu_activate(),
            _ => {}
        }
    } else if let Some(action) = keyboard(key, repeat) {
        chat.action(action)
    }
}

fn edit_key(chat: &mut Chat, key: &Key, text: Option<&str>, modifiers: Modifiers) {
    let enter = if modifiers.shift {
        Edit::Newline
    } else {
        Edit::Commit
    };
    if let Some(command) = keys::editor_key(key, text, modifiers, enter) {
        chat.edit(command);
    }
}

/// Run the list window.
#[derive(argh::FromArgs)]
struct Options {
    /// open the live inspector
    #[cfg(feature = "live-inspector")]
    #[argh(switch)]
    inspect: bool,
    /// run the native smoke test
    #[argh(switch)]
    smoke: bool,
    /// replay on the GPU
    #[argh(switch)]
    gpu_replay: bool,
    /// replay on the CPU
    #[argh(switch)]
    replay: bool,
    /// run a headless KDL script and write captures to OUTPUT
    #[argh(option, arg_name = "script")]
    headless: Option<std::path::PathBuf>,
    /// capture directory for --headless
    #[argh(positional)]
    output: Option<std::path::PathBuf>,
}

fn main() -> Result<(), String> {
    let options: Options = argh::from_env();
    if [
        options.smoke,
        options.gpu_replay,
        options.replay,
        options.headless.is_some(),
    ]
    .into_iter()
    .filter(|enabled| *enabled)
    .count()
        > 1
    {
        return Err("choose one run mode".into());
    }
    if let Some(script) = options.headless {
        let output = options.output.ok_or("--headless requires SCRIPT OUTPUT")?;
        #[cfg(feature = "headless")]
        return syna::headless::run_script(Chat::headless, &script, &output);
        #[cfg(not(feature = "headless"))]
        {
            let _ = (script, output);
            return Err("rebuild with --features headless".into());
        }
    }
    if options.output.is_some() {
        return Err("unexpected output directory without --headless".into());
    }
    if options.gpu_replay {
        replay::gpu();
        return Ok(());
    }
    if options.replay {
        replay::run();
        return Ok(());
    }
    let mut chat = Chat::new(100_000);
    if options.smoke {
        chat.smoke = Some(chat::Smoke::Startup);
    }
    #[allow(clippy::needless_update)]
    let window = syna_host_winit::Options {
        title: chat.window_title(),
        size: Size {
            width: 640.,
            height: 760.,
        },
        minimum: Size {
            width: 340.,
            height: 300.,
        },
        #[cfg(feature = "live-inspector")]
        inspector_fonts: Some(chat::fonts),
        #[cfg(feature = "live-inspector")]
        open_inspector: options.inspect,
        ..Default::default()
    };
    syna_host_winit::run(chat, window)
}

#[cfg(test)]
mod tests {
    use {super::*, accesskit::Action};

    #[test]
    fn host_actions_match_portable_state_and_restore_saved_messages() {
        let mut chat = Chat::new(100_000);
        chat.resize(Size {
            width: 640.,
            height: 760.,
        });
        chat.action(ListAction::Focus(true));
        chat.frame(Duration::ZERO);
        let tree = accessibility::tree(&mut chat, 1.5);
        let list = tree
            .nodes
            .iter()
            .find(|(_, node)| node.scroll_y().is_some())
            .unwrap();
        let first = list.1.children()[0];
        let node = |index| {
            if index == 1 {
                &list.1
            } else {
                &tree.nodes.iter().find(|(id, _)| *id == first).unwrap().1
            }
        };
        assert_eq!(node(1).size_of_set(), Some(100_000));
        assert_eq!(node(1).children().len(), chat.list.rows().count());
        if cfg!(target_os = "macos") {
            assert_eq!(node(1).role(), accesskit::Role::Group);
            assert_eq!(node(2).role(), accesskit::Role::Button);
            assert!(
                node(2)
                    .label()
                    .unwrap()
                    .replace(['\u{2068}', '\u{2069}', ','], "")
                    .starts_with("Message 1 of 100000. Selected.")
            );
        } else {
            assert_eq!(node(1).role(), accesskit::Role::ListBox);
            assert_eq!(node(2).role(), accesskit::Role::ListBoxOption);
        }
        assert_eq!(node(2).position_in_set(), Some(0));
        assert_eq!(node(2).is_selected(), Some(true));
        assert_eq!(node(2).bounds().unwrap().y0, 102.);
        assert!(node(2).label().unwrap().contains("Sunset"));
        assert_eq!(tree.focus, first);
        chat.pointer(25., 90., true);
        chat.pointer(25., 90., false);
        assert!(chat.semantics().items[0].name.ends_with("Saved"));
        accessibility::handle(&mut chat, list.0, Action::ScrollDown);
        assert!(chat.list.selected().unwrap() > 0);
        chat.action(keyboard(&Key::Named(NamedKey::End), false).unwrap());
        chat.frame(Duration::from_secs(1));
        let end = accessibility::tree(&mut chat, 1.);
        assert_ne!(end.focus, first);
        let last = &end.nodes.iter().find(|(id, _)| *id == end.focus).unwrap().1;
        assert_eq!(last.position_in_set(), Some(99999));
        if cfg!(target_os = "macos") {
            assert!(
                last.label()
                    .unwrap()
                    .replace(['\u{2068}', '\u{2069}', ','], "")
                    .starts_with("Message 100000 of 100000.")
            );
        }
        assert_eq!(last.is_selected(), Some(true));
        accessibility::handle(&mut chat, first, Action::Focus);
        assert_eq!(chat.list.selected(), Some(99999));
        chat.action(ListAction::First);
        chat.frame(Duration::from_secs(2));
        assert!(chat.semantics().items[0].name.ends_with("Saved"));
        let current = accessibility::tree(&mut chat, 1.).focus;
        accessibility::handle(&mut chat, current, Action::Focus);
        accessibility::handle(&mut chat, current, Action::Click);
        assert!(chat.semantics().items[0].name.ends_with("Unsaved"));
        chat.action(keyboard(&Key::Named(NamedKey::Enter), false).unwrap());
        assert!(chat.semantics().items[0].name.ends_with("Saved"));
        assert!(keyboard(&Key::Named(NamedKey::Enter), true).is_none());
    }

    #[test]
    fn wrapped_rows_clip_images_and_stop_looping_under_reduced_motion() {
        let mut chat = Chat::new(100);
        chat.resize(Size {
            width: 640.,
            height: 760.,
        });
        chat.frame(Duration::ZERO);
        assert!(chat.deadline.is_some());
        chat.frame(Duration::from_secs(1));
        assert!(chat.deadline.is_some());
        let image = syna::render::cpu_frame(chat.extractor.scene(), 640, 760);
        let pixel = |x: usize, y: usize| &image.data_as_u8_slice()[(y * 640 + x) * 4..][..4];
        assert_ne!(pixel(75, 150), pixel(75, 240));
        let wide = chat.semantics().items[2].bounds.size.height;
        chat.resize(Size {
            width: 360.,
            height: 1000.,
        });
        chat.frame(Duration::from_secs(2));
        assert!(chat.semantics().items[2].bounds.size.height > wide);
        chat.ui.reduced_motion = true;
        chat.action(ListAction::Scroll(150.));
        chat.frame(Duration::from_secs(3));
        assert!(chat.deadline.is_none());
        let image = syna::render::cpu_frame(chat.extractor.scene(), 360, 1000);
        let pixel = |y: usize| &image.data_as_u8_slice()[(y * 360 + 200) * 4..][..4];
        assert_eq!(pixel(67), [11, 19, 32, 255]);
        assert_ne!(pixel(70), pixel(67));
        assert!(chat.frame(Duration::from_secs(4)).is_none());
    }
}

#[cfg(test)]
mod menu_tests {
    use {
        super::*,
        accesskit::{Action, Role},
        syna::commands::Status,
    };

    fn start() -> Chat {
        let mut chat = Chat::new(100_000);
        chat.ui.reduced_motion = true;
        chat.resize(Size {
            width: 640.,
            height: 760.,
        });
        chat.action(ListAction::Focus(true));
        chat.frame(Duration::ZERO);
        chat
    }

    fn press(chat: &mut Chat, key: NamedKey) {
        key_pressed(chat, &Key::Named(key), false, Modifiers::default());
    }

    #[test]
    fn overlay_paints_and_accepts_input_above_list_clip() {
        let mut chat = start();
        let original = chat.semantics();
        let before = syna::render::cpu_frame_scaled(chat.extractor.scene(), 960, 1140, 1.5);
        chat.context_at([220., 74.]);
        chat.frame(Duration::ZERO);
        let menu = chat.menu.unwrap();
        let bounds = chat.ui.layout.geometry(menu.root.0).unwrap().0;
        assert_eq!(bounds.y, 10.);
        assert_eq!(original.items, chat.semantics().items);
        let after = syna::render::cpu_frame_scaled(chat.extractor.scene(), 960, 1140, 1.5);
        let index = (45 * 960 + 360) * 4;
        assert_ne!(
            before.data_as_u8_slice()[index..index + 4],
            after.data_as_u8_slice()[index..index + 4]
        );
        for change in [
            PointerChange::Down(PointerButton::Primary),
            PointerChange::Up(PointerButton::Primary),
        ] {
            chat.menu_pointer([240., 30.], change, Duration::ZERO);
        }
        assert!(chat.menu.is_none());
        assert!(chat.semantics().items[0].name.ends_with("Saved"));
        chat.frame(Duration::ZERO);
        assert_eq!(chat.ui.input().focus(), Some(chat.list.root.0));
        let closed = syna::render::cpu_frame_scaled(chat.extractor.scene(), 960, 1140, 1.5);
        assert_eq!(
            before.data_as_u8_slice()[index..index + 4],
            closed.data_as_u8_slice()[index..index + 4]
        );
    }

    #[test]
    fn changing_language_keeps_menu_focus_commands_and_list_positions() {
        let mut chat = start();
        press(&mut chat, NamedKey::ContextMenu);
        chat.frame(Duration::ZERO);
        let menu = chat.menu.unwrap();
        for (caption, selection) in [
            ("Guardar", "Seleccionado"),
            ("சேமி", "தேர்ந்தெடுக்கப்பட்டது"),
            ("حفظ", "محددة"),
            ("שמירה", "נבחרה"),
            ("Save", "Selected"),
        ] {
            press(&mut chat, NamedKey::F5);
            chat.frame(Duration::ZERO);
            assert_eq!(chat.ui.input().focus(), Some(menu.buttons[0].0));
            assert_eq!(chat.ui.semantics(menu.buttons[0].0).unwrap().name, caption);
            let tree = accessibility::tree(&mut chat, 1.);
            assert!(tree.nodes.iter().any(|(_, node)| {
                node.role() == Role::MenuItem && node.label() == Some(caption)
            }));
            if cfg!(target_os = "macos") {
                assert!(
                    tree.nodes
                        .iter()
                        .any(|(_, node)| node.position_in_set() == Some(0)
                            && node.label().unwrap().contains(selection)),
                    "{selection}"
                );
            }
            assert_eq!(chat.run_command(chat::menu::ITEMS[1].0), Status::Disabled);
        }
    }

    #[test]
    fn menu_rechecks_disabled_commands_and_rejects_stale_accessibility_actions() {
        let mut chat = start();
        press(&mut chat, NamedKey::ContextMenu);
        chat.frame(Duration::ZERO);
        let menu = chat.menu.unwrap();
        let tree = accessibility::tree(&mut chat, 1.5);
        let entries = tree
            .nodes
            .iter()
            .filter(|(_, node)| node.role() == Role::MenuItem)
            .collect::<Vec<_>>();
        assert_eq!(entries.len(), 4);
        assert_eq!(tree.focus, entries[0].0);
        assert!(entries[1].1.is_disabled());
        press(&mut chat, NamedKey::ArrowDown);
        assert_eq!(chat.ui.input().focus(), Some(menu.buttons[2].0));
        press(&mut chat, NamedKey::Tab);
        assert_eq!(chat.ui.input().focus(), Some(menu.buttons[3].0));
        press(&mut chat, NamedKey::Tab);
        assert_eq!(chat.ui.input().focus(), Some(menu.buttons[0].0));
        let disabled = chat.ui.layout.geometry(menu.buttons[1].0).unwrap().0;
        for change in [
            PointerChange::Down(PointerButton::Primary),
            PointerChange::Up(PointerButton::Primary),
        ] {
            chat.menu_pointer([disabled.x + 5., disabled.y + 4.], change, Duration::ZERO);
        }
        accessibility::handle(&mut chat, entries[1].0, Action::Click);
        key_pressed(
            &mut chat,
            &Key::Character("s".into()),
            false,
            Modifiers {
                control: true,
                shift: true,
                ..Default::default()
            },
        );
        assert_eq!(chat.run_command(chat::menu::ITEMS[1].0), Status::Disabled);
        assert!(chat.menu.is_some());
        assert!(chat.semantics().items[0].name.ends_with("Unsaved"));
        press(&mut chat, NamedKey::Escape);
        assert_eq!(chat.ui.input().focus(), Some(chat.list.root.0));
        let second = tree
            .nodes
            .iter()
            .find(|(_, node)| node.position_in_set() == Some(1))
            .unwrap()
            .0;
        accessibility::handle(&mut chat, second, Action::ShowContextMenu);
        chat.frame(Duration::ZERO);
        accessibility::handle(&mut chat, entries[2].0, Action::Click);
        assert_eq!(chat.semantics().total, 100_000);
        press(&mut chat, NamedKey::Enter);
        assert!(chat.semantics().items[1].name.ends_with("Saved"));
        assert_eq!(chat.list.selected(), Some(0));
        chat.context_for(1);
        chat.frame(Duration::ZERO);
        let tree = accessibility::tree(&mut chat, 1.);
        accessibility::handle(&mut chat, tree.focus, Action::Click);
        assert!(chat.semantics().items[1].name.ends_with("Unsaved"));
        assert!(chat.menu.is_none());
    }

    #[test]
    fn outside_press_cannot_activate_a_row_and_focus_loss_cancels_capture() {
        let mut chat = start();
        chat.context_at([350., 120.]);
        chat.frame(Duration::ZERO);
        chat.menu_pointer(
            [30., 90.],
            PointerChange::Down(PointerButton::Primary),
            Duration::ZERO,
        );
        chat.pointer(30., 90., false);
        assert!(chat.menu.is_none());
        assert!(chat.semantics().items[0].name.ends_with("Unsaved"));
        key_pressed(
            &mut chat,
            &Key::Named(NamedKey::F10),
            false,
            Modifiers {
                shift: true,
                ..Default::default()
            },
        );
        chat.frame(Duration::ZERO);
        chat.menu_pointer(
            [80., 48.],
            PointerChange::Down(PointerButton::Primary),
            Duration::ZERO,
        );
        assert!(chat.ui.input().capture(0).is_some());
        chat.window_focus(false, Duration::ZERO);
        assert_eq!(chat.ui.input().focus(), None);
        chat.frame(Duration::ZERO);
        assert!(chat.ui.input().capture(0).is_none());
        assert!(chat.menu.is_none());
        assert!(!chat.semantics().focused);
    }

    #[test]
    fn anchored_menu_clamps_tracks_scroll_and_dies_with_owner() {
        let mut chat = start();
        let persistent_edges = chat.ui.world.binding_stats().edges - chat.row_binding_count();
        chat.context_at([639., 759.]);
        chat.frame(Duration::ZERO);
        let menu = chat.menu.unwrap();
        let bounds = chat.ui.layout.geometry(menu.root.0).unwrap().0;
        assert_eq!(bounds.x + bounds.size.width, 640.);
        assert_eq!(bounds.y + bounds.size.height, 760.);
        chat.resize(Size {
            width: 360.,
            height: 500.,
        });
        chat.frame(Duration::ZERO);
        assert!(chat.menu.is_none());
        assert!(!chat.ui.world.contains(menu.root.0));
        chat.context_at([350., 175.]);
        chat.frame(Duration::ZERO);
        let menu = chat.menu.unwrap();
        let bounds = chat.ui.layout.geometry(menu.root.0).unwrap().0;
        assert_eq!(bounds.x + bounds.size.width, 360.);
        chat.action(ListAction::Scroll(20.));
        chat.frame(Duration::ZERO);
        assert_eq!(
            chat.ui.layout.geometry(menu.root.0).unwrap().0.y,
            bounds.y - 20.
        );
        press(&mut chat, NamedKey::Delete);
        chat.frame(Duration::ZERO);
        assert_eq!(chat.list.selected(), Some(1));
        assert_eq!(chat.semantics().total, 99_999);
        let tree = accessibility::tree(&mut chat, 1.);
        let first = &tree
            .nodes
            .iter()
            .find(|(_, node)| node.position_in_set() == Some(0))
            .unwrap()
            .1;
        assert_eq!(first.position_in_set(), Some(0));
        if cfg!(target_os = "macos") {
            assert!(
                first
                    .label()
                    .unwrap()
                    .replace(['\u{2068}', '\u{2069}', ','], "")
                    .starts_with("Message 1 of 99999.")
            );
        }
        assert!(!chat.ui.world.contains(menu.root.0));
        assert!(chat.menu.is_none());
        assert_eq!(chat.ui.input().scope(), None);
        assert_eq!(
            chat.ui.world.binding_stats().edges,
            persistent_edges + chat.row_binding_count()
        );
        chat.context_for(1);
        chat.frame(Duration::ZERO);
        chat.action(ListAction::Scroll(10000.));
        chat.frame(Duration::ZERO);
        assert!(chat.menu.is_none());
        assert!(chat.semantics().focused);
    }
}

#[cfg(test)]
mod editing_tests;
