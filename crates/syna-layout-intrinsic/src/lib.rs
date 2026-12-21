//! Size children to their shared maximum intrinsic width or height.
use syna_layout::{
    Arrangement, ChildQuery, Constraints, IntrinsicQuery, LayoutAlgorithm, Measurement, Rect,
};

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct IntrinsicWidth;

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct IntrinsicHeight;

fn solve(
    bounds: Constraints,
    count: usize,
    width: bool,
    query: &mut dyn FnMut(usize, ChildQuery) -> Measurement,
) -> (Measurement, Vec<Rect>) {
    let max = bounds.max();
    let request = if width {
        IntrinsicQuery::MaxWidth(max.height)
    } else {
        IntrinsicQuery::MaxHeight(max.width)
    };
    let tight = request.extent(bounds.min()) == request.extent(max);
    let child = if tight {
        bounds
    } else {
        let extent = (0..count)
            .map(|index| request.extent(query(index, ChildQuery::Intrinsic(request)).size))
            .fold(0., f32::max);
        bounds.tighten(width.then_some(extent), (!width).then_some(extent))
    };
    let mut size = child.min();
    let mut baseline = None;
    for index in 0..count {
        let metric = query(index, ChildQuery::Measure(child));
        size.width = size.width.max(metric.size.width);
        size.height = size.height.max(metric.size.height);
        baseline = baseline.or(metric.baseline);
    }
    let size = child.constrain(size);
    (
        Measurement { size, baseline },
        vec![
            Rect {
                size,
                ..Default::default()
            };
            count
        ],
    )
}

macro_rules! intrinsic_axis {
    ($name:ident,$width:literal) => {
        impl LayoutAlgorithm for $name {
            type Item = ();

            fn arrange(
                &self,
                bounds: Constraints,
                items: &[()],
                measure: &mut dyn FnMut(usize, Constraints) -> Measurement,
            ) -> (Measurement, Vec<Rect>) {
                solve(bounds, items.len(), $width, &mut |index, query| {
                    measure(
                        index,
                        match query {
                            ChildQuery::Measure(bounds) => bounds,
                            ChildQuery::Intrinsic(request) => request.constraints(),
                        },
                    )
                })
            }

            fn arrange_with(
                &self,
                bounds: Constraints,
                items: &[()],
                query: &mut dyn FnMut(usize, ChildQuery) -> Measurement,
            ) -> Arrangement {
                solve(bounds, items.len(), $width, query).into()
            }

            fn intrinsic_measure(
                &self,
                request: IntrinsicQuery,
                items: &[()],
                query: &mut dyn FnMut(usize, ChildQuery) -> Measurement,
            ) -> Measurement {
                let mut result = Measurement::default();
                for index in 0..items.len() {
                    let child = query(index, ChildQuery::Intrinsic(request));
                    result.size.width = result.size.width.max(child.size.width);
                    result.size.height = result.size.height.max(child.size.height);
                    result.baseline = result.baseline.or(child.baseline);
                }
                result
            }
        }
    };
}

intrinsic_axis!(IntrinsicWidth, true);
intrinsic_axis!(IntrinsicHeight, false);
