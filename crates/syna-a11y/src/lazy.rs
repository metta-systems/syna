//! Components own logical content. A backend can request the complete hierarchy
//! or just a viewport with lookahead. Focused items survive outside the range.
use {
    super::{Node, NodeId, Rect, TextPosition, Window, character_count},
    alloc::{borrow::Cow, collections::BTreeMap, string::String, sync::Arc, vec::Vec},
    core::ops::Range,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Materialization {
    Complete,
    Viewport { overscan: usize, eager_limit: usize },
}

impl Default for Materialization {
    fn default() -> Self {
        Self::Viewport {
            overscan: 2,
            eager_limit: 64,
        }
    }
}

/// Logical indices in document order. Only requested items invoke the provider.
/// Use stable model keys for node IDs, never the offset within this iterator.
pub struct LazyProvider {
    total: usize,
    range: Range<usize>,
    pinned: Vec<usize>,
}

impl LazyProvider {
    pub fn visible(total: usize, visible: Range<usize>) -> Self {
        Self::new(
            total,
            visible,
            Materialization::Viewport {
                overscan: 0,
                eager_limit: 0,
            },
        )
    }

    pub fn new(total: usize, visible: Range<usize>, policy: Materialization) -> Self {
        let range = match policy {
            Materialization::Viewport {
                overscan,
                eager_limit,
            } if total > eager_limit => {
                visible.start.saturating_sub(overscan).min(total)
                    ..visible.end.saturating_add(overscan).min(total)
            }
            _ => 0..total,
        };
        Self {
            total,
            range,
            pinned: Vec::new(),
        }
    }

    pub fn pin(&mut self, index: usize) {
        if index < self.total && !self.range.contains(&index) {
            self.pinned.push(index);
        }
    }

    pub fn is_complete(&self) -> bool {
        self.range == (0..self.total)
    }

    pub fn materialize<T>(mut self, provide: impl FnMut(usize) -> T) -> impl Iterator<Item = T> {
        self.pinned.sort_unstable();
        self.pinned.dedup();
        let split = self
            .pinned
            .partition_point(|&index| index < self.range.start);
        let after = self.pinned.split_off(split);
        self.pinned
            .into_iter()
            .chain(self.range)
            .chain(after)
            .map(provide)
    }
}

/// A compact text provider. The caller supplies one source and sparse line
/// geometry. Backends can read individual lines or stream them all. Newlines
/// belong to the preceding line and a trailing newline leaves an empty line.
#[derive(Clone, Debug, PartialEq)]
pub struct LazyLines {
    source: String,
    starts: Vec<usize>,
    bounds: BTreeMap<usize, Rect>,
    local: NodeId,
    ids: Option<Arc<[u64]>>,
    changes: Option<Vec<usize>>,
}

impl LazyLines {
    /// Reserve consecutive local keys beginning at `local` for line requests.
    pub fn new(source: String, local: NodeId) -> Self {
        let starts = core::iter::once(0)
            .chain(source.match_indices('\n').map(|(offset, _)| offset + 1))
            .collect::<Vec<_>>();
        assert!(local.0.checked_add((starts.len() - 1) as u128).is_some());
        Self {
            source,
            starts,
            bounds: BTreeMap::new(),
            local,
            ids: None,
            changes: None,
        }
    }

    pub fn source(&self) -> &str {
        &self.source
    }

    pub fn count(&self) -> usize {
        self.starts.len()
    }

    pub fn line(&self, index: usize) -> &str {
        &self.source[self.starts[index]
            ..self
                .starts
                .get(index + 1)
                .copied()
                .unwrap_or(self.source.len())]
    }

    pub fn line_index(&self, byte: usize) -> usize {
        assert!(self.source.is_char_boundary(byte));
        self.starts.partition_point(|&start| start <= byte) - 1
    }

    pub fn position(&self, byte: usize) -> TextPosition {
        let index = self.line_index(byte);
        TextPosition {
            node: self.id(index),
            character_index: character_count(&self.source[self.starts[index]..byte]),
        }
    }

    pub fn set_bounds(&mut self, index: usize, bounds: Rect) {
        assert!(index < self.count());
        self.bounds.insert(index, bounds);
    }

    pub fn bounds(&self, index: usize) -> Option<Rect> {
        self.bounds.get(&index).copied()
    }

    pub fn id(&self, index: usize) -> NodeId {
        assert!(index < self.count());
        self.ids
            .as_ref()
            .map_or_else(|| self.local_id(index), |ids| NodeId(ids[index].into()))
    }

    pub fn index(&self, id: NodeId) -> Option<usize> {
        if let Some(ids) = &self.ids {
            let target = u64::try_from(id.0).ok()?;
            return ids.iter().position(|&id| id == target);
        }
        let index = id.0.checked_sub(self.local.0)?;
        (index < self.count() as u128).then_some(index as usize)
    }

    /// None means publish all lines. A delta is valid only for consecutive updates.
    pub fn changes(&self) -> Option<&[usize]> {
        self.changes.as_deref()
    }

    pub(super) fn local_id(&self, index: usize) -> NodeId {
        NodeId(self.local.0 + index as u128)
    }

    pub(super) fn map(&self, key: NodeId) -> Option<NodeId> {
        let index = key.0.checked_sub(self.local.0)?;
        (index < self.count() as u128).then(|| self.id(index as usize))
    }

    pub(super) fn attach(&mut self, previous: Option<&Self>, next: &mut u64) {
        let allocate = |next: &mut u64, count: usize| {
            let first = *next;
            *next = next
                .checked_add(count as u64)
                .expect("semantic identity exhausted");
            (first..*next).map(|id| id + 1)
        };
        let Some(old) = previous.filter(|old| old.local == self.local) else {
            self.ids = Some(allocate(next, self.count()).collect());
            self.changes = None;
            return;
        };
        let mut changed = Vec::new();
        if self.count() == old.count() {
            self.ids = old.ids.clone();
            if self.source != old.source {
                changed
                    .extend((0..self.count()).filter(|&index| self.line(index) != old.line(index)));
            }
            for &index in self.bounds.keys().chain(old.bounds.keys()) {
                if self.bounds(index) != old.bounds(index) {
                    changed.push(index);
                }
            }
        } else {
            // A split or join shifts local line numbers. Keep the platform
            // identities of the common prefix and suffix, including blank lines.
            let shared = self.count().min(old.count());
            let prefix = (0..shared)
                .take_while(|&index| self.line(index) == old.line(index))
                .count();
            let suffix = (1..=shared - prefix)
                .take_while(|&distance| {
                    self.line(self.count() - distance) == old.line(old.count() - distance)
                })
                .count();
            let end = self.count() - suffix;
            let old_end = old.count() - suffix;
            let ids = old.ids.as_ref().unwrap();
            let mut next_ids = Vec::with_capacity(self.count());
            next_ids.extend_from_slice(&ids[..prefix]);
            next_ids.extend(allocate(next, end - prefix));
            next_ids.extend_from_slice(&ids[old_end..]);
            self.ids = Some(next_ids.into());
            changed.extend(prefix..end);
            for &index in self.bounds.keys() {
                if index < prefix || index >= end {
                    changed.push(index);
                }
            }
            for &index in old.bounds.keys() {
                if index < prefix {
                    changed.push(index);
                } else if index >= old_end {
                    changed.push(end + (index - old_end));
                }
            }
        }
        changed.sort_unstable();
        changed.dedup();
        self.changes = Some(changed);
    }
}

#[test]
fn materializes_only_requested_items_in_order() {
    let mut provider = LazyProvider::new(1_000_000, 500..503, Materialization::default());
    for index in [999_999, 4, 500, 4] {
        provider.pin(index);
    }
    assert_eq!(
        provider.materialize(|index| index).collect::<Vec<_>>(),
        [4, 498, 499, 500, 501, 502, 503, 504, 999_999]
    );
}

impl Window {
    /// Stream a self-contained snapshot for tooling that needs concrete nodes.
    /// Normal updates use the compact window and each provider's line changes.
    pub fn expanded_nodes(&self) -> impl Iterator<Item = (NodeId, Cow<'_, Node>)> {
        self.nodes.iter().flat_map(|(&id, node)| {
            let parent = match &node.lines {
                None => Cow::Borrowed(node),
                Some(lines) => {
                    let mut expanded = node.clone();
                    let text = expanded.lines.take().unwrap();
                    expanded.value = Some(text.source);
                    expanded.children = (0..lines.count()).map(|index| lines.id(index)).collect();
                    Cow::Owned(expanded)
                }
            };
            let runs = node.lines.iter().flat_map(|lines| {
                (0..lines.count()).map(move |index| {
                    let mut run = Node::text_run(lines.line(index));
                    run.bounds = lines.bounds(index);
                    (lines.id(index), Cow::Owned(run))
                })
            });
            core::iter::once((id, parent)).chain(runs)
        })
    }
}
