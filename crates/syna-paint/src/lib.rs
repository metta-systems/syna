//! Portable paint descriptions in logical pixels relative to the owning box.
//! Colors are straight-alpha sRGB, packed as 0xRRGGBBAA.
#![no_std]
extern crate alloc;

mod vector;
pub use {
    kurbo::{Cap, Join},
    vector::{Spread, VectorImage, VectorOp},
};

pub use kurbo::{Affine, PathEl, Point, Rect};
use {
    alloc::sync::Arc,
    kurbo::{RoundedRect, Shape as _},
};

#[derive(Clone, Debug, PartialEq)]
pub enum Shape {
    Rounded {
        rect: Rect,
        radius: f64,
    },
    /// Nonzero winding. Close every contour for fills and clips.
    Path(Arc<[PathEl]>),
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Brush {
    Solid(u32),
    Linear {
        start: Point,
        end: Point,
        colors: [u32; 2],
    },
    Radial {
        center: Point,
        radius: f32,
        colors: [u32; 2],
    },
}

#[derive(Clone, Debug, PartialEq)]
pub enum Layer {
    Fill {
        shape: Shape,
        brush: Brush,
    },
    /// Centered stroke with round joins and caps.
    Stroke {
        shape: Shape,
        brush: Brush,
        width: f64,
    },
    /// The rectangle includes the shadow offset. Sigma is the blur standard deviation.
    Shadow {
        rect: Rect,
        radius: f64,
        sigma: f64,
        color: u32,
    },
}

fn rounded_valid(rect: Rect, radius: f64) -> bool {
    rect.is_finite()
        && rect.width() > 0.
        && rect.height() > 0.
        && radius.is_finite()
        && radius >= 0.
}

impl Shape {
    pub fn valid(&self, closed: bool) -> bool {
        let elements = match self {
            Self::Rounded { rect, radius } => return rounded_valid(*rect, *radius),
            Self::Path(elements) => elements,
        };
        let mut open = false;
        let mut drawn = false;
        for element in elements.iter() {
            if !element.is_finite() {
                return false;
            }
            match element {
                PathEl::MoveTo(_) if !open || !closed => open = true,
                PathEl::ClosePath if open => open = false,
                PathEl::LineTo(_) | PathEl::QuadTo(..) | PathEl::CurveTo(..) if open => {
                    drawn = true
                }
                _ => return false,
            }
        }
        drawn && (!closed || !open)
    }

    pub fn contains(&self, point: Point) -> bool {
        match self {
            Self::Rounded { rect, radius } => {
                RoundedRect::from_rect(*rect, *radius).contains(point)
            }
            Self::Path(elements) => elements.as_ref().winding(point) != 0,
        }
    }

    pub fn bounds(&self) -> Rect {
        match self {
            Self::Rounded { rect, .. } => *rect,
            Self::Path(elements) => elements.as_ref().bounding_box(),
        }
    }

    pub fn path(&self) -> kurbo::BezPath {
        match self {
            Self::Rounded { rect, radius } => RoundedRect::from_rect(*rect, *radius).to_path(0.01),
            Self::Path(elements) => kurbo::BezPath::from_vec(elements.to_vec()),
        }
    }
}

impl Brush {
    fn valid(self) -> bool {
        match self {
            Self::Solid(_) => true,
            Self::Linear { start, end, .. } => start.is_finite() && end.is_finite() && start != end,
            Self::Radial { center, radius, .. } => {
                center.is_finite() && radius.is_finite() && radius > 0.
            }
        }
    }
}

impl Layer {
    pub fn valid(&self) -> bool {
        match self {
            Self::Fill { shape, brush } => shape.valid(true) && brush.valid(),
            Self::Stroke {
                shape,
                brush,
                width,
            } => shape.valid(false) && brush.valid() && width.is_finite() && *width > 0.,
            Self::Shadow {
                rect,
                radius,
                sigma,
                ..
            } => rounded_valid(*rect, *radius) && sigma.is_finite() && *sigma > 0.,
        }
    }

    pub fn ink(&self) -> Rect {
        match self {
            Self::Fill { shape, .. } => shape.bounds(),
            Self::Stroke { shape, width, .. } => shape.bounds().inflate(width / 2., width / 2.),
            // Both Vello backends truncate the Gaussian at 2.5 standard deviations.
            Self::Shadow { rect, sigma, .. } => rect.inflate(2.5 * sigma, 2.5 * sigma),
        }
    }
}

#[cfg(test)]
mod tests {
    use {super::*, PathEl::*};

    #[test]
    fn only_strokes_accept_open_paths() {
        let line = Shape::Path([MoveTo((3., 4.).into()), LineTo((9., 7.).into())].into());
        assert!(!line.valid(true));
        let stroke = Layer::Stroke {
            shape: line,
            width: 4.,
            brush: Brush::Solid(255),
        };
        assert!(stroke.valid());
        assert_eq!(stroke.ink(), Rect::new(1., 2., 11., 9.));
        assert!(!Shape::Path([LineTo((0., 0.).into())].into()).valid(false));
        assert!(
            !Shape::Path([MoveTo((0., 0.).into()), LineTo((f64::NAN, 0.).into())].into())
                .valid(false)
        );
    }

    #[test]
    fn degenerate_gradients_and_blurs_are_rejected() {
        let origin = Point::ORIGIN;
        assert!(
            !Brush::Radial {
                center: origin,
                radius: 0.,
                colors: [0, 1]
            }
            .valid()
        );
        assert!(
            !Brush::Linear {
                start: origin,
                end: origin,
                colors: [0, 1]
            }
            .valid()
        );
        assert!(
            !Layer::Shadow {
                rect: Rect::new(0., 0., 5., 5.),
                radius: 1.,
                sigma: f64::INFINITY,
                color: 255
            }
            .valid()
        );
    }
}
