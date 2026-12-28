//! Single-selection, variable-height lists. Keys belong to the application.
//! Keep keys unique and do not reuse them for unrelated items.
use alloc::{string::String, vec::Vec};

pub use syna_layout_viewport as viewport;
use {
    super::{Container, Ui},
    core::time::Duration,
    syna_layout::ViewportRevisions,
    viewport::Heights,
};

/// Scroll policy for a size change. Text components map a source position or
/// caret to a row-local pixel and the desired viewport coordinate.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum ListAnchor {
    #[default]
    Leading,
    FollowEnd,
    Point {
        key: u64,
        local_y: f32,
        viewport_y: f32,
    },
}

use {
    alloc::collections::BTreeMap,
    core::ops::Range,
    syna_core::{Entity, LayoutStyle, Rect, Size},
};

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum ListAction {
    Scroll(f64),
    Previous,
    Next,
    PageUp,
    PageDown,
    First,
    Last,
    Reveal(u64),
    Select(u64),
    Activate(u64),
    ActivateSelection,
    Focus(bool),
}

#[derive(Debug, PartialEq)]
pub struct ItemSemantics {
    pub key: u64,
    pub index: usize,
    pub name: String,
    pub bounds: Rect,
}

#[derive(Debug, PartialEq)]
pub struct ListSemantics {
    pub total: usize,
    pub focused: bool,
    pub selected: Option<u64>,
    pub viewport: Size,
    pub offset: f64,
    pub max_offset: f64,
    pub items: Vec<ItemSemantics>,
}

pub struct KeyedList {
    pub root: Container,
    keys: Vec<u64>,
    indices: BTreeMap<u64, usize>,
    // Accumulate in double precision so long timelines still scroll by subpixels.
    edges: Heights,
    revisions: ViewportRevisions,
    measured: Vec<u64>,
    cursor: usize,
    idle_at: Option<Duration>,
    following: bool,
    scheduled: Option<Duration>,
    mounted: BTreeMap<u64, Entity>,
    size: Size,
    offset: f64,
    selected: Option<u64>,
    focused: bool,
    pressed: Option<(u64, Entity)>,
}

impl KeyedList {
    pub fn new(ui: &mut Ui) -> Self {
        Self {
            root: ui.column(),
            keys: Vec::new(),
            indices: BTreeMap::new(),
            edges: Heights::default(),
            revisions: ViewportRevisions::default(),
            measured: alloc::vec![],
            cursor: 0,
            idle_at: None,
            following: false,
            scheduled: None,
            mounted: BTreeMap::new(),
            size: Size::default(),
            offset: 0.,
            selected: None,
            focused: false,
            pressed: None,
        }
    }

    /// Rebuild on model changes. Preserve the leading item's position across reorder.
    pub fn replace(&mut self, rows: impl IntoIterator<Item = (u64, f32)>) {
        let anchor = self.anchor();
        self.pressed = None;
        self.keys.clear();
        self.indices.clear();
        self.edges.rebuild(rows.into_iter().map(|(key, height)| {
            assert!(height.is_finite() && height > 0.);
            assert!(
                self.indices.insert(key, self.keys.len()).is_none(),
                "duplicate list key"
            );
            self.keys.push(key);
            f64::from(height)
        }));
        self.measured.clear();
        self.measured.resize(self.keys.len(), self.revisions.width);
        self.cursor = self.keys.len();
        self.idle_at = None;
        self.selected = self
            .selected
            .filter(|key| self.indices.contains_key(key))
            .or_else(|| self.keys.first().copied());
        self.restore(anchor);
    }

    /// Reflow existing items without rebuilding the key index.
    pub fn resize(&mut self, size: Size, mut height: impl FnMut(u64) -> f32) {
        assert!(
            size.width.is_finite()
                && size.width >= 0.
                && size.height.is_finite()
                && size.height >= 0.
        );
        let anchor = self.anchor();
        let previous = self.revisions;
        self.revisions.update(self.size, size);
        if self.revisions.width != previous.width || self.pending_measurements() {
            self.edges.rebuild(self.keys.iter().map(|&key| {
                let value = height(key);
                assert!(value.is_finite() && value > 0.);
                f64::from(value)
            }));
            self.measured.fill(self.revisions.width);
            self.cursor = self.keys.len();
            self.idle_at = None;
        }
        self.size = size;
        self.restore(anchor);
    }

    /// Previous heights remain estimates until measured at the new width.
    /// Call measure_window before reconciling, including after scrolling.
    pub fn resize_window(&mut self, size: Size, policy: ListAnchor) {
        assert!(
            size.width.is_finite()
                && size.width >= 0.
                && size.height.is_finite()
                && size.height >= 0.
        );
        let at_end = self.max_offset() > 0. && self.offset >= self.max_offset();
        let anchor = self.anchor();
        self.following = policy == ListAnchor::FollowEnd;
        let previous = self.revisions;
        self.revisions.update(self.size, size);
        if previous.width != self.revisions.width {
            self.cursor = 0;
        }
        if previous != self.revisions {
            self.idle_at = None;
        }
        self.size = size;
        match policy {
            ListAnchor::FollowEnd if at_end => self.offset = self.max_offset(),
            ListAnchor::Point {
                key,
                local_y,
                viewport_y,
            } if self.indices.contains_key(&key) => {
                self.offset = (self.edges.prefix(self.indices[&key])
                    + f64::from(local_y - viewport_y))
                .clamp(0., self.max_offset());
            }
            _ => self.restore(anchor),
        }
    }

    /// Invalidate measurements for a changed font or scale without visiting rows.
    pub fn invalidate_heights(&mut self) {
        self.revisions.width += 1;
        self.cursor = 0;
        self.idle_at = None;
    }

    pub fn pending_measurements(&self) -> bool {
        self.cursor < self.keys.len()
    }

    pub fn row_offset(&self, index: usize) -> f64 {
        self.edges.prefix(index)
    }

    fn measure_one(&mut self, index: usize, height: &mut impl FnMut(u64) -> f32) {
        if self.measured[index] != self.revisions.width {
            let key = self.keys[index];
            self.set_height(key, height(key));
        }
    }

    /// Resolve visible rows and overscan to a fixed point. Shrinking estimates
    /// can expose more rows. At most one measurement per row per revision.
    pub fn measure_window(&mut self, overscan: usize, mut height: impl FnMut(u64) -> f32) {
        if !self.pending_measurements() {
            return;
        }
        loop {
            let visible = self.visible();
            if visible.is_empty() {
                return;
            }
            let start = visible.start.saturating_sub(overscan);
            let end = visible.end.saturating_add(overscan).min(self.keys.len());
            for index in start..end {
                self.measure_one(index, &mut height);
            }
            if start == 0 && end == self.keys.len() {
                self.cursor = end;
                self.idle_at = None;
                return;
            }
            if self.visible() == visible {
                return;
            }
        }
    }

    /// Bound both visits and measurements. Delay work while resizing or scrolling.
    /// Return the next wakeup in the caller's monotonic clock.
    pub fn refine(
        &mut self,
        now: Duration,
        budget: usize,
        mut height: impl FnMut(u64) -> f32,
    ) -> Option<Duration> {
        if !self.pending_measurements()
            || budget == 0
            || self.size.width == 0.
            || self.size.height == 0.
        {
            return None;
        }
        let deadline = *self
            .idle_at
            .get_or_insert_with(|| now.saturating_add(Duration::from_millis(80)));
        if now < deadline {
            return Some(deadline);
        }
        let end = self.cursor.saturating_add(budget).min(self.keys.len());
        while self.cursor < end {
            self.measure_one(self.cursor, &mut height);
            self.cursor += 1;
        }
        self.idle_at = self
            .pending_measurements()
            .then(|| now.saturating_add(Duration::from_millis(9)));
        self.idle_at
    }

    /// Common host policy. Two extra rows on each side, then at most eight
    /// more row visits per idle frame. Only visible rows are mounted.
    pub fn prepare_window(
        &mut self,
        ui: &mut Ui,
        now: Duration,
        mut height: impl FnMut(&mut Ui, u64) -> f32,
    ) {
        self.measure_window(2, |key| height(ui, key));
        let next = self.refine(now, 8, |key| height(ui, key));
        // A correction near the end can move the clamped viewport.
        self.measure_window(2, |key| height(ui, key));
        if self.scheduled.is_some_and(|when| when <= now) {
            self.scheduled = None;
        }
        if let Some(deadline) = next
            && self.scheduled.is_none()
        {
            ui.layout.repaint_at(self.root.0, deadline);
            self.scheduled = Some(deadline);
        }
    }

    fn anchor(&self) -> Option<(u64, f64)> {
        let index = self.index_at(self.offset);
        Some((
            *self.keys.get(index)?,
            self.offset - self.edges.prefix(index),
        ))
    }

    fn restore(&mut self, anchor: Option<(u64, f64)>) {
        if let Some((key, delta)) = anchor
            && let Some(&index) = self.indices.get(&key)
        {
            self.offset =
                (self.edges.prefix(index) + delta).min(self.edges.prefix(index + 1).next_down());
        }
        self.offset = self.offset.min(self.max_offset());
    }

    /// Current vertical scroll position in logical pixels.
    pub fn offset(&self) -> f64 {
        self.offset
    }

    /// Unclipped row origin relative to the viewport.
    pub fn row_top(&self, key: u64) -> Option<f64> {
        Some(self.edges.prefix(*self.indices.get(&key)?) - self.offset)
    }

    fn max_offset(&self) -> f64 {
        (self.edges.prefix(self.keys.len()) - f64::from(self.size.height)).max(0.)
    }

    fn index_at(&self, y: f64) -> usize {
        self.edges.index_at(y)
    }

    fn visible(&self) -> Range<usize> {
        if self.size.height <= 0. || self.size.width <= 0. {
            return 0..0;
        }
        let bottom = self.offset + f64::from(self.size.height);
        self.index_at(self.offset)..(self.index_at(bottom.next_down()) + 1).min(self.keys.len())
    }

    pub fn selected(&self) -> Option<u64> {
        self.selected
    }

    pub fn mounted(&self, key: u64) -> Option<Entity> {
        self.mounted.get(&key).copied()
    }

    pub fn rows(&self) -> impl Iterator<Item = (u64, Entity)> + '_ {
        self.visible().filter_map(|index| {
            let key = self.keys[index];
            Some((key, *self.mounted.get(&key)?))
        })
    }

    /// Mount only entering subtrees. Update retained content through ECS properties.
    pub fn reconcile(&mut self, ui: &mut Ui, mut build: impl FnMut(&mut Ui, u64) -> Container) {
        let range = self.visible();
        self.mounted.retain(|key, entity| {
            if self
                .indices
                .get(key)
                .is_some_and(|index| range.contains(index))
                && ui.world.contains(*entity)
            {
                return true;
            }
            ui.world.despawn(*entity);
            false
        });
        let mut before = None;
        for index in range.clone().rev() {
            let key = self.keys[index];
            let entity = *self.mounted.entry(key).or_insert_with(|| build(ui, key).0);
            let height = (self.edges.prefix(index + 1) - self.edges.prefix(index)) as f32;
            ui.world
                .set(entity, LayoutStyle::ROW_HEIGHT, height)
                .unwrap();
            ui.world
                .reparent(entity, Some(self.root.0), before)
                .unwrap();
            before = Some(entity);
        }
        let scroll = if range.is_empty() {
            0.
        } else {
            (self.offset - self.edges.prefix(range.start)) as f32
        };
        ui.layout.variable_rows(self.root.0, self.size, scroll);
    }

    /// Adjust a single item without rebuilding the key index or touching other rows.
    pub fn set_height(&mut self, key: u64, height: f32) {
        assert!(height.is_finite() && height > 0.);
        let Some(&index) = self.indices.get(&key) else {
            return;
        };
        self.measured[index] = self.revisions.width;
        let delta = f64::from(height) - (self.edges.prefix(index + 1) - self.edges.prefix(index));
        if delta == 0. {
            return;
        }
        let follow = self.following && self.max_offset() > 0. && self.offset >= self.max_offset();
        let anchor = self.anchor();
        self.edges.add(index, delta);
        if follow {
            self.offset = self.max_offset();
        } else {
            self.restore(anchor);
        }
    }

    /// Keep a caret visible even in a row taller than the viewport.
    pub fn reveal_region(&mut self, key: u64, top: f32, height: f32) {
        let Some(&index) = self.indices.get(&key) else {
            return;
        };
        let top = self.edges.prefix(index) + f64::from(top);
        let bottom = top + f64::from(height);
        self.offset = self
            .offset
            .clamp((bottom - f64::from(self.size.height)).min(top), top)
            .clamp(0., self.max_offset());
    }

    pub fn contains(&self, key: u64) -> bool {
        self.indices.contains_key(&key)
    }

    /// Remove one model key, keeping the previous top row anchored if possible.
    /// The next reconciliation tears down its subtree.
    pub fn remove(&mut self, key: u64) -> bool {
        let Some(index) = self.indices.remove(&key) else {
            return false;
        };
        let anchor = self.anchor();
        self.keys.remove(index);
        self.edges.remove(index);
        self.measured.remove(index);
        if index < self.cursor {
            self.cursor -= 1;
        }
        for position in self.indices.values_mut() {
            if *position > index {
                *position -= 1;
            }
        }
        if self.selected == Some(key) {
            self.selected = self.keys.get(index).or_else(|| self.keys.last()).copied();
        }
        self.pressed = None;
        self.restore(anchor);
        true
    }

    pub fn key_at(&self, [x, y]: [f32; 2]) -> Option<u64> {
        (x >= 0. && x < self.size.width && y >= 0. && y < self.size.height)
            .then(|| self.index_at(self.offset + f64::from(y)))
            .and_then(|index| self.keys.get(index))
            .copied()
    }

    /// Coordinates are local to the list. A release must hit the same mounted generation.
    pub fn pointer(&mut self, [x, y]: [f32; 2], down: bool) -> Option<u64> {
        self.pointer_on(self.key_at([x, y]), down)
    }

    /// For hosts that resolve transformed row hits in window space.
    pub fn pointer_on(&mut self, key: Option<u64>, down: bool) -> Option<u64> {
        let hit = key.and_then(|key| Some((key, *self.mounted.get(&key)?)));
        let pressed = self.pressed.take();
        if down {
            self.pressed = hit;
            self.focused = true;
        } else if let Some((key, _)) = hit
            && pressed == hit
        {
            return self.apply(ListAction::Activate(key));
        }
        None
    }

    /// Returns a key only on successful activation. Deleted targets are ignored.
    pub fn apply(&mut self, action: ListAction) -> Option<u64> {
        use ListAction::*;
        let height = f64::from(self.size.height);
        let current = self
            .selected
            .map(|key| self.indices[&key])
            .unwrap_or_default();
        let index = match action {
            Focus(value) => {
                self.focused = value;
                self.pressed = None;
                return None;
            }
            Scroll(delta) => {
                if delta.is_finite() {
                    self.idle_at = None;
                    self.offset = (self.offset + delta).clamp(0., self.max_offset())
                }
                return None;
            }
            _ if self.keys.is_empty() => return None,
            First => 0,
            Last => self.keys.len() - 1,
            Previous => current.saturating_sub(1),
            Next => current + 1,
            PageUp => self
                .index_at((self.edges.prefix(current) - height).max(0.))
                .min(current.saturating_sub(1)),
            PageDown => self
                .index_at(self.edges.prefix(current) + height)
                .max(current + 1),
            Reveal(key) | Select(key) | Activate(key) => *self.indices.get(&key)?,
            ActivateSelection => current,
        }
        .min(self.keys.len() - 1);
        let key = self.keys[index];
        if !matches!(action, Reveal(_)) {
            self.selected = Some(key);
            self.focused = true;
        }
        let top = self.edges.prefix(index);
        self.offset = self
            .offset
            .clamp((self.edges.prefix(index + 1) - height).min(top), top)
            .min(self.max_offset());
        matches!(action, Activate(_) | ActivateSelection).then_some(key)
    }

    pub fn semantics(&self, mut name: impl FnMut(u64) -> String) -> ListSemantics {
        ListSemantics {
            total: self.keys.len(),
            focused: self.focused,
            selected: self.selected,
            viewport: self.size,
            offset: self.offset,
            max_offset: self.max_offset(),
            items: self
                .visible()
                .map(|index| {
                    let key = self.keys[index];
                    let top = (self.edges.prefix(index) - self.offset).max(0.);
                    let bottom = (self.edges.prefix(index + 1) - self.offset)
                        .min(f64::from(self.size.height));
                    ItemSemantics {
                        key,
                        index,
                        name: name(key),
                        bounds: Rect {
                            x: 0.,
                            y: top as f32,
                            size: Size {
                                width: self.size.width,
                                height: (bottom - top) as f32,
                            },
                        },
                    }
                })
                .collect(),
        }
    }
}
