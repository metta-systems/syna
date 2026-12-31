use {
    super::*,
    syna_animation::{Frame, Timing, Transition},
    syna_host::NamedKey,
    syna_input::{Button as PointerButton, PointerChange},
    syna_layout_absolute::{Absolute, AbsolutePlacement},
    syna_layout_viewport::{Carousel, Geometry, Padding, Run, Section, Viewport},
};

pub struct Sliver {
    section: Section,
    padding: Padding,
    key: Option<Box<dyn Fn(usize) -> String>>,
    measure: Option<Box<dyn FnMut(usize, f32) -> f32>>,
    build: Box<dyn FnMut(usize, Geometry) -> Widget>,
}

impl Sliver {
    /// Stable model keys let the viewport find the same leading item after reorder.
    pub fn keyed(mut self, key: impl Fn(usize) -> String + 'static) -> Self {
        self.key = Some(Box::new(key));
        self
    }
}

pub struct SliverList;

impl SliverList {
    /// Estimate the stride, then use the mounted child's intrinsic extent.
    pub fn estimated(
        count: usize,
        estimate: f32,
        build: impl FnMut(usize) -> Widget + 'static,
    ) -> Sliver {
        SliverGrid::estimated(count, 1, estimate, build)
    }

    /// The callback receives the item index and available cross extent.
    /// Return the content length without the view's gap.
    pub fn variable(
        count: usize,
        estimate: f32,
        measure: impl FnMut(usize, f32) -> f32 + 'static,
        build: impl FnMut(usize) -> Widget + 'static,
    ) -> Sliver {
        SliverGrid::variable(count, 1, estimate, measure, build)
    }

    pub fn builder(
        count: usize,
        extent: f32,
        build: impl FnMut(usize) -> Widget + 'static,
    ) -> Sliver {
        SliverGrid::builder(count, 1, extent, build)
    }
}

pub struct SliverGrid;

impl SliverGrid {
    /// All cells in a row share its largest measured extent.
    pub fn estimated(
        count: usize,
        lanes: usize,
        estimate: f32,
        build: impl FnMut(usize) -> Widget + 'static,
    ) -> Sliver {
        let mut sliver = Self::builder(count, lanes, estimate, build);
        sliver.section = Section::Variable(Run {
            count,
            lanes,
            extent: estimate,
        });
        sliver
    }

    pub fn variable(
        count: usize,
        lanes: usize,
        estimate: f32,
        measure: impl FnMut(usize, f32) -> f32 + 'static,
        build: impl FnMut(usize) -> Widget + 'static,
    ) -> Sliver {
        let mut sliver = Self::estimated(count, lanes, estimate, build);
        sliver.measure = Some(Box::new(measure));
        sliver
    }

    pub fn builder(
        count: usize,
        lanes: usize,
        extent: f32,
        mut build: impl FnMut(usize) -> Widget + 'static,
    ) -> Sliver {
        Sliver {
            key: None,
            measure: None,
            padding: Padding::default(),
            section: Section::Items(Run {
                count,
                lanes,
                extent,
            }),
            build: Box::new(move |index, _| build(index)),
        }
    }
}

pub struct SliverToBoxAdapter(f32, Widget);

impl SliverToBoxAdapter {
    pub fn new(extent: f32, child: impl Into<Widget>) -> Self {
        Self(extent, child.into())
    }
}

impl From<SliverToBoxAdapter> for Sliver {
    fn from(value: SliverToBoxAdapter) -> Self {
        let mut child = Some(value.1);
        SliverList::builder(1, value.0, move |_| child.take().unwrap())
    }
}

pub struct SliverPersistentHeader;

impl SliverPersistentHeader {
    pub fn pinned(
        min: f32,
        max: f32,
        mut build: impl FnMut(Geometry) -> Widget + 'static,
    ) -> Sliver {
        Sliver {
            section: Section::Header { min, max },
            padding: Padding::default(),
            key: None,
            measure: None,
            build: Box::new(move |_, geometry| build(geometry)),
        }
    }
}

pub struct SliverFillRemaining;

impl SliverFillRemaining {
    pub fn builder(minimum: f32, mut build: impl FnMut(Geometry) -> Widget + 'static) -> Sliver {
        Sliver {
            section: Section::Fill { minimum },
            padding: Padding::default(),
            key: None,
            measure: None,
            build: Box::new(move |_, geometry| build(geometry)),
        }
    }
}

pub struct SliverPadding;

impl SliverPadding {
    pub fn wrap(padding: Padding, child: impl Into<Sliver>) -> Sliver {
        Sliver {
            padding,
            ..child.into()
        }
    }
}

pub struct CarouselView;

impl CarouselView {
    pub fn builder(
        size: Size,
        geometry: Carousel,
        name: impl Into<String>,
        label: impl Fn(usize) -> String + 'static,
        build: impl FnMut(usize) -> Widget + 'static,
    ) -> Widget {
        let mut view = CustomScrollView::new(size)
            .horizontal()
            .sliver(SliverList::builder(geometry.count(), 1., build));
        view.carousel = Some((geometry, name.into(), Box::new(label)));
        view.into()
    }
}

type SlideLabels = Box<dyn Fn(usize) -> String>;
pub struct CustomScrollView {
    carousel: Option<(Carousel, String, SlideLabels)>,
    size: Option<Size>,
    shrink: bool,
    axis: Axis,
    sections: Vec<Sliver>,
    gap: f32,
}

impl CustomScrollView {
    pub fn new(size: Size) -> Self {
        Self {
            size: Some(size),
            shrink: false,
            axis: Axis::Column,
            carousel: None,
            sections: vec![],
            gap: 0.,
        }
    }

    /// Use the actual slot assigned by the parent, including nested panes.
    pub fn auto() -> Self {
        Self {
            size: None,
            ..Self::new(Size::default())
        }
    }

    /// Prefer the estimated content length, subject to the parent's constraints.
    pub fn shrink_wrap(mut self, enabled: bool) -> Self {
        self.shrink = enabled;
        self
    }

    pub fn horizontal(mut self) -> Self {
        self.axis = Axis::Row;
        self
    }

    pub fn gap(mut self, gap: f32) -> Self {
        self.gap = gap;
        self
    }

    pub fn sliver(mut self, section: impl Into<Sliver>) -> Self {
        self.sections.push(section.into());
        self
    }
}

impl From<CustomScrollView> for Widget {
    fn from(view: CustomScrollView) -> Self {
        Self::new::<CustomScrollView>(Description::Scroll(view))
    }
}

pub(crate) struct Drag {
    pointer: u64,
    pub(super) owner: Entity,
    last: f32,
    travel: f32,
}

/// Absolute slots with a natural main-axis length for loose parents.
#[derive(Clone, Copy, PartialEq)]
struct Wrapped {
    axis: Axis,
    extent: f32,
}

impl syna_layout::LayoutAlgorithm for Wrapped {
    type Item = AbsolutePlacement;
    fn arrange(
        &self,
        bounds: BoxConstraints,
        items: &[AbsolutePlacement],
        measure: &mut dyn FnMut(usize, BoxConstraints) -> syna_layout::Measurement,
    ) -> (syna_layout::Measurement, Vec<syna_layout::Rect>) {
        let mut size = bounds.max();
        if self.axis == Axis::Column {
            size.height = self.extent;
        } else {
            size.width = self.extent;
        }
        if !size.width.is_finite() {
            size.width = bounds.min().width;
        }
        if !size.height.is_finite() {
            size.height = bounds.min().height;
        }
        Absolute::default().arrange(
            BoxConstraints::tight(bounds.constrain(size)),
            items,
            measure,
        )
    }
}

#[derive(Default)]
pub(super) struct ScrollState {
    labels: Option<SlideLabels>,
    viewport: Viewport,
    allocation: Option<Size>,
    measured_cells: HashMap<(usize, usize), Entity>,
    revision: u64,
    gap: f32,
    cross: f32,
    pending: Option<CustomScrollView>,
    wrapped: bool,
    carousel: Option<Carousel>,
    offset: f64,
    snap: Option<Transition<f32>>,
    clips: Vec<(Entity, f32)>,
    axis: Axis,
    anchor: Option<(usize, usize, String, f32)>,
}

impl ScrollState {
    fn wrap(&self, ui: &mut Ui, owner: Entity) {
        let extent = self.viewport.content_extent() as f32;
        ui.world
            .set(
                owner,
                LayoutStyle::CONTAINER,
                Wrapped {
                    axis: self.axis,
                    extent,
                }
                .into(),
            )
            .unwrap();
    }

    pub(super) fn ready(&self, ui: &Ui, owner: Entity) -> bool {
        self.pending.is_some() && ui.layout.allocated_slot(owner).is_some()
    }

    pub(super) fn refine(&mut self, ui: &mut Ui, owner: Entity) -> bool {
        if self.allocation.is_none() && self.measured_cells.is_empty() {
            return false;
        }
        let Some(slot) = ui.layout.allocated_slot(owner) else {
            return false;
        };
        if self.allocation.is_some_and(|size| size != slot.size) {
            return true;
        }
        if self.measured_cells.is_empty() {
            return false;
        }
        self.revision += 1;
        let vertical = self.axis == Axis::Column;
        let cross = self.cross;
        self.viewport
            .measure_visible(cross, self.gap, self.revision, |section, index, width| {
                let entity = *self.measured_cells.get(&(section, index))?;
                let query = if vertical {
                    syna_layout::IntrinsicQuery::MaxHeight(width)
                } else {
                    syna_layout::IntrinsicQuery::MaxWidth(width)
                };
                // Widget::sized supplies its constraints through FlexItem.
                // Absolute placement bypasses flex, so honor them here too.
                let item = ui
                    .world
                    .resolve(entity, Attached::<FlexItem>::VALUE)
                    .map(|resolved| resolved.value)
                    .unwrap_or_default();
                let (min, max) = if vertical {
                    (item.min.height, item.max.height)
                } else {
                    (item.min.width, item.max.width)
                };
                if min == max {
                    return Some(min);
                }
                ui.layout
                    .intrinsic_extent(&ui.world, entity, query)
                    .map(|extent| extent.clamp(min, max))
            })
    }

    #[cfg(feature = "providers")]
    pub(super) fn replace_clip_owner(&mut self, old: Entity, current: Entity) {
        for entity in self.measured_cells.values_mut() {
            if *entity == old {
                *entity = current;
            }
        }
        if let Some((owner, _)) = self.clips.iter_mut().find(|(owner, _)| *owner == old) {
            *owner = current;
        }
    }

    fn scroll(&mut self, delta: f64) -> bool {
        self.anchor = None;
        self.snap = None;
        if let Some(carousel) = &self.carousel {
            let previous = self.offset;
            self.offset = (previous + delta).clamp(0., carousel.stop(usize::MAX));
            self.offset != previous
        } else {
            self.viewport.scroll(delta)
        }
    }

    fn settle(&mut self, now: core::time::Duration, step: isize) {
        let Some(carousel) = &self.carousel else {
            return;
        };
        let index = carousel
            .nearest(
                self.snap
                    .as_ref()
                    .map_or(self.offset, |motion| motion.target().into()),
            )
            .saturating_add_signed(step);
        self.snap_to(now, index);
    }

    fn snap_to(&mut self, now: core::time::Duration, index: usize) {
        let Some(carousel) = &self.carousel else {
            return;
        };
        let mut track = Transition::settled(self.offset as f32);
        track.retarget(now, carousel.stop(index) as f32, Timing::millis(180));
        self.snap = Some(track);
    }
}

impl Store {
    pub(super) fn allocate_scroll(
        &mut self,
        ui: &mut Ui,
        element: &mut Element,
        owner: Entity,
    ) -> bool {
        let Some(state) = self.scrolls.get_mut(&owner) else {
            return false;
        };
        let Some(slot) = ui.layout.allocated_slot(owner) else {
            return false;
        };
        let Some(view) = state.pending.take() else {
            return false;
        };
        state.allocation = Some(slot.size);
        let length = if view.axis == Axis::Column {
            slot.size.height
        } else {
            slot.size.width
        };
        state.viewport.layout(
            length,
            view.sections
                .iter()
                .map(|section| (section.section, section.padding))
                .collect(),
        );
        self.place_view(ui, element, view, slot.size);
        true
    }

    pub(super) fn scroll_view(
        &mut self,
        ui: &mut Ui,
        parent: Container,
        element: &mut Element,
        view: CustomScrollView,
    ) {
        let entity = *element
            .owner
            .get_or_insert_with(|| parent.child(ui, Absolute::default()).0);
        let scroll = self.scrolls.entry(entity).or_default();
        scroll.axis = view.axis;
        scroll.gap = view.gap;
        scroll.measured_cells.clear();
        scroll.pending = None;
        let size = view
            .size
            .or_else(|| ui.layout.allocated_slot(entity).map(|slot| slot.size));
        scroll.allocation = if view.size.is_none() { size } else { None };
        let descriptors = view
            .sections
            .iter()
            .map(|section| (section.section, section.padding))
            .collect();
        let size_or_zero = size.unwrap_or_default();
        let length = if view.axis == Axis::Column {
            size_or_zero.height
        } else {
            size_or_zero.width
        };
        scroll.viewport.layout(length, descriptors);
        if view.shrink {
            scroll.wrap(ui, entity);
        } else if scroll.wrapped {
            ui.world
                .set(entity, LayoutStyle::CONTAINER, Absolute::default().into())
                .unwrap();
        }
        scroll.wrapped = view.shrink;
        let Some(size) = size else {
            scroll.pending = Some(view);
            return;
        };
        self.place_view(ui, element, view, size);
    }

    fn place_view(
        &mut self,
        ui: &mut Ui,
        element: &mut Element,
        mut view: CustomScrollView,
        size: Size,
    ) {
        let entity = element.entity();
        let scroll = self.scrolls.get_mut(&entity).unwrap();
        let vertical = view.axis == Axis::Column;
        let (length, cross) = if vertical {
            (size.height, size.width)
        } else {
            (size.width, size.height)
        };
        scroll.cross = cross;
        scroll.revision += 1;
        if let Some((carousel, name, labels)) = view.carousel {
            scroll.labels = Some(labels);
            if let Some(old) = &scroll.carousel
                && old != &carousel
            {
                scroll.offset = carousel.stop(old.nearest(scroll.offset));
                scroll.snap = None;
            }
            scroll.carousel = Some(carousel);
            if ui.world.get::<syna_input::Interactive>(entity).is_none() {
                ui.world
                    .insert(entity, syna_input::Interactive::default())
                    .unwrap();
            }
            ui.world
                .insert(
                    entity,
                    syna_widgets::Semantics {
                        role: syna_widgets::Role::Group,
                        name,
                        enabled: true,
                        focused: false,
                        pressed: false,
                        hovered: false,
                        action: None,
                    },
                )
                .unwrap();
        } else {
            if scroll.carousel.take().is_some() {
                scroll.labels = None;
                scroll.offset = 0.;
                scroll.snap = None;
                ui.world.remove::<syna_input::Interactive>(entity);
                ui.world.remove::<syna_widgets::Semantics>(entity);
            }
        }
        let old_clips = core::mem::take(&mut scroll.clips);
        if let Some((section, index, key, local)) = scroll.anchor.take()
            && let Some(sliver) = view.sections.get(section)
            && let Some(key_at) = &sliver.key
            && (index >= scroll.viewport.run(section).count || key_at(index) != key)
            && let Some(next) =
                (0..scroll.viewport.run(section).count).find(|&index| key_at(index) == key)
        {
            let delta = scroll.viewport.position(section, next) - local;
            scroll.viewport.scroll(delta.into());
        }
        if view.sections.iter().any(|sliver| sliver.measure.is_some()) {
            scroll.viewport.measure_visible(
                cross,
                view.gap,
                scroll.revision,
                |section, index, width| {
                    view.sections[section]
                        .measure
                        .as_mut()
                        .map(|measure| measure(index, width))
                },
            );
            if view.shrink {
                scroll.wrap(ui, entity);
            }
        }
        // A covered page can be resized while its focused tile is offstage.
        // Reveal its existing ECS owner before reconciliation can recycle it.
        if let Some(owner) = self.return_focus
            && let Some(previous) = element.children.iter().find(|child| {
                core::iter::successors(Some(owner), |current| ui.world.parent(*current))
                    .any(|ancestor| ancestor == child.entity())
            })
            && let Some(key) = previous.key.as_deref()
        {
            for (section, sliver) in view.sections.iter().enumerate() {
                if let Some(key_at) = &sliver.key
                    && let Some(index) =
                        (0..scroll.viewport.run(section).count).find(|&index| key_at(index) == key)
                {
                    let start = scroll.viewport.position(section, index);
                    let end = start + scroll.viewport.geometry(section, index, cross, 0.).extent
                        - view.gap;
                    if end <= 0. || start >= length {
                        scroll.viewport.scroll(start.into());
                    }
                    break;
                }
            }
        }
        let mut placements = vec![];
        let mut widgets = vec![];
        let mut sections = view.sections;
        let mut place =
            |section: usize, index: usize, geometry: Geometry, side: f32, width: f32| {
                let sliver = &mut sections[section];
                let main = geometry.position;
                let extent = geometry.extent;
                let clip = geometry.constraints.overlap;
                let (left, top, width, height) = if vertical {
                    (side, main, width, extent)
                } else {
                    (main, side, extent, width)
                };
                let mut widget = (sliver.build)(index, geometry);
                if let Some(key_at) = &sliver.key {
                    let key = key_at(index);
                    if main <= clip && scroll.anchor.is_none() {
                        scroll.anchor = Some((section, index, key.clone(), main));
                    }
                    widget.key = Some(key);
                }
                if widget.key.is_none() {
                    widget.key = Some(format!("section-{section}-{index}"))
                }
                widgets.push(widget);
                placements.push((
                    AbsolutePlacement {
                        left: Some(left),
                        top: Some(top),
                        width: Some(width),
                        height: Some(height),
                        ..Default::default()
                    },
                    section,
                    index,
                    scroll.viewport.run(section).count,
                    clip,
                ));
            };
        if let Some(carousel) = &scroll.carousel {
            for index in carousel.visible(scroll.offset) {
                let (position, extent) = carousel.tile(scroll.offset, index);
                let geometry = Geometry {
                    position,
                    extent,
                    constraints: syna_layout_viewport::Constraints {
                        offset: (-position).max(0.),
                        remaining: (length - position.max(0.)).max(0.),
                        cross,
                        overlap: 0.,
                    },
                };
                place(0, index, geometry, 0., cross);
            }
        } else {
            scroll.viewport.visit(cross, view.gap, place);
        }
        self.reconcile(ui, Container(entity), &mut element.children, widgets);
        let scroll = self.scrolls.get_mut(&entity).unwrap();
        for (child, (slot, section, index, count, clip)) in element.children.iter().zip(placements)
        {
            if matches!(sections[section].section, Section::Variable(_))
                && sections[section].measure.is_none()
            {
                scroll
                    .measured_cells
                    .insert((section, index), child.entity());
            }
            let (start, extent) = if vertical {
                (slot.top, slot.height)
            } else {
                (slot.left, slot.width)
            };
            if clip > 0.
                || start
                    .is_some_and(|start| start < 0. || start + extent.unwrap_or_default() > length)
            {
                scroll.clips.push((child.entity(), clip));
            } else if old_clips
                .iter()
                .any(|&(entity, _)| entity == child.entity())
            {
                ui.world.clear(child.entity(), PaintStyle::CLIP).unwrap();
            }
            ui.world
                .set(child.entity(), Attached::<AbsolutePlacement>::VALUE, slot)
                .unwrap();
            if count > 1 || scroll.carousel.is_some() {
                self.positions.insert(child.entity(), (index, count));
            } else {
                self.positions.remove(&child.entity());
            }
        }
    }
}

impl Tree {
    /// For manual frame drivers, call after the final layout pass. Rebuild
    /// on the next frame if measured rows or parent allocations changed.
    pub fn refine_viewports(&mut self, ui: &mut Ui) -> bool {
        for (&owner, scroll) in &mut self.store.scrolls {
            self.store.reflow |= scroll.ready(ui, owner) || scroll.refine(ui, owner);
        }
        self.store.reflow
    }

    pub fn offset(&self, key: &str) -> Option<f64> {
        let state = self.store.scrolls.get(&self.entity(key)?)?;
        Some(if state.carousel.is_some() {
            state.offset
        } else {
            state.viewport.offset()
        })
    }

    pub fn scroll_by(&mut self, key: &str, delta: f64) -> bool {
        let Some(entity) = self.entity(key) else {
            return false;
        };
        self.store
            .scrolls
            .get_mut(&entity)
            .is_some_and(|state| state.scroll(delta))
    }

    pub(crate) fn page(&mut self, ui: &Ui, forward: bool) -> bool {
        let target = self
            .store
            .scrolls
            .iter()
            .find(|(owner, state)| state.axis == Axis::Column && self.active(ui, **owner))
            .map(|(owner, _)| *owner);
        let Some(target) = target else { return false };
        let height = ui
            .layout
            .allocated_slot(target)
            .map_or(0., |slot| slot.size.height);
        self.store
            .scrolls
            .get_mut(&target)
            .unwrap()
            .scroll(f64::from(height) * if forward { 0.9 } else { -0.9 })
    }

    pub(crate) fn wheel(&mut self, ui: &Ui, delta: [f32; 2], now: core::time::Duration) -> bool {
        let horizontal = delta[0].abs() > delta[1].abs();
        let axis = if horizontal { Axis::Row } else { Axis::Column };
        let distance = if horizontal { delta[0] } else { delta[1] };
        let mut targets = self
            .store
            .scrolls
            .iter()
            .filter(|(owner, state)| state.axis == axis && self.active(ui, **owner))
            .map(|(owner, _)| *owner);
        let Some(first) = targets.next() else {
            return false;
        };
        let target = if let Some(point) = self.store.pointer {
            let Some(target) = core::iter::once(first).chain(targets).find(|owner| {
                ui.accessible_bounds(*owner).is_some_and(|bounds| {
                    point[0] >= bounds.x
                        && point[0] < bounds.x + bounds.size.width
                        && point[1] >= bounds.y
                        && point[1] < bounds.y + bounds.size.height
                })
            }) else {
                return false;
            };
            target
        } else {
            first
        };
        let state = self.store.scrolls.get_mut(&target).unwrap();
        let changed = state.scroll(-distance as f64);
        if changed && state.carousel.is_some() {
            state.settle(now + core::time::Duration::from_millis(100), 0);
        }
        changed
    }
}

impl Tree {
    pub(super) fn animate_scroll(&mut self, frame: &mut Frame) -> bool {
        let mut changed = false;
        for state in self.store.scrolls.values_mut() {
            if let Some(track) = &mut state.snap {
                let offset = f64::from(frame.sample(track));
                changed |= state.offset != offset;
                state.offset = offset;
                if !track.is_active() {
                    state.snap = None;
                }
            }
        }
        changed
    }

    pub(super) fn clip_sections(&self, ui: &mut Ui) {
        for (&owner, state) in &self.store.scrolls {
            if state.clips.is_empty() {
                continue;
            }
            let Some(bounds) = ui.layout.allocated_slot(owner) else {
                continue;
            };
            for &(child, amount) in &state.clips {
                let mut clip = bounds;
                if state.axis == Axis::Column {
                    clip.y += amount;
                    clip.size.height = (clip.size.height - amount).max(0.);
                } else {
                    clip.x += amount;
                    clip.size.width = (clip.size.width - amount).max(0.);
                }
                ui.world.set(child, PaintStyle::CLIP, clip).unwrap();
            }
        }
    }

    pub(crate) fn carousel_key(
        &mut self,
        ui: &Ui,
        key: NamedKey,
        now: core::time::Duration,
    ) -> bool {
        let Some(owner) = ui.input().focus() else {
            return false;
        };
        if !self.active(ui, owner) {
            return false;
        }
        let Some(state) = self.store.scrolls.get_mut(&owner) else {
            return false;
        };
        if state.carousel.is_none() {
            return false;
        }
        let step = match key {
            NamedKey::ArrowRight => 1,
            NamedKey::ArrowLeft => -1,
            NamedKey::Home => isize::MIN,
            NamedKey::End => isize::MAX,
            _ => return false,
        };
        state.settle(now, step);
        true
    }

    pub(crate) fn carousel_pointer(
        &mut self,
        ui: &mut Ui,
        pointer: u64,
        change: PointerChange,
        point: [f32; 2],
        now: core::time::Duration,
    ) -> bool {
        if self
            .store
            .drag
            .as_ref()
            .is_some_and(|drag| drag.pointer != pointer)
        {
            return false;
        }
        if change == PointerChange::Down(PointerButton::Primary) {
            self.store.drag = None;
            let target = self
                .store
                .scrolls
                .iter()
                .find(|(owner, state)| {
                    state.carousel.is_some()
                        && self.active(ui, **owner)
                        && ui.input().contains_point(**owner, point)
                })
                .map(|(&owner, _)| owner);
            if let Some(owner) = target {
                self.store.drag = Some(Drag {
                    pointer,
                    owner,
                    last: point[0],
                    travel: 0.,
                });
                self.store.scrolls.get_mut(&owner).unwrap().snap = None;
                ui.change_focus(|input, world| input.focus_entity(world, owner));
                return true;
            }
        }
        let Some(drag) = self.store.drag.as_mut() else {
            return false;
        };
        let owner = drag.owner;
        let Some(state) = self.store.scrolls.get_mut(&owner) else {
            return false;
        };
        match change {
            PointerChange::Move => {
                let delta = drag.last - point[0];
                drag.travel += delta.abs();
                drag.last = point[0];
                state.scroll(f64::from(delta));
            }
            PointerChange::Cancel | PointerChange::Up(PointerButton::Primary) => {
                let tap = change != PointerChange::Cancel && drag.travel < 4.;
                self.store.drag = None;
                if tap
                    && let Some(index) = ui.world.children(owner).find_map(|slide| {
                        let bounds = ui.accessible_bounds(slide)?;
                        let inside = point[0] >= bounds.x
                            && point[0] < bounds.x + bounds.size.width
                            && point[1] >= bounds.y
                            && point[1] < bounds.y + bounds.size.height;
                        self.store
                            .positions
                            .get(&slide)
                            .filter(|_| inside)
                            .map(|&(index, _)| index)
                    })
                {
                    state.snap_to(now, index);
                } else {
                    state.settle(now, 0);
                }
            }
            _ => return false,
        }
        true
    }
}

impl Tree {
    pub(super) fn carousel_subtrees<'a>(
        &'a self,
        ui: &'a Ui,
    ) -> impl Iterator<Item = syna_a11y::Subtree> + 'a {
        self.store
            .scrolls
            .iter()
            .filter_map(move |(&owner, state)| {
                let carousel = state.carousel.as_ref()?;
                if !self.active(ui, owner) {
                    return None;
                }
                let labels = state.labels.as_ref()?;
                let slides = ui.world.children(owner).filter_map(|child| {
                    let &(position, _) = self.store.positions.get(&child)?;
                    Some((position, child, labels(position)))
                });
                Some(ui.accessible_carousel(
                    owner,
                    &ui.semantics(owner)?.name,
                    carousel.count(),
                    carousel.nearest(state.offset),
                    slides,
                ))
            })
    }

    pub(crate) fn carousel_access(
        &mut self,
        ui: &mut Ui,
        request: &syna_a11y::Request,
        now: core::time::Duration,
    ) -> bool {
        let Some(state) = self.store.scrolls.get_mut(&request.owner) else {
            return false;
        };
        let Some(carousel) = &state.carousel else {
            return false;
        };
        if request.target != syna_a11y::ROOT {
            let index = (request.target.0 - 1) as usize;
            if index >= carousel.count() {
                return false;
            }
            state.snap_to(now, index);
        }
        ui.change_focus(|input, world| input.focus_entity(world, request.owner));
        true
    }
}
