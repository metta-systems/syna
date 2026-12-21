//! Absolute children use local content coordinates and never enlarge their parent.
use syna_layout::{Constraints, Insets, LayoutAlgorithm, Measurement, Placement, Rect, Size};

#[derive(Default, Clone, Copy, Debug, PartialEq)]
pub struct Absolute {
    pub padding: Insets,
}

/// Distances from content edges. Opposite edges stretch a child to fill the gap.
#[derive(Default, Clone, Copy, Debug, PartialEq)]
pub struct AbsolutePlacement {
    pub left: Option<f32>,
    pub top: Option<f32>,
    pub right: Option<f32>,
    pub bottom: Option<f32>,
    pub width: Option<f32>,
    pub height: Option<f32>,
}

impl Placement for AbsolutePlacement {
    fn valid(&self) -> bool {
        [self.left, self.right, self.top, self.bottom]
            .into_iter()
            .flatten()
            .all(f32::is_finite)
            && [self.width, self.height]
                .into_iter()
                .flatten()
                .all(|length| length.is_finite() && length >= 0.)
    }
}

fn length(span: f32, start: Option<f32>, end: Option<f32>, size: Option<f32>) -> Option<f32> {
    if let (Some(start), Some(end)) = (start, end) {
        Some((span - start - end).max(0.))
    } else {
        size
    }
}

impl LayoutAlgorithm for Absolute {
    type Item = AbsolutePlacement;

    fn padding(&self) -> Insets {
        self.padding
    }

    fn arrange(
        &self,
        constraints: Constraints,
        items: &[Self::Item],
        measure: &mut dyn FnMut(usize, Constraints) -> Measurement,
    ) -> (Measurement, Vec<Rect>) {
        let bounds = constraints.deflate(self.padding);
        let mut inner = bounds.max();
        if inner.width.is_infinite() {
            inner.width = bounds.min().width;
        }
        if inner.height.is_infinite() {
            inner.height = bounds.min().height;
        }
        let slots = items
            .iter()
            .enumerate()
            .map(|(index, item)| {
                let width = length(inner.width, item.left, item.right, item.width);
                let height = length(inner.height, item.top, item.bottom, item.height);
                let natural = if width.is_none() || height.is_none() {
                    let child = Constraints::new(
                        Size {
                            width: width.unwrap_or(0.),
                            height: height.unwrap_or(0.),
                        },
                        Size {
                            width: width.unwrap_or(bounds.max().width),
                            height: height.unwrap_or(bounds.max().height),
                        },
                    );
                    measure(index, child).size
                } else {
                    Size::default()
                };
                let width = width.unwrap_or(natural.width);
                let height = height.unwrap_or(natural.height);
                let x = item
                    .left
                    .unwrap_or_else(|| item.right.map_or(0., |right| inner.width - right - width));
                let y = item.top.unwrap_or_else(|| {
                    item.bottom
                        .map_or(0., |bottom| inner.height - bottom - height)
                });
                Rect {
                    x: x + self.padding.left,
                    y: y + self.padding.top,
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

impl syna_contracts::ComponentContract for Absolute {
    fn describe() -> syna_contracts::Descriptor {
        syna_contracts::Descriptor::new("absolute")
            .children()
            .attached::<f32>("absolute.left")
            .attached::<f32>("absolute.right")
            .attached::<f32>("absolute.bottom")
            .attached::<f32>("absolute.top")
            .attached::<f32>("absolute.width")
            .attached::<f32>("absolute.height")
    }
}
