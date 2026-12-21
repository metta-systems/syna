use {
    super::*,
    syna::{
        a11y::{self, ActionData, TextPosition, TextSelection},
        components::{AccessResult, Accessible, Capability, Editable, Focusable, ImeTarget, Owner},
        edit::{Clipboard, Edit, Outcome, Status},
        headless::MemoryClipboard,
        inspect::Graph,
    },
    syna_declarative::Screen,
    syna_markdown_view::MarkdownView,
};

fn frame() -> Frame {
    Frame::new(Duration::ZERO, true)
}

fn mount_registry(ui: &mut Ui) -> (Registry<()>, Signal<bool>) {
    let mut registry = Registry::default();
    let show = ui.world.signal(true);
    registry.input("show", Binding::Bool(show));
    registry.component::<MarkdownView>();
    (registry, show)
}

fn compose(screen: &Screen<()>, ui: &Ui, window: &mut Window) {
    let providers = screen.providers_for(ui, Some(window));
    ui.accessibility(window, "Reader", providers);
}

fn check(document: Document) {
    let (mut ui, _, _, _) = setup();
    let parent = ui.container(Stack::default());
    let (registry, show) = mount_registry(&mut ui);
    let initial = ui.world.binding_stats();
    let mut clipboard = MemoryClipboard::default();
    let registry = std::sync::Arc::new(registry);
    for _ in 0..3 {
        let mut screen = registry.mount(&mut ui, parent, &document).unwrap();
        let field = screen.field(&["find"]).unwrap().root();
        let handle = screen.export::<MarkdownView>("document").unwrap();
        let owner = handle.entity;
        screen
            .instance_mut(handle)
            .unwrap()
            .set_editing(&mut ui, true);
        let stats = screen.update_frame(&mut ui, bounds(), frame()).unwrap();
        assert_eq!(stats.component_passes, 1);
        assert_eq!(
            ui.accessible_bounds(owner).unwrap().size,
            Size {
                width: 320.,
                height: 198.
            }
        );
        assert!(screen.services().focus(&mut ui, owner));
        assert!(screen.services().preedit(&mut ui, owner, "draft", None));
        assert_eq!(
            screen
                .services()
                .dispatch(&mut ui, owner, Command::<Edit>::Paste, &mut clipboard)
                .0,
            Status::Disabled
        );
        assert!(screen.services().focus(&mut ui, field));
        assert!(
            !screen
                .instance_mut(screen.export::<MarkdownView>("document").unwrap())
                .unwrap()
                .composing()
        );
        let target = ui.world.children(field).next().unwrap();
        assert_eq!(
            screen.services().dispatch(
                &mut ui,
                target,
                Command::Custom(Edit::Insert("abc".into())),
                &mut clipboard
            ),
            (Status::Enabled, Outcome::Changed)
        );
        ui.change_focus(|input, world| input.traverse_focus(world, false));
        assert_eq!(ui.input().focus(), Some(owner));
        assert_eq!(
            screen
                .update_frame(&mut ui, bounds(), frame())
                .unwrap()
                .component_passes,
            0
        );
        let caret = screen
            .services()
            .get::<dyn ImeTarget>(&ui, owner)
            .unwrap()
            .caret(&ui)
            .unwrap();
        assert!(caret.y >= 42. && caret.y < bounds().size.height);
        let mut window = Window::default();
        compose(&screen, &ui, &mut window);
        let editor = window.focus();
        let run = window.nodes[&editor].child(0).unwrap();
        let selection = window
            .request(
                &ui.world,
                editor,
                a11y::Action::SetTextSelection,
                Some(ActionData::SetTextSelection(TextSelection {
                    anchor: TextPosition {
                        node: run,
                        character_index: 0,
                    },
                    focus: TextPosition {
                        node: run,
                        character_index: 5,
                    },
                })),
            )
            .unwrap();
        assert_eq!(
            screen
                .services()
                .accessible_request(&mut ui, selection, &mut clipboard),
            AccessResult::Handled
        );
        assert_eq!(
            screen
                .services()
                .get::<dyn Editable>(&ui, owner)
                .unwrap()
                .selection()
                .1
                .byte,
            5
        );
        assert_eq!(
            screen
                .services()
                .dispatch(&mut ui, owner, Command::<Edit>::Copy, &mut clipboard)
                .0,
            Status::Enabled
        );
        assert_eq!(clipboard.read().as_deref(), Some("Field"));
        let old = window.id(field, a11y::ROOT).unwrap();
        let delayed = window
            .request(
                &ui.world,
                old,
                a11y::Action::SetValue,
                Some(ActionData::Value("stale".into())),
            )
            .unwrap();
        assert!(screen.services().focus(&mut ui, field));
        assert!(
            screen
                .services()
                .preedit(&mut ui, field, "unfinished", None)
        );
        assert!(
            screen
                .field(&["find"])
                .unwrap()
                .editor()
                .composition()
                .is_some()
        );
        let graph = Graph::capture(&ui.world);
        ui.world.set_signal(show, false).unwrap();
        screen.update_frame(&mut ui, bounds(), frame()).unwrap();
        compose(&screen, &ui, &mut window);
        assert!(!window.nodes.contains_key(&old));
        assert!(!graph.stale(&ui.world).is_empty());
        assert!(Graph::capture(&ui.world).stale(&ui.world).is_empty());
        assert!(screen.services().focus(&mut ui, owner));
        assert!(screen.services().commit_ime(&mut ui, owner, "New"));
        ui.world.set_signal(show, true).unwrap();
        let mut wider = bounds();
        wider.size.width = 540.;
        assert_eq!(
            screen
                .update_frame(&mut ui, wider, frame())
                .unwrap()
                .component_passes,
            1
        );
        assert_eq!(ui.accessible_bounds(owner).unwrap().size.width, 540.);
        let replacement = screen.field(&["find"]).unwrap().root();
        assert_ne!(replacement, field);
        assert_eq!(
            screen
                .services()
                .dispatch(&mut ui, field, Command::<Edit>::Paste, &mut clipboard),
            (Status::Unhandled, Outcome::Unchanged)
        );
        assert!(!screen.services().focus(&mut ui, field));
        assert!(!screen.services().commit_ime(&mut ui, field, "lost"));
        assert_eq!(
            screen
                .services()
                .accessible_request(&mut ui, delayed, &mut clipboard),
            AccessResult::Unhandled
        );
        assert_eq!(ui.input().focus(), Some(owner));
        assert_eq!(screen.field(&["find"]).unwrap().editor().text(), "");
        assert_eq!(
            screen
                .instance_mut(screen.export::<MarkdownView>("document").unwrap())
                .unwrap()
                .source(),
            "New notes"
        );
        screen.unmount(&mut ui);
        assert_eq!(ui.world.binding_stats().nodes, initial.nodes);
        assert_eq!(ui.world.binding_stats().edges, initial.edges);
        assert!(Graph::capture(&ui.world).stale(&ui.world).is_empty());
    }
}

#[cfg(feature = "runtime")]
#[test]
fn runtime_services() {
    check(parse(include_str!("../../ui/services.syna")))
}

#[cfg(feature = "generated")]
#[test]
fn generated_services() {
    check(include!(concat!(env!("OUT_DIR"), "/services.rs")))
}

#[test]
fn imperative_hierarchies_do_not_share_service_state() {
    let (mut ui, _, _, _) = setup();
    let parent = ui.container(Grid::new([Track::Fraction(1.); 2], [Track::Fraction(1.)]));
    let left = parent.child(&mut ui, Stack::default());
    let right = parent.child(&mut ui, Stack::default());
    ui.world
        .set(
            right.0,
            Attached::<GridPlacement>::VALUE,
            GridPlacement::cell(0, 1),
        )
        .unwrap();
    let mount = |ui: &mut Ui, parent| {
        TextField::mount(
            ui,
            parent,
            tr!("Find"),
            "",
            Lines::Single,
            Size {
                width: 120.,
                height: 32.,
            },
        )
        .unwrap()
    };
    let mut first = mount(&mut ui, left);
    let mut other = mount(&mut ui, right);
    ui.update(bounds(), Duration::ZERO).unwrap();
    let stale = first.root();
    let survivor = other.root();
    {
        let mut services = Services::default();
        services.add(&mut first);
        services.add(&mut other);
        assert!(services.focus(&mut ui, stale));
        assert!(services.preedit(&mut ui, stale, "a", None));
        assert_eq!(services.providers(&ui, None).len(), 2);
    }
    first.unmount(&mut ui);
    let mut replacement = mount(&mut ui, left);
    ui.update(bounds(), Duration::ZERO).unwrap();
    assert_eq!(stale.identity().0, replacement.root().identity().0);
    let mut services = Services::default();
    services.add(&mut replacement);
    services.add(&mut other);
    assert!(services.focus(&mut ui, survivor));
    assert!(!services.commit_ime(&mut ui, stale, "wrong"));
    assert!(services.commit_ime(&mut ui, survivor, "ok"));
    assert_eq!(other.editor().text(), "ok");
}

#[test]
fn optional_capabilities_need_no_base_trait_changes() {
    struct Readout(LabelHandle);
    impl Owner for Readout {
        fn owner(&self) -> Entity {
            self.0.0
        }
    }

    impl Accessible for Readout {
        fn subtree(&self, ui: &Ui, _: Option<&Window>) -> Option<a11y::Subtree> {
            let mut node = a11y::Node::new(a11y::Role::Label);
            node.label = Some("Value".into());
            node.bounds = ui.accessible_bounds(self.owner());
            Some(a11y::Subtree {
                owner: self.owner(),
                root: a11y::ROOT,
                revision: None,
                focus: None,
                nodes: vec![(a11y::ROOT, node)],
            })
        }
    }
    // A downstream interface can be added without editing the shared registry.
    trait Meter {
        fn value(&self) -> u32;
    }

    impl Meter for Readout {
        fn value(&self) -> u32 {
            42
        }
    }

    impl syna::components::Expose<dyn Meter> for Readout {
        fn read(&self) -> &(dyn Meter + 'static) {
            self
        }

        fn write(&mut self) -> &mut (dyn Meter + 'static) {
            self
        }
    }
    let (mut ui, parent, _, _) = setup();
    let mut value = Readout(parent.label(&mut ui, "Value"));
    let owner = value.owner();
    Registration::new(&mut ui, &value)
        .accessible()
        .provide::<dyn Meter>();
    let mut services = Services::default();
    services.add(&mut value);
    assert!(ui.world.get::<Capability<dyn Accessible>>(owner).is_some());
    assert!(services.get::<dyn Accessible>(&ui, owner).is_some());
    assert!(services.get::<dyn Focusable>(&ui, owner).is_none());
    assert!(services.get::<dyn ImeTarget>(&ui, owner).is_none());
    ui.world.remove::<Capability<dyn Accessible>>(owner);
    assert!(services.get::<dyn Accessible>(&ui, owner).is_none());
    assert_eq!(services.get::<dyn Meter>(&ui, owner).unwrap().value(), 42);
}

#[test]
#[ignore = "host timing comparison, run in release mode"]
fn layout_pass_cost() {
    use std::time::Instant;
    #[cfg(feature = "generated")]
    let document: Document = include!(concat!(env!("OUT_DIR"), "/services.rs"));
    #[cfg(not(feature = "generated"))]
    let document = parse(include_str!("../../ui/services.syna"));
    for paragraphs in [16, 128, 1024] {
        let text = (0..paragraphs)
        .map(|index| {
            format!(
                "Paragraph {index}. A long line of text measures wrapping and the cost of resizing a document in its allocated grid cell.\n\n"
            )
        })
        .collect::<String>();
        for case in ["idle", "height", "width"] {
            for mode in ["known", "automatic", "isolated"] {
                let preallocated = mode == "known";
                if mode == "isolated" && case == "idle" {
                    continue;
                }
                let mut delivery = Vec::new();
                let mut layout = Vec::new();
                let (mut ui, _, _, _) = setup();
                let parent = ui.container(Stack::default());
                let (registry, _) = mount_registry(&mut ui);
                let mut screen = std::sync::Arc::new(registry)
                    .mount(&mut ui, parent, &document)
                    .unwrap();
                screen
                    .instance_mut(screen.export::<MarkdownView>("document").unwrap())
                    .unwrap()
                    .replace(&mut ui, text.clone());
                let mut times = vec![];
                let mut extra = 0;
                for step in 0..110 {
                    let width = if case == "width" && step % 2 == 1 {
                        580.
                    } else {
                        800.
                    };
                    let height = if case == "height" && step % 2 == 1 {
                        620.
                    } else {
                        720.
                    };
                    let viewport = Rect {
                        size: Size { width, height },
                        ..Default::default()
                    };
                    let handle = screen.export::<MarkdownView>("document").unwrap();
                    let owner = handle.entity;
                    let start = Instant::now();
                    if preallocated {
                        screen.instance_mut(handle).unwrap().resize(
                            &mut ui,
                            Size {
                                width,
                                height: height - 42.,
                            },
                        );
                    }
                    let mut frame = Frame::new(Duration::from_micros(8333 * step), false);
                    screen.update(&mut ui, &mut frame).unwrap();
                    if preallocated {
                        // The normal tick reads last frame's field slot. Deliver the
                        // known width after that tick so it cannot be overwritten.
                        screen
                            .field(&["find"])
                            .unwrap()
                            .update(&mut ui, Size { width, height: 42. });
                    }
                    let stats = if mode == "isolated" {
                        // Time the two stages separately on a replay. Discard the
                        // frame stats here, since this run never extracts a scene.
                        let now = frame.now;
                        ui.update_frame_with_layout(viewport, frame, |ui| {
                            let before = Instant::now();
                            assert!(screen.after_layout(ui)?);
                            let delivered = Instant::now();
                            ui.layout.update(&mut ui.world, viewport, now)?;
                            if step >= 10 {
                                layout.push(delivered.elapsed().as_nanos());
                                delivery.push(delivered.duration_since(before).as_nanos());
                            }
                            Ok(false)
                        })
                        .unwrap()
                    } else {
                        ui.update_frame_with_layout(viewport, frame, |ui| screen.after_layout(ui))
                            .unwrap()
                    };
                    let elapsed = start.elapsed().as_nanos();
                    assert_eq!(
                        ui.accessible_bounds(owner).unwrap().size,
                        Size {
                            width,
                            height: height - 42.
                        }
                    );
                    if step >= 10 {
                        times.push(elapsed);
                        extra += stats.component_passes;
                    }
                }
                times.sort_unstable();
                if mode == "isolated" {
                    delivery.sort_unstable();
                    layout.sort_unstable();
                    println!(
                        "isolated {paragraphs} {case} delivery p50 {} p95 {} layout p50 {} p95 {}",
                        delivery[49], delivery[94], layout[49], layout[94]
                    );
                    continue;
                }
                assert_eq!(
                    extra,
                    if case == "idle" || preallocated {
                        0
                    } else {
                        100
                    }
                );
                println!(
                    "passes {paragraphs} {case} preallocated {preallocated} extra {extra} p50 {} p95 {} p99 {} max {} over {}",
                    times[49],
                    times[94],
                    times[98],
                    times[99],
                    times.iter().filter(|&&n| n > 8_333_333).count()
                );
            }
        }
    }
}

#[cfg(feature = "runtime")]
#[test]
fn allocation_pass_never_advances_component_time_twice() {
    use syna::components::AfterLayout;
    struct Probe {
        root: Entity,
        ticks: usize,
        slot: Option<Rect>,
    }

    impl Owner for Probe {
        fn owner(&self) -> Entity {
            self.root
        }
    }

    impl ComponentContract for Probe {
        fn describe() -> Descriptor {
            Descriptor::new("probe")
        }
    }

    impl syna_declarative::Component for Probe {
        fn mount(ui: &mut Ui, parent: Container, _: &Properties) -> Self {
            let probe = Self {
                root: parent.child(ui, Stack::default()).0,
                ticks: 0,
                slot: None,
            };
            Registration::new(ui, &probe).after_layout();
            probe
        }
    }

    impl Instance for Probe {
        fn root(&self) -> Entity {
            self.root
        }

        fn update(&mut self, _: &mut Ui, _: &Properties, _: &mut Frame) {
            self.ticks += 1;
        }
    }

    impl AfterLayout for Probe {
        fn after_layout(
            &mut self,
            _: &mut Ui,
            slot: Rect,
        ) -> Result<bool, syna::core::UpdateError> {
            Ok(self.slot.replace(slot) != Some(slot))
        }
    }
    let (mut ui, _, _, _) = setup();
    let parent = ui.container(Stack::default());
    let mut registry = Registry::<()>::default();
    registry.component::<Probe>();
    let mut screen = std::sync::Arc::new(registry)
        .mount(
            &mut ui,
            parent,
            &parse(r#"stack {probe key="first";probe key="second"}"#),
        )
        .unwrap();
    for (index, width) in [320., 320., 560.].into_iter().enumerate() {
        let mut viewport = bounds();
        viewport.size.width = width;
        let stats = screen.update_frame(&mut ui, viewport, frame()).unwrap();
        assert_eq!(stats.component_passes, usize::from(index != 1));
        for key in ["first", "second"] {
            let probe = screen
                .instance_mut(screen.export::<Probe>(key).unwrap())
                .unwrap();
            assert_eq!(probe.ticks, index + 1);
            assert_eq!(probe.slot.unwrap().size.width, width);
        }
    }
}

#[cfg(feature = "runtime")]
#[test]
fn direct_document_text_is_only_observed_when_an_expression_reads_it() {
    for mixed in [false, true] {
        let (mut ui, _, _, _) = setup();
        let parent = ui.container(Stack::default());
        let (mut registry, show) = mount_registry(&mut ui);
        let source = ui.world.signal(String::from("Field notes"));
        registry.input("source", Binding::Text(source));
        let mut markup =
            include_str!("../../ui/services.syna").replace("\"Field notes\"", "source");
        if mixed {
            markup = markup.replace("if show", r#"if source == "Field notes""#);
        }
        let mut screen = std::sync::Arc::new(registry)
            .mount(&mut ui, parent, &parse(&markup))
            .unwrap();
        let handle = screen.export::<MarkdownView>("document").unwrap();
        assert_eq!(screen.instance_mut(handle).unwrap().source(), "Field notes");
        ui.world.set_signal(source, "changed".to_owned()).unwrap();
        screen.flush(&mut ui).unwrap();
        assert_eq!(screen.field(&["find"]).is_some(), !mixed);
        if !mixed {
            assert_eq!(screen.flush_stats().changed, 0);
            ui.world.set_signal(show, false).unwrap();
            screen.flush(&mut ui).unwrap();
            assert!(screen.field(&["find"]).is_none());
        }
        let handle = screen.export::<MarkdownView>("document").unwrap();
        assert_eq!(screen.instance_mut(handle).unwrap().source(), "Field notes");
    }
}
