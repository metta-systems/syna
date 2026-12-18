//! Exercise the selectors VoiceOver queries, beyond the AccessKit consumer tree.
#[cfg(not(target_os = "macos"))]
fn main() {}

#[cfg(target_os = "macos")]
fn main() {
    use accesskit::{
        ActionHandler, ActionRequest, ActivationHandler, Node, NodeId, Role, Tree, TreeUpdate,
    };
    use objc2::{msg_send, rc::Id, runtime::Bool, sel};
    use objc2_app_kit::NSView;
    use objc2_foundation::{MainThreadMarker, NSRange};

    struct Fixture;
    impl ActionHandler for Fixture {
        fn do_action(&mut self, _: ActionRequest) {}
    }
    impl ActivationHandler for Fixture {
        fn request_initial_tree(&mut self) -> Option<TreeUpdate> {
            let mut row = Node::new(Role::TreeItem);
            let mut cell = Node::new(Role::Cell);
            cell.set_row_index(3);
            cell.set_column_index(2);
            cell.set_column_span(2);
            row.push_child(NodeId(1));
            Some(TreeUpdate {
                nodes: vec![(NodeId(0), row), (NodeId(1), cell)],
                tree: Some(Tree::new(NodeId(0))),
                focus: NodeId(1),
            })
        }
    }

    let marker = MainThreadMarker::new().unwrap();
    // SAFETY: the view outlives the adapter on the main thread. The adapter
    // returns an NSAccessibilityElement and AppKit declares both ranges as NSRange.
    unsafe {
        let view = NSView::new(marker);
        let mut adapter =
            accesskit_macos::Adapter::new(Id::as_ptr(&view).cast_mut().cast(), true, Fixture);
        let cell = adapter.focus(&mut Fixture);
        assert!(!cell.is_null());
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
