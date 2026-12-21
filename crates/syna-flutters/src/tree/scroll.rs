use {
    super::*,
    syna::{
        Absolute, AbsolutePlacement,
        widgets::list::viewport::{Run, Viewport},
    },
};

pub struct Sliver {
    run: Run,
    key: Option<Box<dyn Fn(usize) -> String>>,
    build: Box<dyn FnMut(usize) -> Widget>,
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
    pub fn builder(
        count: usize,
        lanes: usize,
        extent: f32,
        build: impl FnMut(usize) -> Widget + 'static,
    ) -> Sliver {
        Sliver {
            key: None,
            run: Run {
                count,
                lanes,
                extent,
            },
            build: Box::new(build),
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

pub struct CustomScrollView {
    size: Size,
    axis: Axis,
    sections: Vec<Sliver>,
    gap: f32,
}

impl CustomScrollView {
    pub fn new(size: Size) -> Self {
        Self {
            size,
            axis: Axis::Column,
            sections: vec![],
            gap: 0.,
        }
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

#[derive(Default)]
pub(super) struct ScrollState {
    viewport: Viewport,
    axis: Axis,
    anchor: Option<(usize, usize, String, f32)>,
}

impl ScrollState {
    fn scroll(&mut self, delta: f64) -> bool {
        self.anchor = None;
        self.viewport.scroll(delta)
    }
}

impl Store {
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
        let vertical = view.axis == Axis::Column;
        let (length, cross) = if vertical {
            (view.size.height, view.size.width)
        } else {
            (view.size.width, view.size.height)
        };
        scroll.viewport.arrange(
            length,
            view.sections.iter().map(|section| section.run).collect(),
        );
        if let Some((section, index, key, local)) = scroll.anchor.take()
            && let Some(sliver) = view.sections.get(section)
            && let Some(key_at) = &sliver.key
            && (index >= sliver.run.count || key_at(index) != key)
            && let Some(next) = (0..sliver.run.count).find(|&index| key_at(index) == key)
        {
            let delta = scroll.viewport.position(section, next) - local;
            scroll.viewport.scroll(delta.into());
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
                    && let Some(index) = (0..sliver.run.count).find(|&index| key_at(index) == key)
                {
                    let start = scroll.viewport.position(section, index);
                    let end = start + sliver.run.extent - view.gap;
                    if end <= 0. || start >= length {
                        scroll.viewport.scroll(start.into());
                    }
                    break;
                }
            }
        }
        let mut placements = vec![];
        let mut widgets = vec![];
        for (section, mut sliver) in view.sections.into_iter().enumerate() {
            let run = sliver.run;
            let breadth = (cross + view.gap) / run.lanes as f32;
            for index in scroll.viewport.visible(section) {
                let main = scroll.viewport.position(section, index);
                let side = (index % run.lanes) as f32 * breadth;
                let extent = (run.extent - view.gap).max(0.);
                let width = (breadth - view.gap).max(0.);
                let (left, top, width, height) = if vertical {
                    (side, main, width, extent)
                } else {
                    (main, side, extent, width)
                };
                let mut widget = (sliver.build)(index);
                if let Some(key_at) = &sliver.key {
                    let key = key_at(index);
                    if main <= 0. && scroll.anchor.is_none() {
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
                    index,
                    run.count,
                ));
            }
        }
        self.reconcile(ui, Container(entity), &mut element.children, widgets);
        for (child, (slot, index, count)) in element.children.iter().zip(placements) {
            ui.world
                .set(child.entity(), Attached::<AbsolutePlacement>::VALUE, slot)
                .unwrap();
            if count > 1 {
                self.positions.insert(child.entity(), (index, count));
            } else {
                self.positions.remove(&child.entity());
            }
        }
    }
}

impl Tree {
    pub fn offset(&self, key: &str) -> Option<f64> {
        Some(
            self.store
                .scrolls
                .get(&self.entity(key)?)?
                .viewport
                .offset(),
        )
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

    pub(crate) fn wheel(&mut self, ui: &Ui, delta: [f32; 2]) -> bool {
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
        self.store
            .scrolls
            .get_mut(&target)
            .unwrap()
            .scroll(-distance as f64)
    }
}
