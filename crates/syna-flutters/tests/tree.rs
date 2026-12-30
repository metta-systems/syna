use {
    core::{cell::Cell, time::Duration},
    std::rc::Rc,
    syna_commands::Command,
    syna_edit::Edit,
    syna_flutters::{column, *},
    syna_host::MemoryClipboard,
    syna_l10n::tr,
    syna_layout::{Align, Insets, Rect, Size},
    syna_layout_flex::FlexItem,
    syna_widgets::Ui,
};

fn setup() -> (Ui, Tree) {
    let mut ui = Ui::default();
    ui.layout.set_text(
        syna_text::Text::new([dejavu::sans::regular().into()], 1024 * 1024).unwrap(),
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
            syna_animation::Frame::new(Duration::ZERO, false),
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

#[cfg(feature = "providers")]
#[test]
fn watched_subtree_releases_graph_edges() {
    use providers::{ProviderRef, provider};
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
        ui.world
            .set(root, syna_theme::Theme::SCALE, size / 16.)
            .unwrap();
        let mut plain = Ui::default();
        plain.layout.set_text(
            syna_text::Text::new([dejavu::sans::regular().into()], 1024 * 1024).unwrap(),
            1.,
        );
        let root = plain.column();
        let row = root.child(
            &mut plain,
            syna_layout_flex::Flex {
                axis: syna_layout_flex::Axis::Row,
                gap: 12.,
                align: Align::Center,
                padding: Insets::all(8.),
                ..Default::default()
            },
        );
        let column = row.child(&mut plain, syna_layout_flex::Flex::default());
        plain
            .world
            .set(
                column.0,
                syna_core::Attached::<FlexItem>::VALUE,
                FlexItem::weighted(1.),
            )
            .unwrap();
        let text = column.label(&mut plain, summary);
        plain
            .world
            .set(text.0, syna_core::TextStyle::SIZE, size)
            .unwrap();
        let action = row.label(&mut plain, "Open");
        plain
            .world
            .set(action.0, syna_core::TextStyle::SIZE, size)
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
    use {
        syna_layout::Measurement,
        syna_layout_flex::{Axis, Flex},
    };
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
#[cfg(feature = "providers")]
fn mixed_sections_build_only_the_viewport_and_release_old_watches() {
    use providers::{ProviderRef, provider};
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
        syna_edit::Lines,
        syna_layout_grid::{Grid, GridPlacement, Track},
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
    let mut window = syna_a11y::Window::default();
    tree.semantics(&ui, &mut window, "Demo");
    assert!(window.id(owner, syna_a11y::ROOT).is_some());
    tree.rebuild(&mut ui, Widget::label("removed"));
    assert!(!ui.world.contains(owner));
    assert!(tree.component::<MountedField>("draft").is_none());
    assert!(!tree.services().focus(&mut ui, owner));
}

#[test]
fn native_teardown_precedes_page_removal_and_clears_old_callbacks() {
    struct Probe(syna_core::Entity, Rc<Cell<usize>>);
    impl syna_components::Owner for Probe {
        fn owner(&self) -> syna_core::Entity {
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

#[test]
fn layout_builder_tracks_a_local_slot_without_rebuilding_its_parent() {
    use {
        syna_animation::Frame,
        syna_core::Attached,
        syna_layout_absolute::{Absolute, AbsolutePlacement},
        syna_layout_stack::Stack,
    };

    let mut ui = Ui::default();
    let mut tree = Tree::new(ui.container(Stack::default()));
    let calls = Rc::new(Cell::new(0));
    let observed = calls.clone();
    let pane = LayoutBuilder::new(move |_, bounds| {
        observed.set(observed.get() + 1);
        assert_eq!(bounds.min(), bounds.max());
        let title = if bounds.max().width >= 560. {
            "Wide"
        } else {
            "Compact"
        };
        Widget::label(title).key("title")
    });
    let placement = |width| AbsolutePlacement {
        width: Some(width),
        height: Some(90.),
        ..Default::default()
    };
    tree.rebuild(
        &mut ui,
        Layout::new(Absolute::default()).placed(placement(570.), Widget::from(pane).key("pane")),
    );
    let pane = tree.entity("pane").unwrap();
    let window = Rect {
        size: Size {
            width: 1000.,
            height: 400.,
        },
        ..Default::default()
    };
    let mut retained = None;
    for (width, count, passes, title) in [
        (570., 1, 1, "Wide"),
        (570., 1, 0, "Wide"),
        (550., 2, 1, "Compact"),
        (560., 3, 1, "Wide"),
    ] {
        ui.world
            .set(pane, Attached::<AbsolutePlacement>::VALUE, placement(width))
            .unwrap();
        let stats = ui
            .update_frame_with_layout(window, Frame::new(Duration::ZERO, true), |ui| {
                tree.after_layout(ui)
            })
            .unwrap();
        assert_eq!(calls.get(), count);
        assert_eq!(stats.component_passes, passes);
        let label = tree.entity("title").unwrap();
        assert_eq!(label, *retained.get_or_insert(label));
        assert_eq!(
            ui.world
                .resolve(label, syna_core::Label::TEXT)
                .unwrap()
                .value,
            title
        );
        assert_eq!(
            ui.layout.allocated_slot(label).unwrap().size,
            Size { width, height: 90. }
        );
    }
    let size = ui.observe_size(pane);
    tree.unmount(&mut ui);
    ui.update(window, Duration::ZERO).unwrap();
    assert!(ui.world.signal_value(size).is_none());
}

#[test]
fn nested_builder_defers_new_allocation_and_returns_to_idle() {
    let mut ui = Ui::default();
    let mut tree = Tree::new(ui.container(syna_layout_stack::Stack::default()));
    tree.rebuild(
        &mut ui,
        LayoutBuilder::new(|_, _| {
            LayoutBuilder::new(|_, bounds| {
                assert_eq!(bounds.max().width, 400.);
                Widget::label("Nested").key("nested")
            })
            .into()
        }),
    );
    let bounds = Rect {
        size: Size {
            width: 400.,
            height: 120.,
        },
        ..Default::default()
    };
    let update = |tree: &mut Tree, ui: &mut Ui| {
        ui.update_frame_with_layout(
            bounds,
            syna_animation::Frame::new(Duration::ZERO, true),
            |ui| tree.after_layout(ui),
        )
        .unwrap()
    };
    let first = update(&mut tree, &mut ui);
    assert_eq!(first.component_passes, 1);
    assert_eq!(first.next_deadline, Some(Duration::ZERO));
    let second = update(&mut tree, &mut ui);
    assert_eq!(second.component_passes, 1);
    assert!(tree.entity("nested").is_some());
    assert_eq!(second.next_deadline, None);
    assert_eq!(update(&mut tree, &mut ui).component_passes, 0);
}

#[test]
fn sizing_composition_matches_direct_ecs_at_both_text_scales() {
    fn snapshot(adapter: bool, scale: f32) -> Vec<(Rect, Option<Rect>)> {
        let mut ui = Ui::default();
        ui.layout.set_text(
            syna_text::Text::new([dejavu::sans::regular().into()], 1024 * 1024).unwrap(),
            scale,
        );
        let root = ui.column();
        let mut tree = Tree::new(root);
        let fraction = FractionallySizedBox {
            width: Some(0.75),
            height: None,
        };
        let ratio = AspectRatio(16. / 9.);
        let fit = FittedBox::new(BoxFit::Contain);
        let text = "Natural caption";
        let label = if adapter {
            let caption = Layout::new(IntrinsicWidth).child(
                Layout::new(IntrinsicHeight)
                    .child(Widget::from(Text::new(text).size(14.)).key("caption")),
            );
            let preview = Layout::new(fraction)
                .child(Layout::new(ratio).child(Layout::new(fit).child(caption)));
            tree.rebuild(&mut ui, preview);
            tree.entity("caption").unwrap()
        } else {
            root.child(&mut ui, fraction)
                .child(&mut ui, ratio)
                .child(&mut ui, fit)
                .child(&mut ui, IntrinsicWidth)
                .child(&mut ui, IntrinsicHeight)
                .label(&mut ui, text)
                .0
        };
        let mut snapshots = Vec::new();
        for width in [320., 460.] {
            update(&mut tree, &mut ui, width);
            let mut current = Some(label);
            while let Some(entity) = current {
                snapshots.push((
                    ui.layout.allocated_slot(entity).unwrap(),
                    ui.accessible_bounds(entity),
                ));
                current = ui.world.parent(entity);
            }
        }
        snapshots
    }
    for scale in [1., 1.5] {
        assert_eq!(snapshot(true, scale), snapshot(false, scale));
    }
}

#[test]
fn pinned_and_padded_slots_match_native_geometry_at_both_scales() {
    use syna_layout_viewport::{Padding, Run, Section, Viewport};
    for scale in [1., 1.5] {
        let (mut ui, mut tree) = setup();
        ui.layout.set_text(
            syna_text::Text::new([dejavu::sans::regular().into()], 1024 * 1024).unwrap(),
            scale,
        );
        let padding = Padding {
            before: 8.,
            after: 8.,
            start: 12.,
            end: 10.,
        };
        let mut viewport = Viewport::default();
        viewport.layout(
            400.,
            vec![
                (
                    Section::Header {
                        min: 40.,
                        max: 100.,
                    },
                    Padding::default(),
                ),
                (
                    Section::Items(Run {
                        lanes: 1,
                        extent: 60.,
                        count: 100000,
                    }),
                    padding,
                ),
            ],
        );
        for delta in [0., 35., 88., 120000., -65.] {
            viewport.scroll(delta);
            tree.scroll_by("viewport", delta);
            let widget = CustomScrollView::new(Size {
                width: 320.,
                height: 400.,
            })
            .sliver(SliverPersistentHeader::pinned(40., 100., |_| {
                Widget::label("Header").key("header")
            }))
            .sliver(SliverPadding::wrap(
                padding,
                SliverList::builder(100000, 60., |index| {
                    Widget::label(index.to_string()).key(format!("item-{index}"))
                }),
            ));
            tree.rebuild(&mut ui, Widget::from(widget).key("viewport"));
            update(&mut tree, &mut ui, 320.);
            viewport.visit(320., 0., |section, index, geometry, side, width| {
                let key = if section == 0 {
                    "header".to_owned()
                } else {
                    format!("item-{index}")
                };
                let slot = ui
                    .layout
                    .allocated_slot(tree.entity(&key).unwrap())
                    .unwrap();
                assert_eq!(
                    slot,
                    Rect {
                        x: side,
                        y: geometry.position,
                        size: Size {
                            width,
                            height: geometry.extent
                        }
                    }
                );
            });
            assert!(tree.stats().entities <= 10);
        }
    }
}

#[cfg(feature = "providers")]
#[test]
fn weighted_carousel_recycles_providers_across_large_jumps() {
    use providers::{ProviderRef, provider};
    #[provider]
    fn caption(_reference: &ProviderRef) -> usize {
        1
    }

    struct Slide;

    impl ConsumerWidget for Slide {
        fn build(&self, _: &BuildContext, reference: &ProviderRef) -> Widget {
            Widget::label(reference.watch(caption()).to_string())
        }
    }
    let (mut ui, mut tree) = setup();
    let size = Size {
        width: 500.,
        height: 400.,
    };
    for offset in [0., 330000., 3300000., -3300000.] {
        tree.scroll_by("gallery", offset);
        tree.rebuild(
            &mut ui,
            CarouselView::builder(
                size,
                syna_layout_viewport::Carousel::weighted(size.width, 10., 100000, 1., 4.),
                "Gallery",
                |index| index.to_string(),
                |index| Widget::consumer(Slide).key(format!("slide-{index}")),
            )
            .key("gallery"),
        );
        update(&mut tree, &mut ui, size.width);
        assert!((2..=4).contains(&tree.stats().subscriptions));
        assert!(tree.stats().entities <= 5);
        assert!(ui.world.binding_stats().edges <= 8);
    }
    tree.rebuild(&mut ui, Widget::label("empty"));
    assert_eq!(tree.stats().subscriptions, 0);
}

#[cfg(feature = "providers")]
#[test]
fn scoped_events_rebuild_only_the_consumer_with_a_changed_projection() {
    use providers::{ProviderRef, provider};

    #[provider]
    fn score(_reference: &ProviderRef) -> usize {
        0
    }

    struct Score(&'static str, Rc<Cell<usize>>);

    impl ConsumerWidget for Score {
        fn build(&self, _: &BuildContext, reference: &ProviderRef) -> Widget {
            self.1.set(self.1.get() + 1);
            let even = reference.select(score(), |value| value % 2 == 0);
            Button::new(even.to_string())
                .on_tap(|context| {
                    let previous = context.read(score());
                    context.set(score(), previous + 1);
                })
                .key(self.0)
        }
    }

    let (mut ui, mut tree) = setup();
    let outer = Rc::new(Cell::new(0));
    let inner = Rc::new(Cell::new(0));
    let view = || {
        column![
            Widget::consumer(Score("outer", outer.clone())),
            ProviderScope::new(Widget::consumer(Score("inner", inner.clone())))
                .override_with(score(), 2)
        ]
    };
    tree.rebuild(&mut ui, view());
    update(&mut tree, &mut ui, 320.);
    let button = tree.entity("inner").unwrap();
    ui.change_focus(|input, world| input.focus_entity(world, button));
    assert!(tree.activate(&mut ui, button));
    ui.world.commit().unwrap();
    assert_eq!(tree.refresh_consumers(&mut ui), 1);
    update(&mut tree, &mut ui, 320.);
    assert_eq!(tree.entity("inner"), Some(button));
    assert_eq!(ui.input().focus(), Some(button));
    assert_eq!((outer.get(), inner.get()), (1, 2));
    assert_eq!(tree.providers().read(&mut ui.world, score()), 0);
    tree.providers().set(&mut ui.world, score(), 4);
    ui.world.commit().unwrap();
    assert_eq!(tree.refresh_consumers(&mut ui), 0);
    assert_eq!(tree.stats().descriptions, 0);
    assert_eq!((outer.get(), inner.get()), (1, 2));
    tree.providers().set(&mut ui.world, score(), 5);
    ui.world.commit().unwrap();
    assert_eq!(tree.refresh_consumers(&mut ui), 1);
    assert_eq!((outer.get(), inner.get()), (2, 2));
    assert_eq!(tree.stats().subscriptions, 2);
    tree.unmount(&mut ui);
    assert_eq!(ui.world.binding_stats().nodes, 0);
}

#[cfg(feature = "providers")]
#[test]
#[ignore = "release comparison of consumer reconciliation and full rebuild"]
fn profile_provider_updates() {
    use {
        providers::{ProviderRef, provider},
        std::time::Instant,
    };

    #[provider]
    fn count(_reference: &ProviderRef, id: usize) -> usize {
        id
    }

    struct Item(usize);
    impl ConsumerWidget for Item {
        fn build(&self, _: &BuildContext, reference: &ProviderRef) -> Widget {
            Widget::label(reference.watch(count(self.0)).to_string())
        }
    }

    let (mut ui, mut tree) = setup();
    let view = || {
        (0..128).fold(column![], |column, index| {
            column.child(Widget::consumer(Item(index)))
        })
    };
    tree.rebuild(&mut ui, view());
    update(&mut tree, &mut ui, 320.);
    for partial in [true, false] {
        let mut samples = Vec::new();
        for value in 0..256 {
            let start = Instant::now();
            tree.providers().set(&mut ui.world, count(42), value);
            ui.world.commit().unwrap();
            if partial {
                assert_eq!(tree.refresh_consumers(&mut ui), 1);
            } else {
                tree.rebuild(&mut ui, view());
            }
            ui.world.commit().unwrap();
            samples.push(start.elapsed());
            assert_eq!(tree.stats().subscriptions, 128);
        }
        samples.sort_unstable();
        println!(
            "selective {partial} p50 {:?} p95 {:?}",
            samples[128], samples[243]
        );
    }
    tree.unmount(&mut ui);
    assert_eq!(ui.world.binding_stats().nodes, 0);
}

#[test]
fn fitted_vector_and_bitmap_share_the_same_image_leaf() {
    use syna_core::{ImageSource, PaintStyle};
    let (mut ui, mut tree) = setup();
    let bytes = include_bytes!("../../../doc/icons/open-lift.svg");
    let source = syna_assets::decode_svg(bytes).unwrap();
    let bitmap = syna_assets::decode_svg_icon(bytes, 64).unwrap();
    let mut previous = None;
    for source in [source, ImageSource::Bitmap(bitmap)] {
        tree.rebuild(
            &mut ui,
            Image::fitted(source.clone(), BoxFit::Contain)
                .key("gallery")
                .sized(180., 90.),
        );
        update(&mut tree, &mut ui, 320.);
        let gallery = tree.entity("gallery").unwrap();
        let child = ui.world.children(gallery).next().unwrap();
        assert_eq!(previous.get_or_insert(child), &child);
        assert_eq!(
            ui.world.resolve(child, PaintStyle::IMAGE).unwrap().value,
            source
        );
        assert_eq!(ui.layout.geometry(child).unwrap().0.size, source.size());
    }
}

fn settle_rows(tree: &mut Tree, ui: &mut Ui, width: f32, view: impl Fn() -> Widget) {
    for _ in 0..8 {
        tree.rebuild(ui, view());
        ui.update_frame_with_layout(
            Rect {
                size: Size {
                    width,
                    height: 400.,
                },
                ..Default::default()
            },
            syna_animation::Frame::new(Duration::ZERO, true),
            |ui| tree.after_layout(ui),
        )
        .unwrap();
        if !tree.refine_viewports(ui) {
            return;
        }
    }
    panic!("viewport did not settle");
}

#[test]
fn automatic_viewport_measures_wrapping_labels_and_shrink_wraps() {
    let (mut ui, mut tree) = setup();
    let view = || {
        Widget::from(
            CustomScrollView::auto().shrink_wrap(true).sliver(
                SliverList::estimated(2, 20., |index| {
                    Text::new("A few words for wrapping. ".repeat(index + 1)).into()
                })
                .keyed(|index| format!("label-{index}")),
            ),
        )
        .key("view")
    };
    let height = |tree: &Tree, ui: &Ui, key: &str| {
        ui.layout
            .allocated_slot(tree.entity(key).unwrap())
            .unwrap()
            .size
            .height
    };
    settle_rows(&mut tree, &mut ui, 520., view);
    let wide = height(&tree, &ui, "view");
    assert_eq!(
        wide,
        height(&tree, &ui, "label-0") + height(&tree, &ui, "label-1")
    );
    settle_rows(&mut tree, &mut ui, 160., view);
    assert!(height(&tree, &ui, "view") > wide);
    assert!(height(&tree, &ui, "label-1") > height(&tree, &ui, "label-0"));
}

#[test]
fn nested_variable_list_keeps_key_and_offset_across_edits_and_reflow() {
    let (mut ui, mut tree) = setup();
    let view = |shift: usize| {
        Expanded::new(column![
            Text::new("Header"),
            Expanded::new(
                Widget::from(
                    CustomScrollView::auto().sliver(
                        SliverList::variable(
                            100_000 - shift,
                            40.,
                            |_, width| if width < 300. { 60. } else { 40. },
                            |index| Text::new(format!("Entry {index}")).into()
                        )
                        .keyed(move |index| format!("entry-{}", index + shift))
                    )
                )
                .key("list")
            )
        ])
    };
    settle_rows(&mut tree, &mut ui, 420., || view(0).into());
    assert!(tree.scroll_by("list", 4007.));
    settle_rows(&mut tree, &mut ui, 420., || view(0).into());
    let owner = tree.entity("entry-100").unwrap();
    let top = ui.layout.allocated_slot(owner).unwrap().y;
    for (width, shift) in [(240., 3), (420., 0)] {
        settle_rows(&mut tree, &mut ui, width, || view(shift).into());
        assert_eq!(Some(owner), tree.entity("entry-100"));
        assert_eq!(ui.layout.allocated_slot(owner).unwrap().y, top);
        assert!(tree.stats().entities < 30);
    }
}

#[test]
fn keyed_grid_keeps_focus_and_reports_logical_positions_after_reorder() {
    let (mut ui, mut tree) = setup();
    let view = |swap: bool| {
        let key = move |index| match (swap, index) {
            (true, 20) => 22,
            (true, 22) => 20,
            _ => index,
        };
        Expanded::new(
            Widget::from(
                CustomScrollView::auto().sliver(
                    SliverGrid::variable(
                        100_000,
                        2,
                        40.,
                        |index, _| if index % 2 == 0 { 30. } else { 40. },
                        move |index| Button::new(format!("Card {}", key(index))).on_tap(|_| {}),
                    )
                    .keyed(move |index| format!("card-{}", key(index))),
                ),
            )
            .key("grid"),
        )
        .into()
    };
    settle_rows(&mut tree, &mut ui, 400., || view(false));
    assert!(tree.scroll_by("grid", 400.));
    settle_rows(&mut tree, &mut ui, 400., || view(false));
    let owner = tree.entity("card-20").unwrap();
    ui.change_focus(|input, world| input.traverse_focus(world, false));
    assert_eq!(ui.input().focus(), Some(owner));
    settle_rows(&mut tree, &mut ui, 400., || view(true));
    assert_eq!(tree.offset("grid"), Some(440.));
    assert_eq!(ui.input().focus(), Some(owner));
    let mut access = syna_a11y::Window::default();
    tree.semantics(&ui, &mut access, "Grid");
    let card = access
        .nodes
        .values()
        .find(|node| node.label.as_deref() == Some("Card 20"))
        .unwrap();
    assert_eq!((card.position, card.total), (Some(22), Some(100_000)));
    assert!(access.nodes.len() < 50);
}

#[test]
fn horizontal_estimated_grid_honors_sized_cells_and_partial_rows() {
    let (mut ui, mut tree) = setup();
    let view = || {
        Expanded::new(
            Widget::from(
                CustomScrollView::auto().horizontal().gap(4.).sliver(
                    SliverGrid::estimated(5, 2, 60., |index| {
                        Widget::from(Text::new("card")).sized([54., 85., 60., 48., 52.][index], 80.)
                    })
                    .keyed(|index| format!("tile-{index}")),
                ),
            )
            .key("grid"),
        )
        .into()
    };
    settle_rows(&mut tree, &mut ui, 400., view);
    let slot = |index| {
        ui.layout
            .allocated_slot(tree.entity(&format!("tile-{index}")).unwrap())
            .unwrap()
    };
    assert_eq!(slot(0).size.width, 85.);
    assert_eq!(slot(2).x, 89.);
    assert_eq!(slot(4).x, 153.);
    assert_eq!(slot(4).size.width, 52.);
}
