use {
    super::*,
    syna_declarative::{
        Collection, Component, ComponentContract, Descriptor, Input, Instance, Properties,
        Registry, Screen, Type, Value, template::message,
    },
    syna_text_field::TextField,
};

#[cfg(feature = "generated")]
#[allow(dead_code)]
mod bindings {
    use super::*;

    include!(concat!(env!("OUT_DIR"), "/exports.rs"));
}

#[cfg(feature = "generated")]
use bindings::ScreenExports;
#[cfg(any(feature = "runtime", feature = "generated"))]
use syna_declarative::syntax::{Diagnostic, Document, Node};

pub(super) struct ToolbarButton {
    root: Entity,
    caption: Entity,
    text: Option<Expr>,
}

impl ComponentContract for ToolbarButton {
    fn describe() -> Descriptor {
        Descriptor::new("toolbar-button")
            .property("text", Type::Message, true)
            .input::<f32>("size")
            .event::<()>("click")
    }
}

impl Component for ToolbarButton {
    fn mount(ui: &mut Ui, parent: Container, _: &Properties) -> Self {
        let part = parent.child(
            ui,
            Flex {
                justify: Justify::Center,
                align: Align::Center,
                ..Default::default()
            },
        );
        ui.world
            .insert(part.0, syna::input::Interactive::default())
            .unwrap();
        let caption = label(ui, part, "", 15., Colors::LIGHT.surface);
        Self {
            root: part.0,
            caption,
            text: None,
        }
    }
}

impl Instance for ToolbarButton {
    fn root(&self) -> Entity {
        self.root
    }

    fn update(&mut self, ui: &mut Ui, properties: &Properties, _: &mut syna::animation::Frame) {
        let Value::Number(size) = properties["size"] else {
            unreachable!()
        };
        ui.world
            .set_style(self.caption, TextStyle::SIZE, size)
            .unwrap();
        let text = match &properties["text"] {
            Value::Message(value) => value.clone(),
            Value::Text(value) => Expr::Text(value.clone()),
            _ => unreachable!(),
        };
        if self.text.as_ref() != Some(&text) {
            ui.bind_message(LabelHandle(self.caption), message(&text));
            self.text = Some(text);
        }
    }
}

struct HeadingButton(Entity);

impl ComponentContract for HeadingButton {
    fn describe() -> Descriptor {
        Descriptor::new("heading-button")
            .input::<String>("text")
            .event::<()>("click")
    }
}

impl Component for HeadingButton {
    fn mount(ui: &mut Ui, parent: Container, properties: &Properties) -> Self {
        let Value::Text(title) = &properties["text"] else {
            unreachable!()
        };
        let entity = label(ui, parent, title, 14., Colors::LIGHT.text);
        ui.world.set(entity, TextStyle::SINGLE_LINE, true).unwrap();
        ui.world
            .set_style(entity, PaintStyle::GROUP_OPACITY, 1.)
            .unwrap();
        animate(ui, entity);
        Self(entity)
    }
}

impl Instance for HeadingButton {
    fn root(&self) -> Entity {
        self.0
    }

    fn update(&mut self, ui: &mut Ui, properties: &Properties, _: &mut syna::animation::Frame) {
        let Value::Text(title) = &properties["text"] else {
            unreachable!()
        };
        if ui.world.get::<Label>(self.0).unwrap().text() != title {
            ui.world.set(self.0, Label::TEXT, title.clone()).unwrap();
        }
    }
}

#[cfg(any(feature = "runtime", feature = "generated"))]
fn bundled() -> Document {
    #[cfg(feature = "generated")]
    {
        include!(concat!(env!("OUT_DIR"), "/reader.rs"))
    }
    #[cfg(not(feature = "generated"))]
    {
        crate::frontend::parse(crate::frontend::PATH, crate::frontend::SOURCE)
            .expect("bundled reader")
    }
}

#[cfg(all(feature = "runtime", feature = "reload"))]
fn recovery() -> Document {
    syna_declarative::syntax::parse("src/recovery.syna", include_str!("recovery.syna"))
        .expect("recovery screen")
}

#[cfg(any(feature = "runtime", feature = "generated"))]
fn load() -> Result<Document, Diagnostic> {
    #[cfg(feature = "runtime")]
    if !cfg!(feature = "generated") || std::env::var_os("SYNA_READER").is_some() {
        let path = std::env::var_os("SYNA_READER")
            .map(std::path::PathBuf::from)
            .unwrap_or_else(|| {
                std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join(crate::frontend::PATH)
            });
        let file = path.display().to_string();
        let source = std::fs::read_to_string(&path).map_err(|error| {
            Diagnostic::new(
                &file,
                syna_declarative::syntax::Span {
                    bytes: 0..0,
                    line: 1,
                    column: 1,
                },
                error.to_string(),
            )
        })?;
        return crate::frontend::parse(&file, &source);
    }
    Ok(bundled())
}

// The reader keeps these handles for its lifetime. Reject conditional or
// ambiguous replacements before reconciliation can invalidate them.
#[cfg(any(feature = "runtime", feature = "generated"))]
fn install(
    screen: &mut Screen<&'static str>,
    ui: &mut Ui,
    document: &Document,
) -> Result<(), Diagnostic> {
    validate(document).inspect_err(|error| screen.report(ui, error))?;
    screen.reconcile(ui, document)
}

#[cfg(any(feature = "runtime", feature = "generated"))]
pub(super) fn validate(document: &Document) -> Result<(), Diagnostic> {
    fn collect<'a>(node: &'a Node, conditional: bool, keys: &mut Vec<(&'a str, &'a str, bool)>) {
        let conditional = conditional || matches!(node.name.as_str(), "if" | "else" | "for");
        for property in &node.properties {
            if property.name == "key"
                && let Expr::Text(key) = &property.value
            {
                keys.push((key, &node.name, conditional));
            }
        }
        for child in &node.children {
            collect(child, conditional, keys);
        }
    }
    let mut keys = vec![];
    collect(&document.root, false, &mut keys);
    for (key, name) in [
        ("pane", "stack"),
        ("divider", "absolute"),
        ("document", "markdown-view"),
        ("outline", "column"),
        ("status", "column"),
        ("theme", "toolbar-button"),
        ("type", "toolbar-button"),
        ("mode", "toolbar-button"),
        ("top", "toolbar-button"),
    ] {
        let mut matches = keys
            .iter()
            .filter(|&&(candidate, component, _)| candidate == key && component == name);
        if !matches.next().is_some_and(|entry| !entry.2) || matches.next().is_some() {
            let error = Diagnostic::new(
                &document.file,
                document.root.span.clone(),
                format!("Reader requires one unconditional {name} with key {key}"),
            );
            return Err(error);
        }
    }
    Ok(())
}

pub(crate) struct Markup {
    pub screen: Screen<&'static str>,
    pub width: Signal<f32>,
    pub open: Signal<bool>,
    pub missed: Signal<bool>,
    pub visible: Collection,
}

impl Markup {
    pub fn new(ui: &mut Ui, root: Container, source: String, gender: &str) -> Self {
        let width = ui.world.signal(0.);
        let open = ui.world.signal(false);
        let missed = ui.world.signal(false);
        let visible = Collection::new(ui, vec![]);
        let mut registry = Registry::default();
        registry.component::<MarkdownView>();
        registry.component::<ToolbarButton>();
        registry.component::<HeadingButton>();
        registry.input("viewport.width", Input::Number(width));
        registry.input("find.open", Input::Bool(open));
        registry.input("find.missed", Input::Bool(missed));
        for (name, value) in [
            ("initial.source", source),
            ("editor.gender", gender.to_owned()),
            ("editor.name", "Alex".to_owned()),
        ] {
            registry.input(name, Input::Text(ui.world.signal(value)));
        }
        registry.observe_collection(
            "outline.visible",
            &[("id", Type::Id), ("title", Type::Text)],
            visible,
        );
        registry.typed_command("navigate", &[Type::Id], "navigate");
        for name in ["theme", "typography", "toggle", "top"] {
            registry.command(name, name);
        }
        let registry = Arc::new(registry);
        let mut screen = if cfg!(any(debug_assertions, feature = "reload")) {
            registry.development(root, root)
        } else {
            registry.screen(root)
        };
        #[cfg(any(feature = "runtime", feature = "generated"))]
        if let Err(error) = load().and_then(|document| install(&mut screen, ui, &document)) {
            eprintln!("{error}");
            #[cfg(feature = "reload")]
            let fallback = recovery();
            #[cfg(not(feature = "reload"))]
            let fallback = bundled();
            install(&mut screen, ui, &fallback).expect("valid bundled reader");
            screen.report(ui, &error);
        }
        #[cfg(not(any(feature = "runtime", feature = "generated")))]
        screen
            .reconcile(ui, crate::frontend::compose(width))
            .expect("valid compiled reader");
        Self {
            screen,
            width,
            open,
            missed,
            visible,
        }
    }

    fn document_handle(&self) -> syna_declarative::Handle<MarkdownView> {
        #[cfg(feature = "generated")]
        return self.screen.document_markdown_view().unwrap();
        #[cfg(not(feature = "generated"))]
        self.screen
            .typed_export::<MarkdownView>("document", "markdown-view")
            .unwrap()
    }

    fn button(&self, key: &str) -> &ToolbarButton {
        self.screen
            .instance(
                self.screen
                    .typed_export::<ToolbarButton>(key, "toolbar-button")
                    .unwrap(),
            )
            .unwrap()
    }

    pub fn caption(&self, owner: Entity) -> Entity {
        ["theme", "type", "mode", "top"]
            .into_iter()
            .map(|key| self.button(key))
            .find(|button| button.root == owner)
            .unwrap()
            .caption
    }

    pub fn control(&self, key: &str) -> Container {
        Container(self.button(key).root)
    }

    pub fn field(&self) -> Option<&syna_text_field::MountedField> {
        self.screen
            .field_ref(self.screen.export::<TextField>("find").ok()?.entity)
    }
}

impl core::ops::Deref for Markup {
    type Target = MarkdownView;

    fn deref(&self) -> &MarkdownView {
        self.screen.instance(self.document_handle()).unwrap()
    }
}

impl core::ops::DerefMut for Markup {
    fn deref_mut(&mut self) -> &mut MarkdownView {
        self.screen.instance_mut(self.document_handle()).unwrap()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg(any(feature = "runtime", feature = "generated"))]
    #[test]
    #[ignore = "release reader startup comparison"]
    fn phase36_startup() {
        use {core::hint::black_box, std::time::Instant};
        let mut loads = Vec::new();
        let mut frames = Vec::new();
        for _ in 0..31 {
            let start = Instant::now();
            let document = black_box(load().unwrap());
            loads.push(start.elapsed());
            drop(document);
            let start = Instant::now();
            let mut reader = Reader::with_gender(crate::SAMPLE.into(), "female");
            reader.resize(Size {
                width: 800.,
                height: 440.,
            });
            black_box(reader.frame());
            frames.push(start.elapsed());
        }
        loads.sort();
        frames.sort();
        eprintln!(
            "load p50 {:?} p95 {:?}, first frame p50 {:?} p95 {:?}",
            loads[15], loads[29], frames[15], frames[29]
        );
    }

    #[cfg(all(feature = "runtime", feature = "reload"))]
    #[test]
    fn recovery_screen_can_return_to_the_reader() {
        let mut reader = Reader::with_gender(crate::SAMPLE.into(), "female");
        let entity = reader.view.root();
        for document in [recovery(), bundled()] {
            validate(&document).unwrap();
            reader
                .view
                .screen
                .reload(&mut reader.ui, &document, &Default::default(), false)
                .unwrap();
            reader.frame();
            assert_eq!(reader.view.root(), entity);
        }
    }

    #[cfg(all(feature = "reload", not(feature = "runtime")))]
    #[test]
    fn compiled_reader_preserves_the_live_editor_through_style_reload() {
        use syna::host::{
            Application,
            reload::{Outcome, Patches, Snapshot},
        };

        let mut reader = Reader::with_gender(crate::SAMPLE.into(), "female");
        reader.resize(Size {
            width: 800.,
            height: 440.,
        });
        reader.frame();
        reader.toggle();
        reader.edit(Command::Custom(Edit::Insert("தமிழ் draft".into())));
        reader.frame();
        let owner = reader.view.root();
        let selection = reader.view.selection();
        let draft = reader.view.source().to_string();
        let mut development = reader.development().unwrap();
        for (revision, style, expected) in [
            (1, "toolbar-button { color: red }", Outcome::Applied),
            (2, "toolbar-button { nonsense: 42 }", Outcome::Rejected),
            (3, "toolbar-button { color: blue }", Outcome::Applied),
        ] {
            let mut snapshot = Snapshot::read(revision, development.paths());
            let stylesheet = snapshot
                .files
                .iter_mut()
                .find(|(path, _)| path.ends_with("reader.scss"))
                .unwrap();
            stylesheet.1 = Ok(style.into());
            development.apply_snapshot(&mut reader, snapshot);
            reader.frame();
            let patch = reader
                .ui
                .world
                .resolve(reader.root.0, Patches::LATEST)
                .unwrap()
                .value;
            assert_eq!(patch.outcome, expected, "{patch:?}");
            assert_eq!(reader.view.root(), owner);
            assert_eq!(reader.view.selection(), selection);
            assert_eq!(reader.view.source().to_string(), draft);
            assert!(reader.editor_focused());
        }
        reader.edit(Command::Undo);
        assert_eq!(reader.view.source().to_string(), crate::SAMPLE);
    }

    #[test]
    fn layout_boundaries_preserve_the_editor_and_composition() {
        let mut reader = Reader::with_gender(crate::SAMPLE.into(), "female");
        let root = reader.view.root();
        reader.resize(Size {
            width: 800.,
            height: 440.,
        });
        reader.frame();
        reader.toggle();
        reader.preedit("தமிழ்".into(), None);
        for (width, side, footer) in [
            (740., 224., 64.),
            (739., 0., 64.),
            (560., 0., 64.),
            (559., 0., 110.),
            (800., 224., 64.),
        ] {
            reader.resize(Size {
                width,
                height: 440.,
            });
            reader.frame();
            assert_eq!(reader.side, side);
            assert_eq!(reader.footer(), footer);
            assert_eq!(reader.view.root(), root);
            assert!(reader.view.editing());
            assert!(reader.view.composing());
        }
    }

    #[test]
    fn reordered_headings_keep_routes_and_removed_find_loses_focus() {
        use syna::host::{Key, Modifiers, NamedKey};
        let mut reader = Reader::with_gender(crate::SAMPLE.into(), "female");
        reader.resize(Size {
            width: 800.,
            height: 440.,
        });
        reader.frame();
        let first = reader.outline[0].1;
        let arguments = reader
            .view
            .screen
            .event(&reader.ui, first, "click")
            .unwrap()
            .1
            .to_vec();
        reader.view.visible.move_row(&mut reader.ui, 0, 1).unwrap();
        reader.view.screen.flush(&mut reader.ui).unwrap();
        assert_eq!(
            reader.ui.world.children(reader.sidebar.0).nth(1),
            Some(first)
        );
        assert_eq!(
            reader
                .view
                .screen
                .event(&reader.ui, first, "click")
                .unwrap()
                .1,
            arguments
        );
        reader.key(
            &Key::Character("f".into()),
            None,
            Modifiers {
                control: true,
                ..Default::default()
            },
            false,
        );
        reader.frame();
        let field = reader.find.as_ref().unwrap().field;
        assert!(reader.find_focused());
        reader.key(
            &Key::Named(NamedKey::Escape),
            None,
            Modifiers::default(),
            false,
        );
        reader.frame();
        assert!(!reader.ui.world.contains(field));
        assert_ne!(reader.ui.input().focus(), Some(field));
        assert!(reader.view.field().is_none());
    }

    #[cfg(feature = "runtime")]
    include!(concat!(env!("CARGO_MANIFEST_DIR"), "/src/markup_tests.rs"));

    #[cfg(all(feature = "runtime", feature = "generated"))]
    #[test]
    fn generated_and_parsed_descriptions_match() {
        let generated: Document = include!(concat!(env!("OUT_DIR"), "/reader.rs"));
        let parsed =
            crate::frontend::parse(crate::frontend::PATH, crate::frontend::SOURCE).unwrap();
        assert_eq!(generated, parsed);
    }
}
