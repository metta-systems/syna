use {
    super::*,
    crate::composition::heading,
    syna::input::{Button as PointerButton, Event, Input, PointerChange},
    syna_declarative::{
        Collection, Screen, Type,
        syntax::Expr,
        template::{Fields, Model, Schema},
    },
    syna_markdown_view::MarkdownView,
};

fn install(ui: &mut Ui, width: f32, rows: Vec<Fields>) -> (Registry<()>, Signal<f32>, Collection) {
    let mut registry = Registry::default();
    let width = ui.world.signal(width);
    registry.input("viewport.width", Binding::Number(width));
    registry.component::<MarkdownView>();
    let visible = Collection::new(ui, rows);
    registry.observe_collection(
        "outline.visible",
        &[("id", Type::Id), ("title", Type::Text)],
        visible,
    );
    registry.typed_command("navigate", &[Type::Id], ());
    (registry, width, visible)
}

fn reference() -> Schema {
    use Type::*;
    let mut schema = Schema::default();
    schema.outputs("viewport", &[("width", Number)]);
    schema.outputs("document", &[("editing", Bool), ("words", Number)]);
    schema.collection("outline.visible", &[("id", Id), ("title", Text)]);
    schema.command("navigate", &[Id]);
    schema.component("stack", &[]);
    schema.component("grid", &[("columns", Tracks), ("rows", Tracks)]);
    schema.component("column", &[("grid.column", Number)]);
    schema.component(
        "markdown-view",
        &[("grid.column", Number), ("source", Text)],
    );
    schema.component("absolute", &[]);
    schema.component("button", &[("text", Message)]);
    schema.optional(
        "button",
        &[
            ("absolute.left", Number),
            ("absolute.right", Number),
            ("absolute.bottom", Number),
            ("on click", Handler),
        ],
    );
    schema.component("label", &[("text", Message), ("absolute.left", Number)]);
    schema
}

fn model(width: f32, rows: Vec<Fields>, words: f32, editing: bool) -> Model {
    Model {
        values: [
            ("viewport.width".into(), Expr::Number(width)),
            ("document.words".into(), Expr::Number(words)),
            ("document.editing".into(), Expr::Bool(editing)),
        ]
        .into(),
        collections: [("outline.visible".into(), rows)].into(),
    }
}

fn document_mut(screen: &mut Screen<()>) -> &mut MarkdownView {
    let handle = screen.export::<MarkdownView>("document").unwrap();
    screen.instance_mut(handle).unwrap()
}

fn exercise(document: Document) {
    let (mut ui, _, _, _) = setup();
    let parent = ui.container(Stack::default());
    let mut rows = vec![heading(1), heading(2)];
    let (registry, width, visible) = install(&mut ui, 0., rows.clone());
    let baseline = ui.world.binding_stats().nodes;
    let mut screen = std::sync::Arc::new(registry)
        .mount(&mut ui, parent, &document)
        .unwrap();
    let theme = screen.export::<Button>("theme").unwrap().entity;
    let count = screen.export::<LabelHandle>("count").unwrap().entity;
    let mode = screen.export::<Button>("mode").unwrap().entity;
    let outline = screen.export::<Flex>("outline").unwrap().entity;
    let mut words = 2.;
    let mut editing = false;
    let mut retained = None;
    for (step, size) in [
        0., 800., 560., 520., 560., 800., 800., 800., 800., 800., 800.,
    ]
    .into_iter()
    .enumerate()
    {
        ui.world.set_signal(width, size).unwrap();
        match step {
            6 => {
                rows.swap(0, 1);
                visible.move_row(&mut ui, 0, 1).unwrap();
            }
            7 => {
                rows[0].insert("title".into(), Expr::Text("Changed".into()));
                visible
                    .edit(&mut ui, 0, |fields| *fields = rows[0].clone())
                    .unwrap();
            }
            8 => {
                document_mut(&mut screen).replace(&mut ui, "one two three".into());
                words = 3.;
            }
            9 => {
                document_mut(&mut screen).set_editing(&mut ui, true);
                editing = true;
            }
            10 => {
                rows.remove(0);
                rows.push(heading(3));
                visible.remove_at(&mut ui, 0).unwrap();
                visible.insert(&mut ui, 1, heading(3)).unwrap();
            }
            _ => {}
        }
        let mut frame = Frame::new(Duration::ZERO, true);
        screen.flush(&mut ui).unwrap();
        assert_eq!(
            screen.flush_stats().mounted_rows,
            if size >= 740. { rows.len() } else { 0 }
        );
        if step == 6 {
            assert_eq!(screen.flush_stats().applied_controls, 0);
        }
        if step == 7 {
            assert_eq!(screen.flush_stats().applied_controls, 1);
        }
        if step == 8 {
            assert_eq!(screen.flush_stats().applied_controls, 1);
            assert_eq!(screen.flush_stats().changed, 1);
        }
        screen.update_components(&mut ui, &mut frame);
        screen.flush(&mut ui).unwrap();
        let mut viewport = bounds();
        viewport.size.width = size;
        ui.update_frame_with_layout(viewport, frame, |ui| screen.after_layout(ui))
            .unwrap();
        let snapshot = reference()
            .resolve(&document, &model(size, rows.clone(), words, editing))
            .unwrap();
        let controls = snapshot.child("controls").unwrap();
        let inset = controls.child("theme").unwrap().number("absolute.left");
        assert_eq!(
            ui.world
                .resolve(theme, Attached::<AbsolutePlacement>::VALUE)
                .unwrap()
                .value
                .left,
            Some(inset)
        );
        assert_eq!(
            Expr::Text(ui.semantics(mode).unwrap().name.clone()),
            controls.child("mode").unwrap().properties["text"]
        );
        assert_eq!(
            ui.semantics(count).unwrap().name,
            controls
                .child("count")
                .unwrap()
                .message("text")
                .english()
                .unwrap()
        );
        let expected = &snapshot
            .child("grid")
            .unwrap()
            .child("outline")
            .unwrap()
            .children;
        let actual: Vec<_> = ui.world.children(outline).collect();
        assert_eq!(actual.len(), expected.len());
        for (entity, row) in actual.iter().zip(expected) {
            assert_eq!(
                Expr::Text(ui.semantics(*entity).unwrap().name.clone()),
                row.properties["text"]
            );
            assert_eq!(
                screen.event(&ui, *entity, "click").unwrap().1,
                &[Expr::Id(row.key.parse().unwrap())]
            );
        }
        if step == 5 {
            retained = Some(actual[0]);
        }
        if step >= 6 {
            assert_eq!(
                screen.export::<Button>("1").unwrap().entity,
                retained.unwrap()
            );
        }
        if size > 0. {
            let rect = ui.accessible_bounds(theme).unwrap();
            let mut window = Window::default();
            ui.accessibility(&mut window, "Reader", screen.providers(&ui));
            let id = window.id(theme, syna::a11y::ROOT).unwrap();
            assert_eq!(window.nodes[&id].bounds, Some(rect));
            assert_eq!(rect.x, inset, "step {step} {rect:?}");
            assert_eq!(ui.input().placement(theme).unwrap().bounds, rect);
            let pointer = |change| Event {
                at: Duration::ZERO,
                modifiers: Default::default(),
                input: Input::Pointer {
                    kind: Default::default(),
                    id: 0,
                    position: [rect.x + 2., rect.y + 2.],
                    change,
                },
            };
            ui.dispatch(&pointer(PointerChange::Down(PointerButton::Primary)));
            assert_eq!(
                ui.dispatch(&pointer(PointerChange::Up(PointerButton::Primary))),
                Some(Action::Activate(Button(theme)))
            );
        }
    }
    screen.flush(&mut ui).unwrap();
    assert_eq!(screen.flush_stats().changed, 0);
    let view = document_mut(&mut screen);
    assert!(
        view.focus(&mut ui),
        "view geometry {:?} input {:?}",
        ui.layout.geometry(view.root()),
        ui.accessible_bounds(view.root())
    );
    view.preedit(&mut ui, "draft ".into(), None);
    screen.flush(&mut ui).unwrap();
    assert_eq!(screen.flush_stats().changed, 0);
    document_mut(&mut screen).commit_ime(&mut ui, "draft ");
    screen.flush(&mut ui).unwrap();
    assert_eq!(screen.flush_stats().applied_controls, 1);
    assert_eq!(
        ui.world.resolve(count, Label::TEXT).unwrap().value,
        "\u{2068}4\u{2069} words"
    );
    visible.insert(&mut ui, rows.len(), heading(1)).unwrap();
    assert!(screen.flush(&mut ui).is_err());
    assert_eq!(
        screen.export::<Button>("1").unwrap().entity,
        retained.unwrap()
    );
    visible.replace(&mut ui, rows).unwrap();
    screen.flush(&mut ui).unwrap();
    screen.unmount(&mut ui);
    assert_eq!(ui.world.binding_stats().nodes, baseline);
    visible.remove(&mut ui);
    assert_eq!(ui.world.binding_stats().nodes, baseline - 3);
}

#[cfg(feature = "runtime")]
#[test]
fn runtime_reactive_reader() {
    exercise(parse(include_str!("../../ui/responsive.syna")));
}

#[cfg(feature = "generated")]
#[test]
fn generated_reactive_reader() {
    exercise(include!(concat!(env!("OUT_DIR"), "/responsive.rs")));
}

#[test]
#[ignore = "host timing comparison, run in release mode"]
fn visible_slice_cost() {
    use {core::hint::black_box, std::time::Instant};
    #[cfg(feature = "generated")]
    let document: Document = include!(concat!(env!("OUT_DIR"), "/responsive.rs"));
    #[cfg(not(feature = "generated"))]
    let document = parse(include_str!("../../ui/responsive.syna"));
    for length in [1_000, 10_000, 100_000] {
        let headings: Vec<_> = (0..length).map(heading).collect();
        let initial = headings[500..516].to_vec();
        let (mut ui, parent, _, _) = setup();
        let (registry, width, visible) = install(&mut ui, 800., initial.clone());
        let mut screen = std::sync::Arc::new(registry)
            .mount(&mut ui, parent, &document)
            .unwrap();
        let outline = screen.export::<Flex>("outline").unwrap().entity;
        let schema = reference();
        let mut inputs = model(800., initial, 2., false);
        for case in ["idle", "reorder", "edit", "resize"] {
            let mut incremental = vec![];
            let mut full = vec![];
            let mut evaluations = 0;
            let mut applied = 0;
            let mut mounted = 0;
            for step in 0..220 {
                let rows = inputs.collections.get_mut("outline.visible").unwrap();
                match case {
                    "reorder" => rows.swap(0, 1),
                    "edit" => {
                        rows[2].insert("title".into(), Expr::Text(format!("Change {step}")));
                    }
                    "resize" => {
                        let size = if step % 2 == 0 { 520. } else { 800. };
                        inputs
                            .values
                            .insert("viewport.width".into(), Expr::Number(size));
                        ui.world.set_signal(width, size).unwrap();
                    }
                    _ => {}
                }
                match case {
                    "edit" => visible
                        .edit(&mut ui, 2, |fields| *fields = rows[2].clone())
                        .unwrap(),
                    "reorder" => visible.move_row(&mut ui, 0, 1).unwrap(),
                    _ => {}
                }
                let start = Instant::now();
                screen.flush(&mut ui).unwrap();
                let elapsed = start.elapsed().as_nanos();
                let start = Instant::now();
                let resolved = black_box(schema.resolve(&document, &inputs).unwrap());
                let baseline = start.elapsed().as_nanos();
                let count = ui.world.children(outline).count();
                assert_eq!(
                    count,
                    resolved
                        .child("grid")
                        .unwrap()
                        .child("outline")
                        .unwrap()
                        .children
                        .len()
                );
                if step >= 20 {
                    incremental.push(elapsed);
                    full.push(baseline);
                    evaluations += screen.flush_stats().evaluations;
                    applied += screen.flush_stats().applied_controls;
                    mounted += count;
                }
            }
            incremental.sort();
            full.sort();
            println!(
                "slice {length} {case} eval {:.2} applied {:.1} rows {:.1} flush ns p50 {} p95 {} full ns p50 {} p95 {}",
                evaluations as f64 / 200.,
                applied as f64 / 200.,
                mounted as f64 / 200.,
                incremental[100],
                incremental[190],
                full[100],
                full[190]
            );
        }
    }
}

#[cfg(feature = "runtime")]
#[test]
fn conditional_document_reconnects_without_reading_removed_signals() {
    let (mut ui, parent, _, open) = setup();
    let mut registry = Registry::<()>::default();
    registry.input("open", Binding::Bool(open));
    registry.component::<MarkdownView>();
    let document = parse(
        r#"column {
        if open {
            markdown-view key="document" source="one two"
            label key="count" text=tr("{count} words", count=document.words)
        } else {
            label key="closed" text="Closed"
        }
    }"#,
    );
    let mut screen = std::sync::Arc::new(registry)
        .mount(&mut ui, parent, &document)
        .unwrap();
    let baseline = ui.world.binding_stats();
    for _ in 0..3 {
        ui.world.set_signal(open, true).unwrap();
        screen.flush(&mut ui).unwrap();
        let count = screen.export::<LabelHandle>("count").unwrap().entity;
        assert_eq!(
            ui.world.resolve(count, Label::TEXT).unwrap().value,
            "\u{2068}2\u{2069} words"
        );
        document_mut(&mut screen).replace(&mut ui, "one two three".into());
        screen.flush(&mut ui).unwrap();
        assert_eq!(
            ui.world.resolve(count, Label::TEXT).unwrap().value,
            "\u{2068}3\u{2069} words"
        );
        ui.world.set_signal(open, false).unwrap();
        screen.flush(&mut ui).unwrap();
        assert!(!ui.world.contains(count));
        assert_eq!(ui.world.binding_stats().nodes, baseline.nodes);
        assert_eq!(ui.world.binding_stats().edges, baseline.edges);
    }
}

#[cfg(feature = "runtime")]
#[test]
fn ecs_outputs_publish_after_exactly_one_tick_and_release_inactive_reads() {
    use syna_declarative::{Output, Outputs};
    struct Status(LabelHandle);
    const TITLE: Output<String> = Output::new("title");
    impl ComponentContract for Status {
        fn describe() -> Descriptor {
            Descriptor::new("status").port(TITLE)
        }
    }

    impl syna_declarative::Component for Status {
        fn mount(ui: &mut Ui, parent: Container, _: &Properties) -> Self {
            Self(parent.label(ui, ""))
        }
    }

    impl Instance for Status {
        fn root(&self) -> Entity {
            self.0.0
        }

        fn outputs(&self, outputs: &mut Outputs) {
            outputs.property(TITLE, self.root(), Label::TEXT)
        }

        fn update(&mut self, ui: &mut Ui, _: &Properties, _: &mut Frame) {
            let mut title = ui.world.resolve(self.root(), Label::TEXT).unwrap().value;
            title.push('!');
            ui.world.set(self.root(), Label::TEXT, title).unwrap();
        }
    }
    let (mut ui, parent, _, show) = setup();
    let mut registry = Registry::<()>::default();
    registry.component::<Status>();
    registry.input("show", Binding::Bool(show));
    let mut screen = std::sync::Arc::new(registry)
        .mount(
            &mut ui,
            parent,
            &parse(
                r#"column {
        status key="connection"
        label key="caption" text=(show ? connection.title : "Hidden")
    }"#,
            ),
        )
        .unwrap();
    let caption = screen.export::<LabelHandle>("caption").unwrap().entity;
    let mut frame = Frame::new(Duration::ZERO, true);
    screen.update_components(&mut ui, &mut frame);
    screen.flush(&mut ui).unwrap();
    assert_eq!(screen.flush_stats().evaluations, 0);
    ui.world.set_signal(show, true).unwrap();
    screen.update(&mut ui, &mut frame).unwrap();
    assert_eq!(ui.world.resolve(caption, Label::TEXT).unwrap().value, "!!");
    screen.flush(&mut ui).unwrap();
    assert_eq!(screen.flush_stats().evaluations, 0);
    assert_eq!(ui.world.resolve(caption, Label::TEXT).unwrap().value, "!!");
}

#[test]
fn height_only_resize_reuses_the_wrapped_paragraph() {
    let (mut ui, parent, ..) = setup();
    let label = parent.label(&mut ui, "a long paragraph that wraps across multiple lines");
    ui.world
        .set(label.0, Attached::<FlexItem>::VALUE, FlexItem::weighted(1.))
        .unwrap();
    let mut frame = bounds();
    frame.size.width = 100.;
    frame.size.height = 120.;
    ui.update(frame, Duration::ZERO).unwrap();
    let initial = ui.layout.text_stats().unwrap();
    for height in [25., 70., 25., 120.] {
        frame.size.height = height;
        let stats = ui.update(frame, Duration::ZERO).unwrap();
        assert_eq!(ui.layout.allocated_slot(label.0).unwrap().size, frame.size);
        let text = ui.layout.text_stats().unwrap();
        assert_eq!(text.shapes, initial.shapes);
        assert_eq!(text.layouts, initial.layouts);
        assert!(stats.cache_hits > 0);
    }
}

#[test]
fn rust_macros_keep_keyed_rows_and_deliver_typed_events() {
    exercise(syna::rsx! {
        Stack {
            Grid { columns: [if viewport.width >= 740 {224} else {0}, fr(1)], rows: [fr(1)],
                Column { key: "outline", grid_column: 0,
                    if viewport.width >= 740 {
                        for heading in outline.visible {
                            Button { key: "{heading.id}", text: heading.title, onclick: navigate(heading.id) }
                        }
                    }
                }
                MarkdownView { key: "document", source: "Field notes", grid_column: 1 }
            }
            Absolute { key: "controls",
                Button { key: "theme", text: "Theme", absolute_left: (if viewport.width < 560 {100} else {14}), absolute_bottom: 14 }
                Button { key: "mode", text: (if document.editing {"View"} else {"Edit"}), absolute_right: 60 }
                Label { key: "count", text: tr!("{count} words", count=document.words), absolute_left: 20 }
            }
        }
    });
    exercise(syna::view! {
        <Stack>
            <Grid columns=[if viewport.width >= 740 {224} else {0}, fr(1)] rows=[fr(1)]>
                <Column key="outline" grid_column=0>
                    <Show when={viewport.width >= 740}>
                        <For each=outline.visible key=|heading| heading.id let:heading>
                            <Button text=heading.title on:click=navigate(heading.id) />
                        </For>
                    </Show>
                </Column>
                <MarkdownView key="document" source="Field notes" grid_column=1 />
            </Grid>
            <Absolute key="controls">
                <Button key="theme" text="Theme" absolute_left={if viewport.width < 560 {100} else {14}} absolute_bottom=14 />
                <Button key="mode" text={if document.editing {"View"} else {"Edit"}} absolute_right=60 />
                <Label key="count" text=tr!("{count} words", count=document.words) absolute_left=20 />
            </Absolute>
        </Stack>
    });
}

#[test]
fn native_callbacks_follow_the_row_key_and_ignore_removed_owners() {
    let (mut ui, parent, _, _) = setup();
    let (registry, width, visible) = install(&mut ui, 800., vec![heading(7), heading(9)]);
    let registry = std::sync::Arc::new(registry);
    let selected = ui.world.signal(String::new());
    let document = syna::view! {
        <Column>
            <Show when={move |cx| cx.read(width)? > 500.}>
                <For each=outline.visible key=|heading| heading.id let:heading>
                    <Button text=heading.title on:click={move |event| {
                        event.ui.world.set_signal(selected,event.key.unwrap().to_owned()).unwrap();
                    }} />
                </For>
            </Show>
        </Column>
    };
    let mut screen = registry.mount(&mut ui, parent, document).unwrap();
    let owner = screen.export::<Button>("7").unwrap().entity;
    visible.move_row(&mut ui, 0, 1).unwrap();
    screen.flush(&mut ui).unwrap();
    assert_eq!(screen.export::<Button>("7").unwrap().entity, owner);
    assert!(screen.dispatch_callback(&mut ui, owner, "click"));
    screen.flush(&mut ui).unwrap();
    assert_eq!(ui.world.signal_value(selected).unwrap(), "7");
    visible.remove_at(&mut ui, 1).unwrap();
    screen.flush(&mut ui).unwrap();
    assert!(!screen.dispatch_callback(&mut ui, owner, "click"));
    let other = screen.export::<Button>("9").unwrap().entity;
    ui.world.set_signal(width, 100.).unwrap();
    screen.flush(&mut ui).unwrap();
    assert!(!screen.dispatch_callback(&mut ui, other, "click"));
    screen.unmount(&mut ui);
}
