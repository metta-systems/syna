use {
    crate::{Rect, Scene, VisualId},
    alloc::{collections::BTreeMap, sync::Arc},
    std::sync::Mutex,
};

/// A bounded set of translated rectangular controls. The host publishes only
/// after successful presentation. Failed or skipped frames leave input alone.
#[derive(Clone, Default)]
pub struct Presentation(Arc<Mutex<State>>);

#[derive(Default)]
struct State {
    bounds: BTreeMap<VisualId, Option<Rect>>,
    pending: bool,
}

impl Presentation {
    /// Replace the watch set, preserving samples for surviving generations.
    pub fn watch(&self, ids: impl IntoIterator<Item = VisualId>) {
        let mut state = self.0.lock().unwrap();
        state.bounds = ids
            .into_iter()
            .map(|id| (id, state.bounds.get(&id).copied().flatten()))
            .collect();
    }

    /// Returns true once per pending geometry notification. Pointer events
    /// can always read the latest bounds, even while the UI is busy.
    pub fn publish(&self, scene: &Scene) -> bool {
        let mut state = self.0.lock().unwrap();
        let mut changed = false;
        for (&id, old) in &mut state.bounds {
            let new = scene.visible_bounds(id);
            if *old != new {
                changed = true;
                *old = new;
            }
        }
        changed && !core::mem::replace(&mut state.pending, true)
    }

    pub fn acknowledge(&self) {
        self.0.lock().unwrap().pending = false;
    }

    pub fn bounds(&self, id: VisualId) -> Option<Rect> {
        self.0.lock().unwrap().bounds.get(&id).copied().flatten()
    }
}
