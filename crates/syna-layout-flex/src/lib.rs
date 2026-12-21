pub use syna_layout::{Align, Insets};
use syna_layout::{Constraints, Intrinsic, LayoutAlgorithm, Measurement, Placement, Rect, Size};

#[derive(Default, Clone, Copy, Debug, PartialEq, Eq)]
pub enum Axis {
    Row,
    #[default]
    Column,
}

#[derive(Default, Clone, Copy, Debug, PartialEq, Eq)]
pub enum Justify {
    #[default]
    Start,
    Center,
    End,
}

#[derive(Default, Clone, Copy, Debug, PartialEq)]
pub struct Flex {
    pub axis: Axis,
    pub padding: Insets,
    pub gap: f32,
    pub align: Align,
    pub justify: Justify,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FlexItem {
    /// None uses the child's measured main-axis size.
    pub basis: Option<f32>,
    pub min: Size,
    pub max: Size,
    pub grow: f32,
    pub shrink: f32,
}

impl Default for FlexItem {
    fn default() -> Self {
        Self {
            basis: None,
            min: Size::default(),
            max: Size {
                width: f32::INFINITY,
                height: f32::INFINITY,
            },
            grow: 0.,
            shrink: 1.,
        }
    }
}

impl FlexItem {
    pub fn fixed(length: f32) -> Self {
        Self {
            basis: Some(length),
            shrink: 0.,
            ..Default::default()
        }
    }

    pub fn weighted(weight: f32) -> Self {
        Self {
            basis: Some(0.),
            grow: weight,
            ..Default::default()
        }
    }

    pub fn valid(&self) -> bool {
        [
            self.min.width,
            self.min.height,
            self.grow,
            self.shrink,
            self.basis.unwrap_or(0.),
        ]
        .into_iter()
        .all(|value| value.is_finite() && value >= 0.)
            && self.max.width >= self.min.width
            && self.max.height >= self.min.height
    }
}

impl Axis {
    fn main(self, size: Size) -> f32 {
        match self {
            Self::Row => size.width,
            Self::Column => size.height,
        }
    }

    fn cross(self, size: Size) -> f32 {
        match self {
            Self::Column => size.width,
            Self::Row => size.height,
        }
    }

    fn size(self, main: f32, cross: f32) -> Size {
        match self {
            Self::Row => Size {
                width: main,
                height: cross,
            },
            Self::Column => Size {
                width: cross,
                height: main,
            },
        }
    }
}

impl Flex {
    pub fn valid(&self) -> bool {
        let padding = self.padding;
        [
            padding.left,
            padding.top,
            padding.right,
            padding.bottom,
            self.gap,
        ]
        .into_iter()
        .all(|value| value.is_finite() && value >= 0.)
    }

    /// Probe natural main-axis extent, then measure at the allocated length.
    /// Loose probes shrink-wrap. Stretch fixes the cross axis when the
    /// parent has allocated it, so a natural-size button can still wrap.
    pub fn solve(
        &self,
        constraints: Constraints,
        items: &[FlexItem],
        mut measure: impl FnMut(usize, Constraints) -> Measurement,
    ) -> (Measurement, Vec<Rect>) {
        let axis = self.axis;
        let padding = self.padding;
        let inner = constraints.deflate(padding);
        let gaps = self.gap * items.len().saturating_sub(1) as f32;
        let limit = (axis.main(inner.max()) - gaps).max(0.);
        let minimum = (axis.main(inner.min()) - gaps).max(0.);
        let cross_limit = axis.cross(inner.max());
        let stretch = self.align == Align::Stretch && axis.cross(inner.min()) == cross_limit;
        let child_bounds = |item: &FlexItem, length: Option<f32>| {
            let cross_max = cross_limit.clamp(axis.cross(item.min), axis.cross(item.max));
            let cross_min = if stretch {
                cross_max
            } else {
                axis.cross(item.min)
            };
            Constraints::new(
                axis.size(length.unwrap_or(axis.main(item.min)), cross_min),
                axis.size(length.unwrap_or(axis.main(item.max)), cross_max),
            )
        };
        let mut metrics = Vec::with_capacity(items.len());
        let mut lengths = Vec::with_capacity(items.len());
        for (index, item) in items.iter().enumerate() {
            // A weighted zero basis needs a natural size until the main axis is allocated.
            let explicit = item
                .basis
                .filter(|&value| minimum == limit || item.grow == 0. || value != 0.);
            let natural = if explicit.is_none() {
                measure(index, child_bounds(item, None))
            } else {
                Measurement::default()
            };
            let basis = explicit.unwrap_or(axis.main(natural.size));
            lengths.push(basis.clamp(axis.main(item.min), axis.main(item.max)));
            metrics.push(natural);
        }
        let natural_main = lengths.iter().sum::<f32>();
        let space = natural_main.clamp(minimum, limit);
        if space != natural_main {
            distribute(axis, space, items, &mut lengths);
        }
        let mut cross = 0f32;
        let mut ascent = 0f32;
        let mut descent = 0f32;
        for (index, item) in items.iter().enumerate() {
            if axis == Axis::Row
                || item.basis.is_some()
                || metrics[index].size.height != lengths[index]
            {
                metrics[index] = measure(index, child_bounds(item, Some(lengths[index])));
            }
            let metric = metrics[index];
            let extent = axis
                .cross(metric.size)
                .clamp(axis.cross(item.min), axis.cross(item.max));
            cross = cross.max(extent);
            if axis == Axis::Row && self.align == Align::Baseline {
                let baseline = metric.baseline.unwrap_or(extent).min(extent);
                ascent = ascent.max(baseline);
                descent = descent.max(extent - baseline);
            }
        }
        cross = cross.max(ascent + descent);
        let span = cross.clamp(axis.cross(inner.min()), cross_limit);
        let natural = constraints.constrain(padding.outer(axis.size(space + gaps, span)));
        let extra = (space - lengths.iter().sum::<f32>()).max(0.);
        let mut cursor = match self.justify {
            Justify::Start => 0.,
            Justify::Center => extra / 2.,
            Justify::End => extra,
        };
        let mut slots = Vec::with_capacity(items.len());
        for (index, item) in items.iter().enumerate() {
            let metric = metrics[index];
            let extent = if self.align == Align::Stretch {
                span
            } else {
                axis.cross(metric.size).min(span)
            }
            .clamp(axis.cross(item.min), axis.cross(item.max));
            let spare = (span - extent).max(0.);
            let offset = match self.align {
                Align::Center => spare / 2.,
                Align::End => spare,
                Align::Baseline if axis == Axis::Row => {
                    ascent - metric.baseline.unwrap_or(extent).min(extent)
                }
                _ => 0.,
            };
            let origin = axis.size(cursor, offset);
            slots.push(Rect {
                x: padding.left + origin.width,
                y: padding.top + origin.height,
                size: axis.size(lengths[index], extent),
            });
            cursor += lengths[index] + self.gap;
        }
        let baseline = if self.align == Align::Baseline && axis == Axis::Row && !items.is_empty() {
            Some(padding.top + ascent)
        } else {
            slots
                .iter()
                .zip(metrics)
                .find_map(|(slot, metric)| metric.baseline.map(|baseline| slot.y + baseline))
        };
        (
            Measurement {
                size: natural,
                baseline,
            },
            slots,
        )
    }
}

fn distribute(axis: Axis, space: f32, items: &[FlexItem], lengths: &mut [f32]) {
    let grow = lengths.iter().sum::<f32>() < space;
    let weight = |item: &FlexItem, length: f32| {
        if grow && length < axis.main(item.max) {
            item.grow
        } else if !grow && length > axis.main(item.min) {
            item.shrink
        } else {
            0.
        }
    };
    // Each additional pass freezes at least one child at a limit.
    loop {
        let remaining = space - lengths.iter().sum::<f32>();
        if remaining == 0. || (remaining > 0.) != grow {
            break;
        }
        let total: f32 = items
            .iter()
            .zip(lengths.iter())
            .map(|(item, &length)| weight(item, length))
            .sum();
        if total == 0. {
            break;
        }
        let mut clamped = false;
        for (item, length) in items.iter().zip(lengths.iter_mut()) {
            let proposed = *length + remaining * (weight(item, *length) / total);
            *length = proposed.clamp(axis.main(item.min), axis.main(item.max));
            clamped |= *length != proposed;
        }
        if !clamped {
            break;
        }
    }
}

impl Flex {
    /// Invert weighted distribution to find the smallest span where every
    /// child fits. Summing minima alone fails for unequal labels in equal slots.
    pub fn intrinsic(&self, children: &[(FlexItem, Intrinsic)]) -> Intrinsic {
        let axis = self.axis;
        let mut items = Vec::with_capacity(children.len());
        let mut adjustment = f32::NEG_INFINITY;
        for &(mut item, child) in children {
            let lower = axis.main(item.min);
            let upper = axis.main(item.max);
            let basis = item
                .basis
                .unwrap_or(axis.main(child.preferred.size))
                .clamp(lower, upper);
            let needed = axis.main(child.minimum.size).clamp(lower, upper);
            if needed > basis && item.grow > 0. {
                adjustment = adjustment.max((needed - basis) / item.grow);
            } else if needed > lower && item.shrink > 0. {
                // A non-growing child already below its content size cannot
                // absorb a further deficit without clipping more content.
                adjustment = adjustment.max((needed.min(basis) - basis) / item.shrink);
            }
            item.basis = Some(basis);
            items.push(item);
        }
        let unbounded = Constraints::default();
        let mut preferred = self
            .solve(unbounded, &items, |index, _| children[index].1.preferred)
            .0;
        for item in &mut items {
            let weight = if adjustment > 0. {
                item.grow
            } else {
                item.shrink
            };
            let basis = item.basis.unwrap();
            if weight > 0. {
                item.basis = Some(
                    (basis + adjustment * weight).clamp(axis.main(item.min), axis.main(item.max)),
                );
            }
            item.grow = 0.;
        }
        let minimum = self
            .solve(unbounded, &items, |index, _| children[index].1.minimum)
            .0;
        preferred.size.width = preferred.size.width.max(minimum.size.width);
        preferred.size.height = preferred.size.height.max(minimum.size.height);
        Intrinsic { minimum, preferred }
    }
}

impl Placement for FlexItem {
    fn valid(&self) -> bool {
        FlexItem::valid(self)
    }
}

impl LayoutAlgorithm for Flex {
    const LOGICAL_HORIZONTAL: bool = true;
    type Item = FlexItem;

    fn padding(&self) -> Insets {
        self.padding
    }

    fn valid(&self) -> bool {
        Flex::valid(self)
    }

    fn arrange(
        &self,
        constraints: Constraints,
        items: &[FlexItem],
        measure: &mut dyn FnMut(usize, Constraints) -> Measurement,
    ) -> (Measurement, Vec<Rect>) {
        self.solve(constraints, items, measure)
    }

    fn intrinsic(&self, items: &[FlexItem], children: &[Intrinsic]) -> Intrinsic {
        self.intrinsic(
            &items
                .iter()
                .copied()
                .zip(children.iter().copied())
                .collect::<Vec<_>>(),
        )
    }
}

impl syna_contracts::ComponentContract for Flex {
    fn describe() -> syna_contracts::Descriptor {
        syna_contracts::Descriptor::new("column")
            .children()
            .optional("center", false)
            .optional("left", 0f32)
            .range("left", 0.0..=100000.)
            .optional("right", 0f32)
            .range("right", 0.0..=100000.)
            .optional("top", 0f32)
            .range("top", 0.0..=100000.)
            .optional("bottom", 0f32)
            .range("bottom", 0.0..=100000.)
            .optional("gap", 0f32)
            .range("gap", 0.0..=100000.)
    }
}
