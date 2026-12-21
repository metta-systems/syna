//! Overlapping children in logical sibling order.
use syna_layout::{
    Align, Constraints, Insets, LayoutAlgorithm, Measurement, Placement, Rect, Size,
};

#[derive(Default, Clone, Copy, Debug, PartialEq)]
pub struct Stack {
    pub padding: Insets,
}

#[derive(Default, Clone, Copy, Debug, PartialEq)]
pub struct StackPlacement {
    pub horizontal: Align,
    pub vertical: Align,
}

impl Placement for StackPlacement {
    fn valid(&self) -> bool {
        self.horizontal != Align::Baseline && self.vertical != Align::Baseline
    }
}

fn align(mode: Align, span: f32, natural: f32) -> (f32, f32) {
    let length = natural.min(span);
    match mode {
        Align::Stretch => (0., span),
        Align::Center => ((span - length) / 2., length),
        Align::End => (span - length, length),
        _ => (0., length),
    }
}

impl LayoutAlgorithm for Stack {
    const LOGICAL_HORIZONTAL: bool = true;
    type Item = StackPlacement;

    fn padding(&self) -> Insets {
        self.padding
    }

    fn arrange(
        &self,
        constraints: Constraints,
        items: &[StackPlacement],
        measure: &mut dyn FnMut(usize, Constraints) -> Measurement,
    ) -> (Measurement, Vec<Rect>) {
        let bounds = constraints.deflate(self.padding);
        let mut inner = bounds.max();
        let metrics: Vec<_> = items
            .iter()
            .enumerate()
            .map(|(index, item)| {
                if inner.width.is_finite()
                    && inner.height.is_finite()
                    && item.horizontal == Align::Stretch
                    && item.vertical == Align::Stretch
                {
                    inner
                } else {
                    let child = bounds.loosen().tighten(
                        (item.horizontal == Align::Stretch && bounds.has_bounded_width())
                            .then_some(inner.width),
                        (item.vertical == Align::Stretch && bounds.has_bounded_height())
                            .then_some(inner.height),
                    );
                    measure(index, child).size
                }
            })
            .collect();
        if inner.width.is_infinite() {
            inner.width = metrics.iter().map(|size| size.width).fold(0., f32::max);
        }
        if inner.height.is_infinite() {
            inner.height = metrics.iter().map(|size| size.height).fold(0., f32::max);
        }
        inner = bounds.constrain(inner);
        let slots = items
            .iter()
            .zip(metrics)
            .map(|(item, size)| {
                let (left, width) = align(item.horizontal, inner.width, size.width);
                let (top, height) = align(item.vertical, inner.height, size.height);
                Rect {
                    x: left + self.padding.left,
                    y: top + self.padding.top,
                    size: Size { width, height },
                }
            })
            .collect();
        (
            Measurement {
                size: constraints.constrain(self.padding.outer(inner)),
                baseline: None,
            },
            slots,
        )
    }
}

impl syna_contracts::ComponentContract for Stack {
    fn describe() -> syna_contracts::Descriptor {
        syna_contracts::Descriptor::new("stack").children()
    }
}
