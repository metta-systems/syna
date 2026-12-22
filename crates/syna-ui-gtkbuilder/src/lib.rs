//! Import the declarative GtkBox subset of GTK 3 and GTK 4 GtkBuilder XML.
pub use syna_syntax::xml::Binding;
use {
    std::collections::{BTreeMap, BTreeSet},
    syna_syntax::{
        Diagnostic, Document, Expr, Node, Property,
        xml::{self, Element, Form, elements, span},
    },
};

type Result<T> = core::result::Result<T, Diagnostic>;

#[derive(Default)]
pub struct Importer {
    bindings: BTreeMap<String, Vec<Binding>>,
}

#[derive(Clone, Copy, PartialEq)]
enum Version {
    Gtk3,
    Gtk4,
}

impl Importer {
    pub fn bind(&mut self, object: &str, binding: Binding) {
        self.bindings
            .entry(object.into())
            .or_default()
            .push(binding);
    }

    pub fn parse(&self, file: &str, source: &str) -> Result<Document> {
        let xml = xml::parse(file, source)?;
        let root = xml.root_element();
        let mut form = Form::new(file, self.bindings.clone());
        let children = elements(root).collect::<Vec<_>>();
        let [requires, object] = children.as_slice() else {
            return Err(form.error(root, "expected one requires and one root object"));
        };
        if !root.has_tag_name("interface") || !requires.has_tag_name("requires") {
            return Err(form.error(root, "expected a GtkBuilder interface with requires"));
        }
        let version = match (
            requires.attribute("lib"),
            requires
                .attribute("version")
                .and_then(|value| value.split_once('.')),
        ) {
            (Some("gtk+"), Some(("3", minor))) if minor.parse::<u32>().is_ok() => Version::Gtk3,
            (Some("gtk"), Some(("4", minor))) if minor.parse::<u32>().is_ok() => Version::Gtk4,
            _ => return Err(form.error(*requires, "expected gtk+ 3.x or gtk 4.x")),
        };
        let node = version.lower(&mut form, *object, 0)?;
        form.finish(root)?;
        Ok(Document {
            file: file.into(),
            root: node,
        })
    }
}

fn text(element: Element<'_, '_>) -> Expr {
    let source = element.text().unwrap_or_default().into();
    if matches!(
        element.attribute("translatable"),
        Some("yes" | "true" | "1")
    ) {
        Expr::Translate(source, element.attribute("context").map(str::to_owned))
    } else {
        Expr::Text(source)
    }
}

impl Version {
    fn lower(self, form: &mut Form<'_>, element: Element<'_, '_>, depth: usize) -> Result<Node> {
        if depth > 64 || !element.has_tag_name("object") {
            return Err(form.error(element, "expected GtkBuilder object within 64 levels"));
        }
        let id = form.register(element, "id")?;
        let class = element.attribute("class").unwrap_or_default();
        let name = match class {
            "GtkBox" => "row",
            "GtkLabel" => "label",
            "GtkButton" => "button",
            "GtkEntry" | "GtkTextView" => "text-field",
            _ => return Err(form.error(element, format!("unsupported GTK class '{class}'"))),
        };
        let mut node = Node {
            name: name.into(),
            span: span(element),
            properties: vec![],
            children: vec![],
        };
        let mut set = |key: &str, value: Expr, location: Element<'_, '_>| {
            node.properties.push(Property {
                name: key.into(),
                span: span(location),
                value_span: span(location),
                value,
            });
        };
        if depth != 0 {
            set("key", Expr::Text(id.into()), element);
        }
        if class == "GtkTextView" {
            set("multiline", Expr::Bool(true), element);
        }
        let mut seen = BTreeSet::new();
        for child in elements(element) {
            if child.has_tag_name("child") && class == "GtkBox" && child.attributes().len() == 0 {
                let nested = form.only_child(child)?;
                node.children.push(self.lower(form, nested, depth + 1)?);
                continue;
            }
            let key = if child.has_tag_name("property") {
                child.attribute("name").unwrap_or_default()
            } else if name == "text-field"
                && ((self == Self::Gtk4 && child.has_tag_name("accessibility"))
                    || (self == Self::Gtk3
                        && child.has_tag_name("child")
                        && child.attribute("internal-child") == Some("accessible")))
            {
                "accessible-name"
            } else {
                return Err(form.error(child, "unsupported child or wrong GTK version"));
            };
            if child.has_tag_name("property")
                && (key == "accessible-name" || elements(child).next().is_some())
            {
                return Err(form.error(child, "expected a scalar GTK property"));
            }
            if !seen.insert(key) {
                return Err(form.error(child, format!("duplicate property '{key}'")));
            }
            match (class, key) {
                ("GtkBox", "orientation") => {
                    node.name = match child.text() {
                        Some("vertical") => "column",
                        Some("horizontal") => "row",
                        _ => return Err(form.error(child, "expected horizontal or vertical")),
                    }
                    .into()
                }
                ("GtkBox", "spacing") => {
                    set("gap", Expr::Number(form.number(child)? as f32), child)
                }
                ("GtkButton" | "GtkLabel", "label") => set("text", text(child), child),
                ("GtkButton", "sensitive") => set(
                    "enabled",
                    Expr::Bool(
                        match child
                            .text()
                            .unwrap_or_default()
                            .to_ascii_lowercase()
                            .as_str()
                        {
                            "true" | "yes" | "1" => true,
                            "false" | "no" | "0" => false,
                            _ => return Err(form.error(child, "invalid sensitive value")),
                        },
                    ),
                    child,
                ),
                ("GtkEntry" | "GtkTextView", "width-request" | "height-request") => set(
                    if key == "width-request" {
                        "width"
                    } else {
                        "height"
                    },
                    Expr::Number(form.number(child)? as f32),
                    child,
                ),
                ("GtkEntry" | "GtkTextView", "accessible-name") => {
                    let (container, property) = if self == Self::Gtk3 {
                        let accessible = form.only_child(child)?;
                        if !accessible.has_tag_name("object")
                            || accessible.attribute("class") != Some("AtkObject")
                        {
                            return Err(form.error(accessible, "expected AtkObject"));
                        }
                        form.register(accessible, "id")?;
                        (accessible, "accessible-name")
                    } else {
                        (child, "label")
                    };
                    let label = form.only_child(container)?;
                    if !label.has_tag_name("property") || label.attribute("name") != Some(property)
                    {
                        return Err(form.error(label, format!("expected {property}")));
                    }
                    set("name", text(label), label);
                }
                _ => return Err(form.error(child, format!("unsupported {class} property '{key}'"))),
            }
        }
        form.apply(id, element, &mut node)?;
        Ok(node)
    }
}
