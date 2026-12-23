//! Greedy line breaking in logical child order.
pub use syna_layout_common::{Axis, Justify};
use {
    syna_layout::{Constraints, LayoutAlgorithm, Measurement, Rect},
    syna_layout_common::{Run, measure_children},
};

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Wrap {
    pub axis: Axis,
    pub gap: f32,
    pub run_gap: f32,
    /// Position children along each run.
    pub justify: Justify,
    /// Position a child across its run.
    pub align: Justify,
    /// Position all runs within the available cross axis.
    pub run_align: Justify,
}

impl Default for Wrap {
    fn default() -> Self {
        Self {
            axis: Axis::Row,
            gap: 0.,
            run_gap: 0.,
            justify: Justify::Start,
            align: Justify::Start,
            run_align: Justify::Start,
        }
    }
}

impl LayoutAlgorithm for Wrap {
    type Item = ();
    const LOGICAL_HORIZONTAL: bool = true;

    fn valid(&self) -> bool {
        [self.gap, self.run_gap]
            .into_iter()
            .all(|gap| gap.is_finite() && gap >= 0.)
    }

    fn arrange(
        &self,
        constraints: Constraints,
        items: &[()],
        measure: &mut dyn FnMut(usize, Constraints) -> Measurement,
    ) -> (Measurement, Vec<Rect>) {
        let axis = self.axis;
        let limit = axis.main(constraints.max());
        let mut slots = measure_children(constraints, items.len(), measure);
        let mut runs = Vec::new();
        let mut run = Run::default();
        for slot in &slots {
            if run.count > 0 && run.length + self.gap + axis.main(slot.size) > limit {
                runs.push(core::mem::take(&mut run));
            }
            run.push(axis, self.gap, slot.size);
        }
        if run.count > 0 {
            runs.push(run);
        }

        let length = runs.iter().map(|run| run.length).fold(0., f32::max);
        let breadth = runs.iter().map(|run| run.breadth).sum::<f32>()
            + self.run_gap * runs.len().saturating_sub(1) as f32;
        let size = constraints.constrain(axis.size(length, breadth));
        let mut cross = self.run_align.offset((axis.cross(size) - breadth).max(0.));
        let mut remaining = slots.as_mut_slice();
        for run in runs {
            let main = self.justify.offset((axis.main(size) - run.length).max(0.));
            let (children, rest) = remaining.split_at_mut(run.count);
            run.place(children, axis, self.gap, axis.size(main, cross), self.align);
            cross += run.breadth + self.run_gap;
            remaining = rest;
        }
        (
            Measurement {
                size,
                baseline: None,
            },
            slots,
        )
    }
}

impl syna_contracts::ComponentContract for Wrap {
    fn describe() -> syna_contracts::Descriptor {
        syna_contracts::Descriptor::new("wrap")
            .children()
            .optional("gap", 0f32)
            .range("gap", 0.0..=100000.)
            .optional("run_gap", 0f32)
            .range("run_gap", 0.0..=100000.)
            .property("align", syna_contracts::Kind::Text, false)
    }
}
