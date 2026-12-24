//! Resolution-independent operations. A flat stream can be split at any command
//! boundary by the bounded scene transport.
use {
    alloc::sync::Arc,
    kurbo::{Affine, Cap, Join, PathEl, Point},
};

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Spread {
    Pad,
    Reflect,
    Repeat,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum VectorOp {
    Transform(Affine),
    Path(PathEl),
    Solid(u32),
    Linear(Point, Point),
    Radial(Point, f32, Point, f32),
    GradientSpace(Affine, Spread),
    Stop(f32, u32),
    Fill {
        even_odd: bool,
    },
    Stroke {
        width: f64,
        cap: Cap,
        join: Join,
        miter: f64,
    },
    Clip {
        even_odd: bool,
    },
    Opacity(f32),
    Pop,
}

#[derive(Clone, Debug, PartialEq)]
pub struct VectorImage {
    pub width: f32,
    pub height: f32,
    pub commands: Arc<[VectorOp]>,
}

impl VectorImage {
    pub const MAX_COMMANDS: usize = 131072;

    pub fn valid(&self) -> bool {
        use VectorOp::*;
        if ![self.width, self.height]
            .iter()
            .all(|v| v.is_finite() && *v > 0.)
            || self.commands.len() > Self::MAX_COMMANDS
        {
            return false;
        }
        let mut depth = 0;
        let mut path = false;
        let mut gradient = false;
        let mut stops = 0;
        let mut offset = 0.;
        let mut transform = Affine::IDENTITY;
        for &command in self.commands.iter() {
            match command {
                Transform(matrix) if matrix.is_finite() && matrix.inverse().is_finite() => {
                    transform = matrix
                }
                Path(element)
                    if element.is_finite()
                        && (transform * element).is_finite()
                        && (path || matches!(element, PathEl::MoveTo(_))) =>
                {
                    path = true
                }
                Solid(_) => gradient = false,
                Linear(start, end) if start.is_finite() && end.is_finite() && start != end => {
                    gradient = true;
                    stops = 0;
                    offset = 0.;
                }
                Radial(start, inner, end, outer)
                    if start.is_finite()
                        && end.is_finite()
                        && inner >= 0.
                        && outer > inner
                        && outer.is_finite() =>
                {
                    gradient = true;
                    stops = 0;
                    offset = 0.;
                }
                GradientSpace(matrix, _)
                    if gradient && matrix.is_finite() && matrix.inverse().is_finite() => {}
                Stop(position, _)
                    if gradient && (offset..=1.).contains(&position) && stops < 1024 =>
                {
                    offset = position;
                    stops += 1;
                }
                Stroke { width, miter, .. }
                    if !width.is_finite() || width <= 0. || !miter.is_finite() || miter < 1. =>
                {
                    return false;
                }
                Fill { .. } | Stroke { .. } if path && (!gradient || stops >= 2) => path = false,
                Clip { .. } if path => {
                    depth += 1;
                    path = false;
                }
                Opacity(value) if (0.0..=1.0).contains(&value) => depth += 1,
                Pop if depth > 0 => depth -= 1,
                _ => return false,
            }
            if depth > 64 {
                return false;
            }
        }
        depth == 0 && !path
    }
}
