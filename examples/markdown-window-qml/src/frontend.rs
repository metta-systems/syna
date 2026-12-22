use crate::{
    qml::{Importer, Kind},
    syntax::{Diagnostic, Document, Expr},
};

pub const PATH: &str = "src/reader.qml";
#[cfg(any(test, not(feature = "generated")))]
pub const SOURCE: &str = include_str!("reader.qml");

pub fn parse(file: &str, source: &str) -> Result<Document, Diagnostic> {
    use Kind::{Bool, Model, Number, Tracks};
    let mut importer = Importer::default();
    for (class, target) in [
        ("Pane", "stack"),
        ("Tracks", "grid"),
        ("ReaderColumn", "column"),
        ("Absolute", "absolute"),
        ("MarkdownView", "markdown-view"),
        ("ToolbarButton", "toolbar-button"),
        ("HeadingButton", "heading-button"),
        ("SearchField", "text-field"),
    ] {
        importer.component("controls", class, target);
    }
    for (name, target, kind) in [
        ("x", "absolute.left", Number),
        ("y", "absolute.top", Number),
        ("height", "absolute.height", Number),
        ("width", "absolute.width", Number),
        ("insetBottom", "absolute.bottom", Number),
        ("insetRight", "absolute.right", Number),
        ("gridColumn", "grid.column", Number),
        ("gridRowSpan", "grid.row_span", Number),
        ("paddingTop", "top", Number),
        ("paddingLeft", "left", Number),
        ("paddingRight", "right", Number),
        ("fontSize", "size", Number),
        ("center", "center", Bool),
        ("source", "source", Kind::String),
        ("text", "text", Kind::String),
        ("rows", "rows", Tracks),
        ("columns", "columns", Tracks),
    ] {
        importer.property(name, target, kind);
    }
    for (input, kind, port) in [
        ("viewportWidth", Number, "viewport.width"),
        ("headings", Model, "outline.visible"),
        ("initialSource", Kind::String, "initial.source"),
        ("editing", Bool, "document.editing"),
        ("findOpen", Bool, "find.open"),
        ("findMissed", Bool, "find.missed"),
    ] {
        importer.input(input, kind, port);
    }
    importer.value(
        "wordCount",
        Kind::String,
        Expr::Localized(
            "{count} words".into(),
            None,
            vec![("count".into(), Expr::Reference("document.words".into()))],
        ),
    );
    importer.value(
        "lastEditor",
        Kind::String,
        Expr::Localized(
            "Last edited by {author}".into(),
            None,
            vec![
                ("author".into(), Expr::Reference("editor.name".into())),
                ("gender".into(), Expr::Reference("editor.gender".into())),
            ],
        ),
    );
    importer.id_signal("navigate", "navigate");
    for (signal, command) in [
        ("switchTheme", "theme"),
        ("typography", "typography"),
        ("toggle", "toggle"),
        ("scrollTop", "top"),
    ] {
        importer.signal(signal, command);
    }
    importer.parse(file, source)
}
