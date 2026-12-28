//! Paint-time placement over any measured container.
use {
    super::*,
    alloc::vec::Vec,
    syna_animation::{Timing, Transition},
    syna_core::painting::Affine,
};

/// Owns the direct children's paint transforms. Use a child container when
/// content also supplies its own transform. Coordinates are child-local.
#[derive(Clone)]
pub struct Flow {
    target: f32,
    timing: Timing,
    place: alloc::rc::Rc<dyn Fn(f32, usize, Size, Rect) -> Affine>,
    track: Transition<f32>,
    children: Vec<Entity>,
}

impl Flow {
    pub fn new(
        target: f32,
        timing: Timing,
        place: impl Fn(f32, usize, Size, Rect) -> Affine + 'static,
    ) -> Self {
        assert!(target.is_finite());
        Self {
            target,
            timing,
            place: alloc::rc::Rc::new(place),
            track: Transition::settled(0.),
            children: Vec::new(),
        }
    }
}

impl Ui {
    /// Updating the delegate preserves its animation clock across rebuilds.
    pub fn set_flow(&mut self, owner: Entity, mut flow: Flow) {
        if let Some(previous) = self.flows.remove(&owner) {
            flow.track = previous.track;
            flow.children = previous.children;
        }
        self.flows.insert(owner, flow);
    }

    pub fn clear_flow(&mut self, owner: Entity) {
        if let Some(flow) = self.flows.remove(&owner) {
            for child in flow.children {
                if self.world.contains(child) {
                    self.world.clear(child, PaintStyle::TRANSFORM).unwrap();
                }
            }
        }
    }

    pub(super) fn paint_flows(&mut self, frame: &mut Frame) {
        // Release moved children before any new parent writes its transform.
        for (&owner, flow) in &mut self.flows {
            for child in flow.children.drain(..) {
                if self.world.contains(child) && self.world.parent(child) != Some(owner) {
                    self.world.clear(child, PaintStyle::TRANSFORM).unwrap();
                }
            }
        }
        self.flows.retain(|&owner, flow| {
            if !self.world.contains(owner) {
                return false;
            }
            let Some(parent) = self.layout.allocated_slot(owner) else {
                return true;
            };
            if flow.track.target() != flow.target {
                flow.track.retarget(frame.now, flow.target, flow.timing);
            }
            let progress = frame.sample(&mut flow.track);
            flow.children.extend(self.world.children(owner));
            for (index, &child) in flow.children.iter().enumerate() {
                let Some(mut slot) = self.layout.allocated_slot(child) else {
                    continue;
                };
                slot.x -= parent.x;
                slot.y -= parent.y;
                let transform = (flow.place)(progress, index, parent.size, slot);
                if self
                    .world
                    .resolve(child, PaintStyle::TRANSFORM)
                    .is_none_or(|current| current.value != transform)
                {
                    self.world
                        .set(child, PaintStyle::TRANSFORM, transform)
                        .unwrap();
                }
            }
            true
        });
    }
}
