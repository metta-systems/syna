use {
    super::*,
    std::collections::BTreeSet,
    syna_contracts::Literal,
    syna_edit::Lines,
    syntax::{Diagnostic, Document, Expr, Node, Span},
    template::{Fields, Resolver},
};

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(super) enum Key {
    Named(String),
    Slot(usize),
}

#[derive(Clone)]
pub(super) enum Kind {
    Layout(layouts::Layout),
    Label(Expr),
    Button {
        text: Expr,
        enabled: Expr,
        icon: String,
        only: bool,
        selection: Option<(syna_widgets::form::Selection, bool)>,
    },
    Field {
        name: Expr,
        lines: Lines,
        size: Size,
    },
    Custom(Properties),
}

use std::rc::Rc;

#[derive(Clone)]
pub(super) struct Plan {
    pub mounted_rows: usize,
    pub version: Rc<()>,
    pub source: usize,
    outer: Option<syna_style::Sheet>,
    has_scope: bool,
    dependencies: Fields,
    collections: BTreeSet<String>,
    parent_layout: Option<Algorithm>,
    pub key: Key,
    pub name: String,
    pub kind: Kind,
    pub events: BTreeMap<String, (String, Vec<Expr>)>,
    pub placement: Option<layouts::ApplyPlacement>,
    pub opacity: Option<Expr>,
    pub animation: Option<syna_animation::Timing>,
    pub styling: styles::Styling,
    pub children: Rc<Vec<Plan>>,
    slot: String,
    span: Span,
}

struct Check<'a, C> {
    registry: &'a Registry<C>,
    resolver: Resolver<'a>,
    ui: &'a Ui,
    changed: &'a BTreeSet<String>,
}

type Result<T> = core::result::Result<T, Diagnostic>;

impl<C> Registry<C> {
    pub(super) fn compile(
        &self,
        ui: &Ui,
        document: &Document,
        program: &reactive::Program,
        active_only: bool,
    ) -> Result<Plan> {
        let model = &program.model;
        let extra = &program.values;
        let previous = program.plan.as_ref();
        let changed = &program.changed;
        let resolver = Resolver {
            active_only,
            schema: program.schema.as_ref().unwrap_or(&self.schema),
            model,
            file: &document.file,
        };
        let mut scope = self.schema.scope(&resolver, &document.root.span)?;
        for (name, value) in extra {
            if scope.insert(name.clone(), value.clone()).is_some() {
                return Err(
                    resolver.error(&document.root.span, format!("duplicate binding {name}"))
                );
            }
        }
        for (name, input) in &self.inputs {
            let value = match input {
                // Only validate type and liveness for direct text bindings.
                // Renderer::Custom passes the original signal to the instance.
                Input::Text(signal) if program.direct_text.contains(name) => ui
                    .world
                    .signal_value(*signal)
                    .map(|_| Expr::Text(String::new())),
                Input::Text(signal) => ui.world.signal_value(*signal).cloned().map(Expr::Text),
                Input::Bool(signal) => ui.world.signal_value(*signal).copied().map(Expr::Bool),
                Input::Number(signal) => ui.world.signal_value(*signal).copied().map(Expr::Number),
            }
            .ok_or_else(|| resolver.error(&document.root.span, format!("missing signal {name}")))?;
            if scope.insert(name.clone(), value).is_some() {
                return Err(
                    resolver.error(&document.root.span, format!("duplicate binding {name}"))
                );
            }
        }
        Check {
            registry: self,
            resolver,
            ui,
            changed,
        }
        .node(&document.root, scope, None, None, previous, None)
    }
}

fn literal(value: &Literal) -> Expr {
    match value {
        Literal::Text(text) => Expr::Text(text.clone()),
        Literal::Number(number) => Expr::Number(*number),
        Literal::Bool(flag) => Expr::Bool(*flag),
        Literal::Id(id) => Expr::Id(*id),
    }
}

impl<C> Check<'_, C> {
    fn node(
        &self,
        node: &Node,
        scope: Fields,
        identity: Option<String>,
        parent: Option<(&Descriptor, &Kind)>,
        previous: Option<&Plan>,
        outer: Option<&syna_style::Sheet>,
    ) -> Result<Plan> {
        let parent_layout = match parent {
            Some((_, Kind::Layout(layout))) => Some(layout.algorithm.clone()),
            _ => None,
        };
        if let Some(old) = previous
            && old.parent_layout == parent_layout
            && (!old.has_scope || old.outer.as_ref() == outer)
            && old.collections.is_disjoint(self.changed)
            && old
                .dependencies
                .iter()
                .all(|(name, value)| scope.get(name) == Some(value))
        {
            return Ok(old.clone());
        }
        let mut dependencies = Fields::new();
        let mut collections = BTreeSet::new();
        fn collect(
            node: &Node,
            scope: &Fields,
            dependencies: &mut Fields,
            collections: &mut BTreeSet<String>,
        ) {
            for property in &node.properties {
                reactive::references(&property.value, &mut |name| {
                    if let Some(value) = scope.get(name) {
                        dependencies.insert(name.into(), value.clone());
                    } else if node.name == "for" {
                        collections.insert(name.into());
                    }
                });
            }
            for child in &node.children {
                collect(child, scope, dependencies, collections);
            }
        }
        collect(node, &scope, &mut dependencies, &mut collections);
        let error = |span: &Span, message: String| self.resolver.error(span, message);
        let name = node.name.as_str();
        let registration = self.registry.components.get(name).ok_or_else(|| {
            error(&node.span, format!("unknown component {name}")).with_repair(
                "a registered component",
                "Register the component or correct its name.",
            )
        })?;
        let descriptor = &registration.descriptor;
        let mut properties = Fields::new();
        let mut attached = Fields::new();
        let mut events = BTreeMap::new();
        let mut seen = BTreeSet::new();
        let is_row = identity.is_some();
        let mut key = identity;
        let mut span = node.span.clone();
        let mut slot = "default".to_string();
        let mut opacity = None;
        let mut styling = styles::Styling::default();
        let mut local = Vec::new();
        let rules = node
            .children
            .iter()
            .take_while(|child| matches!(child.name.as_str(), "style" | "state" | "transition"))
            .count();
        styling.scope = styles::scope(&self.resolver, &scope, &node.children[..rules])?;
        if let (Some(outer), Some(inner)) = (outer, &styling.scope) {
            styling.scope = Some(outer.scoped(inner));
        }
        let inherited = styling.scope.as_ref().or(outer);
        let mut bindings = BTreeMap::new();
        for property in &node.properties {
            let field = property.name.as_str();
            let invalid = |expected: &str| {
                error(&property.value_span, format!("{field} requires {expected}"))
                    .with_repair(expected, format!("Supply {expected} for {field}."))
            };
            if !seen.insert(field) {
                return Err(error(&property.span, format!("duplicate property {field}")));
            }
            if field == "key" {
                let Expr::Text(text) = &property.value else {
                    return Err(invalid("a literal text key"));
                };
                if text.is_empty() || key.replace(text.clone()).is_some() {
                    return Err(invalid("one nonempty key"));
                }
                span = property.value_span.clone();
                continue;
            }
            if field == "slot" {
                let Expr::Text(text) = &property.value else {
                    return Err(invalid("a literal slot name"));
                };
                if parent.is_none() {
                    return Err(invalid("a parent"));
                }
                slot = text.clone();
                continue;
            }
            if field == "tooltip" {
                let value = self
                    .resolver
                    .eval(&property.value, &scope, &property.value_span)?;
                if !matches!(
                    value,
                    Expr::Text(_) | Expr::Translate(..) | Expr::Localized(..)
                ) {
                    return Err(invalid("tooltip text"));
                }
                styling.tooltip = Some(value);
                continue;
            }
            if field == "class" {
                let Expr::Text(class) =
                    self.resolver
                        .eval(&property.value, &scope, &property.value_span)?
                else {
                    return Err(invalid("text"));
                };
                styling.class = Some(class.into());
                continue;
            }
            if field.starts_with("animate.") || field.starts_with("style.") {
                let mut declaration = property.clone();
                declaration.name = field.strip_prefix("style.").unwrap_or(field).into();
                declaration.value =
                    self.resolver
                        .eval(&property.value, &scope, &property.value_span)?;
                local.push(declaration);
                continue;
            }
            let attached_kind = parent.and_then(|(contract, _)| contract.attached.get(field));
            let event = field.strip_prefix("on ");
            if !descriptor.inputs.contains_key(field)
                && attached_kind.is_none()
                && field != "opacity"
                && !event.is_some_and(|event| descriptor.events.contains_key(event))
            {
                return Err(error(
                    &property.span,
                    format!("unknown property {field} on {name}"),
                )
                .with_repair(
                    format!("a property declared by {name} or its parent"),
                    format!(
                        "Remove {field} or use a registered property. Inputs include {:?}.",
                        descriptor.inputs.keys().collect::<Vec<_>>()
                    ),
                ));
            }
            let value = self
                .resolver
                .eval(&property.value, &scope, &property.value_span)?;
            let direct = if let Expr::Reference(input) = &property.value {
                self.registry.inputs.contains_key(input)
            } else {
                false
            };
            if let Some(event) = event {
                let Expr::Invoke(command, args) = value else {
                    return Err(invalid("a command handler"));
                };
                events.insert(event.to_string(), (command, args));
            } else if field == "opacity" {
                if !matches!(value, Expr::Number(number) if (0.0..=1.).contains(&number)) {
                    return Err(invalid("opacity in 0..=1"));
                }
                opacity = Some(if direct {
                    property.value.clone()
                } else {
                    value
                });
            } else if let Some(expected) = attached_kind {
                if template::kind(&value) != Some(*expected) {
                    return Err(invalid(&format!("{expected:?}")));
                }
                attached.insert(field.into(), value);
            } else {
                if direct {
                    bindings.insert(field, property.value.clone());
                }
                properties.insert(field.into(), value);
            }
        }
        let mut declarations = styles::declarations(self.resolver.file, &local)?;
        let animation = declarations.animate_opacity.take();
        if declarations != Default::default() {
            styling.local = Some(declarations);
        }
        let at = |field: &str| {
            node.properties
                .iter()
                .find(|item| item.name == field)
                .map_or(&node.span, |item| &item.value_span)
        };
        for (&field, contract) in &descriptor.inputs {
            if let Some(default) = &contract.default {
                properties
                    .entry(field.into())
                    .or_insert_with(|| literal(default));
            }
            let Some(value) = properties.get(field) else {
                if contract.required {
                    return Err(
                        error(&node.span, format!("{name} requires {field}")).with_repair(
                            format!("{field} ({:?})", contract.kind),
                            format!("Add the {field} property to {name}."),
                        ),
                    );
                }
                continue;
            };
            let valid = match contract.kind {
                Type::Tracks => layouts::tracks(value).is_ok(),
                Type::Message => matches!(
                    value,
                    Expr::Text(_) | Expr::Translate(..) | Expr::Localized(..)
                ),
                expected => template::kind(value) == Some(expected),
            };
            if !valid {
                return Err(
                    error(at(field), format!("{field} requires {:?}", contract.kind)).with_repair(
                        format!("{:?}", contract.kind),
                        format!("Supply a {:?} value for {field}.", contract.kind),
                    ),
                );
            }
            if let (Some(range), Expr::Number(number)) = (&contract.range, value)
                && !range.contains(number)
            {
                return Err(
                    error(at(field), format!("{field} requires a value in {range:?}")).with_repair(
                        format!("{range:?}"),
                        format!("Set {field} within {range:?}."),
                    ),
                );
            }
        }
        if descriptor.keyed && key.is_none() {
            return Err(error(
                &node.span,
                format!("{name} needs an explicit sibling key"),
            ));
        }
        let placement = if let Some((parent_contract, parent_kind)) = parent {
            let Some(rule) = parent_contract.slots.get(slot.as_str()) else {
                return Err(error(
                    at("slot"),
                    format!("{} has no {slot} slot for {name}", parent_contract.name),
                ));
            };
            if !rule.allowed.is_empty() && !rule.allowed.contains(&name) {
                return Err(error(
                    &node.span,
                    format!("{name} is not allowed in {slot}"),
                ));
            }
            if let Kind::Layout(layout) = parent_kind
                && !parent_contract.attached.is_empty()
            {
                (layout.placement)(&layout.algorithm, &attached).map_err(|message| {
                    let field = attached
                        .keys()
                        .find(|field| message.starts_with(field.as_str()))
                        .or_else(|| attached.keys().next());
                    error(field.map_or(&node.span, |name| at(name)), message)
                })?
            } else {
                None
            }
        } else {
            None
        };
        let bound = |field: &str| bindings.get(field).unwrap_or(&properties[field]).clone();
        let kind = match registration.renderer {
            Renderer::Layout(build) => Kind::Layout(
                build(name, &properties).map_err(|message| error(&node.span, message))?,
            ),
            Renderer::Label => Kind::Label(bound("text")),
            Renderer::Button => {
                let Expr::Text(icon) = &properties["icon"] else {
                    return Err(error(&node.span, "expected an icon name".into()));
                };
                use syna_widgets::form::Selection;
                let Expr::Text(kind) = &properties["selection"] else {
                    return Err(error(
                        at("selection"),
                        "expected a selection control name".into(),
                    ));
                };
                let selection = match kind.as_str() {
                    "" => None,
                    "checkbox" => Some(Selection::CheckBox),
                    "radio" => Some(Selection::Radio),
                    "tab" => Some(Selection::Tab),
                    "chip" => Some(Selection::Chip),
                    "radio-chip" => Some(Selection::RadioChip),
                    _ => {
                        return Err(error(
                            at("selection"),
                            format!("unknown selection control {kind}"),
                        ));
                    }
                };
                Kind::Button {
                    text: if selection.is_some() {
                        properties["text"].clone()
                    } else {
                        bound("text")
                    },
                    enabled: bound("enabled"),
                    icon: icon.clone(),
                    only: properties["icon_only"] == Expr::Bool(true),
                    selection: selection
                        .map(|kind| (kind, properties["selected"] == Expr::Bool(true))),
                }
            }
            Renderer::Field => {
                if self.ui.layout.text_stats().is_none() {
                    return Err(error(
                        &node.span,
                        "install a text engine before mounting fields".into(),
                    ));
                }
                let multiple = properties["multiline"] == Expr::Bool(true);
                let Expr::Number(width) = properties["width"] else {
                    unreachable!()
                };
                let height = match properties.get("height") {
                    Some(Expr::Number(height)) => *height,
                    _ if multiple => 96.,
                    _ => 32.,
                };
                Kind::Field {
                    name: properties["name"].clone(),
                    lines: if multiple {
                        Lines::Multiple
                    } else {
                        Lines::Single
                    },
                    size: Size { width, height },
                }
            }
            Renderer::Custom(_) => {
                let mut values = Properties::new();
                for (field, expr) in properties {
                    let value = match expr {
                        Expr::Text(value) => Value::Text(value),
                        Expr::Bool(value) => Value::Bool(value),
                        Expr::Number(value) => Value::Number(value),
                        Expr::Id(value) => Value::Id(value),
                        Expr::Translate(..) | Expr::Localized(..) => Value::Message(expr),
                        Expr::Tracks(_) => Value::Tracks(
                            layouts::tracks(&expr).map_err(|message| error(at(&field), message))?,
                        ),
                        _ => {
                            return Err(error(at(&field), "unsupported component property".into()));
                        }
                    };
                    let value = if let Some(Expr::Reference(input)) = bindings.get(field.as_str()) {
                        Value::Binding(self.registry.inputs[input])
                    } else {
                        value
                    };
                    values.insert(field, value);
                }
                Kind::Custom(values)
            }
        };
        let validate = |children: &[Plan]| {
            let mut keys = BTreeSet::new();
            let mut names = BTreeMap::new();
            for child in children {
                *names.entry(&child.name).or_insert(0) += 1;
            }
            for child in children {
                if matches!(child.key, Key::Slot(_)) && names[&child.name] > 1 {
                    return Err(error(
                        &child.span,
                        format!("{} needs an explicit sibling key", child.name),
                    ));
                }
                if matches!(child.key, Key::Named(_)) && !keys.insert(&child.key) {
                    return Err(
                        error(&child.span, "duplicate sibling key".into()).with_repair(
                            "a unique sibling key",
                            "Give each sibling a distinct key or stable row ID.",
                        ),
                    );
                }
            }
            Ok(())
        };
        let old_children: BTreeMap<_, _> = previous
            .into_iter()
            .flat_map(|plan| plan.children.iter())
            .map(|child| {
                let identity = match &child.key {
                    Key::Named(key) => Some(key.as_str()),
                    _ => None,
                };
                ((child.source, identity), child)
            })
            .collect();
        let mut children = self.resolver.expand(
            &node.children[rules..],
            scope,
            &validate,
            &mut |child, local, key| {
                let identity = key.as_deref().or_else(|| {
                    child
                        .properties
                        .iter()
                        .find_map(|property| match &property.value {
                            Expr::Text(name) if property.name == "key" => Some(name.as_str()),
                            _ => None,
                        })
                });
                let old = old_children
                    .get(&(child.span.bytes.start, identity))
                    .copied();
                self.node(child, local, key, Some((descriptor, &kind)), old, inherited)
            },
        )?;
        for (index, child) in children.iter_mut().enumerate() {
            if matches!(child.key, Key::Slot(_)) {
                child.key = Key::Slot(index)
            }
        }
        for (&slot, rule) in &descriptor.slots {
            let count = children.iter().filter(|child| child.slot == slot).count();
            if !rule.count.contains(&count) {
                return Err(error(
                    &node.span,
                    format!("{slot} requires {:?} children", rule.count),
                ));
            }
        }
        // Plain children inherit through ECS. Only nested sheets need recomposition.
        let has_scope = styling.scope.is_some() || children.iter().any(|child| child.has_scope);
        Ok(Plan {
            has_scope,
            key: key.map_or(Key::Slot(0), Key::Named),
            name: name.into(),
            kind,
            events,
            placement,
            opacity,
            animation,
            styling,
            mounted_rows: usize::from(is_row)
                + children.iter().map(|plan| plan.mounted_rows).sum::<usize>(),
            children: Rc::new(children),
            version: Rc::new(()),
            source: node.span.bytes.start,
            dependencies,
            collections,
            parent_layout,
            outer: if has_scope { outer.cloned() } else { None },
            slot,
            span,
        })
    }
}
