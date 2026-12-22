//! Producer-side authoring with Syna syntax and Basic Catalog component names.
//! The renderer still accepts only protocol data through the usual catalog checks.
use {
    super::{BASIC, MAX_DEPTH, MAX_NODES},
    serde_json::{Value, json},
    std::collections::BTreeSet,
    syna_declarative::syntax::{Diagnostic, Document, Expr, Node},
};

/// Encode a trusted markup document as an A2UI createSurface message.
/// Each component needs a globally unique key. Bindings start at `model`
/// or at the current list item. Action argument names are the final path segments.
pub fn create_surface(id: &str, document: &Document, data: Value) -> Result<Value, Diagnostic> {
    let mut producer = Producer {
        file: &document.file,
        keys: BTreeSet::new(),
        components: vec![],
    };
    let root = producer.emit(&document.root, None, 1)?;
    if root != "root" || id.is_empty() || !data.is_object() {
        return Err(Diagnostic::new(
            &document.file,
            document.root.span.clone(),
            "expected a surface ID, object model and key=\"root\"",
        ));
    }
    Ok(json!({
        "version": "1.0",
        "createSurface": {
            "surfaceId": id,
            "catalogId": BASIC,
            "dataModel": data,
            "components": producer.components
        }
    }))
}

struct Producer<'a> {
    file: &'a str,
    keys: BTreeSet<String>,
    components: Vec<Value>,
}

fn path(reference: &str, item: Option<&str>) -> Option<String> {
    let (base, field) = reference.split_once('.')?;
    let pointer = field.replace('.', "/");
    if base == "model" {
        Some(format!("/{pointer}"))
    } else if Some(base) == item {
        Some(pointer)
    } else {
        None
    }
}

fn literal(expr: &Expr, item: Option<&str>) -> Option<Value> {
    Some(match expr {
        Expr::Text(text) => json!(text),
        Expr::Number(number) if number.is_finite() => json!(number),
        Expr::Bool(flag) => json!(flag),
        Expr::Reference(reference) => json!({"@path":path(reference,item)?}),
        _ => return None,
    })
}

impl Producer<'_> {
    fn emit(
        &mut self,
        node: &Node,
        item: Option<&str>,
        depth: usize,
    ) -> Result<String, Diagnostic> {
        let error = |message: &str| Diagnostic::new(self.file, node.span.clone(), message);
        if depth > MAX_DEPTH || self.components.len() >= MAX_NODES {
            return Err(error("surface exceeds component limits"));
        }
        let mut component = json!({"component":node.name});
        let mut required = None;
        let mut message = None;
        let mut seen = BTreeSet::new();
        for property in &node.properties {
            let name = property.name.as_str();
            let invalid =
                |message: &str| Diagnostic::new(self.file, property.span.clone(), message);
            if !seen.insert(name) {
                return Err(invalid("duplicate property"));
            }
            let value = || {
                literal(&property.value, item)
                    .ok_or_else(|| invalid("expected a literal or scoped data reference"))
            };
            match name {
                "key" => component["id"] = value()?,
                "required" => required = Some(value()?),
                "message" => message = Some(value()?),
                "on event" | "on function" => {
                    if component.get("action").is_some() {
                        return Err(invalid("only one action is allowed"));
                    }
                    let (handler, args) = match &property.value {
                        Expr::Invoke(name, args) => (name, args.as_slice()),
                        Expr::Handler(name) => (name, &[][..]),
                        _ => return Err(invalid("expected handler")),
                    };
                    let mut fields = json!({});
                    for arg in args {
                        let Expr::Reference(reference) = arg else {
                            return Err(invalid("expected a named reference"));
                        };
                        let field = reference.rsplit('.').next().unwrap();
                        if fields.get(field).is_some() {
                            return Err(invalid("duplicate argument name"));
                        }
                        fields[field] =
                            literal(arg, item).ok_or_else(|| invalid("unknown argument scope"))?;
                    }
                    component["action"] = if name == "on event" {
                        json!({"event":{"name":handler,"context":fields}})
                    } else {
                        json!({"functionCall":{"@call":handler,"args":fields}})
                    };
                }
                "component" | "id" | "children" | "child" | "action" => {
                    return Err(invalid("reserved protocol property"));
                }
                _ => component[name] = value()?,
            }
        }
        match (required, message) {
            (Some(value), Some(message)) => {
                component["@checks"] = json!([{
                    "condition": {"@call": "required", "args": {"value": value}},
                    "message": message
                }])
            }
            (None, None) => {}
            _ => return Err(error("required and message must be supplied together")),
        }
        let key = component["id"]
            .as_str()
            .filter(|key| !key.is_empty())
            .ok_or_else(|| error("expected a nonempty key"))?
            .to_owned();
        if !self.keys.insert(key.clone()) {
            return Err(error("duplicate component key"));
        }
        let index = self.components.len();
        self.components.push(Value::Null);
        match (node.name.as_str(), node.children.as_slice()) {
            ("Card" | "Button", [content]) => {
                component["child"] = json!(self.emit(content, item, depth + 1)?)
            }
            ("Card" | "Button", _) => return Err(error("expected one child")),
            ("Column" | "Row" | "List", [repeat]) if repeat.name == "for" => {
                let invalid = || {
                    Diagnostic::new(
                        self.file,
                        repeat.span.clone(),
                        "expected for item in model.items key=item.id with one child",
                    )
                };
                let [binding, identity] = repeat.properties.as_slice() else {
                    return Err(invalid());
                };
                let Expr::Reference(source) = &binding.value else {
                    return Err(invalid());
                };
                let [template] = repeat.children.as_slice() else {
                    return Err(invalid());
                };
                if binding.name == "model"
                    || identity.name != "key"
                    || identity.value != Expr::Reference(format!("{}.id", binding.name))
                {
                    return Err(invalid());
                }
                let pointer = path(source, item).ok_or_else(invalid)?;
                let target = self.emit(template, Some(&binding.name), depth + 1)?;
                component["children"] = json!({"path":pointer,"componentId":target});
            }
            ("Column" | "Row" | "List", children) => {
                let ids = children
                    .iter()
                    .map(|child| self.emit(child, item, depth + 1))
                    .collect::<Result<Vec<_>, _>>()?;
                component["children"] = json!(ids)
            }
            (_, []) => {}
            _ => return Err(error("unexpected children")),
        }
        self.components[index] = component;
        Ok(key)
    }
}
