mod publication;
mod queries;
pub use queries::QueryStats;

pub use publication::GeometryDelta;
use {
    crate::{
        Algorithm, Constraints, Entity, Label, LayoutStyle, Measurement, NonConvergent, Rect,
        Scheduler, Size, TextStyle, World, passes::*,
    },
    alloc::{boxed::Box, string::String, sync::Arc, vec::Vec},
    core::time::Duration,
    hashbrown::{HashMap, HashSet},
    syna_layout::{
        Arrangement, ChildQuery, Intrinsic, MeasureCache, WindowSize, take_column, visible_rows,
    },
    syna_text::{Paragraph, Text},
    syna_world::{TreeEdit, schedule::Worklists},
};

#[derive(Clone, Debug, Default, PartialEq)]
pub struct LabelOutput {
    pub paragraph: Option<Arc<Paragraph>>,
    pub bounds: Rect,
    pub clip: Rect,
    pub hit: Option<Rect>,
    pub accessible_name: String,
    pub color: u32,
}

#[derive(Default, Debug, PartialEq)]
pub struct FrameStats {
    pub passes: [usize; 7],
    pub changed: Vec<Entity>,
    /// A sibling move can affect paint even if geometry is unchanged.
    pub tree_changed: bool,
    pub geometry_changed: Vec<Entity>,
    pub removed: Vec<Entity>,
    pub metadata: Vec<crate::PropertyChange>,
    pub measured: usize,
    pub cache_hits: usize,
    pub arranged: usize,
    pub arrangement_batches: usize,
    /// Additional layout runs requested by component allocation changes.
    pub component_passes: usize,
    pub next_deadline: Option<Duration>,
}

#[derive(Clone, Copy, PartialEq)]
enum Rows {
    Fixed(f32),
    Variable,
}

#[derive(Clone, Copy, PartialEq)]
struct Viewport {
    size: Size,
    scroll: f32,
    rows: Option<Rows>,
}

#[derive(Default)]
struct Node {
    preferred: Vec<(Constraints, Measurement)>,
    arranged: Size,
    shaped: Option<(u64, f32, Arc<Paragraph>)>,
    cache: MeasureCache,
    revision: u64,
    measured: Measurement,
    intrinsic: Option<Size>,
    clip: Rect,
    slot: Rect,
    viewport: Option<Viewport>,
    resized: bool,
    overlay_root: Option<Entity>,
    clips_children: bool,
    transform: Option<Box<syna_paint::Affine>>,
}

#[derive(Default)]
struct State {
    #[cfg(feature = "inspect")]
    inspection: Option<LayoutTrace>,
    queries: queries::Queries,
    text: Option<(Text, f32)>,
    nodes: HashMap<Entity, Node>,
    labels: HashMap<Entity, LabelOutput>,
    dirty: HashSet<Entity>,
    branches: Vec<Entity>,
}

#[derive(Debug, PartialEq, Eq)]
pub enum UpdateError {
    Binding(crate::BindingError),
    Schedule(NonConvergent),
}

/// One layout driver per world. The caller supplies bounds and monotonic time.
#[derive(Default)]
pub struct Layout {
    font_revision: u64,
    state: State,
    scheduler: Scheduler,
    bounds: Option<Rect>,
    sizing: Option<(Entity, WindowSize)>,
    geometry_revision: u64,
    publication: publication::Publication,
}

// Adding or removing a visual anchor changes the placement chain.
fn changes_hit_geometry(change: &crate::PropertyChange) -> bool {
    change.affects & HIT_TEST != 0
        || ((change.property == crate::PaintStyle::BACKGROUND.id()
            || change.property == crate::PaintStyle::GROUP_OPACITY.id())
            && change.previous.is_some() != change.current.is_some())
}

#[cfg(feature = "inspect")]
#[derive(Debug)]
pub enum LayoutEvent {
    Property(crate::PropertyChange),
    Tree(TreeEdit),
    Pass(Entity, u32),
    Measured(Entity, Constraints),
    /// Previous and current available width, line count and intrinsic height.
    Shaped {
        entity: Entity,
        previous: Option<(f32, usize, f32)>,
        current: (f32, usize, f32),
    },
    Propagated {
        child: Entity,
        parent: Entity,
    },
    RootResized(Entity, Option<Size>, Size),
}

#[cfg(feature = "inspect")]
#[derive(Default)]
pub struct LayoutTrace {
    pub events: Vec<LayoutEvent>,
    pub dropped: usize,
}

#[cfg(feature = "inspect")]
fn record(trace: &mut Option<LayoutTrace>, event: LayoutEvent) {
    if let Some(trace) = trace {
        if trace.events.len() < 4096 {
            trace.events.push(event);
        } else {
            trace.dropped += 1;
        }
    }
}

#[cfg(feature = "inspect")]
impl Layout {
    /// Start one observation across both layout and widget presentation passes.
    pub fn begin_trace(&mut self) {
        let trace = self.state.inspection.get_or_insert_with(Default::default);
        trace.events.clear();
        trace.dropped = 0;
    }

    pub fn trace(&self) -> Option<&LayoutTrace> {
        self.state.inspection.as_ref()
    }

    pub fn stop_trace(&mut self) {
        self.state.inspection = None;
    }
}

impl Layout {
    /// A pending presentation edit can move a control before the next layout pass.
    /// In that interval, consumers must read live placements without caching them.
    pub fn geometry_revision(&self, world: &World) -> Option<u64> {
        (!world
            .pending_property_changes()
            .iter()
            .any(changes_hit_geometry))
        .then_some(self.geometry_revision)
    }

    /// Query after committing initial bindings or after a successful update.
    /// The host chooses the content root, excluding independent backdrop layers.
    pub fn window_size(&mut self, world: &World, root: Entity) -> Option<WindowSize> {
        let limits = world.resolve(root, LayoutStyle::LIMITS)?.value;
        if let Some((entity, size)) = self.sizing
            && root == entity
        {
            return Some(size);
        }
        let size = self.state.intrinsic(world, root).window_size(limits);
        self.sizing = Some((root, size));
        Some(size)
    }

    /// Install explicit font data or change scale. Existing fixed-metric
    /// headless fixtures can continue using Layout::default().
    pub fn set_text(&mut self, engine: Text, scale: f32) {
        assert!(scale.is_finite() && scale > 0.);
        self.sizing = None;
        self.font_revision += 1;
        self.state.text = Some((engine, scale));
        self.state.queries.cache.clear();
        for (&entity, node) in &mut self.state.nodes {
            if node.intrinsic.is_some() {
                node.shaped = None;
                self.scheduler.invalidate(entity, TEXT | PAINT | EXTRACT);
            }
        }
    }

    /// Prepare editing geometry from the same font stack, scale and cache as label layout.
    pub fn shape_text(&mut self, text: &str, size: f32, width: f32) -> Option<syna_text::Shaped> {
        let (engine, scale) = self.state.text.as_mut()?;
        Some(engine.shaped(text, size, *scale, width))
    }

    pub fn shape_styled(
        &mut self,
        text: &str,
        size: f32,
        width: f32,
        styles: &[syna_text::StyledRange],
    ) -> Option<syna_text::Shaped> {
        let (engine, scale) = self.state.text.as_mut()?;
        Some(engine.styled(text, size, *scale, width, styles))
    }

    /// Changes when the shaping engine is replaced, even at unchanged scale.
    pub fn font_revision(&self) -> u64 {
        self.font_revision
    }

    pub fn text_stats(&self) -> Option<syna_text::Stats> {
        self.state.text.as_ref().map(|(engine, _)| engine.stats())
    }

    pub fn font(&self, index: usize) -> Option<&Arc<[u8]>> {
        self.state.text.as_ref()?.0.font(index)
    }

    pub(crate) fn overlay_root(&self, entity: Entity) -> Option<Entity> {
        self.state.nodes.get(&entity)?.overlay_root
    }

    pub fn geometry(&self, entity: Entity) -> Option<(Rect, Rect)> {
        self.state.geometry(entity)
    }

    /// Last slot allocated by the parent, before measuring or clipping the child.
    /// A fixed viewport can start with zero content and still have space to fill.
    pub fn allocated_slot(&self, entity: Entity) -> Option<Rect> {
        self.state.nodes.get(&entity).map(|node| node.slot)
    }

    pub(crate) fn layout_transform(&self, entity: Entity) -> Option<syna_paint::Affine> {
        self.state.nodes.get(&entity)?.transform.as_deref().copied()
    }

    pub(crate) fn clips_children(&self, entity: Entity) -> bool {
        self.state
            .nodes
            .get(&entity)
            .is_some_and(|node| node.clips_children)
    }

    pub fn label(&self, entity: Entity) -> Option<&LabelOutput> {
        self.state.labels.get(&entity)
    }

    /// The fixed viewport exposes neither child baselines nor intrinsic sizes.
    pub fn viewport(&mut self, entity: Entity, size: Size, scroll: f32) {
        self.configure(
            entity,
            Viewport {
                size,
                scroll,
                rows: None,
            },
        );
    }

    /// Stack children in equal-height rows using the fixed viewport layout.
    pub fn fixed_rows(&mut self, entity: Entity, size: Size, height: f32, scroll: f32) {
        assert!(height.is_finite() && height > 0.);
        self.configure(
            entity,
            Viewport {
                size,
                scroll,
                rows: Some(Rows::Fixed(height)),
            },
        );
    }

    /// Stack children using their explicit flex basis as height (zero if absent).
    pub fn variable_rows(&mut self, entity: Entity, size: Size, scroll: f32) {
        self.configure(
            entity,
            Viewport {
                size,
                scroll,
                rows: Some(Rows::Variable),
            },
        );
    }

    fn configure(&mut self, entity: Entity, viewport: Viewport) {
        assert!(viewport.scroll >= 0.0 && viewport.scroll.is_finite());
        let node = self.state.nodes.entry(entity).or_default();
        if node.viewport == Some(viewport) {
            return;
        }
        let resized = node.viewport.is_none_or(|old| old.size != viewport.size);
        node.viewport = Some(viewport);
        if resized {
            self.sizing = None;
            node.resized = true;
            self.scheduler.invalidate(entity, MEASURE);
        } else {
            self.state.branches.push(entity);
            self.scheduler.invalidate(entity, ARRANGE);
        }
    }

    pub fn set_animation_deadline(&mut self, deadline: Option<Duration>) {
        self.scheduler.set_animation_deadline(deadline);
    }

    pub fn repaint_at(&mut self, entity: Entity, deadline: Duration) {
        self.scheduler.schedule_at(deadline, entity, PAINT);
    }

    /// Consumes the world's structural and property journals. Return deadlines
    /// to the host without polling a platform clock inside the layout engine.
    pub fn update(
        &mut self,
        world: &mut World,
        bounds: Rect,
        now: Duration,
    ) -> Result<FrameStats, UpdateError> {
        self.update_observed(world, bounds, now, |_| {})
    }

    /// Signals the start of each pass to an optional host profiler.
    pub fn update_observed(
        &mut self,
        world: &mut World,
        bounds: Rect,
        now: Duration,
        mut begin_pass: impl FnMut(u32),
    ) -> Result<FrameStats, UpdateError> {
        world.commit().map_err(UpdateError::Binding)?;
        let mut previous_pass = 0;
        let mut stats = FrameStats::default();
        let state = &mut self.state;
        let scheduler = &mut self.scheduler;
        if self.bounds != Some(bounds) {
            for root in world.roots() {
                #[cfg(feature = "inspect")]
                record(
                    &mut state.inspection,
                    LayoutEvent::RootResized(root, self.bounds.map(|rect| rect.size), bounds.size),
                );
                scheduler.invalidate(root, MEASURE);
            }
            self.bounds = Some(bounds);
        }
        let mut hit_roots = Vec::new();
        let mut retired = Vec::new();
        for edit in world.drain_tree_edits() {
            self.sizing = None;
            #[cfg(feature = "inspect")]
            record(&mut state.inspection, LayoutEvent::Tree(edit));
            stats.tree_changed = true;
            match edit {
                TreeEdit::Spawn(entity) => scheduler.invalidate(entity, MEASURE),
                TreeEdit::Move {
                    entity,
                    old_parent,
                    new_parent,
                } => {
                    hit_roots.push(entity);
                    for node in [Some(entity), old_parent, new_parent].into_iter().flatten() {
                        scheduler.invalidate(node, MEASURE);
                    }
                }
                TreeEdit::Remove { entity, parent } => {
                    retired.push(entity);
                    state.nodes.remove(&entity);
                    state.queries.cache.remove(&entity);
                    if state.labels.remove(&entity).is_some() {
                        stats.removed.push(entity);
                    }
                    if let Some(parent) = parent {
                        scheduler.invalidate(parent, MEASURE);
                    }
                }
            }
        }
        for mut change in world.pending_property_changes().iter().cloned() {
            let placement = change.affects & PLACEMENT != 0;
            if placement {
                let Some(container) = world
                    .parent(change.entity)
                    .and_then(|parent| world.resolve(parent, LayoutStyle::CONTAINER))
                else {
                    continue;
                };
                if change.property != container.value.0.placement() {
                    continue;
                }
                change.affects = MEASURE;
            }
            if changes_hit_geometry(&change) {
                hit_roots.push(change.entity);
            }
            if change.affects & (MEASURE | TEXT) != 0 {
                self.sizing = None;
            } else if change.affects & ARRANGE != 0 {
                // Direction can change without invalidating any measurements.
                state.branches.push(change.entity);
            }
            // Placement belongs to the parent even at a fixed boundary.
            if (placement
                || change.property == LayoutStyle::ROW_HEIGHT.id()
                || change.property == LayoutStyle::OVERLAY.id())
                && let Some(node) = state.nodes.get_mut(&change.entity)
                && node.viewport.is_some()
            {
                node.resized = true;
            }
            #[cfg(feature = "inspect")]
            record(&mut state.inspection, LayoutEvent::Property(change.clone()));
            scheduler.invalidate(change.entity, change.affects);
            if change.affects == 0 {
                stats.metadata.push(change);
            }
        }
        drop(world.drain_property_changes());
        stats.next_deadline = scheduler
            .run(world, now, |entity, pass, work| {
                if pass == TEXT && world.get::<Label>(entity).is_none() {
                    return;
                }
                let Some(visits) = stats.passes.get_mut(pass.trailing_zeros() as usize) else {
                    return;
                };
                if previous_pass != pass {
                    begin_pass(pass);
                    previous_pass = pass;
                }
                #[cfg(feature = "inspect")]
                record(&mut state.inspection, LayoutEvent::Pass(entity, pass));
                *visits += 1;
                match pass {
                    TEXT => work.invalidate(entity, MEASURE),
                    MEASURE => {
                        state.invalidate_path(world, entity);
                        work.invalidate(entity, ARRANGE);
                    }
                    ARRANGE => state.arrange_dirty(world, bounds, work, &mut stats),
                    HIT_TEST | PAINT | SEMANTICS => {
                        if let Some(output) = state.labels.get_mut(&entity) {
                            match pass {
                                HIT_TEST => output.hit = output.bounds.intersect(output.clip),
                                PAINT => {
                                    output.color =
                                        world.resolve(entity, TextStyle::COLOR).unwrap().value
                                }
                                SEMANTICS => {
                                    output.accessible_name = world
                                        .resolve(entity, Label::TEXT)
                                        .map(|text| text.value)
                                        .unwrap_or_default()
                                }
                                _ => unreachable!(),
                            }
                            work.invalidate(entity, EXTRACT);
                        }
                    }
                    EXTRACT => stats.changed.push(entity),
                    _ => {}
                }
            })
            .map_err(UpdateError::Schedule)?;
        if !hit_roots.is_empty()
            || stats.tree_changed
            || !stats.geometry_changed.is_empty()
            || self.geometry_revision == 0
        {
            // Distinguish fresh layout drivers even when their first frame is identical.
            use core::sync::atomic::{AtomicU64, Ordering};
            static NEXT: AtomicU64 = AtomicU64::new(1);
            self.publication.record(
                self.geometry_revision,
                world,
                stats.tree_changed,
                hit_roots
                    .into_iter()
                    .chain(stats.geometry_changed.iter().copied()),
                retired,
            );
            self.geometry_revision = NEXT.fetch_add(1, Ordering::Relaxed);
        }
        Ok(stats)
    }
}

impl State {
    fn intrinsic(&mut self, world: &World, entity: Entity) -> Intrinsic {
        if let Some(viewport) = self.nodes.get(&entity).and_then(|node| node.viewport) {
            return Intrinsic::leaf(Measurement {
                size: viewport.size,
                baseline: None,
            });
        }
        if let Some(container) = world.resolve(entity, LayoutStyle::CONTAINER) {
            let children = world
                .children(entity)
                .filter(|&child| world.resolve(child, LayoutStyle::OVERLAY).is_none())
                .collect::<Vec<_>>();
            let metrics = children
                .iter()
                .map(|&child| self.intrinsic(world, child))
                .collect::<Vec<_>>();
            return container.value.0.intrinsic(world, &children, &metrics);
        }
        if let Some(label) = world.resolve(entity, Label::TEXT) {
            let font = world.resolve(entity, TextStyle::SIZE).unwrap().value;
            let metric = if let Some((engine, scale)) = &mut self.text {
                let styles = world
                    .resolve(entity, TextStyle::SPANS)
                    .map(|property| property.value)
                    .unwrap_or_default();
                let paragraph = engine
                    .styled_in(
                        &label.value,
                        font,
                        *scale,
                        f32::INFINITY,
                        &styles,
                        world
                            .resolve(entity, Label::LOCALE)
                            .map(|property| property.value)
                            .unwrap_or_default(),
                    )
                    .paragraph;
                Measurement {
                    size: paragraph.size,
                    baseline: paragraph.lines.first().map(|line| line.baseline),
                }
            } else {
                Measurement {
                    size: Size {
                        width: label.value.chars().count() as f32 * font / 2.,
                        height: font,
                    },
                    baseline: Some(font * 0.8),
                }
            };
            return Intrinsic::leaf(metric);
        }
        Intrinsic::leaf(image_metric(world, entity).unwrap_or_default())
    }

    fn geometry(&self, entity: Entity) -> Option<(Rect, Rect)> {
        let node = self.nodes.get(&entity)?;
        Some((
            self.labels.get(&entity).map_or(
                Rect {
                    size: node.arranged,
                    ..node.slot
                },
                |output| output.bounds,
            ),
            node.clip,
        ))
    }

    fn invalidate_path(&mut self, world: &World, entity: Entity) {
        let mut current = entity;
        loop {
            if !self.dirty.insert(current) {
                return;
            }
            let node = self.nodes.entry(current).or_default();
            self.queries.cache.remove(&current);
            node.revision += 1;
            node.preferred.clear();
            // Only a change to the viewport's own size can escape this boundary.
            if node.viewport.is_some() && !core::mem::take(&mut node.resized) {
                break;
            }
            let Some(parent) = world.parent(current) else {
                break;
            };
            #[cfg(feature = "inspect")]
            record(
                &mut self.inspection,
                LayoutEvent::Propagated {
                    child: current,
                    parent,
                },
            );
            current = parent;
        }
        self.branches.push(current);
    }

    fn arrange_dirty(
        &mut self,
        world: &World,
        bounds: Rect,
        work: &mut Worklists,
        stats: &mut FrameStats,
    ) {
        if self.branches.is_empty() {
            return;
        }
        stats.arrangement_batches += 1;
        let traversal = world.traversal();
        let mut ranges: Vec<_> = self
            .branches
            .drain(..)
            .filter_map(|root| traversal.subtree_range(root))
            .collect();
        ranges.sort_unstable_by_key(|range| range.start);
        let mut slots = Vec::new();
        let mut covered = 0;
        for range in ranges {
            if range.start < covered {
                continue;
            }
            covered = range.end;
            let root = traversal.preorder()[range.start].entity;
            let slot = if world.parent(root).is_none() {
                bounds
            } else {
                self.nodes[&root].slot
            };
            let clip = if world.parent(root).is_none() {
                bounds
            } else {
                self.nodes[&root].clip
            };
            let existing = world
                .parent(root)
                .and_then(|_| self.nodes.get(&root)?.transform.as_deref().copied());
            slots.push((root, slot, clip, existing));
            while let Some((entity, slot, clip, transform)) = slots.pop() {
                stats.arranged += 1;
                let previous = self.geometry(entity);
                let overlay_root = world.parent(entity).and_then(|owner| {
                    if world.resolve(entity, LayoutStyle::OVERLAY).is_some() {
                        Some(entity)
                    } else {
                        self.nodes.get(&owner).and_then(|node| node.overlay_root)
                    }
                });
                self.measure(world, entity, Constraints::loose(slot.size), stats);
                let node = self.nodes.get_mut(&entity).unwrap();
                let transform_changed = node.transform.as_deref().copied() != transform;
                if transform_changed {
                    node.transform = transform.map(Box::new);
                }
                let was_clipped = core::mem::take(&mut node.clips_children);
                node.overlay_root = overlay_root;
                node.arranged = node.measured.size;
                node.slot = slot;
                node.clip = clip;
                let measured = node.measured;
                let viewport = node.viewport;
                if let Some(intrinsic) = node.intrinsic {
                    let fresh = !self.labels.contains_key(&entity);
                    let output = self.labels.entry(entity).or_default();
                    output.paragraph = node
                        .shaped
                        .as_ref()
                        .map(|(_, _, paragraph)| paragraph.clone());
                    let bounds = Rect {
                        size: intrinsic,
                        ..slot
                    };
                    if fresh || output.bounds != bounds || output.clip != clip {
                        output.bounds = bounds;
                        output.clip = clip;
                        work.invalidate(entity, HIT_TEST | PAINT | SEMANTICS);
                    }
                } else if self.labels.remove(&entity).is_some() {
                    stats.removed.push(entity);
                }
                if transform_changed || previous != self.geometry(entity) {
                    stats.geometry_changed.push(entity);
                }
                let mut remaining = Rect {
                    size: measured.size,
                    ..slot
                };
                for child in world.children(entity) {
                    if let Some(overlay) = world.resolve(child, LayoutStyle::OVERLAY) {
                        let mut rect = overlay.value;
                        rect.size.width = rect.size.width.min(bounds.size.width);
                        rect.size.height = rect.size.height.min(bounds.size.height);
                        rect.x = bounds.x
                            + (slot.x - bounds.x + rect.x)
                                .clamp(0., bounds.size.width - rect.size.width);
                        rect.y = bounds.y
                            + (slot.y - bounds.y + rect.y)
                                .clamp(0., bounds.size.height - rect.size.height);
                        slots.push((child, rect, rect, None));
                    }
                }
                let flow = world
                    .children(entity)
                    .filter(|&child| world.resolve(child, LayoutStyle::OVERLAY).is_none());
                if viewport.is_none()
                    && let Some(container) = world.resolve(entity, LayoutStyle::CONTAINER)
                {
                    let padding = container.value.0.padding();
                    let mirror = container.value.0.logical_horizontal()
                        && world.resolve(entity, LayoutStyle::DIRECTION).unwrap().value
                            == crate::Direction::Rtl;
                    let Arrangement {
                        slots: placements,
                        transforms,
                        ..
                    } = self.solve(
                        world,
                        entity,
                        container.value,
                        Constraints::tight(measured.size),
                        stats,
                    );

                    let inner = Rect {
                        x: slot.x + padding.left,
                        y: slot.y + padding.top,
                        size: Size {
                            width: (measured.size.width - padding.left - padding.right).max(0.),
                            height: (measured.size.height - padding.top - padding.bottom).max(0.),
                        },
                    }
                    .clipped_to(clip);
                    let clips_children = !transforms.is_empty();
                    self.nodes.get_mut(&entity).unwrap().clips_children = clips_children;
                    if was_clipped != clips_children {
                        stats.geometry_changed.push(entity);
                    }
                    for (index, (child, mut placement)) in flow.zip(placements).enumerate() {
                        if mirror {
                            placement.x = padding.left + measured.size.width
                                - padding.right
                                - placement.x
                                - placement.size.width;
                        }
                        placement.x += slot.x;
                        placement.y += slot.y;
                        // A transformed subtree keeps its source clip. The parent
                        // clips the result in destination coordinates.
                        let transform = transforms.get(index).copied();
                        let region = if transform.is_some() {
                            placement
                        } else {
                            placement.clipped_to(inner)
                        };
                        slots.push((child, placement, region, transform));
                    }
                    continue;
                }
                if was_clipped {
                    stats.geometry_changed.push(entity);
                }
                let mut children = flow.peekable();
                let mut row_y = slot.y;
                while let Some(child) = children.next() {
                    let child_slot = if let Some(viewport) = viewport {
                        if let Some(rows) = viewport.rows {
                            let height = match rows {
                                Rows::Fixed(height) => height,
                                Rows::Variable => {
                                    world.resolve(child, LayoutStyle::ROW_HEIGHT).unwrap().value
                                }
                            };
                            let row = Rect {
                                x: slot.x,
                                y: row_y - viewport.scroll,
                                size: Size {
                                    width: measured.size.width,
                                    height,
                                },
                            };
                            row_y += height;
                            row
                        } else {
                            Rect {
                                x: slot.x - viewport.scroll,
                                ..remaining
                            }
                        }
                    } else if children.peek().is_none() {
                        remaining
                    } else {
                        let width = self
                            .measure(world, child, Constraints::loose(remaining.size), stats)
                            .size
                            .width;
                        take_column(&mut remaining, width)
                    };
                    let region = match viewport {
                        Some(viewport) if viewport.rows.is_none() => remaining,
                        Some(_) => child_slot.clipped_to(remaining),
                        _ => child_slot,
                    };
                    let child_clip = region.clipped_to(clip);
                    slots.push((child, child_slot, child_clip, None));
                }
            }
        }
        self.dirty.clear();
    }

    fn solve(
        &mut self,
        world: &World,
        entity: Entity,
        algorithm: Algorithm,
        constraints: Constraints,
        stats: &mut FrameStats,
    ) -> Arrangement {
        let children: Vec<_> = world
            .children(entity)
            .filter(|&child| world.resolve(child, LayoutStyle::OVERLAY).is_none())
            .collect();
        let result = algorithm
            .0
            .arrange(world, &children, constraints, &mut |index, bounds| {
                self.query(world, children[index], bounds, stats)
            });
        assert_eq!(
            result.slots.len(),
            children.len(),
            "layout must place every child"
        );
        assert!(
            result.transforms.is_empty()
                || (result.transforms.len() == children.len()
                    && result
                        .transforms
                        .iter()
                        .all(|transform| transform.is_finite()))
        );
        result
    }

    fn preferred(
        &mut self,
        world: &World,
        entity: Entity,
        constraints: Constraints,
        stats: &mut FrameStats,
    ) -> Measurement {
        let node = self.nodes.entry(entity).or_default();
        if let Some(viewport) = node.viewport {
            return Measurement {
                size: constraints.constrain(viewport.size),
                baseline: None,
            };
        }
        if let Some((_, metric)) = node
            .preferred
            .iter()
            .find(|(limit, _)| *limit == constraints)
        {
            stats.cache_hits += 1;
            return *metric;
        }
        let mut metric = if let Some(container) = world.resolve(entity, LayoutStyle::CONTAINER) {
            #[cfg(feature = "inspect")]
            record(
                &mut self.inspection,
                LayoutEvent::Measured(entity, constraints),
            );
            stats.measured += 1;
            self.solve(world, entity, container.value, constraints, stats)
                .measurement
        } else if world.get::<Label>(entity).is_some() {
            self.measure(world, entity, constraints, stats)
        } else {
            // The source supplies a preferred size. Arrangement still owns
            // the entire allocated slot, including any letterboxing.
            image_metric(world, entity).unwrap_or_default()
        };
        let cache = &mut self.nodes.get_mut(&entity).unwrap().preferred;
        if cache.len() == 2 {
            cache.remove(0);
        }
        metric.size = constraints.constrain(metric.size);
        cache.push((constraints, metric));
        metric
    }

    fn measure(
        &mut self,
        world: &World,
        entity: Entity,
        constraints: Constraints,
        stats: &mut FrameStats,
    ) -> Measurement {
        let node = self.nodes.entry(entity).or_default();
        let available = constraints.max();
        if let Some((engine, scale)) = &mut self.text
            && node.viewport.is_none()
        {
            if node.shaped.as_ref().is_some_and(|(revision, width, _)| {
                *revision == node.revision && *width == available.width
            }) {
                stats.cache_hits += 1;
            } else if let Some(text) = world.resolve(entity, Label::TEXT) {
                let size = world.resolve(entity, TextStyle::SIZE).unwrap().value;
                let width = if world.resolve(entity, TextStyle::SINGLE_LINE).unwrap().value {
                    f32::INFINITY
                } else {
                    available.width
                };
                let styles = world
                    .resolve(entity, TextStyle::SPANS)
                    .map(|property| property.value)
                    .unwrap_or_default();
                let paragraph = engine
                    .styled_in(
                        &text.value,
                        size,
                        *scale,
                        width,
                        &styles,
                        world
                            .resolve(entity, Label::LOCALE)
                            .map(|property| property.value)
                            .unwrap_or_default(),
                    )
                    .paragraph;
                #[cfg(feature = "inspect")]
                if self.inspection.is_some() {
                    record(
                        &mut self.inspection,
                        LayoutEvent::Shaped {
                            entity,
                            previous: node
                                .shaped
                                .as_ref()
                                .map(|(_, width, old)| (*width, old.lines.len(), old.size.height)),
                            current: (
                                available.width,
                                paragraph.lines.len(),
                                paragraph.size.height,
                            ),
                        },
                    );
                }
                node.shaped = Some((node.revision, available.width, paragraph));
                #[cfg(feature = "inspect")]
                record(
                    &mut self.inspection,
                    LayoutEvent::Measured(entity, constraints),
                );
                stats.measured += 1;
            } else {
                node.shaped = None;
            }
            if let Some((_, _, paragraph)) = &node.shaped {
                node.intrinsic = Some(paragraph.size);
                node.measured = Measurement {
                    size: constraints.constrain(paragraph.size),
                    baseline: paragraph.lines.first().map(|line| line.baseline),
                };
                return node.measured;
            }
        }
        let mut reused = true;
        node.measured = node.cache.measure(constraints, node.revision, || {
            reused = false;
            node.intrinsic = None;
            if let Some(viewport) = node.viewport {
                return Measurement {
                    size: viewport.size,
                    baseline: None,
                };
            }
            if let Some(text) = world.resolve(entity, Label::TEXT) {
                let font = world.resolve(entity, TextStyle::SIZE).unwrap().value;
                let glyphs = text.value.chars().count();
                let intrinsic = Size {
                    width: glyphs as f32 * font / 2.0,
                    height: font,
                };
                node.intrinsic = Some(intrinsic);
                return Measurement {
                    size: intrinsic,
                    baseline: Some(font * 0.8),
                };
            }
            Measurement {
                size: available,
                baseline: None,
            }
        });
        if reused {
            stats.cache_hits += 1;
        } else {
            #[cfg(feature = "inspect")]
            record(
                &mut self.inspection,
                LayoutEvent::Measured(entity, constraints),
            );
            stats.measured += 1;
        }
        node.measured
    }
}

fn image_metric(world: &World, entity: Entity) -> Option<Measurement> {
    let source = world.resolve(entity, crate::PaintStyle::IMAGE)?;
    Some(Measurement {
        size: source.value.size(),
        baseline: None,
    })
}

/// Retain only visible fixed-height labels, preserving identity across overlapping scrolls.
pub struct VirtualList {
    pub viewport: Entity,
    row_height: f32,
    rows: alloc::collections::BTreeMap<usize, Entity>,
}

impl VirtualList {
    pub fn new(world: &mut World, row_height: f32) -> Self {
        Self {
            row_height,
            viewport: world.spawn(),
            rows: Default::default(),
        }
    }

    pub fn show(
        &mut self,
        world: &mut World,
        layout: &mut Layout,
        count: usize,
        size: Size,
        offset: f32,
        mut label: impl FnMut(usize) -> Label,
    ) {
        let row_height = self.row_height;
        let visible = visible_rows(count, row_height, offset, size.height);
        self.rows.retain(|index, entity| {
            if visible.contains(index) && world.contains(*entity) {
                return true;
            }
            world.despawn(*entity);
            false
        });
        let scroll = (offset - visible.start as f32 * row_height).max(0.0);
        for index in visible {
            if self.rows.contains_key(&index) {
                continue;
            }
            let entity = world.spawn();
            world.insert(entity, label(index)).unwrap();
            let next = self.rows.range(index..).next().map(|(_, entity)| *entity);
            world.reparent(entity, Some(self.viewport), next).unwrap();
            self.rows.insert(index, entity);
        }
        layout.fixed_rows(self.viewport, size, row_height, scroll);
    }
}
