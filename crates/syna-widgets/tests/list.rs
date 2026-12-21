use {
    core::time::Duration,
    syna_core::{Rect, Size, TextStyle},
    syna_widgets::{
        Ui,
        list::{KeyedList, ListAction::*},
    },
};

#[test]
fn keyed_subtrees_follow_reorder_and_release_bindings_and_pointer_capture() {
    let mut ui = Ui::default();
    let mut list = KeyedList::new(&mut ui);
    let color = ui.world.signal(1u32);
    let size = Size {
        width: 200.,
        height: 40.,
    };
    let reconcile = |list: &mut KeyedList, ui: &mut Ui| {
        list.reconcile(ui, |ui, key| {
            let row = ui.column();
            let label = row.label(ui, key.to_string());
            ui.world
                .bind(label.0, TextStyle::COLOR, move |context| {
                    context.read(color)
                })
                .unwrap();
            row
        });
        ui.update(
            Rect {
                size,
                ..Default::default()
            },
            Duration::ZERO,
        )
        .unwrap();
        let mounted = list.rows().collect::<Vec<_>>();
        assert_eq!(mounted.len(), ui.world.binding_stats().edges);
        assert!(
            ui.world
                .children(list.root.0)
                .eq(mounted.iter().map(|(_, entity)| *entity))
        );
        for (item, (_, entity)) in list
            .semantics(|key| key.to_string())
            .items
            .iter()
            .zip(&mounted)
        {
            assert_eq!(ui.layout.geometry(*entity).unwrap().1, item.bounds);
        }
        mounted
    };
    list.resize(size, |_| unreachable!());
    list.replace([(7, 25.), (8, 15.), (9, 30.), (10, 55.)]);
    let first = reconcile(&mut list, &mut ui);
    assert_eq!(first.len(), 2);
    list.apply(Scroll(8.5));
    let shifted = reconcile(&mut list, &mut ui);
    assert_eq!(shifted.len(), 3);
    assert_eq!(&shifted[..2], &first);
    list.apply(Select(8));
    list.replace([(7, 25.), (9, 30.), (8, 15.), (10, 55.)]);
    let reordered = reconcile(&mut list, &mut ui);
    assert_eq!(reordered, vec![first[0], shifted[2]]);
    assert_eq!(list.selected(), Some(8));
    assert!(!ui.world.contains(first[1].1));
    list.pointer([3., 3.], true);
    list.apply(Last);
    let last = reconcile(&mut list, &mut ui);
    assert_eq!(last.len(), 1);
    assert_eq!(list.pointer([3., 3.], false), None);
    list.apply(First);
    reconcile(&mut list, &mut ui);
    assert_ne!(list.rows().next().unwrap(), first[0]);
    list.replace([(9, 17.)]);
    reconcile(&mut list, &mut ui);
    assert_eq!(list.apply(Activate(7)), None);
    assert_eq!(list.selected(), Some(9));
    list.replace([]);
    assert!(reconcile(&mut list, &mut ui).is_empty());
    assert_eq!(list.apply(ActivateSelection), None);
    ui.world.set_signal(color, 3).unwrap();
    ui.world.commit().unwrap();
    assert_eq!(ui.world.binding_stats().evaluations, 0);
}

#[test]
fn offscreen_navigation_preserves_selection_on_scroll_and_restores_focus() {
    let mut ui = Ui::default();
    let mut list = KeyedList::new(&mut ui);
    let size = Size {
        width: 200.,
        height: 40.,
    };
    list.resize(size, |_| unreachable!());
    list.replace((0..100_000).map(|key| (key, 20.)));
    for (action, expected) in [
        (Next, 1),
        (PageDown, 3),
        (PageUp, 1),
        (Previous, 0),
        (Last, 99999),
        (First, 0),
    ] {
        list.apply(action);
        assert_eq!(list.selected(), Some(expected));
    }
    list.apply(Reveal(99999));
    assert_eq!(list.selected(), Some(0));
    assert_eq!(list.apply(Activate(99999)), Some(99999));
    list.apply(Scroll(-300.));
    list.apply(Focus(false));
    assert!(!list.semantics(|_| String::new()).focused);
    list.apply(Focus(true));
    assert_eq!(list.selected(), Some(99999));
    list.apply(Last);
    list.resize(
        Size {
            width: 150.,
            height: 60.,
        },
        |_| 30.,
    );
    let state = list.semantics(|_| String::new());
    assert_eq!(state.items.len(), 2);
    assert_eq!(state.items[1].key, 99999);
    assert!(state.focused);
}

#[test]
fn lazy_width_revisions_bound_work_and_converge_without_moving_the_anchor() {
    use syna_widgets::list::ListAnchor;
    let mut ui = Ui::default();
    let mut list = KeyedList::new(&mut ui);
    let mut size = Size {
        width: 640.,
        height: 100.,
    };
    list.resize(size, |_| unreachable!());
    list.replace((0..1000).map(|key| (key, 20.)));
    list.apply(Scroll(10007.));
    let height = |key: u64| 10. + (key % 5) as f32;
    let mut visits = vec![0; 1000];
    let mut measure = |key: u64| {
        visits[key as usize] += 1;
        height(key)
    };
    size.width = 320.;
    list.resize_window(size, ListAnchor::Leading);
    list.measure_window(2, &mut measure);
    assert_eq!(list.row_top(500), Some(-7.));
    assert_eq!(list.key_at([0., 3.]), Some(501));
    assert_eq!(
        list.refine(Duration::ZERO, 8, &mut measure),
        Some(Duration::from_millis(80))
    );
    assert!(visits.iter().sum::<usize>() <= 14);
    size.height = 80.;
    list.resize_window(size, ListAnchor::Leading);
    list.measure_window(2, |_| {
        panic!("height-only shrink remeasured an existing row")
    });
    assert_eq!(
        list.refine(Duration::from_millis(40), 8, |_| unreachable!()),
        Some(Duration::from_millis(120))
    );
    for step in 0..125 {
        let mut count = 0;
        list.refine(Duration::from_millis(120 + step * 10), 8, |key| {
            count += 1;
            visits[key as usize] += 1;
            height(key)
        });
        assert!(count <= 8);
        assert_eq!(list.row_top(500), Some(-7.));
    }
    assert!(visits.iter().all(|count| *count == 1));
    assert!(!list.pending_measurements());
    let mut exact = KeyedList::new(&mut ui);
    exact.resize(size, |_| unreachable!());
    exact.replace((0..1000).map(|key| (key, height(key))));
    exact.apply(Scroll(6007.));
    assert_eq!(
        list.semantics(|_| String::new()),
        exact.semantics(|_| String::new())
    );
}

#[test]
fn trailing_affinity_point_and_new_width_supersede_old_estimates() {
    use syna_widgets::list::ListAnchor;
    let mut ui = Ui::default();
    let mut list = KeyedList::new(&mut ui);
    let mut size = Size {
        width: 640.,
        height: 100.,
    };
    list.resize(size, |_| unreachable!());
    list.replace((0..1000).map(|key| (key, 20.)));
    list.apply(Last);
    size.width = 350.;
    list.resize_window(size, ListAnchor::FollowEnd);
    list.measure_window(2, |_| 35.);
    assert_eq!(list.key_at([0., 99.]), Some(999));
    list.apply(Scroll(-250.));
    let key = list.key_at([0., 0.]).unwrap();
    size.width = 300.;
    list.resize_window(size, ListAnchor::FollowEnd);
    list.measure_window(2, |_| 40.);
    assert_eq!(list.key_at([0., 0.]), Some(key));
    list.apply(Reveal(42));
    list.measure_window(2, |_| 40.);
    list.resize_window(
        size,
        ListAnchor::Point {
            key: 42,
            local_y: 22.,
            viewport_y: 4.,
        },
    );
    assert_eq!(list.row_top(42), Some(-18.));
    list.set_height(0, 160.);
    assert_eq!(list.row_top(42), Some(-18.));
    list.remove(1);
    assert_eq!(list.row_top(42), Some(-18.));
}
