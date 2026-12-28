use {alloc::vec::Vec, core::ops::Range, core_maths::CoreFloat};

/// Snap coordinates are independent of animated paint widths. The drag
/// distance between two centers never changes under the pointer.
#[derive(Clone, Debug, PartialEq)]
pub struct Carousel {
    length: f32,
    gap: f32,
    items: Items,
}

#[derive(Clone, Debug, PartialEq)]
enum Items {
    Variable {
        widths: Vec<f32>,
        centers: Vec<f64>,
    },
    Weighted {
        count: usize,
        center: f32,
        neighbor: f32,
    },
}

impl Carousel {
    pub fn variable(length: f32, gap: f32, widths: Vec<f32>) -> Self {
        assert!(length.is_finite() && length >= 0. && gap.is_finite() && gap >= 0.);
        let mut centers = alloc::vec![0.; widths.len()];
        for (index, &width) in widths.iter().enumerate() {
            assert!(width > 0. && width.is_finite());
            if index > 0 {
                centers[index] = centers[index - 1]
                    + f64::from(gap)
                    + (f64::from(widths[index - 1]) + f64::from(width)) / 2.;
            }
        }
        Self {
            length,
            gap,
            items: Items::Variable { widths, centers },
        }
    }

    /// Symmetric weights [side, center, side]. At a snap point the adjacent
    /// tiles occupy the margins. Only the two exchanging focus change width.
    pub fn weighted(length: f32, gap: f32, count: usize, side: f32, center: f32) -> Self {
        assert!(length.is_finite() && length >= 0. && gap.is_finite() && gap >= 0.);
        assert!(side > 0. && center >= side && center.is_finite());
        let available = (length - 2. * gap).max(0.);
        let neighbor = available / (2. + center / side);
        Self {
            length,
            gap,
            items: Items::Weighted {
                count,
                center: available - 2. * neighbor,
                neighbor,
            },
        }
    }

    pub fn count(&self) -> usize {
        match &self.items {
            Items::Variable { widths, .. } => widths.len(),
            Items::Weighted { count, .. } => *count,
        }
    }

    pub fn stop(&self, index: usize) -> f64 {
        let index = index.min(self.count().saturating_sub(1));
        match &self.items {
            Items::Variable { centers, .. } => centers.get(index).copied().unwrap_or_default(),
            Items::Weighted { center, .. } => {
                index as f64 * f64::from((*center + self.gap).max(1.))
            }
        }
    }

    pub fn nearest(&self, offset: f64) -> usize {
        match &self.items {
            Items::Weighted { .. } => (CoreFloat::round(offset / self.stop(1).max(1.)) as usize)
                .min(self.count().saturating_sub(1)),
            Items::Variable { centers, .. } => {
                let next = centers.partition_point(|&center| center < offset);
                if next == 0
                    || (next < centers.len() && centers[next] - offset < offset - centers[next - 1])
                {
                    next
                } else {
                    next - 1
                }
            }
        }
    }

    pub fn visible(&self, offset: f64) -> Range<usize> {
        if self.length == 0. {
            return 0..0;
        }
        match &self.items {
            Items::Weighted { .. } => {
                let leading = CoreFloat::floor(offset / self.stop(1).max(1.)) as usize;
                leading.saturating_sub(1)..leading.saturating_add(3).min(self.count())
            }
            Items::Variable { centers, .. } => {
                let half = f64::from(self.length) / 2.;
                centers
                    .partition_point(|&center| center < offset - half)
                    .saturating_sub(1)
                    ..(centers.partition_point(|&center| center <= offset + half) + 1)
                        .min(centers.len())
            }
        }
    }

    pub fn tile(&self, offset: f64, index: usize) -> (f32, f32) {
        match &self.items {
            Items::Variable { widths, centers } => (
                (centers[index] - offset) as f32 + (self.length - widths[index]) / 2.,
                widths[index],
            ),
            Items::Weighted {
                center, neighbor, ..
            } => {
                let phase = offset / self.stop(1).max(1.);
                let leading = CoreFloat::floor(phase) as usize;
                let fraction = CoreFloat::fract(phase) as f32;
                let stride = neighbor + self.gap;
                let start = stride * (1. - fraction);
                let width = center + (neighbor - center) * fraction;
                if index <= leading {
                    (
                        start - (leading - index) as f32 * stride,
                        if index == leading { width } else { *neighbor },
                    )
                } else {
                    let next = center + neighbor - width;
                    let origin = start + width + self.gap;
                    if index == leading + 1 {
                        (origin, next)
                    } else {
                        (
                            origin + next + self.gap + (index - leading - 2) as f32 * stride,
                            *neighbor,
                        )
                    }
                }
            }
        }
    }
}
