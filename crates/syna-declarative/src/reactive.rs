use {
    super::*,
    std::rc::Rc,
    syna::world::{BindingError, Property, ReadContext},
    syntax::{Diagnostic, Document, Expr, Node},
    template::{Fields, Model, Resolver},
};

#[derive(Clone, Copy)]
struct Row(Signal<Rc<Fields>>);

impl PartialEq for Row {
    fn eq(&self, other: &Self) -> bool {
        self.0.node::<()>() == other.0.node::<()>()
    }
}

/// The host owns the logical data. Each visible row has a separate signal.
/// The order signal changes only on structural edits.
#[derive(Clone, Copy)]
pub struct Collection(Signal<Rc<Vec<Row>>>);

impl Collection {
    pub fn new(ui: &mut Ui, rows: Vec<Fields>) -> Self {
        let order = rows
            .into_iter()
            .map(|fields| Row(ui.world.signal(Rc::new(fields))))
            .collect();
        Self(ui.world.signal(Rc::new(order)))
    }

    fn order(self, ui: &Ui) -> Result<Rc<Vec<Row>>, BindingError> {
        ui.world
            .signal_value(self.0)
            .cloned()
            .ok_or_else(|| BindingError::Missing(vec![self.0.node()]))
    }

    fn invalid(self) -> BindingError {
        BindingError::Invalid(vec![self.0.node()])
    }

    pub fn replace(self, ui: &mut Ui, rows: Vec<Fields>) -> Result<(), BindingError> {
        let old = self.order(ui)?;
        let order = rows
            .into_iter()
            .map(|fields| Row(ui.world.signal(Rc::new(fields))))
            .collect();
        ui.world.set_signal(self.0, Rc::new(order))?;
        for row in old.iter() {
            ui.world.remove_signal(row.0);
        }
        Ok(())
    }

    pub fn edit(
        self,
        ui: &mut Ui,
        index: usize,
        edit: impl FnOnce(&mut Fields),
    ) -> Result<(), BindingError> {
        let order = self.order(ui)?;
        let row = order.get(index).ok_or_else(|| self.invalid())?;
        let mut fields = ui.world.signal_value(row.0).unwrap().clone();
        edit(Rc::make_mut(&mut fields));
        ui.world.set_signal(row.0, fields)
    }

    pub fn insert(self, ui: &mut Ui, index: usize, fields: Fields) -> Result<(), BindingError> {
        let mut order = self.order(ui)?;
        if index > order.len() {
            return Err(self.invalid());
        }
        Rc::make_mut(&mut order).insert(index, Row(ui.world.signal(Rc::new(fields))));
        ui.world.set_signal(self.0, order)
    }

    pub fn remove_at(self, ui: &mut Ui, index: usize) -> Result<(), BindingError> {
        let mut order = self.order(ui)?;
        if index >= order.len() {
            return Err(self.invalid());
        }
        let row = Rc::make_mut(&mut order).remove(index);
        ui.world.set_signal(self.0, order)?;
        ui.world.remove_signal(row.0);
        Ok(())
    }

    pub fn move_row(self, ui: &mut Ui, from: usize, to: usize) -> Result<(), BindingError> {
        let mut order = self.order(ui)?;
        if from >= order.len() || to >= order.len() {
            return Err(self.invalid());
        }
        let rows = Rc::make_mut(&mut order);
        let row = rows.remove(from);
        rows.insert(to, row);
        ui.world.set_signal(self.0, order)
    }

    pub fn remove(self, ui: &mut Ui) {
        if let Ok(order) = self.order(ui) {
            for row in order.iter() {
                ui.world.remove_signal(row.0);
            }
            ui.world.remove_signal(self.0);
        }
    }
}

impl<C> Registry<C> {
    pub fn observe_collection(&mut self, name: &str, fields: &[(&str, Type)], rows: Collection) {
        self.collection(name, fields);
        self.collections.insert(name.to_owned(), rows);
    }
}

pub trait Scalar: syna_contracts::PropertyType + Clone + 'static {
    fn expression(self) -> Expr;
}

macro_rules! scalar {
    ($ty:ty, $variant:ident) => {
        impl Scalar for $ty {
            fn expression(self) -> Expr {
                Expr::$variant(self)
            }
        }
    };
}

scalar!(String, Text);
scalar!(bool, Bool);
scalar!(f32, Number);
scalar!(u64, Id);

pub(super) type Reader = Rc<dyn Fn(&mut ReadContext) -> Result<Expr, BindingError>>;

#[derive(Default)]
pub struct Outputs(BTreeMap<&'static str, (Type, Reader)>);

impl Outputs {
    pub fn signal<T: Scalar>(&mut self, port: Output<T>, source: Signal<T>) {
        self.0.insert(
            port.name,
            (
                T::KIND,
                Rc::new(move |context| context.read(source).map(Scalar::expression)),
            ),
        );
    }

    pub fn property<C: syna::world::Component, T: Scalar>(
        &mut self,
        port: Output<T>,
        owner: Entity,
        field: &'static Property<C, T>,
    ) {
        self.0.insert(
            port.name,
            (
                T::KIND,
                Rc::new(move |context| context.property(owner, field).map(Scalar::expression)),
            ),
        );
    }
}

type Sources = BTreeMap<String, Reader>;

#[derive(Clone)]
pub(super) struct Port {
    pub(super) owner: Entity,
    read: Reader,
}

impl PartialEq for Port {
    fn eq(&self, other: &Self) -> bool {
        self.owner == other.owner
    }
}

pub(super) type Ports = BTreeMap<String, Port>;

impl Outputs {
    pub(super) fn attach(
        self,
        owner: Entity,
        key: &str,
        descriptor: &Descriptor,
        sources: &mut Ports,
    ) -> Result<(), String> {
        for (&field, &kind) in &descriptor.outputs {
            let Some((actual, reader)) = self.0.get(field) else {
                return Err(format!("missing source for {key}.{field}"));
            };
            if kind != *actual {
                return Err(format!("wrong source type for {key}.{field}"));
            }
            if sources
                .insert(
                    format!("{key}.{field}"),
                    Port {
                        owner,
                        read: reader.clone(),
                    },
                )
                .is_some()
            {
                return Err(format!("ambiguous output {key}.{field}"));
            }
        }
        Ok(())
    }
}

pub(super) fn references(expr: &Expr, visit: &mut impl FnMut(&str)) {
    match expr {
        Expr::Reference(name) => visit(name),
        Expr::Choose(test, yes, no) => {
            references(test, visit);
            references(yes, visit);
            references(no, visit)
        }
        Expr::Compare(_, left, right) => {
            references(left, visit);
            references(right, visit)
        }
        Expr::Tracks(values) | Expr::Invoke(_, values) => {
            for value in values {
                references(value, visit)
            }
        }
        Expr::Localized(_, _, args) => {
            for (_, value) in args {
                references(value, visit)
            }
        }
        _ => {}
    }
}

#[derive(Default, Debug, Clone, Copy)]
pub struct FlushStats {
    /// World graph evaluations during the flush, including native bindings.
    pub evaluations: usize,
    /// Non-layout controls applied by the incremental plan.
    pub applied_controls: usize,
    /// Number of expression results that changed.
    pub changed: usize,
    /// Live roots produced by keyed repetitions.
    pub mounted_rows: usize,
}

type Guards = Vec<(Signal<Expr>, bool)>;
type Rows = Rc<Vec<Rc<Fields>>>;

#[derive(Default)]
pub(super) struct Program {
    pub native: native::Bindings,
    pub schema: Option<template::Schema>,
    // Only the signal handle reaches these custom components. Keep the payload
    // out of expression snapshots and the per-frame equality check.
    pub direct_text: std::collections::BTreeSet<String>,
    branches: BTreeMap<String, Vec<Guards>>,
    slices: BTreeMap<String, Signal<Rows>>,
    pub plan: Option<compile::Plan>,
    pub changed: std::collections::BTreeSet<String>,
    observed: BTreeMap<String, Rows>,
    ports: BTreeMap<String, Signal<Option<Port>>>,
    bindings: Vec<(String, Signal<Expr>)>,
    pub document: Option<Document>,
    pub model: Model,
    pub values: Fields,
    pub stats: FlushStats,
}

fn active(
    context: &mut ReadContext,
    guards: &[(Signal<Expr>, bool)],
) -> Result<bool, BindingError> {
    for &(condition, expected) in guards {
        if context.read(condition)? != Expr::Bool(expected) {
            return Ok(false);
        }
    }
    Ok(true)
}

impl Program {
    pub fn retry(&mut self) {
        self.observed.clear();
        self.changed.clear();
    }

    pub fn dispose(&mut self, ui: &mut Ui) {
        for (_, signal) in core::mem::take(&mut self.slices) {
            ui.world.remove_signal(signal)
        }
        for (_, signal) in self.bindings.drain(..) {
            ui.world.remove_signal(signal)
        }
        for (_, signal) in core::mem::take(&mut self.ports) {
            ui.world.remove_signal(signal)
        }
    }

    pub fn prepare<C>(
        registry: &Registry<C>,
        ui: &Ui,
        description: BoundDocument,
        model: &Model,
    ) -> Result<Self, Diagnostic> {
        let BoundDocument { document, bindings } = description;
        let mut program = Self {
            native: bindings,
            model: model.clone(),
            ..Self::default()
        };
        if !program.native.callbacks.is_empty() {
            let mut schema = registry.schema.clone();
            for name in program.native.callbacks.keys() {
                schema.command(name, &[]);
            }
            program.schema = Some(schema);
        }
        program.document = Some(document);
        let document = program.document.as_ref().unwrap();
        fn classify<C>(
            node: &Node,
            registry: &Registry<C>,
            used: &mut std::collections::BTreeSet<String>,
            evaluated: &mut std::collections::BTreeSet<String>,
        ) {
            for property in &node.properties {
                if let Expr::Reference(name) = &property.value
                    && matches!(registry.inputs.get(name), Some(Input::Text(_)))
                    && let Some(component) = registry.components.get(&node.name)
                    && matches!(component.renderer, Renderer::Custom(_))
                    && component
                        .descriptor
                        .inputs
                        .get(property.name.as_str())
                        .is_some_and(|field| field.kind == Type::Text)
                {
                    used.insert(name.clone());
                } else {
                    references(&property.value, &mut |name| {
                        evaluated.insert(name.into());
                    });
                }
            }
            for child in &node.children {
                classify(child, registry, used, evaluated);
            }
        }
        let mut evaluated = std::collections::BTreeSet::new();
        classify(
            &document.root,
            registry,
            &mut program.direct_text,
            &mut evaluated,
        );
        program.direct_text.retain(|name| !evaluated.contains(name));
        for (name, collection) in &registry.collections {
            let order = collection
                .order(ui)
                .map_err(|_| program.error(format!("missing collection {name}")))?;
            program.model.collections.insert(
                name.clone(),
                order
                    .iter()
                    .map(|row| ui.world.signal_value(row.0).unwrap().as_ref().clone())
                    .collect(),
            );
        }

        fn declare<C>(
            node: &Node,
            registry: &Registry<C>,
            values: &mut Fields,
        ) -> Result<(), String> {
            if let Some(registration) = registry.components.get(&node.name)
                && let Some(Expr::Text(key)) = node
                    .properties
                    .iter()
                    .find(|p| p.name == "key")
                    .map(|p| &p.value)
            {
                for (field, kind) in &registration.descriptor.outputs {
                    let value = match kind {
                        Type::Bool => Expr::Bool(false),
                        Type::Text => Expr::Text(String::new()),
                        Type::Number => Expr::Number(0.),
                        Type::Id => Expr::Id(0),
                        _ => return Err(format!("unsupported output {field}")),
                    };
                    if values.insert(format!("{key}.{field}"), value).is_some() {
                        return Err(format!("ambiguous output {key}.{field}"));
                    }
                }
            }
            for child in &node.children {
                declare(child, registry, values)?
            }
            Ok(())
        }
        declare(&document.root, registry, &mut program.values)
            .map_err(|message| program.error(message))?;
        Ok(program)
    }

    fn rows(&mut self, ui: &Ui) -> Result<bool, Diagnostic> {
        let mut changed = false;
        for (name, &source) in &self.slices {
            let rows = ui
                .world
                .signal_value(source)
                .ok_or_else(|| self.error(format!("missing collection {name}")))?;
            if !self
                .observed
                .get(name)
                .is_some_and(|last| Rc::ptr_eq(last, rows))
            {
                let previous = self.observed.insert(name.clone(), rows.clone());
                let current = self.model.collections.get_mut(name).unwrap();
                current.truncate(rows.len());
                for (index, row) in rows.iter().enumerate() {
                    if previous
                        .as_ref()
                        .and_then(|old| old.get(index))
                        .is_some_and(|old| Rc::ptr_eq(old, row))
                    {
                        continue;
                    }
                    if index == current.len() {
                        current.push(row.as_ref().clone());
                    } else {
                        current[index] = row.as_ref().clone();
                    }
                }
                self.changed.insert(name.clone());
                changed = true;
            }
        }
        Ok(changed)
    }

    pub fn error(&self, message: String) -> Diagnostic {
        let document = self.document.as_ref().unwrap();
        Diagnostic::new(&document.file, document.root.span.clone(), message)
    }

    pub fn reconnect(&self, ui: &mut Ui, mut mounted: Ports) -> Result<bool, Diagnostic> {
        let mut changed = false;
        for (name, &signal) in &self.ports {
            let port = mounted.remove(name);
            if ui.world.signal_value(signal) != Some(&port) {
                ui.world
                    .set_signal(signal, port)
                    .map_err(|error| self.error(format!("{error:?}")))?;
                changed = true;
            }
        }
        Ok(changed)
    }

    pub fn port_count(&self) -> usize {
        self.ports.len()
    }

    /// Prepare a candidate against its own graph before replacing live bindings.
    /// Dynamic values must be evaluated before checking ranges and track counts.
    pub fn stage<C>(
        &mut self,
        registry: &Registry<C>,
        ui: &mut Ui,
        ports: Ports,
    ) -> Result<compile::Plan, Diagnostic> {
        let document = self.document.as_ref().unwrap();
        let original = if self.native.readers.is_empty() {
            registry.compile(ui, document, self, false)?;
            None
        } else {
            Some(document.clone())
        };
        self.connect(registry, ui, ports);
        self.refresh(ui)?;
        if let Some(original) = original {
            // Check inactive declarations against the original, unlowered references.
            registry.compile(ui, &original, self, false)?;
        }
        registry.compile(ui, self.document.as_ref().unwrap(), self, true)
    }

    pub fn connect<C>(&mut self, registry: &Registry<C>, ui: &mut Ui, mut mounted: Ports) {
        let mut sources = Sources::new();
        for (name, default) in &self.values {
            let port = ui.world.signal(mounted.remove(name));
            self.ports.insert(name.clone(), port);
            let default = default.clone();
            sources.insert(
                name.clone(),
                Rc::new(move |context| match context.read(port)? {
                    Some(source) => (source.read)(context),
                    None => Ok(default.clone()),
                }),
            );
        }
        for (name, &input) in &registry.inputs {
            if self.direct_text.contains(name) {
                continue;
            }
            sources.insert(
                name.clone(),
                Rc::new(move |context| match input {
                    Input::Bool(signal) => context.read(signal).map(Expr::Bool),
                    Input::Number(signal) => context.read(signal).map(Expr::Number),
                    Input::Text(signal) => context.read(signal).map(Expr::Text),
                }),
            );
        }
        let mut document = self.document.take().unwrap();
        self.lower(
            ui,
            &mut document.root,
            &sources,
            &Rc::new(self.schema.as_ref().unwrap_or(&registry.schema).clone()),
            &[],
        );
        self.document = Some(document);
        for (name, branches) in core::mem::take(&mut self.branches) {
            let Some(&collection) = registry.collections.get(&name) else {
                continue;
            };
            let signal = ui.world.computed(move |context| {
                for guards in &branches {
                    if active(context, guards)? {
                        let order = context.read(collection.0)?;
                        return order
                            .iter()
                            .map(|row| context.read(row.0))
                            .collect::<Result<Vec<_>, _>>()
                            .map(Rc::new);
                    }
                }
                Ok(Rc::default())
            });
            self.slices.insert(name, signal);
        }
    }
    // Compile scoped expressions into the world's transactional graph. Row
    // references stay local to keyed expansion and are checked against its schema.
    fn lower(
        &mut self,
        ui: &mut Ui,
        node: &mut Node,
        sources: &Sources,
        schema: &Rc<template::Schema>,
        guards: &[(Signal<Expr>, bool)],
    ) -> Option<Signal<Expr>> {
        if node.name == "for"
            && let Some(Expr::Reference(collection)) =
                node.properties.first().map(|property| &property.value)
        {
            self.branches
                .entry(collection.clone())
                .or_default()
                .push(guards.to_vec());
        }
        let mut bound = None;
        for property in &mut node.properties {
            if node.name == "for" {
                continue;
            }
            if let Expr::Reference(name) = &property.value
                && let Some((inactive, read)) = self.native.readers.remove(name)
            {
                let conditions = guards.to_vec();
                let signal = ui.world.computed(move |context| {
                    if active(context, &conditions)? {
                        read(context)
                    } else {
                        Ok(inactive.clone())
                    }
                });
                self.bindings.push((name.clone(), signal));
                bound = Some(signal);
                continue;
            }
            let mut reads = Sources::new();
            let mut local = false;
            references(&property.value, &mut |name| {
                if let Some(source) = sources.get(name) {
                    reads.insert(name.into(), source.clone());
                } else if !self.model.values.contains_key(name) {
                    local = true
                }
            });
            // Static conditions must also guard a native descendant whose
            // captures can reference unavailable signals.
            let static_guard = node.name == "if" && !local && !self.native.readers.is_empty();
            if reads.is_empty() && !static_guard {
                continue;
            }
            if local {
                // Mixed row and global expressions are resolved per key. Subscribe
                // only to their global sources here, leaving the row fields local.
                for (name, read) in reads {
                    if !self.values.contains_key(&name) && !self.model.values.contains_key(&name) {
                        let signal = ui.world.computed(move |context| read(context));
                        self.bindings
                            .push((format!("#{}", self.bindings.len()), signal));
                    } else if self.values.contains_key(&name)
                        && !self.bindings.iter().any(|(key, _)| key == &name)
                    {
                        let signal = ui.world.computed(move |context| read(context));
                        self.bindings.push((name, signal));
                    }
                }
                continue;
            }
            let expression = property.value.clone();
            let schema = schema.clone();
            let span = property.value_span.clone();
            let model = Model {
                values: self.model.values.clone(),
                ..Default::default()
            };
            let conditions = guards.to_vec();
            let signal = ui.world.computed(move |context| {
                if !active(context, &conditions)? {
                    // Inactive branches are skipped by the validated expansion.
                    return Ok(Expr::Bool(false));
                }
                let resolver = Resolver {
                    schema: &schema,
                    model: &model,
                    file: "",
                    active_only: true,
                };
                resolver
                    .evaluate(&expression, &span, &mut |name| match reads.get(name) {
                        Some(read) => read(context)
                            .map(Some)
                            .map_err(|error| resolver.error(&span, format!("{error:?}"))),
                        None => Ok(model.values.get(name).cloned()),
                    })
                    .map_err(|error| context.fail(error.message))
            });
            let name = format!("#{}", self.bindings.len());
            self.bindings.push((name.clone(), signal));
            bound = Some(signal);
            // Preserve direct bindings to native ECS fields.
            if !matches!(
                &property.value,
                Expr::Reference(input)
                    if !self.values.contains_key(input) && node.name != "let" && node.name != "if"
            ) {
                property.value = Expr::Reference(name);
            }
        }
        let mut scope = sources.clone();
        let mut branch = guards.to_vec();
        if node.name == "if"
            && let Some(condition) = bound
        {
            branch.push((condition, true));
        }
        let mut otherwise = None;
        for child in &mut node.children {
            let mut active = branch.clone();
            if child.name == "else"
                && let Some(condition) = otherwise
            {
                active.push((condition, false));
            }
            let binding = self.lower(ui, child, &scope, schema, &active);
            otherwise = if child.name == "if" { binding } else { None };
            if child.name == "let"
                && let Some(signal) = binding
            {
                scope.insert(
                    child.properties[0].name.clone(),
                    Rc::new(move |context| context.read(signal)),
                );
            }
        }
        bound
    }

    pub fn refresh(&mut self, ui: &mut Ui) -> Result<bool, Diagnostic> {
        ui.world
            .commit()
            .map_err(|error| self.error(format!("reactive binding failed: {error:?}")))?;
        self.stats = FlushStats {
            evaluations: ui.world.binding_stats().evaluations,
            mounted_rows: self.stats.mounted_rows,
            ..Default::default()
        };
        let rows = self.rows(ui)?;
        for (name, signal) in &self.bindings {
            let value = ui.world.signal_value(*signal).unwrap();
            if self.values.get(name) != Some(value) {
                self.values.insert(name.clone(), value.clone());
                self.stats.changed += 1;
            }
        }
        Ok(rows || self.stats.changed != 0)
    }
}
