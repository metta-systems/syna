use {
    super::*,
    alloc::{boxed::Box, collections::BTreeSet, string::String},
    core::{any::TypeId, cell::RefCell},
    hashbrown::HashMap,
    syna_reactive::{Context, Graph, Links, Node, Signal, Stats},
};

pub type Target = (Entity, PropertyId);
pub type BindingError = syna_reactive::Error<Target>;
type Dependencies = Graph<Target, World>;
type Publish = Box<dyn Fn(&mut World, &Dependencies)>;

#[derive(Default)]
pub(crate) struct Bindings {
    graph: Dependencies,
    pub(super) writers: HashMap<Target, Publish>,
    // Include descriptors read before the first component of their type exists.
    fields: RefCell<BTreeSet<PropertyId>>,
}

impl Bindings {
    pub(crate) fn remove(&mut self, entity: Entity, component: Option<TypeId>) {
        for &field in self.fields.get_mut().iter() {
            if component.is_none_or(|component| field.component == component) {
                let target = (entity, field);
                self.writers.remove(&target);
                self.graph.remove(Node::External(target));
            }
        }
    }

    pub(crate) fn replace_component(&mut self, entity: Entity, component: TypeId) {
        for &field in self.fields.get_mut().iter() {
            if field.component == component && self.writers.remove(&(entity, field)).is_some() {
                self.graph.remove(Node::External((entity, field)));
            }
        }
    }

    pub(super) fn replace(&mut self, target: Target) {
        if self.writers.remove(&target).is_some() {
            self.graph.remove(Node::External(target));
        }
    }

    pub(super) fn changed(&mut self, events: &[PropertyChange]) {
        for event in events {
            self.graph
                .invalidate(Node::External((event.entity, event.property)));
        }
    }

    pub(super) fn moved(&mut self, entity: Entity) {
        // Even a move between equal-valued parents can change future reads.
        for &field in self.fields.get_mut().iter() {
            self.graph.invalidate(Node::External((entity, field)));
        }
    }
}

pub struct ReadContext<'read, 'batch, 'graph>(&'read mut Context<'batch, 'graph, Target, World>);

impl ReadContext<'_, '_, '_> {
    pub fn read<T: Clone + 'static>(&mut self, signal: Signal<T>) -> Result<T, BindingError> {
        self.0.read(signal)
    }

    pub fn fail(&self, message: impl Into<String>) -> BindingError {
        self.0.fail(message)
    }

    /// Track the inherited path up to the first override, including staged bindings.
    pub fn property<C: Component, T: Clone + 'static>(
        &mut self,
        entity: Entity,
        property: &'static Property<C, T>,
    ) -> Result<T, BindingError> {
        let target = (entity, property.id());
        self.0
            .host()
            .bindings
            .fields
            .borrow_mut()
            .insert(property.id());
        let mut current = entity;
        loop {
            if let Some(value) = self.0.external((current, property.id()))? {
                return Ok(value);
            }
            let world = self.0.host();
            if !property.inherit
                || world
                    .get::<C>(current)
                    .is_some_and(|component| !matches!((property.read)(component), Local::Inherit))
            {
                break;
            }
            let Some(parent) = world.parent(current) else {
                break;
            };
            current = parent;
        }
        self.0
            .host()
            .resolve(entity, property)
            .map(|resolved| resolved.value)
            .ok_or_else(|| self.0.missing(Node::External(target)))
    }
}

impl World {
    pub fn signal<T: 'static>(&mut self, value: T) -> Signal<T> {
        self.bindings.graph.signal(value)
    }

    /// Read a signal outside a binding without registering a dependency.
    pub fn signal_value<T: 'static>(&self, signal: Signal<T>) -> Option<&T> {
        self.bindings.graph.value(signal.node())
    }

    pub fn set_signal<T: PartialEq + 'static>(
        &mut self,
        signal: Signal<T>,
        value: T,
    ) -> Result<(), BindingError> {
        self.bindings.graph.set(signal, value)
    }

    pub fn remove_signal<T>(&mut self, signal: Signal<T>) {
        self.bindings.graph.remove(signal.node())
    }

    pub fn computed<T: PartialEq + 'static>(
        &mut self,
        evaluate: impl Fn(&mut ReadContext) -> Result<T, BindingError> + 'static,
    ) -> Signal<T> {
        self.bindings
            .graph
            .computed(move |context| evaluate(&mut ReadContext(context)))
    }

    pub fn bind<C: Component + Clone + Default, T: Clone + 'static>(
        &mut self,
        entity: Entity,
        property: &'static Property<C, T>,
        evaluate: impl Fn(&mut ReadContext) -> Result<T, BindingError> + 'static,
    ) -> Result<(), PropertyError> {
        if !self.contains(entity) {
            return Err(PropertyError::Stale);
        }
        self.properties.register::<C>();
        let property = self.properties.field(property)?.descriptor;
        let target = (entity, property.id());
        self.bindings.fields.get_mut().insert(property.id());
        self.bindings.graph.bind(
            target,
            move |context| {
                let value = evaluate(&mut ReadContext(context))?;
                if !(property.validate)(&value) {
                    return Err(context.invalid());
                }
                if context.host().get::<C>(entity).is_none() {
                    let mut component = C::default();
                    *(property.write)(&mut component) = Local::Value(value.clone());
                    if !context.host().properties.valid(&component) {
                        return Err(context.invalid());
                    }
                }
                Ok(value)
            },
            property.equal,
        );
        self.bindings.writers.insert(
            target,
            Box::new(move |world, graph| {
                let value = graph.value::<T>(Node::External(target)).unwrap().clone();
                world
                    .write_local(entity, property, Local::Value(value))
                    .expect("validated binding target");
            }),
        );
        Ok(())
    }

    pub fn unbind<C: Component + Clone + Default, T: 'static>(
        &mut self,
        entity: Entity,
        property: &'static Property<C, T>,
    ) -> Result<(), PropertyError> {
        if self.bindings.writers.contains_key(&(entity, property.id())) {
            self.clear(entity, property)?;
        }
        Ok(())
    }

    /// Keep direct source edits on failure. Only publish validated outputs.
    pub fn commit(&mut self) -> Result<(), BindingError> {
        let mut graph = core::mem::take(&mut self.bindings.graph);
        let result = graph.commit(self);
        if let Ok(outputs) = &result {
            let writers = core::mem::take(&mut self.bindings.writers);
            for target in outputs {
                writers[target](self, &graph)
            }
            self.bindings.writers = writers;
        }
        self.bindings.graph = graph;
        result.map(|_| ())
    }

    #[cfg(feature = "inspect")]
    pub fn binding_nodes(&self) -> impl Iterator<Item = (Node<Target>, &Links<Target>, bool)> {
        self.bindings.graph.nodes()
    }

    pub fn binding_stats(&self) -> Stats {
        self.bindings.graph.stats()
    }

    pub fn binding_links(&self, node: Node<Target>) -> Option<&Links<Target>> {
        self.bindings.graph.links(node)
    }
}
