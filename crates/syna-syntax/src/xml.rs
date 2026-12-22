//! Utilities shared by the Designer and GtkBuilder frontends.
pub use roxmltree::Node as Element;
use {
    super::{Diagnostic, Expr, Node, Property, Span},
    std::collections::{BTreeMap, BTreeSet},
};

type Result<T> = core::result::Result<T, Diagnostic>;

/// Resolve the port's concrete type and command at Syna registry validation.
#[derive(Clone, Debug)]
pub enum Binding {
    Text(String),
    Enabled(String),
    Clicked(String),
    /// Replace the placeholder type while retaining its children and properties.
    Component(String),
    /// Override a property checked by the target component or layout contract.
    Property(String, Expr),
    When(Expr),
    Repeat {
        item: String,
        collection: Expr,
        key: Expr,
    },
}

pub fn parse<'a>(file: &str, source: &'a str) -> Result<roxmltree::Document<'a>> {
    let options = roxmltree::ParsingOptions {
        nodes_limit: 100_000,
        ..Default::default()
    };
    roxmltree::Document::parse_with_options(source, options).map_err(|error| {
        let position = error.pos();
        let line = position.row as usize;
        let column = position.col as usize;
        let offset = source
            .split_inclusive('\n')
            .take(line - 1)
            .map(str::len)
            .sum::<usize>();
        let offset = offset
            + source[offset..]
                .chars()
                .take(column - 1)
                .map(char::len_utf8)
                .sum::<usize>();
        Diagnostic::new(
            file,
            Span {
                bytes: offset..offset,
                line,
                column,
            },
            error.to_string(),
        )
    })
}

pub struct Form<'a> {
    file: &'a str,
    names: BTreeSet<String>,
    bindings: BTreeMap<String, Vec<Binding>>,
}

pub fn elements<'a, 'input>(
    node: Element<'a, 'input>,
) -> impl Iterator<Item = Element<'a, 'input>> {
    node.children().filter(Element::is_element)
}

pub fn span(node: Element<'_, '_>) -> Span {
    let bytes = node.range();
    let position = node.document().text_pos_at(bytes.start);
    Span {
        bytes,
        line: position.row as usize,
        column: position.col as usize,
    }
}

impl Form<'_> {
    pub fn error(&self, node: Element<'_, '_>, message: impl Into<String>) -> Diagnostic {
        Diagnostic::new(self.file, span(node), message)
    }

    pub fn register<'a>(&mut self, node: Element<'a, '_>, attribute: &str) -> Result<&'a str> {
        let name = node
            .attribute(attribute)
            .filter(|name| !name.is_empty())
            .ok_or_else(|| self.error(node, "missing object name"))?;
        if !self.names.insert(name.into()) {
            return Err(self.error(node, format!("duplicate object name '{name}'")));
        }
        Ok(name)
    }

    pub fn only_child<'a, 'input>(&self, node: Element<'a, 'input>) -> Result<Element<'a, 'input>> {
        let mut children = elements(node);
        let first = children
            .next()
            .ok_or_else(|| self.error(node, "expected a child element"))?;
        if let Some(extra) = children.next() {
            return Err(self.error(extra, "expected only one child element"));
        }
        Ok(first)
    }

    pub fn number(&self, node: Element<'_, '_>) -> Result<u32> {
        node.text()
            .unwrap_or_default()
            .trim()
            .parse()
            .map_err(|_| self.error(node, "expected nonnegative integer"))
    }

    pub fn new(file: &str, bindings: BTreeMap<String, Vec<Binding>>) -> Form<'_> {
        Form {
            file,
            names: BTreeSet::new(),
            bindings,
        }
    }

    pub fn finish(&self, root: Element<'_, '_>) -> Result<()> {
        if let Some(name) = self.bindings.keys().next() {
            return Err(self.error(root, format!("unresolved binding target '{name}'")));
        }
        Ok(())
    }

    pub fn apply(&mut self, object: &str, element: Element<'_, '_>, node: &mut Node) -> Result<()> {
        let mut component = None;
        let mut wrapper = None;
        let location = span(element);
        let property = |name: &str, value| Property {
            name: name.into(),
            span: location.clone(),
            value_span: location.clone(),
            value,
        };
        let mut mapped = BTreeSet::new();
        for binding in self.bindings.remove(object).unwrap_or_default() {
            let (key, value) = match binding {
                Binding::Component(target) if component.is_none() => {
                    component = Some(target);
                    continue;
                }
                Binding::Property(key, value) if key != "key" => (key, value),
                Binding::When(condition) if wrapper.is_none() => {
                    wrapper = Some(("if", vec![property("condition", condition)]));
                    continue;
                }
                Binding::Repeat {
                    item,
                    collection,
                    key,
                } if wrapper.is_none() => {
                    wrapper = Some((
                        "for",
                        vec![property(&item, collection), property("key", key)],
                    ));
                    continue;
                }
                Binding::Text(port) if matches!(node.name.as_str(), "button" | "label") => {
                    ("text".into(), Expr::Reference(port))
                }
                Binding::Enabled(port) if node.name == "button" => {
                    ("enabled".into(), Expr::Reference(port))
                }
                Binding::Clicked(command) if node.name == "button" => {
                    ("on click".into(), Expr::Handler(command))
                }
                _ => return Err(self.error(element, format!("incompatible binding on '{object}'"))),
            };
            if !mapped.insert(key.clone()) {
                return Err(self.error(element, format!("duplicate binding '{key}' on '{object}'")));
            }
            node.properties.retain(|property| property.name != key);
            node.properties.push(property(&key, value));
        }
        if let Some(target) = component {
            node.name = target;
        }
        if let Some((kind, properties)) = wrapper {
            if kind == "for" {
                node.properties.retain(|property| property.name != "key");
            }
            let child = core::mem::replace(
                node,
                Node {
                    name: kind.into(),
                    span: location,
                    properties,
                    children: Vec::new(),
                },
            );
            node.children.push(child);
        }
        Ok(())
    }
}
