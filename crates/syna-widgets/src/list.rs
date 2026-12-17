//! Single-selection, variable-height lists. Keys belong to the application.
//! Keep keys unique and do not reuse them for unrelated items.
use super::{Container, Ui};
use alloc::collections::BTreeMap;
use core::ops::Range;
use syna_core::{Entity, LayoutStyle, Rect, Size};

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
    edges: Vec<f64>,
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
            edges: vec![0.],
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
        self.edges.truncate(1);
        for (key, height) in rows {
            assert!(height.is_finite() && height > 0.);
            assert!(
                self.indices.insert(key, self.keys.len()).is_none(),
                "duplicate list key"
            );
            self.keys.push(key);
            self.edges
                .push(self.edges.last().unwrap() + f64::from(height));
        }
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
        if self.size.width != size.width {
            for (index, &key) in self.keys.iter().enumerate() {
                let height = height(key);
                assert!(height.is_finite() && height > 0.);
                self.edges[index + 1] = self.edges[index] + f64::from(height);
            }
        }
        self.size = size;
        self.restore(anchor);
    }

    fn anchor(&self) -> Option<(u64, f64)> {
        let index = self.index_at(self.offset);
        Some((*self.keys.get(index)?, self.offset - self.edges[index]))
    }
    fn restore(&mut self, anchor: Option<(u64, f64)>) {
        if let Some((key, delta)) = anchor
            && let Some(&index) = self.indices.get(&key)
        {
            self.offset = (self.edges[index] + delta).min(self.edges[index + 1].next_down());
        }
        self.offset = self.offset.min(self.max_offset());
    }
    /// Current vertical scroll position in logical pixels.
    pub fn offset(&self) -> f64 {
        self.offset
    }
    /// Unclipped row origin relative to the viewport.
    pub fn row_top(&self, key: u64) -> Option<f64> {
        Some(self.edges[*self.indices.get(&key)?] - self.offset)
    }
    fn max_offset(&self) -> f64 {
        (self.edges.last().unwrap() - f64::from(self.size.height)).max(0.)
    }
    fn index_at(&self, y: f64) -> usize {
        self.edges
            .partition_point(|edge| *edge <= y)
            .saturating_sub(1)
    }
    fn visible(&self) -> Range<usize> {
        if self.size.height <= 0. || self.size.width <= 0. {
            return 0..0;
        }
        self.index_at(self.offset)
            ..self
                .edges
                .partition_point(|edge| *edge < self.offset + f64::from(self.size.height))
                .min(self.keys.len())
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
            let height = (self.edges[index + 1] - self.edges[index]) as f32;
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
            (self.offset - self.edges[range.start]) as f32
        };
        ui.layout.variable_rows(self.root.0, self.size, scroll);
    }

    /// Adjust a single item without rebuilding the key index or touching other rows.
    pub fn set_height(&mut self, key: u64, height: f32) {
        assert!(height.is_finite() && height > 0.);
        let Some(&index) = self.indices.get(&key) else {
            return;
        };
        let delta = f64::from(height) - (self.edges[index + 1] - self.edges[index]);
        if delta == 0. {
            return;
        }
        let anchor = self.anchor();
        for edge in &mut self.edges[index + 1..] {
            *edge += delta
        }
        self.restore(anchor);
    }

    /// Keep a caret visible even in a row taller than the viewport.
    pub fn reveal_region(&mut self, key: u64, top: f32, height: f32) {
        let Some(&index) = self.indices.get(&key) else {
            return;
        };
        let top = self.edges[index] + f64::from(top);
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
        let height = self.edges[index + 1] - self.edges[index];
        self.edges.remove(index + 1);
        for position in self.indices.values_mut() {
            if *position > index {
                *position -= 1;
            }
        }
        for edge in &mut self.edges[index + 1..] {
            *edge -= height;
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
                .index_at((self.edges[current] - height).max(0.))
                .min(current.saturating_sub(1)),
            PageDown => self.index_at(self.edges[current] + height).max(current + 1),
            Reveal(key) | Select(key) | Activate(key) => *self.indices.get(&key)?,
            ActivateSelection => current,
        }
        .min(self.keys.len() - 1);
        let key = self.keys[index];
        if !matches!(action, Reveal(_)) {
            self.selected = Some(key);
            self.focused = true;
        }
        let top = self.edges[index];
        self.offset = self
            .offset
            .clamp((self.edges[index + 1] - height).min(top), top)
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
                    let top = (self.edges[index] - self.offset).max(0.);
                    let bottom =
                        (self.edges[index + 1] - self.offset).min(f64::from(self.size.height));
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
