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
        let children: *mut AnyObject = msg_send![cell, accessibilityChildren];
        let count: usize = msg_send![children, count];
        assert_eq!(count, 1);
        let label: *mut AnyObject = msg_send![children, firstObject];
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
