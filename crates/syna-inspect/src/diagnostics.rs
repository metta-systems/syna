use {
    crate::{Graph, Key, identity, node_name, origin, pass_names, rect},
    alloc::collections::{BTreeMap, BTreeSet, VecDeque},
    syna_core::{Entity, Layout, LayoutEvent, Node, Rect, Source, World},
    syna_world::TreeEdit,
};

#[derive(Default, Debug)]
pub struct Invalidation {
    pub reasons: Vec<String>,
    pub passes: u32,
    pub bounds: Option<Rect>,
    pub visuals: Vec<syna_scene::VisualId>,
}

#[derive(Debug, PartialEq, Eq)]
pub enum Subscription {
    Added(Key, Key),
    Removed(Key, Key),
    Stale(Key),
    Retained(Key, Key),
}

impl Subscription {
    pub fn description(&self) -> String {
        match *self {
            Self::Added(input, reader) => {
                format!("+ {} -> {}", node_name(input), node_name(reader))
            }
            Self::Removed(input, reader) => {
                format!("- {} -> {}", node_name(input), node_name(reader))
            }
            Self::Stale(key) => format!("Stale {}", node_name(key)),
            Self::Retained(input, reader) => format!(
                "Still subscribed {} -> {}",
                node_name(input),
                node_name(reader)
            ),
        }
    }
}

#[derive(Default, Debug)]
pub struct Update {
    pub sequence: u64,
    pub epoch: Option<u64>,
    pub action: &'static str,
    pub entities: BTreeMap<Entity, Invalidation>,
    pub subscriptions: Vec<Subscription>,
    pub dropped: usize,
}

impl Update {
    fn collect_layout(&mut self, world: &World, layout: &Layout, previous: &Graph) {
        if let Some(trace) = layout.trace() {
            self.dropped += trace.dropped;
            let mut root_widths = BTreeMap::new();
            for event in &trace.events {
                let entity = match *event {
                    LayoutEvent::Property(ref change) => change.entity,
                    LayoutEvent::Tree(
                        TreeEdit::Spawn(entity)
                        | TreeEdit::Move { entity, .. }
                        | TreeEdit::Remove { entity, .. },
                    )
                    | LayoutEvent::Pass(entity, _)
                    | LayoutEvent::Measured(entity, _)
                    | LayoutEvent::RootResized(entity, ..)
                    | LayoutEvent::Shaped { entity, .. }
                    | LayoutEvent::Propagated { parent: entity, .. } => entity,
                };
                let detail = self.entities.entry(entity).or_default();
                match *event {
                    LayoutEvent::Pass(_, pass) => detail.passes |= pass,
                    LayoutEvent::Measured(_, bounds) => detail
                        .reasons
                        .push(format!("Measured with {}", crate::constraint_range(bounds))),
                    LayoutEvent::Shaped {
                        previous,
                        current: (width, lines, height),
                        ..
                    } => {
                        if let Some((old_width, old_lines, old_height)) = previous {
                            if old_width != width
                                && !root_widths.is_empty()
                                && world.contains(entity)
                            {
                                let mut ancestor = world.parent(entity);
                                while let Some(parent) = ancestor {
                                    if let Some(reason) = root_widths.get(&parent) {
                                        detail
                                            .reasons
                                            .push(format!("{}   {reason}", identity(parent)));
                                        break;
                                    }
                                    ancestor = world.parent(parent);
                                }
                            }
                            detail.reasons.push(format!("Width {old_width:.1} -> {width:.1} px   lines {old_lines} -> {lines}   height {old_height:.1} -> {height:.1}"));
                        } else {
                            detail
                                .reasons
                                .push(format!("{lines} lines   height {height:.1} px"));
                        }
                    }
                    LayoutEvent::RootResized(_, previous, size) => {
                        let reason = format!(
                            "Root width {} -> {:.1}",
                            previous.map_or("unset".into(), |old| format!("{:.1}", old.width)),
                            size.width
                        );
                        if previous.is_some_and(|old| old.width != size.width) {
                            root_widths.insert(entity, reason.clone());
                        }
                        detail.reasons.push(reason);
                    }
                    LayoutEvent::Propagated { child, .. } => detail
                        .reasons
                        .push(format!("Measure from child {}", identity(child))),
                    LayoutEvent::Tree(edit) => detail.reasons.push(match edit {
                        TreeEdit::Spawn(_) => "Mounted".into(),
                        TreeEdit::Remove { .. } => "Unmounted".into(),
                        TreeEdit::Move { .. } => "Moved".into(),
                    }),
                    LayoutEvent::Property(ref change) => {
                        let owner = match change.current {
                            Some(
                                Source::Local(owner)
                                | Source::Styled(owner)
                                | Source::Reset { entity: owner, .. },
                            ) => owner,
                            _ => entity,
                        };
                        detail.reasons.push(format!(
                            "{}   {} -> {}   {}",
                            change.property.name,
                            origin(change.previous),
                            origin(change.current),
                            pass_names(change.affects)
                        ));
                        let target = Node::External((owner, change.property));
                        previous.explain(world, target, &mut detail.reasons, &mut self.dropped);
                    }
                }
            }
        }
    }

    fn subscription(&mut self, change: Subscription) {
        if self.subscriptions.len() < 4096 {
            let reader = match change {
                Subscription::Added(_, reader)
                | Subscription::Removed(_, reader)
                | Subscription::Retained(_, reader)
                | Subscription::Stale(reader) => reader,
            };
            if let Node::External((entity, _)) = reader {
                self.entities
                    .entry(entity)
                    .or_default()
                    .reasons
                    .push(change.description());
            }
            self.subscriptions.push(change);
        } else {
            self.dropped += 1;
        }
    }

    pub fn lines(&self, entity: Entity) -> Vec<String> {
        let Some(detail) = self.entities.get(&entity) else {
            return Vec::new();
        };
        let mut lines = vec![format!(
            "Update {}   {}   entity {}",
            self.sequence,
            self.action,
            identity(entity)
        )];
        lines.extend(detail.reasons.iter().cloned());
        if detail.passes != 0 {
            lines.push(format!("Passes   {}", pass_names(detail.passes)));
        }
        if let Some(bounds) = detail.bounds {
            lines.push(format!("Layout   {}", rect(bounds)));
        }
        lines.extend(detail.visuals.iter().map(|visual| format!("{visual:?}")));
        if self.dropped != 0 {
            lines.push(format!("Truncated events   {}", self.dropped));
        }
        lines
    }
}

/// Keep only one graph baseline. Each update stores deltas, never application values.
pub struct Diagnostics {
    previous: Option<Graph>,
    verified: bool,
    expected: BTreeSet<(Key, Key)>,
    updates: VecDeque<Update>,
    capacity: usize,
    sequence: u64,
}

impl Diagnostics {
    pub fn new(capacity: usize) -> Self {
        assert!(capacity > 0);
        Self {
            previous: None,
            verified: false,
            expected: BTreeSet::new(),
            updates: VecDeque::new(),
            capacity,
            sequence: 0,
        }
    }

    /// Start before mutations, including when attaching to an existing world.
    pub fn begin(&mut self, world: &World, layout: &mut Layout) {
        self.previous.get_or_insert_with(|| Graph::capture(world));
        layout.begin_trace();
    }

    /// Use for scopes whose endpoints both survive teardown. Check the next commit.
    pub fn expect_release(&mut self, input: Key, reader: Key) {
        self.expected.insert((input, reader));
    }

    pub fn updates(&self) -> &VecDeque<Update> {
        &self.updates
    }

    pub fn for_entity(&self, entity: Entity) -> impl DoubleEndedIterator<Item = &Update> {
        self.updates
            .iter()
            .filter(move |update| update.entities.contains_key(&entity))
    }

    /// Finish after successful layout even if extraction produced no transaction.
    pub fn finish(
        &mut self,
        world: &World,
        layout: &Layout,
        epoch: Option<u64>,
        action: &'static str,
    ) {
        self.finish_frame(world, layout, epoch, action, None);
    }

    pub(crate) fn finish_frame(
        &mut self,
        world: &World,
        layout: &Layout,
        epoch: Option<u64>,
        action: &'static str,
        extractor: Option<&syna_extract::Extractor>,
    ) {
        let previous = self.previous.get_or_insert_with(Graph::default);
        let mut update = Update {
            epoch,
            action,
            ..Default::default()
        };
        for (input, reader) in core::mem::take(&mut self.expected) {
            if world
                .binding_links(reader)
                .is_some_and(|edges| edges.inputs.contains(&input))
            {
                update.subscription(Subscription::Retained(input, reader));
            }
        }
        update.collect_layout(world, layout, previous);
        // A verified graph stays reciprocal if both adjacency lists still match.
        // Refresh revisions only after explaining changes against the old ones.
        if !self.verified || !previous.refresh_revisions(world) {
            let graph = Graph::capture(world);
            let stale = graph.stale(world);
            self.verified = stale.is_empty();
            for key in stale {
                update.subscription(Subscription::Stale(key));
            }
            for (from, to, added) in [(&*previous, &graph, true), (&graph, &*previous, false)] {
                for (&reader, edges) in &to.nodes {
                    for &input in &edges.inputs {
                        if from
                            .nodes
                            .get(&reader)
                            .is_none_or(|old| old.inputs.binary_search(&input).is_err())
                        {
                            update.subscription(if added {
                                Subscription::Added(input, reader)
                            } else {
                                Subscription::Removed(input, reader)
                            });
                        }
                    }
                }
            }
            *previous = graph;
        }
        if update.entities.is_empty() && update.subscriptions.is_empty() && update.dropped == 0 {
            return;
        }
        for (&entity, detail) in &mut update.entities {
            detail.bounds = layout.geometry(entity).map(|pair| pair.0);
            if let Some(extractor) = extractor {
                for (_, visual) in extractor.visuals(entity) {
                    if detail.visuals.len() < 16 {
                        detail.visuals.push(visual);
                    } else {
                        update.dropped += 1;
                    }
                }
            }
        }
        self.sequence += 1;
        update.sequence = self.sequence;
        if self.updates.len() == self.capacity {
            self.updates.pop_front();
        }
        self.updates.push_back(update);
    }
}

impl Graph {
    fn refresh_revisions(&mut self, world: &World) -> bool {
        self.nodes.len() == world.binding_stats().nodes
            && self.nodes.iter_mut().all(|(&key, edges)| {
                if matches!(key, Node::External((entity, _)) if !world.contains(entity)) {
                    return false;
                }
                let Some(current) = world.binding_links(key) else {
                    return false;
                };
                edges.revision = current.revision;
                current.inputs.iter().eq(&edges.inputs)
                    && current.subscribers.iter().eq(&edges.subscribers)
            })
    }

    fn explain(&self, world: &World, target: Key, reasons: &mut Vec<String>, dropped: &mut usize) {
        let Some(edges) = world.binding_links(target) else {
            return;
        };
        if edges.inputs.is_empty() {
            return;
        }
        let mut pending = vec![target];
        let mut visited = BTreeSet::new();
        let start = reasons.len();
        while let Some(reader) = pending.pop() {
            if !visited.insert(reader) {
                continue;
            }
            let Some(edges) = world.binding_links(reader) else {
                continue;
            };
            for &input in &edges.inputs {
                let Some(current) = world.binding_links(input) else {
                    continue;
                };
                let old = self.nodes.get(&input).map(|entry| entry.revision);
                if old == Some(current.revision)
                    && self
                        .nodes
                        .get(&reader)
                        .is_some_and(|entry| entry.inputs.binary_search(&input).is_ok())
                {
                    continue;
                }
                if reasons.len() - start >= 32 {
                    *dropped += 1;
                    return;
                }
                reasons.push(format!(
                    "{} rev {} -> {} feeds {}",
                    node_name(input),
                    old.map_or("new".into(), |revision| revision.to_string()),
                    current.revision,
                    node_name(reader)
                ));
                pending.push(input);
            }
        }
    }
}
