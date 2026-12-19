use super::*;
use syna_declarative::{
    syntax::{Document, Expr},
    template::{Element, Fields, Kind::*, Model, Schema},
};

#[cfg(not(any(feature = "runtime", feature = "generated")))]
compile_error!("enable runtime or generated");

fn load() -> Document {
    #[cfg(feature = "runtime")]
    if !cfg!(feature = "generated") || std::env::var_os("SYNA_READER").is_some() {
        let path = std::env::var_os("SYNA_READER")
            .map(std::path::PathBuf::from)
            .unwrap_or_else(|| {
                std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src/reader.syna")
            });
        let source = std::fs::read_to_string(&path)
            .unwrap_or_else(|error| panic!("{} {error}", path.display()));
        return syna_declarative::syntax::parse(&path.display().to_string(), &source)
            .unwrap_or_else(|error| panic!("{error}"));
    }
    #[cfg(feature = "generated")]
    {
        include!(concat!(env!("OUT_DIR"), "/reader.rs"))
    }
    #[cfg(not(feature = "generated"))]
    unreachable!()
}

fn schema() -> Schema {
    let mut schema = Schema::default();
    schema.outputs("viewport", &[("width", Number)]);
    schema.outputs("document", &[("words", Number), ("editing", Bool)]);
    schema.outputs("find", &[("open", Bool), ("missed", Bool)]);
    schema.outputs("editor", &[("name", Text), ("gender", Text)]);
    schema.collection("outline.visible", &[("id", Id), ("title", Text)]);
    schema.command("navigate", &[Id]);
    for name in ["theme", "typography", "toggle", "top"] {
        schema.command(name, &[])
    }
    schema.component("stack", &[]);
    schema.component("grid", &[("columns", Tracks), ("rows", Tracks)]);
    schema.component(
        "column",
        &[
            ("gap", Number),
            ("top", Number),
            ("left", Number),
            ("right", Number),
        ],
    );
    schema.component("heading-button", &[("text", Text), ("on click", Handler)]);
    schema.component(
        "markdown-view",
        &[("grid.column", Number), ("footer", Number)],
    );
    schema.component("absolute", &[]);
    schema.component(
        "button",
        &[
            ("text", Message),
            ("size", Number),
            ("width", Number),
            ("height", Number),
            ("absolute.bottom", Number),
            ("on click", Handler),
        ],
    );
    schema.optional(
        "button",
        &[("absolute.left", Number), ("absolute.right", Number)],
    );
    schema.component(
        "row",
        &[
            ("gap", Number),
            ("absolute.left", Number),
            ("absolute.right", Number),
            ("absolute.bottom", Number),
            ("height", Number),
        ],
    );
    schema.component("label", &[("text", Message)]);
    schema.component("text-field", &[("name", Message), ("caption", Message)]);
    schema
}
pub(super) struct Markup {
    document: Document,
    schema: Schema,
    model: Model,
    tree: Element,
}
impl Markup {
    pub fn new(gender: &str) -> Self {
        let schema = schema();
        let document = load();
        let mut model = Model::default();
        for (port, value) in [
            ("viewport.width", Expr::Number(0.)),
            ("document.words", Expr::Number(0.)),
            ("document.editing", Expr::Bool(false)),
            ("find.open", Expr::Bool(false)),
            ("find.missed", Expr::Bool(false)),
            ("editor.name", Expr::Text("Alex".into())),
            ("editor.gender", Expr::Text(gender.into())),
        ] {
            model.values.insert(port.into(), value);
        }
        model.collections.insert("outline.visible".into(), vec![]);
        let tree = schema
            .resolve(&document, &model)
            .unwrap_or_else(|error| panic!("{error}"));
        Self {
            document,
            schema,
            model,
            tree,
        }
    }
    fn refresh(&mut self) {
        self.tree = self
            .schema
            .resolve(&self.document, &self.model)
            .unwrap_or_else(|error| panic!("{error}"));
    }
    pub fn set(&mut self, name: &str, value: Expr) {
        let current = self.model.values.get_mut(name).unwrap();
        if *current != value {
            *current = value;
            self.refresh();
        }
    }
    pub fn headings(&mut self, rows: Vec<Fields>) {
        let current = self.model.collections.get_mut("outline.visible").unwrap();
        if *current != rows {
            *current = rows;
            self.refresh();
        }
    }
    pub fn grid(&self) -> &Element {
        self.tree.child("grid").unwrap()
    }
    pub fn layout(&self) -> Grid {
        Grid::new(self.grid().tracks("columns"), self.grid().tracks("rows"))
    }
    pub fn outline(&self) -> &Element {
        self.grid().child("outline").unwrap()
    }
    pub fn view(&self) -> &Element {
        self.grid().child("document").unwrap()
    }
    pub fn controls(&self) -> &Element {
        self.tree.child("controls").unwrap()
    }
    pub fn control(&self, key: &str) -> &Element {
        self.controls().child(key).unwrap()
    }
    pub fn status(&self) -> &Element {
        self.control("status")
    }
    pub fn placement(&self) -> AbsolutePlacement {
        self.status().absolute_placement()
    }
    pub fn labels(&self, ui: &mut Ui, status: Container) -> (LabelHandle, LabelHandle) {
        let mut labels = std::collections::BTreeMap::new();
        for node in &self.status().children {
            let label = status.label(ui, "");
            ui.bind_message(label, node.message("text"));
            labels.insert(node.key.as_str(), label);
        }
        (labels["count"], labels["editor"])
    }
}

#[cfg(test)]
mod tests {
    use super::*;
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
    #[cfg(all(feature = "runtime", feature = "generated"))]
    #[test]
    fn generated_and_parsed_descriptions_match() {
        let generated: Document = include!(concat!(env!("OUT_DIR"), "/reader.rs"));
        let parsed =
            syna_declarative::syntax::parse("src/reader.syna", include_str!("../reader.syna"))
                .unwrap();
        assert_eq!(generated, parsed);
    }
}
