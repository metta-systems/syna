use {
    core::{cell::Cell, time::Duration},
    std::rc::Rc,
    syna::{
        Align, Command, FlexItem, Insets, Rect, Size, Ui, edit::Edit, host::MemoryClipboard, tr,
    },
    syna_flutters::{column, *},
};

fn setup() -> (Ui, Tree) {
    let mut ui = Ui::default();
    ui.layout.set_text(
        syna::text::Text::new([dejavu::sans::regular().into()], 1024 * 1024).unwrap(),
        1.,
    );
    let tree = Tree::new(ui.column());
    (ui, tree)
}

fn update(tree: &mut Tree, ui: &mut Ui, width: f32) {
    let bounds = Rect {
        size: Size {
            width,
            height: 400.,
        },
        ..Default::default()
    };
    tree.services()
        .update_frame(
            ui,
            bounds,
            syna::animation::Frame::new(Duration::ZERO, false),
        )
        .unwrap();
}

struct Counter(Rc<Cell<usize>>);

struct Count {
    count: usize,
    disposed: Rc<Cell<usize>>,
}

impl StatefulWidget for Counter {
    type State = Count;

    fn create_state(&self) -> Count {
        Count {
            count: 0,
            disposed: self.0.clone(),
        }
    }
}

impl State<Counter> for Count {
    fn build(&mut self, _: &Counter, _: &BuildContext) -> Widget {
        Button::new(self.count.to_string())
            .on_tap(|context| context.set_state::<Counter>(|state| state.count += 1))
    }

    fn dispose(&mut self) {
        self.disposed.set(self.disposed.get() + 1)
    }
}

#[test]
fn reorder_retains_field_and_state_then_replacement_disposes_once() {
    let (mut ui, mut tree) = setup();
    let disposed = Rc::new(Cell::new(0));
    let field = || {
        TextField::new(tr!("Notes"), "seed")
            .on_changed(|_, _| {})
            .key("field")
            .flex(FlexItem::fixed(42.))
    };
    let counter = || Widget::stateful(Counter(disposed.clone())).key("counter");
    tree.rebuild(&mut ui, column![field(), counter()]);
    update(&mut tree, &mut ui, 420.);
    let owner = tree.entity("field").unwrap();
    let button = tree.entity("counter").unwrap();
    let live = tree.stats().entities;
    assert!(tree.activate(&mut ui, button));
    assert!(tree.services().focus(&mut ui, owner));
    let mut clipboard = MemoryClipboard::default();
    tree.services()
        .dispatch(&mut ui, owner, Command::<Edit>::SelectAll, &mut clipboard);
    let selection = tree.field("field").unwrap().editor().selection();
    assert_ne!(selection.0, selection.1);
    for index in 0..20 {
        tree.rebuild(
            &mut ui,
            if index % 2 == 0 {
                column![counter(), field()]
            } else {
                column![field(), counter()]
            },
        );
        update(&mut tree, &mut ui, 420.);
        assert_eq!(tree.stats().entities, live);
        assert_eq!(tree.stats().descriptions, 4);
        assert_eq!(ui.input().focus(), Some(owner));
        assert_eq!(tree.field("field").unwrap().editor().selection(), selection);
        assert_eq!(ui.semantics(button).unwrap().name, "1");
    }
    tree.rebuild(
        &mut ui,
        column![Widget::from(Text::new("Label")).key("counter")],
    );
    update(&mut tree, &mut ui, 420.);
    assert_eq!(disposed.get(), 1);
    assert!(!tree.activate(&mut ui, button));
    assert!(!ui.world.contains(owner));
    assert_eq!(ui.input().focus(), None);
    tree.unmount(&mut ui);
    assert_eq!(disposed.get(), 1);
    assert_eq!(ui.world.traversal().preorder().len(), 1);
}

#[cfg(feature = "riverpod")]
#[test]
fn watched_subtree_releases_graph_edges() {
    use riverpod::{ProviderRef, provider};
    #[provider]
    fn count(_reference: &ProviderRef) -> usize {
        0
    }

    struct Badge;
    impl ConsumerWidget for Badge {
        fn build(&self, _: &BuildContext, reference: &ProviderRef) -> Widget {
            Text::new(reference.watch(count()).to_string()).into()
        }
    }
    let (mut ui, mut tree) = setup();
    let baseline = ui.world.binding_stats();
    tree.rebuild(&mut ui, Text::new("plain"));
    update(&mut tree, &mut ui, 320.);
    let label_edges = ui.world.binding_stats().edges;
    for index in 1..=16 {
        tree.rebuild(&mut ui, Widget::consumer(Badge));
        update(&mut tree, &mut ui, 320.);
        assert_eq!(tree.stats().subscriptions, 1);
        assert_eq!(ui.world.binding_stats().edges, label_edges + 1);
        tree.providers()
            .override_with(&mut ui.world, count(), index);
        ui.world.commit().unwrap();
        assert!(tree.changed(&ui.world));
    }
    tree.rebuild(&mut ui, Text::new("done"));
    update(&mut tree, &mut ui, 320.);
    assert_eq!(ui.world.binding_stats().edges, label_edges);
    tree.unmount(&mut ui);
    assert_eq!(ui.world.binding_stats().nodes, baseline.nodes);
}

#[test]
fn wrapping_card_matches_plain_ecs_at_two_scales() {
    let summary = "Private browsing with tracking protection and synchronized bookmarks.";
    for size in [16., 24.] {
        let (mut ui, mut tree) = setup();
        let card = row![
            Expanded::new(column![Widget::from(Text::new(summary)).key("summary")]),
            Text::new("Open")
        ]
        .align(Align::Center)
        .gap(12.)
        .padding(Insets::all(8.));
        tree.rebuild(&mut ui, card);
        let root = ui.world.roots().next().unwrap();
        ui.world.set(root, syna::Theme::SCALE, size / 16.).unwrap();
        let mut plain = Ui::default();
        plain.layout.set_text(
            syna::text::Text::new([dejavu::sans::regular().into()], 1024 * 1024).unwrap(),
            1.,
        );
        let root = plain.column();
        let row = root.child(
            &mut plain,
            syna::Flex {
                axis: syna::Axis::Row,
                gap: 12.,
                align: Align::Center,
                padding: Insets::all(8.),
                ..Default::default()
            },
        );
        let column = row.child(&mut plain, syna::Flex::default());
        plain
            .world
            .set(
                column.0,
                syna::Attached::<FlexItem>::VALUE,
                FlexItem::weighted(1.),
            )
            .unwrap();
        let text = column.label(&mut plain, summary);
        plain
            .world
            .set(text.0, syna::TextStyle::SIZE, size)
            .unwrap();
        let action = row.label(&mut plain, "Open");
        plain
            .world
            .set(action.0, syna::TextStyle::SIZE, size)
            .unwrap();
        let mut heights = Vec::new();
        for width in [720., 260.] {
            update(&mut tree, &mut ui, width);
            plain
                .update(
                    Rect {
                        size: Size {
                            width,
                            height: 400.,
                        },
                        ..Default::default()
                    },
                    Duration::ZERO,
                )
                .unwrap();
            let slot = ui
                .layout
                .allocated_slot(tree.entity("summary").unwrap())
                .unwrap();
            assert_eq!(slot, plain.layout.allocated_slot(text.0).unwrap());
            heights.push(slot.size.height);
        }
        assert!(heights[1] > heights[0], "{heights:?}");
    }
}

#[test]
fn expanded_row_shrink_wraps_until_allocated_and_overflow_stays_finite() {
    use syna::{Axis, Flex, layout::Measurement};
    let row = Flex {
        axis: Axis::Row,
        ..Default::default()
    };
    let natural = Size {
        width: 80.,
        height: 24.,
    };
    let measure = |_: usize, bounds: BoxConstraints| Measurement {
        size: bounds.constrain(natural),
        ..Default::default()
    };
    let items = [FlexItem::weighted(1.), FlexItem::fixed(40.)];
    let (preferred, slots) = row.solve(BoxConstraints::default(), &items, measure);
    assert_eq!(preferred.size.width, 120.);
    assert_eq!(slots[0].size, natural);
    let extent = Size {
        width: 220.,
        height: 36.,
    };
    let (loose, _) = row.solve(BoxConstraints::loose(extent), &items, measure);
    assert_eq!(loose.size.width, 120.);
    let (_, slots) = row.solve(BoxConstraints::tight(extent), &items, measure);
    assert_eq!(slots[0].size.width, 180.);
    let (clipped, slots) = row.solve(
        BoxConstraints::tight(Size {
            width: 20.,
            height: 36.,
        }),
        &items,
        measure,
    );
    assert_eq!(clipped.size.width, 20.);
    assert_eq!(slots[0].size.width, 0.);
    assert_eq!(slots[1].size.width, 40.);
}

#[test]
#[cfg(feature = "riverpod")]
fn mixed_sections_build_only_the_viewport_and_release_old_watches() {
    use riverpod::{ProviderRef, provider};
    #[provider]
    fn selected(_reference: &ProviderRef) -> usize {
        0
    }

    struct CellLabel(usize);
    impl ConsumerWidget for CellLabel {
        fn build(&self, _: &BuildContext, reference: &ProviderRef) -> Widget {
            let selected = reference.watch(selected());
            Text::new(format!("{} / {selected}", self.0)).into()
        }
    }
    let (mut ui, mut tree) = setup();
    let mut baseline = None;
    for count in [1000usize, 10000, 100000] {
        let view = |shift: usize| {
            Widget::from(
                CustomScrollView::new(Size {
                    width: 440.,
                    height: 240.,
                })
                .sliver(SliverToBoxAdapter::new(40., Text::new("Featured")))
                .sliver(
                    SliverGrid::builder(count, 2, 50., move |index| {
                        Widget::consumer(CellLabel(index + shift))
                    })
                    .keyed(move |index| format!("item-{}", index + shift)),
                )
                .sliver(SliverList::builder(7, 48., |_| Text::new("Footer").into())),
            )
            .key("catalog")
        };
        tree.scroll_by("catalog", -1e7);
        tree.rebuild(&mut ui, view(0));
        update(&mut tree, &mut ui, 440.);
        let first = tree.entity("item-0").unwrap();
        let stats = tree.stats();
        let totals = (
            stats.descriptions,
            stats.entities,
            stats.subscriptions,
            ui.world.binding_stats().edges,
        );
        println!("{count} items {totals:?}");
        assert_eq!(*baseline.get_or_insert(totals), totals);
        assert_eq!(stats.subscriptions, 8);
        assert!(tree.scroll_by("catalog", 540.));
        tree.rebuild(&mut ui, view(0));
        update(&mut tree, &mut ui, 440.);
        assert!(!ui.world.contains(first));
        let leading = tree.entity("item-20").unwrap();
        tree.rebuild(&mut ui, view(2));
        update(&mut tree, &mut ui, 440.);
        assert_eq!(tree.entity("item-20"), Some(leading));
        assert_eq!(tree.offset("catalog"), Some(490.));
    }
    tree.unmount(&mut ui);
    assert_eq!(ui.world.binding_stats().edges, 0);
}

#[test]
fn native_field_retains_its_draft_and_services_when_grid_placement_changes() {
    use {
        syna::{Grid, GridPlacement, Track, edit::Lines},
        syna_text_field::MountedField,
    };
    let (mut ui, mut tree) = setup();
    let build = |column, seed: &'static str| {
        let field = Component::new(
            move |ui, parent| {
                syna_text_field::TextField::mount(
                    ui,
                    parent,
                    tr!("Notes"),
                    seed,
                    Lines::Single,
                    Size {
                        width: 120.,
                        height: 30.,
                    },
                )
                .unwrap()
            },
            MountedField::unmount,
        )
        .key("draft");
        Layout::new(Grid::new(
            [Track::Fixed(110.), Track::Fraction(1.)],
            [Track::Fixed(40.)],
        ))
        .placed(GridPlacement::cell(0, column), field)
    };
    tree.rebuild(&mut ui, build(0, "initial"));
    update(&mut tree, &mut ui, 420.);
    let owner = tree.entity("draft").unwrap();
    assert!(tree.services().focus(&mut ui, owner));
    tree.services().commit_ime(&mut ui, owner, "!");
    let draft = tree
        .component::<MountedField>("draft")
        .unwrap()
        .editor()
        .text()
        .to_owned();
    assert!(draft.contains('!'));
    tree.rebuild(&mut ui, build(1, "replacement"));
    update(&mut tree, &mut ui, 420.);
    assert_eq!(tree.entity("draft"), Some(owner));
    assert_eq!(
        tree.component::<MountedField>("draft")
            .unwrap()
            .editor()
            .text(),
        draft
    );
    assert_eq!(ui.layout.allocated_slot(owner).unwrap().x, 110.);
    let mut window = syna::a11y::Window::default();
    tree.semantics(&ui, &mut window, "Demo");
    assert!(window.id(owner, syna::a11y::ROOT).is_some());
    tree.rebuild(&mut ui, Widget::label("removed"));
    assert!(!ui.world.contains(owner));
    assert!(tree.component::<MountedField>("draft").is_none());
    assert!(!tree.services().focus(&mut ui, owner));
}

#[test]
fn native_teardown_precedes_page_removal_and_clears_old_callbacks() {
    struct Probe(syna::Entity, Rc<Cell<usize>>);
    impl syna::components::Owner for Probe {
        fn owner(&self) -> syna::Entity {
            self.0
        }
    }
    let mut ui = Ui::default();
    let host = ui.column();
    let mut tree = Tree::navigator(&mut ui, host);
    let disposed = Rc::new(Cell::new(0));
    let probe = || {
        let count = disposed.clone();
        Component::new(
            move |ui, parent| Probe(parent.label(ui, "probe").0, count),
            |probe, ui| {
                assert!(ui.world.contains(probe.0));
                probe.1.set(probe.1.get() + 1);
                ui.world.despawn(probe.0);
            },
        )
        .key("probe")
    };
    tree.rebuild(&mut ui, probe().on_activate(|_| {}));
    let owner = tree.entity("probe").unwrap();
    assert!(tree.activate(&mut ui, owner));
    tree.rebuild(&mut ui, probe());
    assert!(!tree.activate(&mut ui, owner));
    assert_eq!(disposed.get(), 0);
    tree.unmount(&mut ui);
    assert_eq!(disposed.get(), 1);
    assert!(!ui.world.contains(owner));
    assert!(ui.world.contains(host.0));
}
