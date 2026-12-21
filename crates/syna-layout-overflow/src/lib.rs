//! Keep actions together in one row or stack the entire group.
pub use syna_layout_common::Justify;
use {
    syna_layout::{Constraints, LayoutAlgorithm, Measurement, Rect},
    syna_layout_common::{Axis, Run, measure_children},
};

#[derive(Default, Clone, Copy, Debug, PartialEq)]
pub struct OverflowBar {
    pub gap: f32,
    pub overflow_gap: f32,
    pub justify: Justify,
    pub overflow_align: Justify,
}

impl LayoutAlgorithm for OverflowBar {
    type Item = ();
    const LOGICAL_HORIZONTAL: bool = true;

    fn valid(&self) -> bool {
        [self.gap, self.overflow_gap]
            .into_iter()
            .all(|gap| gap.is_finite() && gap >= 0.)
    }

    fn arrange(
        &self,
        constraints: Constraints,
        items: &[()],
        measure: &mut dyn FnMut(usize, Constraints) -> Measurement,
    ) -> (Measurement, Vec<Rect>) {
        let mut slots = measure_children(constraints, items.len(), measure);
        let group = |axis, gap| {
            let mut run = Run::default();
            for slot in &slots {
                run.push(axis, gap, slot.size);
            }
            run
        };
        let row = group(Axis::Row, self.gap);
        let (axis, mut run, gap, align) = if row.length > constraints.max().width {
            (
                Axis::Column,
                group(Axis::Column, self.overflow_gap),
                self.overflow_gap,
                self.overflow_align,
            )
        } else {
            (Axis::Row, row, self.gap, Justify::Center)
        };
        let size = constraints.constrain(axis.size(run.length, run.breadth));
        run.breadth = axis.cross(size);
        let main = if axis == Axis::Row {
            self.justify.offset(size.width - run.length)
        } else {
            0.
        };
        run.place(&mut slots, axis, gap, axis.size(main, 0.), align);
        (
            Measurement {
                size,
                baseline: None,
            },
            slots,
        )
    }
}
