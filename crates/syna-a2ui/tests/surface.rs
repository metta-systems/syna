use {
    core::time::Duration,
    serde_json::{Value, json},
    syna_a2ui::{BASIC, Catalog, Dispatch, Surface, Type},
    syna_animation::Frame,
    syna_core::Entity,
    syna_layout::{Rect, Size},
    syna_text::Text,
    syna_widgets::{Container, LabelHandle, Ui},
};

fn setup() -> (Ui, Surface) {
    let mut ui = Ui::default();
    ui.layout.set_text(
        Text::new([dejavu::sans::regular().into()], 1024 * 1024).unwrap(),
        1.,
    );
    let mut catalog = Catalog::default();
    catalog.event("submit", &[("query", Type::Text)]);
    catalog.function("open", &[("id", Type::Number)]);
    let parent = ui.column();
    (ui, Surface::new(parent, catalog))
}

fn frame(ui: &mut Ui, surface: &mut Surface) {
    surface
        .update_frame(
            ui,
            Rect {
                size: Size {
                    width: 800.,
                    height: 800.,
                },
                ..Default::default()
            },
            Frame::new(Duration::ZERO, true),
        )
        .unwrap();
}

fn send(
    ui: &mut Ui,
    surface: &mut Surface,
    operation: &str,
    mut body: Value,
) -> Result<(), String> {
    body["surfaceId"] = json!("main");
    surface.receive(ui, &json!({"version":"1.0",(operation):body}).to_string())
}

#[test]
fn incremental_form_and_atomic_rejection() {
    let (mut ui, mut surface) = setup();
    send(
        &mut ui,
        &mut surface,
        "createSurface",
        json!({"catalogId":BASIC,"components":[
        {"id":"field","component":"TextField","label":"Search","value":{"@path":"/q"}}
    ],"dataModel":{"q":"syna"}}),
    )
    .unwrap();
    assert!(surface.entity("field").is_none());
    send(&mut ui,&mut surface,"updateComponents",json!({"components":[
        {"id":"root","component":"Column","children":["field","query","button"]},
        {"id":"query","component":"Text","text":{"@path":"/q"}},
        {"id":"button","component":"Button","child":"caption","action":{"event":{"name":"submit","context":{"query":{"@path":"/q"}}}}}
    ]})).unwrap();
    frame(&mut ui, &mut surface);
    let field = surface.entity("field").unwrap();
    assert!(surface.screen().field_ref(field).unwrap().focus(&mut ui));
    assert!(surface.entity("button").is_none());
    send(
        &mut ui,
        &mut surface,
        "updateComponents",
        json!({"components":[{"id":"caption","component":"Text","text":"Send"}]}),
    )
    .unwrap();
    frame(&mut ui, &mut surface);
    assert_eq!(ui.input().focus(), Some(field));
    let button = surface.entity("button").unwrap();
    for invalid in [
        json!({"id":"root","component":"Column","children":["root"]}),
        json!({"id":"button","component":"Button","child":"caption","action":{"event":{"name":"erase"}}}),
        json!({"id":"query","component":"Text","text":{"@call":"open","args":{"id":1}}}),
        json!({"id":"query","component":"Unknown"}),
        json!({"id":"query","component":"Modal"}),
        json!({"id":"query","component":"Video"}),
        json!({"id":"query","component":"AudioPlayer"}),
    ] {
        assert!(
            send(
                &mut ui,
                &mut surface,
                "updateComponents",
                json!({"components":[invalid]})
            )
            .is_err()
        );
        assert_eq!(surface.entity("button"), Some(button));
    }
    send(
        &mut ui,
        &mut surface,
        "updateDataModel",
        json!({"path":"/q","value":"hello"}),
    )
    .unwrap();
    frame(&mut ui, &mut surface);
    assert_eq!(
        surface.screen().field_ref(field).unwrap().editor().text(),
        "hello"
    );
    assert_eq!(
        ui.semantics(surface.entity("query").unwrap()).unwrap().name,
        "hello"
    );
    let Some(Dispatch::Producer(message)) = surface.activate(&mut ui, button).unwrap() else {
        panic!()
    };
    assert_eq!(message["action"]["context"]["query"], "hello");
    for _ in 0..2 {
        send(&mut ui, &mut surface, "deleteSurface", json!({})).unwrap();
    }
    assert!(!ui.world.contains(field));
    assert_eq!(surface.activate(&mut ui, button).unwrap(), None);
}

#[test]
fn scoped_templates_and_local_actions() {
    let (mut ui, mut surface) = setup();
    send(&mut ui,&mut surface,"createSurface",json!({"components":[
        {"id":"root","component":"List","children":{"path":"/items","componentId":"row"}},
        {"id":"row","component":"Button","child":"caption","action":{"functionCall":{"@call":"open","args":{"id":{"@path":"id"}}}}},
        {"id":"caption","component":"Text","text":{"@path":"name"}}
    ],"dataModel":{"items":[{"name":"first","id":9},{"name":"second","id":5}]}})).unwrap();
    frame(&mut ui, &mut surface);
    let row = surface.screen().entity(&["#1"]).unwrap();
    assert_eq!(
        surface.activate(&mut ui, row).unwrap(),
        Some(Dispatch::Local {
            name: "open".into(),
            args: json!({"id":5})
        })
    );
}

#[test]
fn native_controls_write_back() {
    let (mut ui, mut surface) = setup();
    send(&mut ui,&mut surface,"createSurface",json!({"components":[
        {"id":"root","component":"Card","child":"form"},
        {"id":"form","component":"Column","children":["check","pick","range","tabs","date","rule","icon","image"]},
        {"id":"check","component":"CheckBox","label":"Use time","value":{"@path":"/checked"}},
        {"id":"pick","component":"ChoicePicker","options":[{"label":"A","value":"a"}],"value":{"@path":"/picks"}},
        {"id":"range","component":"Slider","min":1,"max":5,"steps":4,"value":{"@path":"/number"}},
        {"id":"tabs","component":"Tabs","tabs":[{"title":"One","child":"first"},{"title":"Two","child":"second"}]},
        {"id":"first","component":"Row","children":[]},
        {"id":"second","component":"Text","text":"Second"},
        {"id":"date","component":"DateTimeInput","label":"Date","enableDate":true,"value":{"@path":"/date"}},
        {"id":"rule","component":"Divider"},
        {"id":"icon","component":"Icon","name":"check"},
        {"id":"image","component":"Image","url":"unknown"}
    ],"dataModel":{"number":2,"checked":false,"picks":[],"date":"2026-01-01"}})).unwrap();
    frame(&mut ui, &mut surface);
    let check_state = |ui: &Ui, surface: &Surface, active: bool| {
        use syna_a11y::{Role, Window};
        let mut window = Window::default();
        ui.accessibility(&mut window, "Test", surface.screen().providers(ui));
        let named = |name: &str| {
            window
                .nodes
                .values()
                .find(|node| node.label.as_deref() == Some(name))
                .unwrap()
        };
        assert_eq!(named("Use time").role, Role::CheckBox);
        assert_eq!(named("Use time").checked, Some(active));
        assert_eq!(named("A").role, Role::RadioButton);
        assert_eq!(named("A").checked, Some(active));
        assert_eq!(named("One").role, Role::Tab);
        assert_eq!(named("One").selected, Some(!active));
        assert_eq!(named("Two").selected, Some(active));
    };
    check_state(&ui, &surface, false);
    for address in [
        &["form", "check"][..],
        &["form", "pick", "0"],
        &["form", "range", "more"],
        &["form", "tabs", "headers", "1"],
    ] {
        let owner = surface.screen().entity(address).unwrap();
        surface.activate(&mut ui, owner).unwrap();
        frame(&mut ui, &mut surface);
    }
    check_state(&ui, &surface, true);
    assert_eq!(surface.data()["number"], 3.);
    assert_eq!(surface.data()["checked"], true);
    assert_eq!(surface.data()["picks"], json!(["a"]));
    assert!(surface.entity("second").is_some());
}

#[test]
fn surfaces_are_isolated_and_reuse_invalidates_routes() {
    let (mut ui, mut first) = setup();
    let mut second = Surface::new(ui.column(), Catalog::default());
    let root = json!({"components":[{"id":"root","component":"Text","text":{"@path":"/title"}}],"dataModel":{"title":"Before"}});
    let baseline = ui.world.binding_stats().nodes;
    send(&mut ui, &mut first, "createSurface", root.clone()).unwrap();
    second.receive(&mut ui,&json!({"version":"1.0","createSurface":{"surfaceId":"other","components":root["components"],"dataModel":root["dataModel"]}}).to_string()).unwrap();
    let old = first.entity("root").unwrap();
    send(
        &mut ui,
        &mut first,
        "updateDataModel",
        json!({"path":"/title","value":"After"}),
    )
    .unwrap();
    assert_eq!(first.entity("root"), Some(old));
    assert_eq!(second.data()["title"], "Before");
    assert!(send(&mut ui, &mut second, "updateDataModel", json!({"value":{}})).is_err());
    first.clear(&mut ui);
    send(&mut ui, &mut first, "createSurface", root).unwrap();
    assert_ne!(first.entity("root"), Some(old));
    assert_eq!(first.activate(&mut ui, old).unwrap(), None);
    first.clear(&mut ui);
    second.clear(&mut ui);
    frame(&mut ui, &mut first);
    assert_eq!(ui.world.binding_stats().nodes, baseline);
}

#[test]
fn disabled_actions_and_malformed_context_cannot_dispatch() {
    let (mut ui, mut surface) = setup();
    send(&mut ui,&mut surface,"createSurface",json!({"components":[
        {"id":"root","component":"Button","child":"caption","action":{"event":{"name":"submit","context":{"query":{"@path":"/query"}}}},
        "@checks":[{"condition":{"@call":"required","args":{"value":{"@path":"/query"}}},"message":"Missing"}]},
        {"id":"caption","component":"Text","text":"Send"}
    ]})).unwrap();
    frame(&mut ui, &mut surface);
    let button = surface.entity("root").unwrap();
    assert!(surface.activate(&mut ui, button).unwrap().is_none());
    send(
        &mut ui,
        &mut surface,
        "updateDataModel",
        json!({"path":"/query","value":33}),
    )
    .unwrap();
    frame(&mut ui, &mut surface);
    assert!(surface.activate(&mut ui, button).is_err());
    send(
        &mut ui,
        &mut surface,
        "updateDataModel",
        json!({"path":"/query","value":"ok"}),
    )
    .unwrap();
    frame(&mut ui, &mut surface);
    assert!(surface.activate(&mut ui, button).unwrap().is_some());
    send(
        &mut ui,
        &mut surface,
        "updateDataModel",
        json!({"path":"/query","value":null}),
    )
    .unwrap();
    assert_eq!(surface.activate(&mut ui, button).unwrap(), None);
    surface.clear(&mut ui);
    assert_eq!(surface.activate(&mut ui, button).unwrap(), None);
}

#[test]
fn registered_component_uses_native_contract() {
    use syna_declarative::{
        Component, ComponentContract, Descriptor, Instance, Properties, Value as Property,
    };
    struct Badge(LabelHandle);

    impl ComponentContract for Badge {
        fn describe() -> Descriptor {
            Descriptor::new("badge").input::<String>("title")
        }
    }

    impl Component for Badge {
        fn mount(ui: &mut Ui, parent: Container, _properties: &Properties) -> Self {
            Self(parent.label(ui, ""))
        }
    }

    impl Instance for Badge {
        fn root(&self) -> Entity {
            self.0.0
        }

        fn update(&mut self, ui: &mut Ui, properties: &Properties, _frame: &mut Frame) {
            let Property::Text(title) = &properties["title"] else {
                panic!()
            };
            ui.world
                .set(self.root(), syna_core::Label::TEXT, title.clone())
                .unwrap();
        }
    }

    let (mut ui, _) = setup();
    let mut catalog = Catalog::default();
    catalog.component::<Badge>("local", "Badge").unwrap();
    let mut surface = Surface::new(ui.column(), catalog);
    let badge =
        json!({"id":"root","@catalogId":"local","component":"Badge","title":{"@path":"/title"}});
    send(
        &mut ui,
        &mut surface,
        "createSurface",
        json!({"components":[badge],"dataModel":{"title":"Verified"}}),
    )
    .unwrap();
    frame(&mut ui, &mut surface);
    let owner = surface.entity("root").unwrap();
    assert_eq!(ui.semantics(owner).unwrap().name, "Verified");
    assert!(
        send(
            &mut ui,
            &mut surface,
            "updateDataModel",
            json!({"path":"/title","value":true})
        )
        .is_err()
    );
    assert_eq!(surface.data()["title"], "Verified");
}

#[test]
fn reject_oversized_and_deep_messages_before_mount() {
    let (mut ui, mut surface) = setup();
    assert!(
        surface
            .receive(&mut ui, &" ".repeat(1024 * 1024 + 1))
            .is_err()
    );
    let components:Vec<_>=(0..60).map(|index|json!({"component":"Card","id":index.to_string(),"child":(index+1).to_string()})).collect();
    assert!(
        send(
            &mut ui,
            &mut surface,
            "createSurface",
            json!({"components":components})
        )
        .is_err()
    );
    assert!(surface.entity("root").is_none());
}

#[test]
fn incremental_and_fresh_trees_agree_and_idle_work_stops() {
    let (mut ui, mut surface) = setup();
    let mut definition = json!({"components":[{"id":"root","component":"Column","children":["heading","title"]},{"id":"heading","component":"Text","variant":"h1","text":"Title"},{"id":"title","component":"Text","text":{"@path":"/name"}}],"dataModel":{"name":"first"}});
    send(&mut ui, &mut surface, "createSurface", definition.clone()).unwrap();
    frame(&mut ui, &mut surface);
    let entity = surface.entity("title").unwrap();
    for name in ["second", "third", "a much longer line"] {
        send(
            &mut ui,
            &mut surface,
            "updateDataModel",
            json!({"path":"/name","value":name}),
        )
        .unwrap();
        frame(&mut ui, &mut surface);
        assert_eq!(surface.entity("title"), Some(entity));
        definition["dataModel"]["name"] = json!(name);
        let (mut reference, mut fresh) = setup();
        send(
            &mut reference,
            &mut fresh,
            "createSurface",
            definition.clone(),
        )
        .unwrap();
        frame(&mut reference, &mut fresh);
        let expected = fresh.entity("title").unwrap();
        assert_eq!(ui.semantics(entity), reference.semantics(expected));
        assert_eq!(
            ui.layout.allocated_slot(entity),
            reference.layout.allocated_slot(expected)
        );
        frame(&mut ui, &mut surface);
        assert_eq!(ui.binding_evaluations(), 0);
    }
}

#[test]
fn image_resolves_only_host_registered_vector_geometry() {
    use syna_core::{
        ImageSource, PaintStyle,
        painting::{PathEl, VectorImage, VectorOp},
    };
    let mut ui = Ui::default();
    let mut catalog = Catalog::default();
    let source = ImageSource::Vector(
        VectorImage {
            width: 16.,
            height: 16.,
            commands: [
                VectorOp::Solid(0xff0000ff),
                VectorOp::Path(PathEl::MoveTo((0., 0.).into())),
                VectorOp::Path(PathEl::LineTo((16., 0.).into())),
                VectorOp::Path(PathEl::LineTo((0., 16.).into())),
                VectorOp::Path(PathEl::ClosePath),
                VectorOp::Fill { even_odd: false },
            ]
            .into(),
        }
        .into(),
    );
    catalog.image("brand", source.clone());
    let mut surface = Surface::new(ui.column(), catalog);
    send(
        &mut ui,
        &mut surface,
        "createSurface",
        json!({"components":[
            {"id":"root","component":"Column","children":["logo","missing"]},
            {"id":"logo","component":"Image","url":"brand"},
            {"id":"missing","component":"Image","url":"unknown"}
        ]}),
    )
    .unwrap();
    frame(&mut ui, &mut surface);
    let resolve = |key| {
        ui.world
            .resolve(surface.entity(key).unwrap(), PaintStyle::IMAGE)
            .map(|property| property.value)
    };
    assert_eq!(resolve("logo"), Some(source));
    assert_eq!(resolve("missing"), None);
}
