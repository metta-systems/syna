#[path = "../../markdown-common/declarative/qml_ports.rs"]
mod reader_qml;
#[path = "../../markdown-common/declarative/slint_ports.rs"]
mod reader_slint;
#[path = "../../markdown-common/declarative/xml_ports.rs"]
mod reader_xml;

use {
    std::path::Path,
    syna::{gtkbuilder, qml, qtdesigner, slint},
    syna_declarative::syntax::{
        self, Document, Expr, lexer,
        xml::{self, Binding},
    },
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Format {
    Syna,
    Qml,
    Designer,
    Gtk3,
    Gtk4,
    Slint,
}

impl Format {
    pub const ALL: [Self; 6] = [
        Self::Syna,
        Self::Qml,
        Self::Designer,
        Self::Gtk3,
        Self::Gtk4,
        Self::Slint,
    ];
    pub fn name(self) -> &'static str {
        match self {
            Self::Syna => "Syna",
            Self::Qml => "QML",
            Self::Designer => "Qt Designer",
            Self::Gtk3 => "GTK 3",
            Self::Gtk4 => "GTK 4",
            Self::Slint => "Slint",
        }
    }

    pub fn extension(self) -> &'static str {
        match self {
            Self::Syna => "syna",
            Self::Qml => "qml",
            Self::Slint => "slint",
            _ => "ui",
        }
    }

    pub fn detect(path: &Path, source: &str) -> Result<Self, String> {
        match path
            .extension()
            .and_then(|s| s.to_str())
            .unwrap_or_default()
            .to_ascii_lowercase()
            .as_str()
        {
            "syna" => Ok(Self::Syna),
            "qml" => Ok(Self::Qml),
            "slint" => Ok(Self::Slint),
            "ui" => Self::xml_format(source),
            _ => Err("Choose a .syna, .qml, .slint or .ui file.".into()),
        }
    }

    fn xml_format(source: &str) -> Result<Self, String> {
        let xml = xml::parse("form.ui", source).map_err(|error| error.to_string())?;
        let root = xml.root_element();
        if root.has_tag_name("ui") {
            return Ok(Self::Designer);
        }
        if root.has_tag_name("interface") {
            for item in xml::elements(root).filter(|child| child.has_tag_name("requires")) {
                match (
                    item.attribute("lib"),
                    item.attribute("version")
                        .and_then(|version| version.split('.').next()),
                ) {
                    (Some("gtk+"), Some("3")) => return Ok(Self::Gtk3),
                    (Some("gtk"), Some("4")) => return Ok(Self::Gtk4),
                    _ => (),
                }
            }
        }
        Err("Expected Qt Designer <ui> or a GtkBuilder interface declaring GTK 3 or 4.".into())
    }

    pub fn parse(self, source: &str) -> Result<Document, String> {
        let source = source.trim_start_matches('\u{feff}');
        let file = format!("preview.{}", self.extension());
        match self {
            Self::Syna => syntax::parse(&file, source),
            Self::Gtk3 | Self::Gtk4 | Self::Designer => {
                let xml = xml::parse(&file, source).map_err(|error| error.to_string())?;
                let names: std::collections::BTreeSet<_> = xml
                    .descendants()
                    .filter_map(|element| {
                        element.attribute(if self == Self::Designer { "name" } else { "id" })
                    })
                    .collect();
                let reader = [
                    "surface", "pane", "tracks", "document", "controls", "divider",
                ]
                .iter()
                .all(|name| names.contains(name));
                if self == Self::Designer {
                    let mut importer = qtdesigner::Importer::default();
                    if reader {
                        reader_xml::bind(|object, binding| importer.bind(object, binding));
                    }
                    importer.parse(&file, source)
                } else {
                    let mut importer = gtkbuilder::Importer::default();
                    if reader {
                        reader_xml::bind(|object, binding| importer.bind(object, binding));
                    }
                    importer.parse(&file, source)
                }
            }
            Self::Qml | Self::Slint => {
                // Resolve declared input ports without loading application code.
                let tokens = lexer::tokens(&file, source).map_err(|error| error.to_string())?;
                let words: Vec<_> = tokens.iter().map(|token| token.text).collect();
                // Reader component interfaces are declared in the same port maps used by the apps.
                if words.contains(&"MarkdownView") {
                    if self == Self::Slint && words.contains(&r#""controls.slint""#) {
                        return reader_slint::parse(&file, source)
                            .map_err(|error| error.to_string());
                    }
                    if self == Self::Qml && words.contains(&r#""controls""#) {
                        return reader_qml::parse(&file, source).map_err(|error| error.to_string());
                    }
                }
                let mut quick = qml::Importer::default();
                let mut slint = slint::Importer::default();
                let mut records = std::collections::BTreeMap::new();
                for index in 0..words.len() {
                    if let ["import", "{", rest @ ..] = &words[index..]
                        && let Some(end) = rest.iter().position(|word| *word == "}")
                        && let ["}", "from", file, ..] = &rest[end..]
                    {
                        for &name in &rest[..end] {
                            records.insert(name, file.trim_matches('"'));
                        }
                    }
                    match words[index..] {
                        ["required", "property", kind, name, ..] if name != "modelData" => {
                            let (kind, value) = match kind {
                                "string" => (qml::Kind::String, Expr::Text(name.into())),
                                "bool" => (qml::Kind::Bool, Expr::Bool(true)),
                                "real" => (qml::Kind::Number, Expr::Number(120.)),
                                "var" => (qml::Kind::Model, Expr::Reference(name.into())),
                                _ => continue,
                            };
                            quick.value(name, kind, value);
                        }
                        ["signal", name, "(", "int", ..] => quick.id_signal(name, name),
                        ["signal", name, "(", ..] => quick.signal(name, name),
                        ["in", "property", "<", kind, ">", name, ..] => {
                            let value = match kind {
                                "string" => Expr::Text(name.into()),
                                "bool" => Expr::Bool(true),
                                _ => Expr::Number(120.),
                            };
                            slint.input(name, kind, value);
                        }
                        ["in", "property", "<", "[", kind, "]", ">", name, ..] => {
                            if let Some(file) = records.get(kind) {
                                slint.record(file, kind);
                            }
                            slint.input(name, &format!("[{kind}]"), Expr::Reference(name.into()))
                        }
                        _ => (),
                    }
                }
                if self == Self::Qml {
                    quick.parse(&file, source)
                } else {
                    slint.parse(&file, source)
                }
            }
        }
        .map_err(|error| error.to_string())
    }

    pub fn starter(self) -> String {
        match self {
            Self::Syna => include_str!("../ui/starter.syna").into(),
            Self::Qml => include_str!("../ui/starter.qml").into(),
            Self::Designer => include_str!("../ui/starter.ui").into(),
            Self::Slint => include_str!("../ui/starter.slint").into(),
            Self::Gtk3 | Self::Gtk4 => include_str!("../ui/starter-gtk.ui").replace(
                r#"lib="gtk" version="4.0""#,
                if self == Self::Gtk3 {
                    r#"lib="gtk+" version="3.24""#
                } else {
                    r#"lib="gtk" version="4.0""#
                },
            ),
        }
    }
}
