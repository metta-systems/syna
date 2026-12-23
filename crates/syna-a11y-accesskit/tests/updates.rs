use {
    accesskit_consumer::{NodeRef, Tree, TreeChangeHandler},
    core::time::Duration,
    std::sync::Arc,
    syna_a11y_accesskit::Bridge,
    syna_layout::{Rect, Size},
    syna_markdown_view::MarkdownView,
    syna_text::Text,
    syna_widgets::Ui,
};

struct Changes;

impl TreeChangeHandler for Changes {
    fn node_added(&mut self, _: &NodeRef) {}

    fn node_updated(&mut self, _: &NodeRef, _: &NodeRef) {}

    fn focus_moved(&mut self, _: Option<&NodeRef>, _: Option<&NodeRef>) {}

    fn node_removed(&mut self, _: &NodeRef) {}
}

#[test]
fn incremental_matches_full_after_recycling_resize_mode_and_composition() {
    check_document(25);
    check_document(125);
}

fn check_document(repetitions: usize) {
    let mut ui = Ui::default();
    ui.layout.set_text(
        Text::new([Arc::<[u8]>::from(dejavu::sans::regular())], 1024 * 1024).unwrap(),
        1.,
    );
    let root = ui.column();
    let mut view = MarkdownView::mount(
        &mut ui,
        root,
        "# Test\n\nBody text.\n\n".repeat(repetitions),
    );
    let button = root.button(&mut ui, "Edit");
    let mut bridge = Bridge::default();
    let mut consumer: Option<Tree> = None;
    for step in 0..8 {
        let size = Size {
            width: if step < 2 { 360. } else { 270. },
            height: 240.,
        };
        view.resize(&mut ui, size);
        match step {
            1 => view.scroll(460.),
            3 => view.set_editing(&mut ui, true),
            4 => view.preedit(&mut ui, "界".into(), Some((3, 3))),
            5 => view.commit_ime(&mut ui, "語"),
            6 => view.set_editing(&mut ui, false),
            _ => {}
        }
        view.update(&mut ui).unwrap();
        ui.update(
            Rect {
                size: Size {
                    height: 320.,
                    ..size
                },
                ..Default::default()
            },
            Duration::ZERO,
        )
        .unwrap();
        assert!(view.focus(&mut ui));
        let provider = view.accessibility_update(&ui, &bridge.window);
        if repetitions == 125 && !view.editing() {
            assert!(provider.nodes.len() < 60);
        }
        if step == 1 {
            assert!(provider.nodes.len() < 50);
        }
        ui.accessibility(&mut bridge.window, "Test", [provider]);
        let scale = if step < 2 { 1. } else { 1.5 };
        let delta = bridge.update(scale);
        if step == 7 {
            assert!(delta.nodes.is_empty());
        }
        if let Some(tree) = &mut consumer {
            tree.update_and_process_changes(delta, &mut Changes);
        } else {
            consumer = Some(Tree::new(delta, true));
        }
        let state = consumer.as_ref().unwrap().state();
        // The inspector must still see offscreen runs after scroll, scale
        // changes, editing and IME. Compare with the live incremental consumer.
        let snapshot = bridge.snapshot();
        let logical = bridge
            .window
            .nodes
            .values()
            .filter_map(|node| node.lines.as_ref())
            .map(|lines| lines.count())
            .sum::<usize>();
        assert_eq!(snapshot.nodes.len(), bridge.window.nodes.len() + logical);
        assert!(snapshot.nodes.iter().any(|(_, node)| {
            node.role() == accesskit::Role::TextRun && node.bounds().is_none()
        }));
        for (id, node) in snapshot.nodes {
            assert_eq!(
                state
                    .node_by_tree_local_id(id, accesskit::TreeId::ROOT)
                    .unwrap()
                    .data(),
                &node
            );
        }
        let mut fresh = syna_a11y::Window::default();
        ui.accessibility(&mut fresh, "Test", [view.accessibility(&ui)]);
        fn check_nodes(
            left: &syna_a11y::Window,
            right: &syna_a11y::Window,
            first: syna_a11y::NodeId,
            second: syna_a11y::NodeId,
        ) {
            let mut a = left.nodes[&first].clone();
            let mut b = right.nodes[&second].clone();
            assert_eq!(a.children.len(), b.children.len());
            for (one, two) in a.children.drain(..).zip(b.children.drain(..)) {
                check_nodes(left, right, one, two);
            }
            if let (Some(one), Some(two)) = (&mut a.selection, &mut b.selection) {
                one.anchor.node = two.anchor.node;
                one.focus.node = two.focus.node;
            }
            match (a.lines.take(), b.lines.take()) {
                (Some(left), Some(right)) => {
                    assert_eq!(left.source(), right.source());
                    assert_eq!(left.count(), right.count());
                    for index in 0..left.count() {
                        assert_eq!(left.line(index), right.line(index));
                        assert_eq!(left.bounds(index), right.bounds(index));
                    }
                }
                (None, None) => {}
                _ => panic!("mismatched text providers"),
            }
            assert_eq!(a, b);
        }
        check_nodes(&bridge.window, &fresh, syna_a11y::ROOT, syna_a11y::ROOT);
        bridge.reset();
        let full = bridge.update(scale);
        assert_eq!(state.focus().map(|node| node.locate().0), Some(full.focus));
        for (id, node) in full.nodes {
            assert_eq!(
                state
                    .node_by_tree_local_id(id, accesskit::TreeId::ROOT)
                    .unwrap()
                    .data(),
                &node
            );
        }
    }
    let changes = bridge.geometry([(button.0, Rect::default())]);
    assert_eq!(changes.nodes.len(), 1);
    assert_eq!(changes.nodes[0].1.role(), accesskit::Role::Button);
    assert!(changes.tree.is_none());
}

#[test]
fn recycled_virtual_rows_keep_totals_and_retire_old_requests() {
    use syna_widgets::list::{KeyedList, ListAction};
    let mut ui = Ui::default();
    let mut list = KeyedList::new(&mut ui);
    let size = Size {
        width: 200.,
        height: 60.,
    };
    list.replace((0..100_000).map(|key| (key, 20.)));
    list.resize(size, |_| 20.);
    list.apply(ListAction::Focus(true));
    let mut bridge = Bridge::default();
    let mut consumer: Option<Tree> = None;
    let mut old = None;
    for action in [ListAction::First, ListAction::Last, ListAction::First] {
        list.apply(action);
        list.reconcile(&mut ui, |ui, _| ui.column());
        ui.update(
            Rect {
                size,
                ..Default::default()
            },
            Duration::ZERO,
        )
        .unwrap();
        let state = list.semantics(|key| format!("Entry {key}"));
        let tree = list.accessibility(&ui, state, "Entries", "Entry", "entries", None);
        ui.accessibility(&mut bridge.window, "List", [tree]);
        let delta = bridge.update(1.);
        if let Some(tree) = &mut consumer {
            tree.update_and_process_changes(delta, &mut Changes);
        } else {
            consumer = Some(Tree::new(delta, true));
        }
        let state = consumer.as_ref().unwrap().state();
        let full = bridge.snapshot();
        assert_eq!(state.focus().map(|node| node.locate().0), Some(full.focus));
        for (id, node) in full.nodes {
            assert_eq!(
                state
                    .node_by_tree_local_id(id, accesskit::TreeId::ROOT)
                    .unwrap()
                    .data(),
                &node
            );
        }
        let current = state.focus().unwrap();
        assert_eq!(current.data().size_of_set(), Some(100_000));
        assert_eq!(
            current.data().position_in_set(),
            Some(if action == ListAction::Last {
                99_999
            } else {
                0
            })
        );
        if let Some(previous) = old {
            assert!(
                bridge
                    .request(&ui.world, previous, accesskit::Action::Click, None)
                    .is_none()
            );
        } else {
            old = Some(current.locate().0);
        }
    }
}

#[test]
fn transport_splits_oversized_clusters_but_rejects_partial_selection() {
    use {
        accesskit::{Action, ActionData, TextPosition, TextSelection},
        syna_a11y::{Node, NodeId, Role, Subtree},
    };
    let mut world = syna_core::World::new();
    let owner = world.spawn();
    let mut bridge = Bridge::default();
    let text = format!("a{}👩‍💻", "\u{301}".repeat(130));
    let mut editor = Node::new(Role::MultilineTextInput);
    editor.add_action(syna_a11y::Action::SetTextSelection);
    editor.push_child(NodeId(1));
    let position = syna_a11y::TextPosition {
        node: NodeId(1),
        character_index: 1,
    };
    editor.selection = Some(syna_a11y::TextSelection {
        anchor: position,
        focus: position,
    });
    bridge.window.compose(
        "Editor",
        [Subtree {
            revision: None,
            owner,
            root: NodeId(0),
            focus: Some(NodeId(0)),
            nodes: vec![(NodeId(0), editor), (NodeId(1), Node::text_run(&text))],
        }],
    );
    let tree = Tree::new(bridge.update(1.), true);
    let field = tree.state().focus().unwrap();
    let selection = field.data().text_selection().unwrap();
    assert_eq!(
        field
            .text_selection_focus()
            .unwrap()
            .to_global_utf16_index(),
        131
    );
    let request = |focus| {
        bridge.request(
            &world,
            field.locate().0,
            Action::SetTextSelection,
            Some(ActionData::SetTextSelection(TextSelection {
                anchor: selection.anchor,
                focus,
            })),
        )
    };
    assert!(
        request(TextPosition {
            character_index: 1,
            ..selection.focus
        })
        .is_none()
    );
    let Some(syna_a11y::ActionData::SetTextSelection(result)) =
        request(selection.focus).unwrap().data
    else {
        panic!()
    };
    assert_eq!(result.focus, position);
}

#[test]
fn lazy_editor_streams_lines_and_rejects_retired_selection_targets() {
    use {
        accesskit::{Action, ActionData, TextPosition, TextSelection},
        syna_a11y::{LazyLines, Node, NodeId, Role, Subtree},
    };
    let mut world = syna_core::World::new();
    let owner = world.spawn();
    let mut bridge = Bridge::default();
    let compose = |bridge: &mut Bridge, text: &str| {
        let mut editor = Node::new(Role::MultilineTextInput);
        editor.add_action(syna_a11y::Action::SetTextSelection);
        editor.lines = Some(Box::new(LazyLines::new(text.into(), NodeId(10))));
        bridge.window.compose(
            "Editor",
            [Subtree {
                owner,
                revision: None,
                root: NodeId(0),
                focus: Some(NodeId(0)),
                nodes: vec![(NodeId(0), editor)],
            }],
        );
        bridge.update(1.)
    };
    let initial = compose(&mut bridge, "first\n\n👩‍💻 word\n");
    assert_eq!(bridge.window.nodes.len(), 2);
    let mut tree = Tree::new(initial, true);
    let field = tree.state().focus().unwrap();
    let target = field.locate().0;
    let remote = field.data().children()[2];
    let request = |bridge: &Bridge| {
        let anchor = TextPosition {
            node: remote,
            character_index: 0,
        };
        bridge.request(
            &world,
            target,
            Action::SetTextSelection,
            Some(ActionData::SetTextSelection(TextSelection {
                anchor,
                focus: TextPosition {
                    character_index: 1,
                    ..anchor
                },
            })),
        )
    };
    let Some(syna_a11y::ActionData::SetTextSelection(selection)) = request(&bridge).unwrap().data
    else {
        panic!()
    };
    assert_eq!(selection.focus.node, NodeId(12));
    let delta = compose(&mut bridge, "first\n\n👩‍💻 change\n");
    assert_eq!(
        delta
            .nodes
            .iter()
            .filter(|(_, node)| node.role() == accesskit::Role::TextRun)
            .count(),
        1
    );
    tree.update_and_process_changes(delta, &mut Changes);
    assert_eq!(
        tree.state().focus().unwrap().document_range().text(),
        "first\n\n👩‍💻 change\n"
    );
    assert!(
        compose(&mut bridge, "first\n\n👩‍💻 change\n")
            .nodes
            .is_empty()
    );
    let split = compose(&mut bridge, "fi\nrst\n\n👩‍💻 change\n");
    assert_eq!(
        split
            .nodes
            .iter()
            .filter(|(_, node)| node.role() == accesskit::Role::TextRun)
            .count(),
        2
    );
    tree.update_and_process_changes(split, &mut Changes);
    assert_eq!(tree.state().focus().unwrap().data().children()[3], remote);
    let Some(syna_a11y::ActionData::SetTextSelection(selection)) = request(&bridge).unwrap().data
    else {
        panic!()
    };
    assert_eq!(selection.focus.node, NodeId(13));
    let join = compose(&mut bridge, "first\n\n👩‍💻 change\n");
    assert_eq!(
        join.nodes
            .iter()
            .filter(|(_, node)| node.role() == accesskit::Role::TextRun)
            .count(),
        1
    );
    tree.update_and_process_changes(join, &mut Changes);
    assert_eq!(tree.state().focus().unwrap().data().children()[2], remote);
    let replacement = compose(&mut bridge, "only one");
    tree.update_and_process_changes(replacement, &mut Changes);
    assert!(request(&bridge).is_none());
    assert_eq!(
        tree.state().focus().unwrap().document_range().text(),
        "only one"
    );
}
