//! Import Qt Designer 4.0 forms into Syna's source description.
//! The caller supplies XML and explicit ports. No Qt runtime or file lookup.
pub use syna_syntax::xml::Binding;
use {
    std::collections::BTreeMap,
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
        if !root.has_tag_name("ui") || root.attribute("version") != Some("4.0") {
            return Err(form.error(root, "expected a Qt Designer <ui version=\"4.0\"> form"));
        }
        let mut widget = None;
        for child in elements(root) {
            match child.tag_name().name() {
                "class" if elements(child).next().is_none() => {}
                "resources" | "connections" if elements(child).next().is_none() => {}
                "widget" if widget.is_none() && child.attribute("class") == Some("QWidget") => {
                    widget = Some(child)
                }
                _ => {
                    return Err(
                        form.error(child, "unsupported form declaration or extra root widget")
                    );
                }
            }
        }
        let widget = widget.ok_or_else(|| form.error(root, "expected a QWidget root"))?;
        form.register(widget, "name")?;
        let layout = form.only_child(widget)?;
        if !layout.has_tag_name("layout") {
            return Err(form.error(layout, "expected one root layout"));
        }
        let node = lower(&mut form, layout, 0)?;
        form.finish(root)?;
        Ok(Document {
            file: file.into(),
            root: node,
        })
    }
}

fn size(form: &Form<'_>, node: Element<'_, '_>) -> Result<[u32; 2]> {
    let parts = elements(node).collect::<Vec<_>>();
    match &parts[..] {
        [width, height] if width.has_tag_name("width") && height.has_tag_name("height") => {
            Ok([form.number(*width)?, form.number(*height)?])
        }
        _ => Err(form.error(node, "expected width and height")),
    }
}

fn lower(form: &mut Form<'_>, element: Element<'_, '_>, depth: usize) -> Result<Node> {
    if depth > 64 {
        return Err(form.error(element, "form nesting exceeds 64 levels"));
    }
    let class = element.attribute("class").unwrap_or_default();
    let name = match (element.tag_name().name(), class) {
        ("layout", "QHBoxLayout") => "row",
        ("layout", "QVBoxLayout") => "column",
        ("widget", "QLabel") => "label",
        ("widget", "QPushButton") => "button",
        ("widget", "QLineEdit" | "QPlainTextEdit") => "text-field",
        _ => return Err(form.error(element, format!("unsupported Qt class '{class}'"))),
    };
    let object = form.register(element, "name")?;
    let mut node = Node {
        name: name.into(),
        span: span(element),
        properties: vec![],
        children: vec![],
    };
    let mut set = |key: &str, value: Expr, source: Element<'_, '_>| {
        let location = span(source);
        node.properties.push(Property {
            name: key.into(),
            span: location.clone(),
            value,
            value_span: location,
        });
    };
    if depth != 0 {
        set("key", Expr::Text(object.into()), element);
    }
    if class == "QPlainTextEdit" {
        set("multiline", Expr::Bool(true), element);
    }

    let mut properties = BTreeMap::new();
    for child in elements(element) {
        match child.tag_name().name() {
            "item" if element.has_tag_name("layout") && child.attributes().len() == 0 => {
                let content = form.only_child(child)?;
                node.children.push(lower(form, content, depth + 1)?);
            }
            "property" => {
                let key = child.attribute("name").unwrap_or_default();
                if properties.insert(key, form.only_child(child)?).is_some() {
                    return Err(form.error(child, format!("duplicate property '{key}'")));
                }
            }
            _ => return Err(form.error(child, "unsupported child or layout item attributes")),
        }
    }
    if name == "text-field"
        && (properties.contains_key("minimumSize") || properties.contains_key("maximumSize"))
    {
        let (Some(minimum), Some(maximum)) = (
            properties.remove("minimumSize"),
            properties.remove("maximumSize"),
        ) else {
            return Err(form.error(element, "expected both minimumSize and maximumSize"));
        };
        if !minimum.has_tag_name("size")
            || !maximum.has_tag_name("size")
            || size(form, minimum)? != size(form, maximum)?
        {
            return Err(form.error(maximum, "only fixed editor sizes are supported"));
        }
        for part in elements(minimum) {
            set(
                part.tag_name().name(),
                Expr::Number(form.number(part)? as f32),
                part,
            );
        }
    }
    for (key, value) in properties {
        if elements(value).next().is_some() {
            return Err(form.error(value, "expected a scalar Designer property"));
        }
        let (target, expression) = match (name, key, value.tag_name().name()) {
            ("row" | "column", "spacing", "number") => {
                ("gap", Expr::Number(form.number(value)? as f32))
            }
            ("button", "enabled", "bool") => (
                "enabled",
                Expr::Bool(
                    value
                        .text()
                        .unwrap_or_default()
                        .parse()
                        .map_err(|_| form.error(value, "expected true or false"))?,
                ),
            ),
            ("button" | "label", "text", "string") | ("text-field", "accessibleName", "string") => {
                let text = value.text().unwrap_or_default().to_owned();
                let expression = if value.attribute("notr") == Some("true") {
                    Expr::Text(text)
                } else {
                    Expr::Translate(text, value.attribute("comment").map(str::to_owned))
                };
                (if key == "text" { "text" } else { "name" }, expression)
            }
            _ => {
                return Err(form.error(
                    value,
                    format!("unsupported {class} property '{key}' or value type"),
                ));
            }
        };
        set(target, expression, value);
    }
    form.apply(object, element, &mut node)?;
    Ok(node)
}
