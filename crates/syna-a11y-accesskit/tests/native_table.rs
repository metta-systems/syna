//! Exercise the selectors VoiceOver queries, beyond the AccessKit consumer tree.
#[cfg(not(target_os = "macos"))]
fn main() {}

#[cfg(target_os = "macos")]
fn main() {
    use {
        accesskit::{ActionHandler, ActionRequest, ActivationHandler, TreeUpdate},
        objc2::{MainThreadMarker, msg_send, rc::Retained, runtime::Bool, sel},
        objc2_app_kit::NSView,
        objc2_foundation::NSRange,
    };

    struct Fixture;
    impl ActionHandler for Fixture {
        fn do_action(&mut self, _: ActionRequest) {}
    }

    impl ActivationHandler for Fixture {
        fn request_initial_tree(&mut self) -> Option<TreeUpdate> {
            use syna_a11y::{Node, NodeId, Role, Subtree};
            let mut bridge = syna_a11y_accesskit::Bridge::default();
            let mut world = syna_core::World::new();
            let mut table = Node::new(Role::Table);
            let mut nodes = vec![];
            for index in 0..4 {
                let row_id = NodeId(10 + index);
                let cell_id = NodeId(20 + index);
                let label_id = NodeId(30 + index);
                let mut row = Node::new(Role::Row);
                row.row_index = Some(index as usize);
                let mut cell = Node::new(Role::Cell);
                cell.row_index = Some(index as usize);
                cell.column_index = Some(2);
                cell.column_span = Some(2);
                cell.set_value("Vega");
                let mut label = Node::new(Role::Label);
                label.set_value("Vega");
                table.push_child(row_id);
                row.push_child(cell_id);
                cell.push_child(label_id);
                nodes.extend([(row_id, row), (cell_id, cell), (label_id, label)]);
            }
            nodes.push((NodeId(1), table));
            bridge.window.compose(
                "Table",
                [Subtree {
                    revision: None,
                    owner: world.spawn(),
                    root: NodeId(1),
                    nodes,
                    focus: Some(NodeId(23)),
                }],
            );
            Some(bridge.update(1.))
        }
    }

    let marker = MainThreadMarker::new().unwrap();
    controls(marker);
    assert_ne!(
        syna_a11y_accesskit::system_preferences().screen_reader,
        syna_a11y::ScreenReader::Unknown
    );
    // SAFETY: the view outlives the adapter on the main thread. The adapter
    // returns an NSAccessibilityElement and AppKit declares both ranges as NSRange.
    unsafe {
        let view = NSView::new(marker);
        let mut adapter =
            accesskit_macos::Adapter::new(Retained::as_ptr(&view).cast_mut().cast(), true, Fixture);
        let cell = adapter.focus(&mut Fixture).cast::<AnyObject>();
        assert!(!cell.is_null());
        use objc2::runtime::AnyObject;
        let parent: *mut AnyObject = msg_send![cell, accessibilityParent];
        let table: *mut AnyObject = msg_send![parent, accessibilityParent];
        let rows: *mut AnyObject = msg_send![table, accessibilityRows];
        let count: usize = msg_send![rows, count];
        assert_eq!(count, 4);
        for index in 0..count {
            let item: *mut AnyObject = msg_send![rows, objectAtIndex: index];
            let allowed: Bool =
                msg_send![item, isAccessibilitySelectorAllowed: sel!(accessibilityIndex)];
            assert!(allowed.as_bool());
            let position: isize = msg_send![item, accessibilityIndex];
            assert_eq!(position, index as isize);
        }
        let allowed: Bool =
            msg_send![cell, isAccessibilitySelectorAllowed: sel!(accessibilityIndex)];
        assert!(!allowed.as_bool());
        for column in [-1isize, 1, 2, 3, 4] {
            let found: *mut AnyObject =
                msg_send![table, accessibilityCellForColumn: column, row: 3isize];
            if (2..4).contains(&column) {
                assert_eq!(found, cell);
            } else {
                assert!(found.is_null());
            }
        }
        let duplicate: *mut AnyObject = msg_send![cell, accessibilityValue];
        assert!(duplicate.is_null());
        let children: *mut AnyObject = msg_send![cell, accessibilityChildren];
        let count: usize = msg_send![children, count];
        assert_eq!(count, 1);
        let label: *mut AnyObject = msg_send![children, firstObject];
        let title: *mut AnyObject = msg_send![cell, accessibilityTitleUIElement];
        assert_eq!(title, label);
        let value: *mut AnyObject = msg_send![label, accessibilityValue];
        let length: usize = msg_send![value, length];
        assert_eq!(length, 4);
        for selector in [
            sel!(accessibilityRowIndexRange),
            sel!(accessibilityColumnIndexRange),
        ] {
            let allowed: Bool = msg_send![cell, isAccessibilitySelectorAllowed: selector];
            assert!(allowed.as_bool(), "{selector:?} unavailable");
        }
        let row: NSRange = msg_send![cell, accessibilityRowIndexRange];
        let column: NSRange = msg_send![cell, accessibilityColumnIndexRange];
        assert_eq!((row.location, row.length), (3, 1));
        assert_eq!((column.location, column.length), (2, 2));
    }
}

#[cfg(target_os = "macos")]
fn controls(marker: objc2::MainThreadMarker) {
    use {
        accesskit::{Action, ActionHandler, ActionRequest, ActivationHandler, TreeUpdate},
        core::time::Duration,
        objc2::{
            msg_send,
            rc::Retained,
            runtime::{AnyObject, Bool},
            sel,
        },
        objc2_app_kit::NSView,
        objc2_foundation::NSString,
        std::sync::mpsc,
        syna_widgets::{Ui, form::Selection},
    };

    struct Initial(Option<TreeUpdate>);
    impl ActivationHandler for Initial {
        fn request_initial_tree(&mut self) -> Option<TreeUpdate> {
            self.0.take()
        }
    }
    struct Capture(mpsc::Sender<ActionRequest>);
    impl ActionHandler for Capture {
        fn do_action(&mut self, request: ActionRequest) {
            let _ = self.0.send(request);
        }
    }

    use accesskit::{ActionData, Node, NodeId, Role, TreeId, TreeInfo};
    for role in [Role::TextInput, Role::MultilineTextInput] {
        for writable in [false, true] {
            let mut field = Node::new(role);
            field.add_action(Action::ReplaceSelectedText);
            if !writable {
                field.set_read_only();
            }
            field.push_child(NodeId(1));
            let mut run = Node::new(Role::TextRun);
            run.set_value("a");
            run.set_character_lengths([1]);
            let mut initial = Initial(Some(TreeUpdate {
                tree_id: TreeId::ROOT,
                tree: Some(TreeInfo::new(NodeId(0))),
                nodes: vec![(NodeId(0), field), (NodeId(1), run)],
                focus: NodeId(0),
            }));
            let (sender, receiver) = mpsc::channel();
            let sample = "אב 🦀 e\u{301}";
            // SAFETY: The view outlives the adapter and the setter takes NSString.
            unsafe {
                let view = NSView::new(marker);
                let mut adapter = accesskit_macos::Adapter::new(
                    Retained::as_ptr(&view).cast_mut().cast(),
                    true,
                    Capture(sender),
                );
                let node = adapter.focus(&mut initial).cast::<AnyObject>();
                assert!(!node.is_null());
                let allowed: Bool = msg_send![node, isAccessibilitySelectorAllowed: sel!(setAccessibilitySelectedText:)];
                assert_eq!(allowed.as_bool(), writable);
                let text = NSString::from_str(sample);
                let _: () = msg_send![node, setAccessibilitySelectedText: &*text];
            }
            if writable {
                let request = receiver.try_recv().unwrap();
                assert_eq!(request.target_node, NodeId(0));
                assert_eq!(request.action, Action::ReplaceSelectedText);
                assert_eq!(request.data, Some(ActionData::Value(sample.into())));
            }
            assert!(receiver.try_recv().is_err());
        }
    }

    for (kind, role) in [
        (Selection::CheckBox, "AXCheckBox"),
        (Selection::Radio, "AXRadioButton"),
        (Selection::Tab, "AXRadioButton"),
    ] {
        for selected in [false, true] {
            let mut ui = Ui::default();
            let parent = ui.column();
            let choice = kind.button(&mut ui, parent, "Choice", selected);
            let bounds = syna_layout::Rect {
                size: syna_layout::Size {
                    width: 240.,
                    height: 80.,
                },
                ..Default::default()
            };
            ui.update(bounds, Duration::ZERO).unwrap();
            ui.change_focus(|input, world| assert!(input.focus_entity(world, choice.0)));
            ui.update(bounds, Duration::ZERO).unwrap();
            let mut bridge = syna_a11y_accesskit::Bridge::default();
            ui.accessibility(&mut bridge.window, "Test", []);
            let mut initial = Initial(Some(bridge.update(1.)));
            let (sender, receiver) = mpsc::channel();
            // SAFETY: The NSView outlives its main-thread adapter. The focused
            // element exposes AppKit string, NSNumber and BOOL selectors.
            unsafe {
                let view = NSView::new(marker);
                let mut adapter = accesskit_macos::Adapter::new(
                    Retained::as_ptr(&view).cast_mut().cast(),
                    true,
                    Capture(sender),
                );
                let node = adapter.focus(&mut initial).cast::<AnyObject>();
                assert!(!node.is_null());
                let actual: Retained<NSString> = msg_send![node, accessibilityRole];
                assert_eq!(actual.to_string(), role);
                if kind == Selection::Tab {
                    let subrole: Retained<NSString> = msg_send![node, accessibilitySubrole];
                    assert_eq!(subrole.to_string(), "AXTabButton");
                }
                let value: *mut AnyObject = msg_send![node, accessibilityValue];
                assert!(!value.is_null());
                let checked: Bool = msg_send![value, boolValue];
                assert_eq!(checked.as_bool(), selected);
                let pressed: Bool = msg_send![node, accessibilityPerformPress];
                assert!(pressed.as_bool());
            }
            let request = receiver.try_recv().unwrap();
            assert_eq!(request.action, Action::Click);
            let action = bridge
                .request(&ui.world, request.target_node, request.action, request.data)
                .unwrap();
            assert_eq!(
                ui.accessible_action(&action),
                Some(syna_widgets::Action::Activate(choice))
            );
        }
    }
}
