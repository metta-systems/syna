//! Geometry, measurement and arrangement independent of the UI world.
mod flex;
pub use flex::*;

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Size {
    pub width: f32,
    pub height: f32,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Rect {
    pub x: f32,
    pub y: f32,
    pub size: Size,
}

impl Rect {
    pub fn clipped_to(self, other: Self) -> Self {
        let x = self.x.max(other.x);
        let y = self.y.max(other.y);
        let width = (self.x + self.size.width).min(other.x + other.size.width) - x;
        let height = (self.y + self.size.height).min(other.y + other.size.height) - y;
        Self {
            x,
            y,
            size: Size {
                width: width.max(0.0),
                height: height.max(0.0),
            },
        }
    }

    pub fn intersect(self, other: Self) -> Option<Self> {
        let clipped = self.clipped_to(other);
        (clipped.size.width > 0.0 && clipped.size.height > 0.0).then_some(clipped)
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Constraints {
    min: Size,
    max: Size,
}

impl Constraints {
    pub fn new(min: Size, max: Size) -> Self {
        assert!(
            min.width >= 0.0
                && min.height >= 0.0
                && min.width <= max.width
                && min.height <= max.height
        );
        Self { min, max }
    }

    pub fn constrain(self, size: Size) -> Size {
        Size {
            width: size.width.clamp(self.min.width, self.max.width),
            height: size.height.clamp(self.min.height, self.max.height),
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Measurement {
    pub size: Size,
    pub baseline: Option<f32>,
}

/// A new revision invalidates every constraint variant measured for this node.
#[derive(Default)]
pub struct MeasureCache {
    revision: u64,
    entries: Vec<(Constraints, Measurement)>,
}

impl MeasureCache {
    pub fn measure(
        &mut self,
        constraints: Constraints,
        revision: u64,
        compute: impl FnOnce() -> Measurement,
    ) -> Measurement {
        if self.revision != revision {
            self.entries.clear();
            self.revision = revision;
        }
        if let Some((_, result)) = self.entries.iter().find(|(key, _)| *key == constraints) {
            return *result;
        }
        let mut result = compute();
        result.size = constraints.constrain(result.size);
        // Bound memory during continuous window resizing.
        if self.entries.len() == 2 {
            self.entries.remove(0);
        }
        self.entries.push((constraints, result));
        result
    }
}

/// Allocate a horizontal slot, leaving any unused width for later siblings.
pub fn take_column(remaining: &mut Rect, width: f32) -> Rect {
    let width = width.clamp(0.0, remaining.size.width);
    let mut slot = *remaining;
    slot.size.width = width;
    remaining.x += width;
    remaining.size.width -= width;
    slot
}

/// Fixed-height rows intersecting the half-open viewport.
pub fn visible_rows(
    count: usize,
    row_height: f32,
    offset: f32,
    height: f32,
) -> core::ops::Range<usize> {
    assert!(row_height.is_finite() && row_height > 0.0 && offset >= 0.0 && height >= 0.0);
    let start = ((offset / row_height).floor() as usize).min(count);
    let end = if height == 0.0 {
        start
    } else {
        (((offset + height) / row_height).ceil() as usize).min(count)
    };
    start..end
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn measure_reuses_distinct_constraints_until_revision_changes() {
        let mut cache = MeasureCache::default();
        let loose = Constraints::new(
            Size::default(),
            Size {
                width: 100.0,
                height: 60.0,
            },
        );
        let tight = Constraints::new(
            Size {
                width: 8.0,
                height: 12.0,
            },
            Size {
                width: 20.0,
                height: 40.0,
            },
        );
        let measure = || Measurement {
            size: Size {
                width: 50.0,
                height: 10.0,
            },
            baseline: Some(8.0),
        };
        assert_eq!(cache.measure(loose, 0, measure), measure());
        assert_eq!(
            cache.measure(tight, 0, measure).size,
            Size {
                width: 20.0,
                height: 12.0
            }
        );
        assert_eq!(cache.measure(loose, 0, || panic!()), measure());
        assert_eq!(
            cache.measure(loose, 1, Measurement::default),
            Measurement::default()
        );
    }
}
