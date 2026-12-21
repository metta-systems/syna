//! Read-only developer tools. No window, renderer or event loop is required.
extern crate alloc;

mod diagnostics;
mod history;

use {
    alloc::{
        boxed::Box,
        collections::BTreeMap,
        format,
        string::{String, ToString},
        vec::Vec,
    },
    core::any::{Any, TypeId},
    syna_core::{Entity, Layout, Node, PropertyId, Rect, Source, Target, World},
};
pub use {diagnostics::*, history::*};

type Formatter = Box<dyn Fn(&dyn Any) -> String>;

pub struct Formats(BTreeMap<TypeId, Formatter>);

impl Default for Formats {
    fn default() -> Self {
        let mut formats = Self(BTreeMap::new());
        formats.register::<bool>(|value| value.to_string());
        formats.register::<f32>(|value| value.to_string());
        formats.register::<u32>(|value| format!("#{value:08X}"));
        formats.register::<[f32; 2]>(|value| format!("{value:?}"));
        formats.register::<String>(|value| format!("<{} bytes>", value.len()));
        formats.register::<syna_core::Background>(|value| format!("#{:08X}", value.color));
        formats.register::<Rect>(|value| {
            format!(
                "{:.1},{:.1}  {:.1}x{:.1}",
                value.x, value.y, value.size.width, value.size.height
            )
        });
        formats
    }
}

impl Formats {
    pub fn register<T: 'static>(&mut self, format: impl Fn(&T) -> String + 'static) {
        self.0.insert(
            TypeId::of::<T>(),
            Box::new(move |value| format(value.downcast_ref().unwrap())),
        );
    }

    pub fn inspect(&self, world: &World, layout: &Layout, entity: Entity) -> Option<Snapshot> {
        if !world.contains(entity) {
            return None;
        }
        let mut components: Vec<_> = world.component_names(entity).collect();
        components.sort_unstable();
        let mut fields = Vec::new();
        world.inspect_fields(entity, |field| {
            let value = field.value.map_or_else(
                || "<unset>".into(),
                |value| {
                    self.0
                        .get(&value.type_id())
                        .map_or_else(|| "<opaque>".into(), |format| format(value))
                },
            );
            fields.push(Field {
                component: field.component,
                property: field.property,
                local: field.local,
                value,
                source: field.source,
                bound: field.bound,
                affects: field.affects,
            });
        });
        fields.sort_by_key(|field| (field.component, field.property.name));
        let ancestors =
            core::iter::successors(world.parent(entity), |&owner| world.parent(owner)).collect();
        Some(Snapshot {
            entity,
            ancestors,
            components,
            fields,
            geometry: layout.geometry(entity),
        })
    }
}

#[derive(Debug)]
pub struct Snapshot {
    pub entity: Entity,
    pub ancestors: Vec<Entity>,
    pub components: Vec<&'static str>,
    pub fields: Vec<Field>,
    pub geometry: Option<(Rect, Rect)>,
}

#[derive(Debug)]
pub struct Field {
    pub component: &'static str,
    pub property: PropertyId,
    pub local: &'static str,
    pub value: String,
    pub source: Option<Source>,
    pub bound: bool,
    pub affects: u32,
}

pub type Key = Node<Target>;

#[derive(Debug, Default)]
pub struct Graph {
    pub nodes: BTreeMap<Key, Edges>,
}

#[derive(Debug)]
pub struct Edges {
    pub inputs: Vec<Key>,
    pub subscribers: Vec<Key>,
    pub revision: u64,
    pub dirty: bool,
}

impl Graph {
    pub fn capture(world: &World) -> Self {
        let nodes = world
            .binding_nodes()
            .map(|(key, links, dirty)| {
                (
                    key,
                    Edges {
                        inputs: links.inputs.iter().copied().collect(),
                        subscribers: links.subscribers.iter().copied().collect(),
                        revision: links.revision,
                        dirty,
                    },
                )
            })
            .collect();
        Self { nodes }
    }

    /// Check both directions. An unused signal with no edges is valid.
    pub fn stale(&self, world: &World) -> Vec<Key> {
        self.nodes
            .iter()
            .filter_map(|(&key, edges)| {
                let stale = matches!(key, Node::External((entity, _)) if !world.contains(entity))
                    || edges.inputs.iter().any(|input| {
                        self.nodes
                            .get(input)
                            .is_none_or(|other| other.subscribers.binary_search(&key).is_err())
                    })
                    || edges.subscribers.iter().any(|reader| {
                        self.nodes
                            .get(reader)
                            .is_none_or(|other| other.inputs.binary_search(&key).is_err())
                    });
                stale.then_some(key)
            })
            .collect()
    }
}

pub fn node_name(key: Key) -> String {
    match key {
        Node::Signal(id) => format!("signal {id}"),
        Node::External((entity, property)) => format!("{}  {}", identity(entity), property.name),
    }
}

pub fn origin(source: Option<Source>) -> String {
    match source {
        None => "unset".into(),
        Some(Source::Default) => "default".into(),
        Some(Source::Theme) => "theme".into(),
        Some(Source::Local(entity)) => format!("local {}", identity(entity)),
        Some(Source::Styled(entity)) => format!("style {}", identity(entity)),
        Some(Source::Reset { entity, themed }) => format!(
            "reset {} to {}",
            identity(entity),
            if themed { "theme" } else { "default" }
        ),
    }
}
