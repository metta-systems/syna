use {
    super::*,
    core::cell::Cell,
    std::{rc::Rc, sync::Arc},
};

#[test]
fn native_bindings_track_only_live_reads_and_release_captures() {
    let (mut ui, parent, title, dirty) = setup();
    let registry = Arc::new(registry(title, dirty));
    let baseline = ui.world.binding_stats().nodes;
    let reads = Rc::new(Cell::new(0));
    let tracker = reads.clone();
    let document = syna::rsx! {
        Column {
            Button { key: "save",
                text: move |cx| {
                    tracker.set(tracker.get() + 1);
                    if cx.read(dirty)? {
                        format!("Save {}", cx.read(title)?)
                    } else {
                        String::from("Saved")
                    }
                },
                onclick: move |event| event.ui.world.set_signal(dirty, true).unwrap()
            }
        }
    };
    let mut screen = registry.mount(&mut ui, parent, document).unwrap();
    let save = screen.entity(&["save"]).unwrap();
    refresh(&mut ui, &mut screen, &mut Window::default());
    assert_eq!(ui.semantics(save).unwrap().name, "Saved");
    let before = reads.get();
    ui.world.set_signal(title, "changed".into()).unwrap();
    screen.flush(&mut ui).unwrap();
    assert_eq!(reads.get(), before);
    assert!(screen.dispatch_callback(&mut ui, save, "click"));
    screen.flush(&mut ui).unwrap();
    refresh(&mut ui, &mut screen, &mut Window::default());
    assert_eq!(ui.semantics(save).unwrap().name, "Save changed");
    ui.world.set_signal(dirty, false).unwrap();
    screen.flush(&mut ui).unwrap();
    let before = reads.get();
    ui.world.set_signal(title, "again".into()).unwrap();
    screen.flush(&mut ui).unwrap();
    assert_eq!(reads.get(), before);
    screen.unmount(&mut ui);
    assert_eq!(Rc::strong_count(&reads), 1);
    assert_eq!(ui.world.binding_stats().nodes, baseline);
}

#[test]
fn native_reconciliation_validates_before_replacing_the_live_callbacks() {
    let (mut ui, parent, title, dirty) = setup();
    let registry = Arc::new(registry(title, dirty));
    let clicks = Rc::new(Cell::new(0));
    let button = |increment| {
        let target = clicks.clone();
        syna::view! {
            <Button key="save" text={move |cx| cx.read(title)?}
                on:click=move |_| target.set(target.get() + increment) />
        }
    };
    let mut screen = registry.mount(&mut ui, parent, button(1)).unwrap();
    let save = screen.entity(&[]).unwrap();
    let baseline = ui.world.binding_stats().nodes;
    let missing = ui.world.signal(String::new());
    ui.world.remove_signal(missing);
    let rejected = clicks.clone();
    let invalid = syna::rsx! {
        Button { key: "save", text: move |cx| cx.read(missing)?, onclick: move |_| rejected.set(90) }
    };
    assert!(screen.reconcile(&mut ui, invalid).is_err());
    assert_eq!(ui.world.binding_stats().nodes, baseline);
    assert_eq!(Rc::strong_count(&clicks), 2);
    assert!(screen.dispatch_callback(&mut ui, save, "click"));
    assert_eq!(clicks.get(), 1);
    screen.reconcile(&mut ui, button(10)).unwrap();
    assert_eq!(screen.entity(&[]), Some(save));
    assert_eq!(Rc::strong_count(&clicks), 2);
    assert!(screen.dispatch_callback(&mut ui, save, "click"));
    assert_eq!(clicks.get(), 11);
    let reload = button(100);
    let report = screen
        .reload(&mut ui, reload, &Default::default(), false)
        .unwrap();
    assert_eq!(report.retained, 1);
    assert_eq!(Rc::strong_count(&clicks), 2);
    assert!(screen.dispatch_callback(&mut ui, save, "click"));
    assert_eq!(clicks.get(), 111);
    screen.unmount(&mut ui);
    assert_eq!(Rc::strong_count(&clicks), 1);
}

#[test]
fn shared_registry_keeps_handlers_local_and_portable_dispatch_consumes_only_inline_clicks() {
    use syna::{headless::MemoryClipboard, host, messaging::Handler};
    struct Probe {
        ui: Ui,
        screen: syna_declarative::Screen<Command<()>>,
        extractor: Extractor,
        commands: Vec<Command<()>>,
    }

    impl Handler<(), host::HostContext<'_>> for Probe {
        fn handle(&mut self, (): (), _: &mut host::HostContext) {}
    }

    impl host::Application for Probe {
        type Message = ();
        fn ui(&self) -> &Ui {
            &self.ui
        }

        fn resources(&mut self) -> (&mut Ui, &mut Extractor) {
            (&mut self.ui, &mut self.extractor)
        }

        fn event(&mut self, event: host::Event, host: &mut host::HostContext) {
            if let Some(action) = self.screen.dispatch(&mut self.ui, event, host) {
                self.commands
                    .push(*self.screen.command(&self.ui, action).unwrap());
            }
        }

        fn frame(&mut self, _: &mut host::HostContext) -> host::Frame {
            host::Frame::default()
        }
    }

    let (mut ui, parent, title, dirty) = setup();
    let registry = Arc::new(registry(title, dirty));
    let button = |target: Rc<Cell<usize>>| {
        syna::rsx! {
            Column {
                Button { key: "inline", text: "Increment", enabled: document.dirty,
                    onclick: move |_| target.set(target.get() + 1)
                }
                Button { key: "named", text: "Save", onclick: save }
            }
        }
    };
    let first = Rc::new(Cell::new(0));
    let second = Rc::new(Cell::new(0));
    let mut screen = registry
        .mount(&mut ui, parent, button(first.clone()))
        .unwrap();
    let another = registry
        .mount(&mut ui, parent, button(second.clone()))
        .unwrap();
    let owner = screen.entity(&["inline"]).unwrap();
    let named = screen.entity(&["named"]).unwrap();
    let mut tree = Window::default();
    refresh(&mut ui, &mut screen, &mut tree);
    assert!(!screen.dispatch_callback(&mut ui, owner, "click"));
    ui.world.set_signal(dirty, true).unwrap();
    refresh(&mut ui, &mut screen, &mut tree);
    let mut window = host::Window::new(
        Probe {
            ui,
            screen,
            extractor: Extractor::default(),
            commands: vec![],
        },
        || {},
    );
    let mut clipboard = MemoryClipboard::default();
    for entity in [owner, named] {
        let id = tree.id(entity, syna::a11y::ROOT).unwrap();
        let request = tree
            .request(&window.app.ui.world, id, syna::a11y::Action::Click, None)
            .unwrap();
        window.event(host::Event::Access(request), Duration::ZERO, &mut clipboard);
    }
    assert_eq!(window.app.commands, [Command::Save]);
    assert_eq!(first.get(), 1);
    assert_eq!(second.get(), 0);
    another.unmount(&mut window.app.ui);
    assert_eq!(Rc::strong_count(&second), 1);
    window.app.screen.unmount(&mut window.app.ui);
    assert_eq!(Rc::strong_count(&first), 1);
}

#[test]
fn native_layout_validates_actual_values_and_skips_inactive_reads() {
    let (mut ui, parent, title, dirty) = setup();
    let registry = Arc::new(registry(title, dirty));
    let columns = ui.world.signal(2.0_f32);
    let dormant = ui.world.signal(String::new());
    ui.world.remove_signal(dormant);
    let grid = syna::rsx! {
        Grid { columns: move |cx| cx.read(columns)?, rows: 1,
            if false {
                Label { key: "never", text: move |cx| cx.read(dormant)? }
            }
            if document.dirty {
                Label { key: "hidden", text: move |cx| cx.read(dormant)? }
            }
        }
    };
    let mut screen = registry.mount(&mut ui, parent, grid).unwrap();
    let root = screen.entity(&[]).unwrap();
    let invalid = syna::view! { <Grid columns={move || 0.0_f32} rows=1 /> };
    assert!(screen.reconcile(&mut ui, invalid).is_err());
    assert_eq!(screen.entity(&[]), Some(root));
    ui.world.set_signal(columns, 3.).unwrap();
    screen.flush(&mut ui).unwrap();
    assert_eq!(screen.flush_stats().changed, 1);
    screen.unmount(&mut ui);
}
