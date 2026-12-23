//! Typed expansion for applications that mount their own component types.
//! Resolve a complete snapshot before touching the world. Component outputs
//! and action arguments are owned, so event delivery needs no model borrows.
use {
    super::syntax::{self, Diagnostic, Document, Expr, Node, Span},
    std::collections::{BTreeMap, BTreeSet},
    syna_l10n::Message,
    syna_layout_grid::Track,
};

pub use syna_contracts::Kind;

pub type Fields = BTreeMap<String, Expr>;

#[derive(Default, Clone)]
pub struct Model {
    pub values: Fields,
    pub collections: BTreeMap<String, Vec<Fields>>,
}

#[derive(Default, Clone)]
pub struct Schema {
    components: BTreeMap<String, BTreeMap<String, Kind>>,
    optional: BTreeMap<String, BTreeMap<String, Kind>>,
    commands: BTreeMap<String, Vec<Kind>>,
    collections: BTreeMap<String, BTreeMap<String, Kind>>,
    inputs: BTreeMap<String, Kind>,
}

fn fields(items: &[(&str, Kind)]) -> BTreeMap<String, Kind> {
    items
        .iter()
        .map(|&(name, kind)| (name.to_owned(), kind))
        .collect()
}

impl Schema {
    pub fn component(&mut self, name: &str, properties: &[(&str, Kind)]) {
        self.components.insert(name.into(), fields(properties));
    }

    /// Optional properties may be absent, but are still type checked when supplied.
    pub fn optional(&mut self, component: &str, properties: &[(&str, Kind)]) {
        self.optional.insert(component.into(), fields(properties));
    }

    pub fn outputs(&mut self, port: &str, properties: &[(&str, Kind)]) {
        for (field, kind) in fields(properties) {
            self.inputs.insert(format!("{port}.{field}"), kind);
        }
    }

    pub fn command(&mut self, name: &str, args: &[Kind]) {
        self.commands.insert(name.into(), args.to_vec());
    }

    pub fn collection(&mut self, name: &str, row: &[(&str, Kind)]) {
        self.collections.insert(name.into(), fields(row));
    }

    pub(crate) fn scope(&self, resolver: &Resolver<'_>, span: &Span) -> Result<Fields> {
        let mut scope = Fields::new();
        for (name, expected) in &self.inputs {
            let value = resolver
                .model
                .values
                .get(name)
                .filter(|value| kind(value) == Some(*expected))
                .ok_or_else(|| resolver.error(span, format!("missing or invalid output {name}")))?;
            scope.insert(name.clone(), value.clone());
        }
        Ok(scope)
    }

    pub fn resolve(&self, doc: &Document, model: &Model) -> Result<Element> {
        let resolver = Resolver {
            active_only: false,
            schema: self,
            model,
            file: &doc.file,
        };
        let scope = self.scope(&resolver, &doc.root.span)?;
        let mut roots = resolver.children(core::slice::from_ref(&doc.root), scope)?;
        if roots.len() != 1 {
            return Err(resolver.error(&doc.root.span, "expected a single root"));
        }
        Ok(roots.remove(0))
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Element {
    pub name: String,
    pub key: String,
    pub properties: Fields,
    pub children: Vec<Element>,
}

impl Element {
    pub fn child(&self, key: &str) -> Option<&Self> {
        self.children.iter().find(|child| child.key == key)
    }

    pub fn number(&self, key: &str) -> f32 {
        let Expr::Number(value) = self.properties[key] else {
            panic!("expected number")
        };
        value
    }

    pub fn tracks(&self, key: &str) -> Vec<Track> {
        let Expr::Tracks(values) = &self.properties[key] else {
            panic!("expected tracks")
        };
        values
            .iter()
            .map(|value| match value {
                Expr::Fraction(weight) => Track::Fraction(*weight),
                Expr::Number(size) => Track::Fixed(*size),
                _ => unreachable!(),
            })
            .collect()
    }

    pub fn message(&self, key: &str) -> Message<String> {
        message(&self.properties[key])
    }
}

pub fn message(value: &Expr) -> Message<String> {
    match value {
        Expr::Text(text) => Message::plain(text.clone(), None),
        Expr::Translate(source, context) => Message::plain(source.clone(), context.clone()),
        Expr::Localized(source, context, args) => {
            let mut result = Message::plain(source.clone(), context.clone());
            result.pattern = syntax::pattern(source, args).expect("checked message");
            for (name, value) in args {
                result = match value {
                    Expr::Number(number) => result.with_argument(name.clone(), *number),
                    Expr::Text(text) => result.with_argument(name.clone(), text.clone()),
                    _ => unreachable!(),
                };
            }
            result
        }
        _ => panic!("expected message"),
    }
}

type Result<T> = core::result::Result<T, Diagnostic>;

pub(crate) fn kind(value: &Expr) -> Option<Kind> {
    Some(match value {
        Expr::Text(_) => Kind::Text,
        Expr::Number(value) if value.is_finite() => Kind::Number,
        Expr::Bool(_) => Kind::Bool,
        Expr::Id(_) => Kind::Id,
        Expr::Translate(..) | Expr::Localized(..) => Kind::Message,
        Expr::Handler(_) | Expr::Invoke(..) => Kind::Handler,
        Expr::Tracks(_) => Kind::Tracks,
        _ => return None,
    })
}

pub(crate) struct Resolver<'a> {
    pub active_only: bool,
    pub schema: &'a Schema,
    pub model: &'a Model,
    pub file: &'a str,
}

impl Resolver<'_> {
    pub(crate) fn error(&self, span: &Span, message: impl Into<String>) -> Diagnostic {
        Diagnostic::new(self.file, span.clone(), message)
    }

    pub(crate) fn eval(&self, value: &Expr, scope: &Fields, span: &Span) -> Result<Expr> {
        self.evaluate(value, span, &mut |name| Ok(scope.get(name).cloned()))
    }

    pub(crate) fn evaluate(
        &self,
        value: &Expr,
        span: &Span,
        read: &mut dyn FnMut(&str) -> Result<Option<Expr>>,
    ) -> Result<Expr> {
        let mut eval = |value: &Expr| self.evaluate(value, span, read);
        let invalid = || self.error(span, "incompatible expression types");
        match value {
            Expr::Reference(name) => read(name)?.ok_or_else(|| {
                self.error(span, format!("unknown binding {name}"))
                    .with_repair(
                        "a declared input or output",
                        "Check the name, scope and registered type.",
                    )
            }),
            Expr::Choose(test, yes, no) => {
                let Expr::Bool(test) = eval(test)? else {
                    return Err(invalid());
                };
                if self.active_only {
                    return eval(if test { yes } else { no });
                }
                let (yes, no) = (eval(yes)?, eval(no)?);
                if kind(&yes) != kind(&no) {
                    return Err(invalid());
                }
                Ok(if test { yes } else { no })
            }
            Expr::Compare(op, left, right) => {
                let (left, right) = (eval(left)?, eval(right)?);
                if kind(&left) != kind(&right) {
                    return Err(invalid());
                }
                let result = match op.as_str() {
                    "==" => left == right,
                    "!=" => left != right,
                    _ => {
                        let (Expr::Number(left), Expr::Number(right)) = (left, right) else {
                            return Err(invalid());
                        };
                        match op.as_str() {
                            "<" => left < right,
                            ">" => left > right,
                            "<=" => left <= right,
                            ">=" => left >= right,
                            _ => return Err(invalid()),
                        }
                    }
                };
                Ok(Expr::Bool(result))
            }
            Expr::Tracks(values) => {
                let tracks = values
                    .iter()
                    .map(|track| match track {
                        Expr::Fraction(weight) if weight.is_finite() && *weight > 0. => {
                            Ok(track.clone())
                        }
                        _ => match eval(track)? {
                            Expr::Number(size) if size >= 0. => Ok(Expr::Number(size)),
                            _ => Err(invalid()),
                        },
                    })
                    .collect::<Result<Vec<_>>>()?;
                Ok(Expr::Tracks(tracks))
            }
            Expr::Localized(source, context, args) => {
                let args = args
                    .iter()
                    .map(|(name, value)| {
                        let value = eval(value)?;
                        if !matches!(value, Expr::Number(_) | Expr::Text(_)) {
                            return Err(invalid());
                        }
                        Ok((name.clone(), value))
                    })
                    .collect::<Result<Vec<_>>>()?;
                syntax::pattern(source, &args).map_err(|error| self.error(span, error))?;
                Ok(Expr::Localized(source.clone(), context.clone(), args))
            }
            Expr::Handler(name) | Expr::Invoke(name, _) => {
                let args = if let Expr::Invoke(_, args) = value {
                    args.iter().map(eval).collect::<Result<Vec<_>>>()?
                } else {
                    vec![]
                };
                if !self
                    .schema
                    .commands
                    .get(name)
                    .is_some_and(|types| types.iter().copied().map(Some).eq(args.iter().map(kind)))
                {
                    return Err(self
                        .error(span, format!("invalid command {name}"))
                        .with_repair(
                            "a registered command signature",
                            "Check the command name and argument types.",
                        ));
                }
                Ok(Expr::Invoke(name.clone(), args))
            }
            _ if kind(value).is_some() => Ok(value.clone()),
            _ => Err(invalid()),
        }
    }

    fn children(&self, nodes: &[Node], scope: Fields) -> Result<Vec<Element>> {
        let result = self.expand(nodes, scope, &|_| Ok(()), &mut |node, scope, key| {
            self.element(node, scope, key)
        })?;
        let mut keys = BTreeSet::new();
        for item in &result {
            if !keys.insert(&item.key) {
                return Err(self.error(&nodes[0].span, format!("duplicate key {}", item.key)));
            }
        }
        Ok(result)
    }

    pub(crate) fn expand<T>(
        &self,
        nodes: &[Node],
        mut scope: Fields,
        validate: &impl Fn(&[T]) -> Result<()>,
        lower: &mut impl FnMut(&Node, Fields, Option<String>) -> Result<T>,
    ) -> Result<Vec<T>> {
        let mut result = vec![];
        let mut otherwise = None;
        for node in nodes {
            let previous = otherwise.take();
            let invalid = || self.error(&node.span, format!("invalid {} declaration", node.name));
            match node.name.as_str() {
                "let" => {
                    let [binding] = node.properties.as_slice() else {
                        return Err(invalid());
                    };
                    let value = self.eval(&binding.value, &scope, &binding.value_span)?;
                    if scope.insert(binding.name.clone(), value).is_some() {
                        return Err(invalid());
                    }
                    continue;
                }
                "if" | "else" => {
                    let active = if node.name == "if" {
                        let [condition] = node.properties.as_slice() else {
                            return Err(invalid());
                        };
                        let Expr::Bool(test) =
                            self.eval(&condition.value, &scope, &condition.value_span)?
                        else {
                            return Err(invalid());
                        };
                        otherwise = Some(!test);
                        test
                    } else {
                        if !node.properties.is_empty() {
                            return Err(invalid());
                        }
                        previous.ok_or_else(invalid)?
                    };
                    if self.active_only && !active {
                        continue;
                    }
                    let branch = self.expand(&node.children, scope.clone(), validate, lower)?;
                    if active {
                        result.extend(branch)
                    }
                }
                "for" => {
                    let [binding, key] = node.properties.as_slice() else {
                        return Err(invalid());
                    };
                    let Expr::Reference(collection) = &binding.value else {
                        return Err(invalid());
                    };
                    if key.name != "key" || node.children.len() != 1 {
                        return Err(invalid());
                    }
                    let schema = self
                        .schema
                        .collections
                        .get(collection)
                        .ok_or_else(invalid)?;
                    let rows = self.model.collections.get(collection).ok_or_else(invalid)?;
                    if self.active_only && rows.is_empty() {
                        continue;
                    }
                    // Validate the row template even when the viewport is empty.
                    for row in rows.iter().map(Some).chain(rows.is_empty().then_some(None)) {
                        let mut local = scope.clone();
                        for (field, expected) in schema {
                            let value = if let Some(row) = row {
                                row.get(field)
                                    .filter(|value| kind(value) == Some(*expected))
                                    .ok_or_else(invalid)?
                                    .clone()
                            } else {
                                match expected {
                                    Kind::Text => Expr::Text("row".into()),
                                    Kind::Id => Expr::Id(0),
                                    Kind::Number => Expr::Number(0.),
                                    Kind::Bool => Expr::Bool(false),
                                    _ => return Err(invalid()),
                                }
                            };
                            local.insert(format!("{}.{field}", binding.name), value);
                        }
                        let identity = match self.eval(&key.value, &local, &key.value_span)? {
                            Expr::Id(id) => id.to_string(),
                            Expr::Text(text) if !text.is_empty() => text,
                            _ => return Err(invalid()),
                        };
                        let child = lower(&node.children[0], local, Some(identity))?;
                        if row.is_some() {
                            result.push(child)
                        }
                    }
                }
                _ => result.push(lower(node, scope.clone(), None)?),
            }
        }
        validate(&result)?;
        Ok(result)
    }

    fn element(&self, node: &Node, scope: Fields, mut key: Option<String>) -> Result<Element> {
        let schema =
            self.schema.components.get(&node.name).ok_or_else(|| {
                self.error(&node.span, format!("unknown component {}", node.name))
            })?;
        let optional = self.schema.optional.get(&node.name);
        let mut properties = Fields::new();
        for property in &node.properties {
            let value = self.eval(&property.value, &scope, &property.value_span)?;
            if property.name == "key" {
                let Expr::Text(name) = value else {
                    return Err(self.error(&property.span, "expected text key"));
                };
                if name.is_empty() || key.replace(name).is_some() {
                    return Err(self.error(&property.span, "empty or duplicate key"));
                }
            } else {
                let expected = schema
                    .get(&property.name)
                    .or_else(|| optional.and_then(|fields| fields.get(&property.name)));
                let valid = expected.is_some_and(|expected| {
                    Some(*expected) == kind(&value)
                        || (*expected == Kind::Message && matches!(value, Expr::Text(_)))
                });
                if !valid || properties.insert(property.name.clone(), value).is_some() {
                    return Err(self.error(
                        &property.span,
                        format!("invalid property {}", property.name),
                    ));
                }
            }
        }
        for name in schema.keys() {
            if !properties.contains_key(name) {
                return Err(self.error(&node.span, format!("missing {name}")));
            }
        }
        Ok(Element {
            name: node.name.clone(),
            key: key.unwrap_or_else(|| node.name.clone()),
            properties,
            children: self.children(&node.children, scope)?,
        })
    }
}

#[cfg(all(test, feature = "runtime"))]
mod tests {
    use {super::*, syna_widgets::Ui};

    fn row(id: u64) -> Fields {
        [
            ("id".into(), Expr::Id(id)),
            ("title".into(), Expr::Text(format!("Heading {id}"))),
        ]
        .into()
    }

    #[test]
    fn keyed_rows_survive_reordering_and_reject_stale_clicks() {
        let doc = syntax::parse(
            "test.syna",
            r#"column {
            for item in data.rows key=item.id {
                button text=item.title { on click => follow(item.id) }
            }
        }"#,
        )
        .unwrap();
        let mut registry = crate::Registry::default();
        registry.typed_command("follow", &[Kind::Id], ());
        registry.collection("data.rows", &[("id", Kind::Id), ("title", Kind::Text)]);
        let mut ui = Ui::default();
        let parent = ui.column();
        let mut screen = std::sync::Arc::new(registry).screen(parent);
        let mut sync = |rows: Vec<Fields>| {
            let model = Model {
                collections: [("data.rows".into(), rows)].into(),
                ..Default::default()
            };
            screen.reconcile_with(&mut ui, &doc, &model)?;
            Ok::<Vec<_>, Diagnostic>(ui.world.children(screen.entity(&[]).unwrap()).collect())
        };
        let original = sync(vec![row(2), row(u64::MAX), row(3)]).unwrap();
        assert!(sync(vec![row(2), row(2)]).is_err());
        let next = sync(vec![row(3), row(u64::MAX)]).unwrap();
        assert_eq!(next, [original[2], original[1]]);
        assert!(ui.world.children(screen.entity(&[]).unwrap()).eq(next));
        assert!(screen.event(&ui, original[0], "click").is_none());
        assert!(!ui.world.contains(original[0]));
        assert_eq!(
            screen.event(&ui, original[1], "click").unwrap().1,
            &[Expr::Id(u64::MAX)]
        );
    }

    #[test]
    fn rejects_invalid_inactive_bindings_and_empty_row_handlers() {
        let mut schema = Schema::default();
        schema.component("column", &[]);
        schema.component("button", &[("on click", Kind::Handler)]);
        schema.command("go", &[Kind::Id]);
        schema.collection("data.rows", &[("id", Kind::Id)]);
        let model = Model {
            collections: [("data.rows".into(), vec![])].into(),
            ..Default::default()
        };
        for source in [
            "column {if false { button {on click => go(missing)} }}",
            "column {for row in data.rows key=row.id {button {on click => go(1)}}}",
            "column {let x=true ? 1 : false}",
            "column {let x=true;let x=false}",
        ] {
            let document = syntax::parse("bad.syna", source).unwrap();
            assert!(schema.resolve(&document, &model).is_err(), "{source}");
        }
    }
}
