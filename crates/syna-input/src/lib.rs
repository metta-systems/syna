//! Window-local routing over the latest committed UI geometry.
#![no_std]
extern crate alloc;

mod pointer;
pub use pointer::{PenData, PenTool, PointerKind};

use {
    alloc::{boxed::Box, string::String, vec::Vec},
    core::time::Duration,
    hashbrown::HashMap,
    syna_core::{Component, Entity, Layout, PaintGeometry, Rect, World},
};

/// Attach to opt into hit testing. Disabled controls cannot hold focus or capture.
#[derive(Clone, Copy, Debug)]
pub struct Interactive {
    pub enabled: bool,
    pub focusable: bool,
}

impl Default for Interactive {
    fn default() -> Self {
        Self {
            enabled: true,
            focusable: true,
        }
    }
}

impl Component for Interactive {}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Modifiers {
    pub shift: bool,
    pub control: bool,
    pub alt: bool,
    pub meta: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Button {
    Primary,
    Secondary,
    Middle,
    Other(u16),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PointerChange {
    Down(Button),
    Move,
    Up(Button),
    Cancel,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Key {
    Tab,
    Space,
    Enter,
    Escape,
    Character(String),
    Other,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Input {
    Pointer {
        kind: PointerKind,
        id: u64,
        position: [f32; 2],
        change: PointerChange,
    },
    Key {
        key: Key,
        pressed: bool,
        repeat: bool,
    },
    Focus(bool),
    Modifiers,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Event {
    pub at: Duration,
    pub modifiers: Modifiers,
    pub input: Input,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Phase {
    Capture,
    Target,
    Bubble,
}

#[derive(Debug)]
pub struct Delivery<'a> {
    pub event: &'a Event,
    pub phase: Phase,
    pub target: Entity,
    pub current: Entity,
    pub local: Option<[f32; 2]>,
}

type Mutation = Box<dyn FnOnce(&mut World)>;

#[derive(Default)]
pub struct Control {
    stopped: bool,
    prevented: bool,
    deferred: Vec<Mutation>,
}

impl Control {
    pub fn stop_propagation(&mut self) {
        self.stopped = true;
    }

    pub fn prevent_default(&mut self) {
        self.prevented = true;
    }

    pub fn defer(&mut self, change: impl FnOnce(&mut World) + 'static) {
        self.deferred.push(Box::new(change));
    }
}

#[derive(Default, Debug)]
pub struct Outcome {
    pub target: Option<Entity>,
    pub activated: Option<Entity>,
    pub prevented: bool,
    pub visits: usize,
    pub depth: usize,
    pub mutated: bool,
}

struct Node {
    shape: Option<alloc::sync::Arc<syna_core::painting::Shape>>,
    clip_parent: Option<Entity>,
    parent: Option<Entity>,
    placement: PaintGeometry,
    visible: bool,
}
// Keep preorder positions out of the hot pointer scan.
#[derive(Default)]
struct TargetLayer {
    positions: Vec<usize>,
    hits: Vec<(Entity, Rect)>,
}

impl TargetLayer {
    fn push(&mut self, index: usize, entity: Entity, region: Rect) {
        self.positions.push(index);
        self.hits.push((entity, region));
    }

    fn truncate(&mut self, end: usize) {
        let count = self.positions.partition_point(|&index| index < end);
        self.positions.truncate(count);
        self.hits.truncate(count);
    }

    fn replace(&mut self, range: &core::ops::Range<usize>, updates: &mut Self) {
        let start = self.positions.partition_point(|&index| index < range.start);
        let end = self.positions.partition_point(|&index| index < range.end);
        self.positions
            .splice(start..end, updates.positions.drain(..));
        self.hits.splice(start..end, updates.hits.drain(..));
    }
}

#[derive(Default)]
pub struct Dispatcher {
    nodes: HashMap<Entity, Node>,
    targets: [TargetLayer; 2],
    focus: Option<Entity>,
    scopes: Vec<(Entity, Option<Entity>)>,
    captured: HashMap<u64, Entity>,
    positions: HashMap<u64, [f32; 2]>,
    // Least to most recently active hover-capable pointer.
    hovers: Vec<(u64, Option<Entity>)>,
    armed: Option<(Key, Entity)>,
    inactive: bool,
    published: Option<(u64, u64)>,
    commit_visits: usize,
    refresh_after_capture: bool,
}

fn within(world: &World, root: Option<Entity>, entity: Entity) -> bool {
    root.is_none_or(|root| {
        core::iter::successors(Some(entity), |&node| world.parent(node)).any(|node| node == root)
    })
}

impl Dispatcher {
    pub fn scope(&self) -> Option<Entity> {
        self.scopes.last().map(|entry| entry.0)
    }

    /// Constrain targeting and traversal to a logical subtree. A newly mounted
    /// scope receives its first eligible focus target on the next commit.
    pub fn push_scope(&mut self, world: &World, root: Entity) -> bool {
        if !world.contains(root) || self.scopes.iter().any(|entry| entry.0 == root) {
            return false;
        }
        self.scopes.push((root, self.focus));
        self.captured.clear();
        self.armed = None;
        self.set_focus(None);
        self.reconcile(world);
        self.refresh_hover(world);
        true
    }

    pub fn pop_scope(&mut self, world: &World) -> Option<Entity> {
        let (root, previous) = self.scopes.pop()?;
        self.captured.clear();
        self.armed = None;
        self.set_focus(previous);
        self.reconcile(world);
        self.refresh_hover(world);
        Some(root)
    }

    pub fn focus_entity(&mut self, world: &World, entity: Entity) -> bool {
        if self.inactive
            || !focusable(world, entity)
            || !within(world, self.scope(), entity)
            || !self.nodes.get(&entity).is_some_and(|node| node.visible)
        {
            return false;
        }
        self.set_focus(Some(entity));
        true
    }

    pub fn traverse_focus(&mut self, world: &World, reverse: bool) {
        if !self.inactive {
            self.traverse(world, reverse)
        }
    }

    pub fn focus(&self) -> Option<Entity> {
        self.focus
    }

    pub fn capture(&self, id: u64) -> Option<Entity> {
        self.captured.get(&id).copied()
    }

    /// Latest mouse or pen hover. Touch contacts do not replace it.
    pub fn hovered(&self) -> Option<Entity> {
        self.hovers.last().and_then(|entry| entry.1)
    }

    pub fn hovered_by(&self, id: u64) -> Option<Entity> {
        self.hovers.iter().find(|entry| entry.0 == id)?.1
    }

    pub fn is_hovered(&self, entity: Entity) -> bool {
        self.hovers.iter().any(|entry| entry.1 == Some(entity))
    }

    /// Capture stays active while dragging across a moving button's edge.
    pub fn held(&self, entity: Entity) -> bool {
        self.armed
            .as_ref()
            .is_some_and(|(_, target)| *target == entity)
            || self.captured.values().any(|target| *target == entity)
    }

    pub fn pressed(&self, entity: Entity) -> bool {
        self.armed
            .as_ref()
            .is_some_and(|(_, target)| *target == entity)
            || self.captured.iter().any(|(pointer, target)| {
                *target == entity
                    && self.positions.get(pointer).is_some_and(|point| {
                        let placement = self.nodes[target].placement;
                        placement
                            .bounds
                            .intersect(placement.clip)
                            .is_some_and(|region| {
                                contains(region, *point) && self.contains_point(*target, *point)
                            })
                    })
            })
    }

    fn refresh_hover(&mut self, world: &World) {
        for index in 0..self.hovers.len() {
            let id = self.hovers[index].0;
            self.hovers[index].1 = self
                .positions
                .get(&id)
                .and_then(|point| self.hit(world, *point, &mut 0))
                .filter(|target| self.capture(id).is_none_or(|captured| captured == *target));
        }
    }

    /// Entities whose presentation can depend on current input state.
    pub fn interaction_targets(&self) -> impl Iterator<Item = Entity> + '_ {
        self.focus
            .into_iter()
            .chain(self.hovers.iter().filter_map(|entry| entry.1))
            .chain(self.captured.values().copied())
    }

    /// Number of tree entries visited by the most recent commit.
    pub fn commit_visits(&self) -> usize {
        self.commit_visits
    }

    /// Refresh after a successful UI commit. A rejected frame leaves the
    /// previous target tree intact.
    pub fn commit(&mut self, world: &World, layout: &Layout) {
        self.commit_visits = 0;
        let revision = layout
            .geometry_revision(world)
            .map(|geometry| (geometry, world.component_revision::<Interactive>()));
        let refresh = core::mem::take(&mut self.refresh_after_capture);
        if revision.is_some() && self.published == revision {
            if refresh {
                self.refresh_hover(world);
            }
            return;
        }
        let delta = self
            .published
            .zip(revision)
            .filter(|((_, old), (_, new))| old == new)
            .and_then(|((previous, _), _)| layout.geometry_changes_since(previous));
        self.published = revision;
        let order = world.traversal().preorder();
        if let Some(delta) = delta.filter(|delta| !delta.covers_all(order.len())) {
            for entity in &delta.removed {
                self.nodes.remove(entity);
            }
            // Keep each layer sorted by preorder. A deletion can truncate the
            // old suffix without leaving any changed positions in the new tree.
            for layer in &mut self.targets {
                layer.truncate(order.len());
            }
            let mut updates = [TargetLayer::default(), TargetLayer::default()];
            for range in &delta.ranges {
                for index in range.clone() {
                    let entity = order[index].entity;
                    if let Some((layer, region)) = self.publish_node(world, layout, entity) {
                        updates[layer].push(index, entity, region);
                    }
                }
                for (layer, changes) in self.targets.iter_mut().zip(&mut updates) {
                    layer.replace(range, changes);
                }
            }
        } else {
            self.nodes.clear();
            for layer in &mut self.targets {
                layer.truncate(0);
            }
            for (index, visit) in order.iter().enumerate() {
                if let Some((layer, region)) = self.publish_node(world, layout, visit.entity) {
                    self.targets[layer].push(index, visit.entity, region);
                }
            }
        }
        self.reconcile(world);
        self.refresh_hover(world);
    }

    #[inline]
    fn publish_node(
        &mut self,
        world: &World,
        layout: &Layout,
        entity: Entity,
    ) -> Option<(usize, Rect)> {
        self.commit_visits += 1;
        let Some(relative) = layout.paint_geometry(world, entity) else {
            self.nodes.remove(&entity);
            return None;
        };
        let parent = relative
            .parent
            .and_then(|id| self.nodes.get(&id))
            .map(|node| &node.placement);
        let clip_parent = relative.parent.and_then(|ancestor| {
            let node = self.nodes.get(&ancestor)?;
            if node.shape.is_some() || node.placement.mapping.as_coeffs()[..4] != [1., 0., 0., 1.] {
                Some(ancestor)
            } else {
                node.clip_parent
            }
        });
        let placement = relative.in_window(parent);
        let region = placement.bounds.intersect(placement.clip);
        self.nodes.insert(
            entity,
            Node {
                parent: world.parent(entity),
                shape: world
                    .resolve(entity, syna_core::PaintStyle::SHAPE_CLIP)
                    .map(|value| value.value),
                clip_parent,
                placement,
                visible: region.is_some(),
            },
        );
        let region = region?;
        enabled(world, entity).then_some((usize::from(placement.overlay), region))
    }

    fn reconcile(&mut self, world: &World) {
        while self.scope().is_some_and(|root| !world.contains(root)) {
            let (_, previous) = self.scopes.pop().unwrap();
            self.set_focus(previous);
            self.captured.clear();
        }
        let scope = self.scope();
        let valid = |id: &Entity| {
            self.nodes.get(id).is_some_and(|node| node.visible)
                && enabled(world, *id)
                && within(world, scope, *id)
        };
        self.captured.retain(|_, id| valid(id));
        self.positions.retain(|pointer, _| {
            self.hovers.iter().any(|entry| entry.0 == *pointer)
                || self.captured.contains_key(pointer)
        });
        if self
            .focus
            .is_some_and(|id| !valid(&id) || !focusable(world, id))
        {
            self.set_focus(None);
        }
        if scope.is_some() && self.focus.is_none() && !self.inactive {
            self.traverse(world, false);
        }
    }

    fn set_focus(&mut self, next: Option<Entity>) {
        if self.focus != next {
            self.armed = None;
            self.focus = next;
        }
    }

    fn traverse(&mut self, world: &World, reverse: bool) {
        let mut order = self
            .targets
            .iter()
            .flat_map(|layer| &layer.hits)
            .map(|&(entity, _)| entity)
            .filter(|id| focusable(world, *id) && within(world, self.scope(), *id))
            .collect::<Vec<_>>();
        if reverse {
            order.reverse();
        }
        let next = order
            .iter()
            .position(|id| Some(*id) == self.focus)
            .and_then(|index| order.get(index + 1))
            .or_else(|| order.first())
            .copied();
        self.set_focus(next);
    }

    /// Last committed window placement. Collapsed subtrees have no placement.
    pub fn placement(&self, entity: Entity) -> Option<PaintGeometry> {
        let node = self.nodes.get(&entity)?;
        node.placement
            .mapping
            .inverse()
            .is_finite()
            .then_some(node.placement)
    }

    pub fn contains_point(&self, entity: Entity, point: [f32; 2]) -> bool {
        self.nodes.get(&entity).is_some_and(|node| {
            let placement = node.placement;
            placement.local(point).is_some_and(|[x, y]| {
                x >= 0.
                    && y >= 0.
                    && x < placement.source.size.width
                    && y < placement.source.size.height
            }) && self.inside_clips(entity, point)
        })
    }

    /// Test the clip chain independently of the entity's intrinsic size.
    pub fn inside_clips(&self, entity: Entity, point: [f32; 2]) -> bool {
        if !self
            .nodes
            .get(&entity)
            .is_some_and(|node| contains(node.placement.clip, point))
        {
            return false;
        }
        let mut current = Some(entity);
        while let Some(id) = current {
            let node = &self.nodes[&id];
            let placement = &node.placement;
            let Some([x, y]) = placement.local(point) else {
                return false;
            };
            let source = [x + placement.source.x, y + placement.source.y];
            if !contains(placement.source_clip, source)
                || node
                    .shape
                    .as_ref()
                    .is_some_and(|shape| !shape.contains((x as f64, y as f64).into()))
            {
                return false;
            }
            current = node.clip_parent;
        }
        true
    }

    fn hit(&self, world: &World, point: [f32; 2], visits: &mut usize) -> Option<Entity> {
        self.targets.iter().rev().find_map(|layer| {
            layer
                .hits
                .iter()
                .rev()
                .find(|(entity, region)| {
                    *visits += 1;
                    contains(*region, point)
                        && self.contains_point(*entity, point)
                        && enabled(world, *entity)
                        && within(world, self.scope(), *entity)
                })
                .map(|&(entity, _)| entity)
        })
    }

    /// The callback sees an immutable world for the whole route. Deferred
    /// changes run in registration order before the default action.
    pub fn dispatch(
        &mut self,
        world: &mut World,
        event: &Event,
        mut handler: impl FnMut(&World, Delivery<'_>, &mut Control),
    ) -> Outcome {
        self.reconcile(world);
        let mut result = Outcome::default();
        if self.inactive && !matches!(event.input, Input::Focus(true)) {
            return result;
        }
        let mut hit = None;
        let mut position = None;
        result.target = match &event.input {
            Input::Pointer {
                id,
                position: point,
                change,
                ..
            } => {
                position = Some(*point);
                let captured = self.capture(*id);
                if *change != PointerChange::Cancel
                    && (captured.is_none() || *change == PointerChange::Up(Button::Primary))
                {
                    hit = self.hit(world, *point, &mut result.visits);
                }
                captured.or(hit)
            }
            _ => self.focus,
        };
        let mut control = Control::default();
        if let Some(target) = result.target {
            let mut path = Vec::new();
            let mut cursor = self.nodes[&target].parent;
            while let Some(entity) = cursor {
                if !world.contains(entity) {
                    break;
                }
                path.push(entity);
                cursor = self.nodes[&entity].parent;
            }
            result.depth = path.len() + 1;
            let route = path
                .iter()
                .rev()
                .map(|&id| (Phase::Capture, id))
                .chain([(Phase::Target, target)])
                .chain(path.iter().map(|&id| (Phase::Bubble, id)));
            for (phase, current) in route {
                let local = position.and_then(|point| self.nodes[&current].placement.local(point));
                handler(
                    world,
                    Delivery {
                        event,
                        phase,
                        target,
                        current,
                        local,
                    },
                    &mut control,
                );
                if control.stopped {
                    break;
                }
            }
        }
        result.prevented = control.prevented;
        result.mutated = !control.deferred.is_empty();
        for change in control.deferred {
            change(world);
        }
        self.reconcile(world);
        let target = result.target.filter(|id| enabled(world, *id));
        match &event.input {
            Input::Focus(focused) => {
                self.inactive = !*focused;
                if !focused {
                    self.scopes.clear();
                    self.captured.clear();
                    self.positions.clear();
                    self.hovers.clear();
                    self.set_focus(None);
                }
            }
            Input::Pointer { id, change, .. } => match change {
                PointerChange::Cancel => {
                    self.captured.remove(id);
                }
                PointerChange::Down(Button::Primary) if !result.prevented => {
                    self.set_focus(target.filter(|id| focusable(world, *id)));
                    if let Some(target) = target {
                        self.captured.insert(*id, target);
                    }
                }
                PointerChange::Up(Button::Primary) => {
                    let pressed = self.captured.remove(id);
                    if !result.prevented && pressed == hit {
                        result.activated = pressed;
                    }
                }
                _ => {}
            },
            Input::Key {
                key: Key::Tab,
                pressed: true,
                repeat: false,
            } if !result.prevented => self.traverse(world, event.modifiers.shift),
            Input::Key {
                key: key @ (Key::Space | Key::Enter),
                pressed,
                repeat: false,
            } => {
                if *pressed {
                    self.armed = target
                        .filter(|id| !result.prevented && self.focus == Some(*id))
                        .map(|id| (key.clone(), id));
                } else if self.armed.as_ref().is_some_and(|(armed, _)| armed == key) {
                    let (_, id) = self.armed.take().unwrap();
                    if !result.prevented && Some(id) == self.focus {
                        result.activated = Some(id);
                    }
                }
            }
            _ => {}
        }
        if let Input::Pointer {
            id,
            kind,
            position,
            change,
        } = event.input
        {
            self.hovers.retain(|entry| entry.0 != id);
            if change == PointerChange::Cancel {
                self.positions.remove(&id);
            } else {
                if kind.can_hover() {
                    let hovered = if let Some(target) = self.capture(id) {
                        self.contains_point(target, position).then_some(target)
                    } else {
                        hit.filter(|target| enabled(world, *target))
                    };
                    self.hovers.push((id, hovered));
                }
                if kind.can_hover() || self.capture(id).is_some() {
                    self.positions.insert(id, position);
                } else {
                    self.positions.remove(&id);
                }
            }
        }
        result
    }
}

fn contains(region: Rect, point: [f32; 2]) -> bool {
    point[0] >= region.x
        && point[0] < region.x + region.size.width
        && point[1] >= region.y
        && point[1] < region.y + region.size.height
}

fn enabled(world: &World, id: Entity) -> bool {
    world
        .get::<Interactive>(id)
        .is_some_and(|control| control.enabled)
}

fn focusable(world: &World, id: Entity) -> bool {
    world
        .get::<Interactive>(id)
        .is_some_and(|control| control.enabled && control.focusable)
}
