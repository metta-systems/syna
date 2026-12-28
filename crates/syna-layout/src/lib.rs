//! Geometry, measurement and arrangement independent of the UI world.
#![no_std]
extern crate alloc;

use alloc::vec::Vec;

/// Independent invalidation clocks for one allocated slot. Consumers compare
/// only the dimensions their measurement depends on.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ViewportRevisions {
    pub width: u64,
    pub height: u64,
}

impl ViewportRevisions {
    pub fn update(&mut self, previous: Size, next: Size) {
        if previous.width != next.width {
            self.width += 1;
        }
        if previous.height != next.height {
            self.height += 1;
        }
    }
}

/// Client-area measurements in logical pixels. Infinity means an unrestricted axis.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct WindowSize {
    pub minimum: Size,
    pub preferred: Size,
    pub maximum: Size,
}

impl WindowSize {
    pub fn with_preferred(mut self, size: Size) -> Self {
        self.preferred = crate::Constraints::new(self.minimum, self.maximum).constrain(size);
        self
    }
}

/// Intrinsic measurements of a subtree, independent of its assigned slot.
#[derive(Clone, Copy, Debug)]
pub struct Intrinsic {
    pub minimum: Measurement,
    pub preferred: Measurement,
}

impl Intrinsic {
    pub fn leaf(metric: Measurement) -> Self {
        Self {
            minimum: metric,
            preferred: metric,
        }
    }

    pub fn window_size(self, limits: Constraints) -> WindowSize {
        WindowSize {
            minimum: limits.constrain(self.minimum.size),
            preferred: self.preferred.size,
            maximum: limits.max,
        }
        .with_preferred(self.preferred.size)
    }
}

#[derive(Default, Clone, Copy, Debug, PartialEq, Eq)]
pub enum Align {
    Start,
    Center,
    End,
    #[default]
    Stretch,
    Baseline,
}

#[derive(Default, Clone, Copy, Debug, PartialEq)]
pub struct Insets {
    pub left: f32,
    pub top: f32,
    pub right: f32,
    pub bottom: f32,
}

impl Insets {
    pub fn all(value: f32) -> Self {
        Self {
            left: value,
            top: value,
            right: value,
            bottom: value,
        }
    }
}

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
    /// Apply a local transform about this box, then translate in parent space.
    pub fn placement(self, local: syna_paint::Affine, translation: [f32; 2]) -> syna_paint::Affine {
        use syna_paint::Affine;
        let shift = Affine::translate((translation[0] as f64, translation[1] as f64));
        if local == Affine::IDENTITY {
            return shift;
        }
        let origin = Affine::translate((self.x as f64, self.y as f64));
        shift * origin * local * Affine::translate((-(self.x as f64), -(self.y as f64)))
    }

    pub fn transformed(self, matrix: syna_paint::Affine) -> Self {
        if matrix.as_coeffs()[..4] == [1., 0., 0., 1.] {
            let offset = matrix.translation();
            return Self {
                x: self.x + offset.x as f32,
                y: self.y + offset.y as f32,
                ..self
            };
        }
        let rect = matrix.transform_rect_bbox(self.outline());
        Self {
            x: rect.x0 as f32,
            y: rect.y0 as f32,
            size: Size {
                width: rect.width() as f32,
                height: rect.height() as f32,
            },
        }
    }

    pub fn outline(self) -> syna_paint::Rect {
        syna_paint::Rect::new(
            self.x.into(),
            self.y.into(),
            self.x as f64 + self.size.width as f64,
            self.y as f64 + self.size.height as f64,
        )
    }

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
        let bounds = Self { min, max };
        assert!(bounds.valid(), "invalid layout constraints: {bounds:?}");
        bounds
    }

    pub fn tight(size: Size) -> Self {
        Self::new(size, size)
    }

    pub fn loose(max: Size) -> Self {
        Self::new(Size::default(), max)
    }

    pub fn min(self) -> Size {
        self.min
    }

    pub fn max(self) -> Size {
        self.max
    }

    pub fn has_bounded_width(self) -> bool {
        self.max.width.is_finite()
    }

    pub fn has_bounded_height(self) -> bool {
        self.max.height.is_finite()
    }

    pub fn is_tight(self) -> bool {
        self.min == self.max
    }

    /// Fix the supplied axes within their original limits.
    pub fn tighten(self, width: Option<f32>, height: Option<f32>) -> Self {
        let mut result = self;
        if let Some(width) = width {
            let width = width.clamp(self.min.width, self.max.width);
            result.min.width = width;
            result.max.width = width;
        }
        if let Some(height) = height {
            let height = height.clamp(self.min.height, self.max.height);
            result.min.height = height;
            result.max.height = height;
        }
        assert!(result.valid());
        result
    }

    pub fn loosen(self) -> Self {
        Self::loose(self.max)
    }

    pub fn deflate(self, padding: Insets) -> Self {
        assert!(padding.valid());
        Self::new(padding.inner(self.min), padding.inner(self.max))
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
    let start = (libm::floorf(offset / row_height) as usize).min(count);
    let end = if height == 0.0 {
        start
    } else {
        (libm::ceilf((offset + height) / row_height) as usize).min(count)
    };
    start..end
}

impl Default for Constraints {
    fn default() -> Self {
        Self::new(
            Size::default(),
            Size {
                width: f32::INFINITY,
                height: f32::INFINITY,
            },
        )
    }
}

impl Constraints {
    pub fn valid(&self) -> bool {
        self.min.width.is_finite()
            && self.min.height.is_finite()
            && self.min.width >= 0.
            && self.min.height >= 0.
            && self.max.width >= self.min.width
            && self.max.height >= self.min.height
    }
}

impl Insets {
    pub fn valid(&self) -> bool {
        [self.top, self.bottom, self.left, self.right]
            .into_iter()
            .all(|value| value.is_finite() && value >= 0.)
    }

    pub fn inner(self, size: Size) -> Size {
        Size {
            width: (size.width - self.left - self.right).max(0.),
            height: (size.height - self.top - self.bottom).max(0.),
        }
    }

    pub fn outer(self, size: Size) -> Size {
        // A padded natural size must still fit its child after deflation.
        fn padded(length: f32, start: f32, end: f32) -> f32 {
            let outer = length + start + end;
            if outer - start - end < length {
                outer.next_up()
            } else {
                outer
            }
        }
        Size {
            width: padded(size.width, self.left, self.right),
            height: padded(size.height, self.top, self.bottom),
        }
    }
}

/// An algorithm's own non-inherited metadata on each direct child.
pub trait Placement: Clone + Default + PartialEq + 'static {
    fn valid(&self) -> bool {
        true
    }
}

/// The argument is the available extent on the *other* axis.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum IntrinsicQuery {
    MinWidth(f32),
    MaxWidth(f32),
    MinHeight(f32),
    MaxHeight(f32),
}

impl IntrinsicQuery {
    pub fn constraints(self) -> Constraints {
        let mut max = Constraints::default().max();
        match self {
            Self::MinWidth(height) | Self::MaxWidth(height) => max.height = height,
            Self::MinHeight(width) | Self::MaxHeight(width) => max.width = width,
        }
        // The opposite axis is an allocation. A weighted row must divide
        // this exact width before asking how tall its wrapped labels are.
        Constraints::loose(max).tighten(
            max.width.is_finite().then_some(max.width),
            max.height.is_finite().then_some(max.height),
        )
    }

    pub fn extent(self, size: Size) -> f32 {
        match self {
            Self::MinWidth(_) | Self::MaxWidth(_) => size.width,
            Self::MinHeight(_) | Self::MaxHeight(_) => size.height,
        }
    }

    fn within(self, bounds: Constraints) -> Self {
        match self {
            Self::MinWidth(_) => Self::MinWidth(bounds.max().height),
            Self::MaxWidth(_) => Self::MaxWidth(bounds.max().height),
            Self::MinHeight(_) => Self::MinHeight(bounds.max().width),
            Self::MaxHeight(_) => Self::MaxHeight(bounds.max().width),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum ChildQuery {
    Measure(Constraints),
    Intrinsic(IntrinsicQuery),
}

/// Slots stay in layout coordinates. Optional child-local transforms apply
/// inside the parent's clip, outside each child's own paint transform.
pub struct Arrangement {
    pub measurement: Measurement,
    pub slots: Vec<Rect>,
    /// Empty for ordinary layout, otherwise one entry per slot.
    pub transforms: Vec<syna_paint::Affine>,
}

impl From<(Measurement, Vec<Rect>)> for Arrangement {
    fn from((measurement, slots): (Measurement, Vec<Rect>)) -> Self {
        Self {
            measurement,
            slots,
            transforms: Vec::new(),
        }
    }
}

impl Placement for () {}

/// Measure children with independent bounds on each axis. Return a constrained
/// size and one local slot per child in order. A final allocation is tight.
/// Unbounded axes request natural size. The driver owns recursion and caching.
pub trait LayoutAlgorithm: PartialEq + 'static {
    type Item: Placement;

    /// Opt in when horizontal slots follow logical start/end. Physical coordinates
    /// (for example absolute positioning) stay fixed across direction changes.
    const LOGICAL_HORIZONTAL: bool = false;

    fn padding(&self) -> Insets {
        Insets::default()
    }

    fn valid(&self) -> bool {
        self.padding().valid()
    }

    fn arrange(
        &self,
        constraints: Constraints,
        items: &[Self::Item],
        measure: &mut dyn FnMut(usize, Constraints) -> Measurement,
    ) -> (Measurement, Vec<Rect>);

    /// Full protocol. Existing rectangle-only algorithms keep their fast path.
    fn arrange_with(
        &self,
        bounds: Constraints,
        items: &[Self::Item],
        query: &mut dyn FnMut(usize, ChildQuery) -> Measurement,
    ) -> Arrangement {
        self.arrange(bounds, items, &mut |index, limits| {
            query(index, ChildQuery::Measure(limits))
        })
        .into()
    }

    /// Propagate the query through the same track, padding and spacing rules
    /// as ordinary layout. An algorithm may specialize its intrinsic policy.
    fn intrinsic_measure(
        &self,
        request: IntrinsicQuery,
        items: &[Self::Item],
        query: &mut dyn FnMut(usize, ChildQuery) -> Measurement,
    ) -> Measurement {
        self.arrange_with(
            request.constraints(),
            items,
            &mut |index, child| match child {
                ChildQuery::Measure(bounds) => {
                    let mut metric = query(index, ChildQuery::Intrinsic(request.within(bounds)));
                    metric.size = bounds.constrain(metric.size);
                    metric
                }
                ChildQuery::Intrinsic(_) => query(index, child),
            },
        )
        .measurement
    }

    fn intrinsic(&self, items: &[Self::Item], children: &[Intrinsic]) -> Intrinsic {
        let natural = Constraints::default();
        let minimum = self
            .arrange(natural, items, &mut |index, _| children[index].minimum)
            .0;
        let preferred = self
            .arrange(natural, items, &mut |index, _| children[index].preferred)
            .0;
        Intrinsic { minimum, preferred }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn padding_preserves_fractional_natural_sizes() {
        let insets = Insets::all(10.);
        for length in [31.472, 39.956, 61.334, 63.999996, 100.] {
            let size = Size {
                width: length,
                height: length,
            };
            let inner = insets.inner(insets.outer(size));
            assert!(inner.width >= length && inner.height >= length);
        }
    }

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

#[test]
fn viewport_revisions_are_local_and_independent() {
    let mut revisions = ViewportRevisions::default();
    let other = revisions;
    let mut size = Size {
        width: 400.,
        height: 300.,
    };
    revisions.update(Size::default(), size);
    revisions.update(size, size);
    let taller = Size {
        height: 600.,
        ..size
    };
    revisions.update(size, taller);
    size.width = 330.;
    revisions.update(taller, size);
    assert_eq!((revisions.width, revisions.height), (2, 3));
    assert_eq!(other, ViewportRevisions::default());
}

#[test]
fn tightening_and_deflation_preserve_valid_bounds_on_each_axis() {
    let size = |width, height| Size { width, height };
    let bounds = Constraints::new(size(12., 5.), size(80., f32::INFINITY));
    assert!(bounds.has_bounded_width());
    assert!(!bounds.has_bounded_height());
    assert_eq!(bounds.loosen(), Constraints::loose(bounds.max()));
    let inner = bounds.deflate(Insets::all(4.));
    assert_eq!(inner.min(), size(4., 0.));
    assert_eq!(inner.max(), size(72., f32::INFINITY));
    let narrow = inner.tighten(Some(1.), None);
    assert!(!narrow.is_tight());
    assert_eq!(
        narrow.tighten(None, Some(30.)),
        Constraints::tight(size(4., 30.))
    );
    assert_eq!(inner.tighten(Some(100.), None).min().width, 72.);
}
