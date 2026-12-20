use crate::syntax::{Diagnostic, Document, Expr};

pub const PATH: &str = "src/reader.slint";
#[cfg(any(test, not(feature = "generated")))]
pub const SOURCE: &str = include_str!("reader.slint");

pub fn parse(file: &str, source: &str) -> Result<Document, Diagnostic> {
    let mut importer = crate::slint::Importer::default();
    importer.record("controls.slint", "Heading");
    for (name, target) in [
        ("Stack", "stack"),
        ("Tracks", "grid"),
        ("Column", "column"),
        ("Absolute", "absolute"),
        ("MarkdownView", "markdown-view"),
        ("ToolbarButton", "toolbar-button"),
        ("HeadingButton", "heading-button"),
        ("SearchField", "text-field"),
    ] {
        importer.component("controls.slint", name, target);
    }
    for (input, kind, port) in [
        ("viewport-width", "float", "viewport.width"),
        ("headings", "[Heading]", "outline.visible"),
        ("initial-source", "string", "initial.source"),
        ("editing", "bool", "document.editing"),
        ("find-open", "bool", "find.open"),
        ("find-missed", "bool", "find.missed"),
    ] {
        importer.input(input, kind, Expr::Reference(port.into()));
    }
    importer.input(
        "word-count",
        "string",
        Expr::Localized(
            "{count} words".into(),
            None,
            vec![("count".into(), Expr::Reference("document.words".into()))],
        ),
    );
    importer.input(
        "last-editor",
        "string",
        Expr::Localized(
            "Last edited by {author}".into(),
            None,
            vec![
                ("author".into(), Expr::Reference("editor.name".into())),
                ("gender".into(), Expr::Reference("editor.gender".into())),
            ],
        ),
    );
    importer.parse(file, source)
}
