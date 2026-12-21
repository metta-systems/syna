//! Constraint policies for a single child. Extra children share the same slot.
use syna_layout::{Constraints, LayoutAlgorithm, Measurement, Rect, Size};

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct AspectRatio(pub f32);

impl AspectRatio {
    /// Largest available rectangle. With two unbounded axes start at the
    /// child's preferred width, or its height if the width is zero.
    pub fn resolve(self, bounds: Constraints, natural: Size) -> Size {
        let max = bounds.max();
        let min = bounds.min();
        let upper = max.width.min(max.height * self.0);
        // Preserve the constraining dimension exactly when no ratio can fit.
        if max.width < min.height * self.0 {
            return Size {
                width: max.width,
                height: min.height,
            };
        }
        if max.height * self.0 < min.width {
            return Size {
                width: min.width,
                height: max.height,
            };
        }
        let lower = min.width.max(min.height * self.0);
        let width = if upper.is_finite() {
            upper
        } else if natural.width > 0. {
            natural.width
        } else {
            natural.height * self.0
        };
        let width = width.max(lower).min(f32::MAX);
        bounds.constrain(Size {
            width,
            height: (width / self.0).min(f32::MAX),
        })
    }
}

impl LayoutAlgorithm for AspectRatio {
    type Item = ();

    fn valid(&self) -> bool {
        self.0.is_finite() && self.0 > 0.
    }

    fn arrange(
        &self,
        bounds: Constraints,
        items: &[()],
        measure: &mut dyn FnMut(usize, Constraints) -> Measurement,
    ) -> (Measurement, Vec<Rect>) {
        let natural =
            if !bounds.has_bounded_width() && !bounds.has_bounded_height() && !items.is_empty() {
                measure(0, Constraints::default()).size
            } else {
                Size::default()
            };
        let size = self.resolve(bounds, natural);
        let baseline = (!items.is_empty())
            .then(|| measure(0, Constraints::tight(size)).baseline)
            .flatten();
        (
            Measurement { size, baseline },
            vec![
                Rect {
                    size,
                    ..Default::default()
                };
                items.len()
            ],
        )
    }
}

#[derive(Default, Clone, Copy, Debug, PartialEq)]
pub struct FractionallySizedBox {
    pub width: Option<f32>,
    pub height: Option<f32>,
}

impl FractionallySizedBox {
    /// Unbounded axes have no finite reference length, so leave them loose.
    pub fn child_bounds(self, bounds: Constraints) -> Constraints {
        let mut min = bounds.min();
        let mut max = bounds.max();
        if let Some(factor) = self.width
            && max.width.is_finite()
        {
            max.width = (max.width * factor).min(f32::MAX);
            min.width = max.width;
        }
        if let Some(factor) = self.height
            && max.height.is_finite()
        {
            max.height = (max.height * factor).min(f32::MAX);
            min.height = max.height;
        }
        Constraints::new(min, max)
    }
}

impl LayoutAlgorithm for FractionallySizedBox {
    type Item = ();

    fn valid(&self) -> bool {
        [self.width, self.height]
            .into_iter()
            .flatten()
            .all(|factor| factor >= 0. && factor.is_finite())
    }

    fn arrange(
        &self,
        bounds: Constraints,
        items: &[()],
        measure: &mut dyn FnMut(usize, Constraints) -> Measurement,
    ) -> (Measurement, Vec<Rect>) {
        let child = self.child_bounds(bounds);
        let metric = if items.is_empty() {
            Measurement::default()
        } else {
            measure(0, child)
        };
        let content = child.constrain(metric.size);
        let size = bounds.constrain(content);
        let slot = Rect {
            x: (size.width - content.width) * 0.5,
            y: (size.height - content.height) * 0.5,
            size: content,
        };
        (
            Measurement {
                size,
                baseline: metric.baseline.map(|baseline| baseline + slot.y),
            },
            vec![slot; items.len()],
        )
    }
}
