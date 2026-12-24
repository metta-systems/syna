//! Shared vector interpretation. Backends only issue native draw calls.
use {
    crate::{color, layer_transform},
    syna_scene::{Item, Spread, VectorImage, VectorOp},
    vello_cpu::{
        kurbo::{Affine, BezPath, Rect, Shape, Stroke},
        peniko::{Brush, Extend, Fill, Gradient},
    },
};

pub enum VectorDraw<'a> {
    Paint {
        path: &'a BezPath,
        transform: Affine,
        brush: &'a Brush,
        space: Affine,
        fill: Fill,
        stroke: Option<Stroke>,
    },
    Push {
        path: &'a BezPath,
        transform: Affine,
        fill: Fill,
        opacity: f32,
    },
    Pop,
}

pub fn replay_vector(
    item: &Item<'_>,
    image: &VectorImage,
    scale: f32,
    mut emit: impl FnMut(VectorDraw<'_>),
) {
    let size = item.visual.bounds.size;
    let fit = (size.width / image.width).min(size.height / image.height);
    if fit <= 0. || !fit.is_finite() {
        return;
    }
    let origin = Affine::translate((
        ((size.width - image.width * fit) * 0.5) as f64,
        ((size.height - image.height * fit) * 0.5) as f64,
    ));
    let viewport = layer_transform(item, scale) * origin * Affine::scale(fit.into());
    let bounds = Rect::new(0., 0., image.width.into(), image.height.into()).to_path(0.1);
    emit(VectorDraw::Push {
        path: &bounds,
        transform: viewport,
        fill: Fill::NonZero,
        opacity: (item.visual.color & 255) as f32 / 255.,
    });
    let mut transform = viewport;
    let mut path = BezPath::new();
    let mut brush = Brush::Solid(color(0x000000ff));
    let mut space = Affine::IDENTITY;
    let rule = |even_odd| {
        if even_odd {
            Fill::EvenOdd
        } else {
            Fill::NonZero
        }
    };
    for &command in image.commands.iter() {
        match command {
            VectorOp::Transform(matrix) => transform = viewport * matrix,
            VectorOp::Path(element) => path.push(element),
            VectorOp::Solid(value) => {
                brush = Brush::Solid(color(value));
                space = Affine::IDENTITY;
            }
            VectorOp::Linear(start, end) => {
                brush = Brush::Gradient(Gradient::new_linear(start, end))
            }
            VectorOp::Radial(start, inner, end, outer) => {
                brush = Brush::Gradient(Gradient::new_two_point_radial(start, inner, end, outer))
            }
            VectorOp::GradientSpace(matrix, spread) => {
                space = matrix;
                if let Brush::Gradient(gradient) = &mut brush {
                    gradient.extend = match spread {
                        Spread::Pad => Extend::Pad,
                        Spread::Reflect => Extend::Reflect,
                        Spread::Repeat => Extend::Repeat,
                    };
                }
            }
            VectorOp::Stop(offset, value) => {
                if let Brush::Gradient(gradient) = &mut brush {
                    gradient.stops.push((offset, color(value)).into());
                }
            }
            VectorOp::Fill { .. } | VectorOp::Stroke { .. } => {
                let (fill, stroke) = match command {
                    VectorOp::Fill { even_odd } => (rule(even_odd), None),
                    VectorOp::Stroke {
                        width,
                        cap,
                        join,
                        miter,
                    } => {
                        let mut stroke = Stroke::new(width).with_caps(cap).with_join(join);
                        stroke.miter_limit = miter;
                        (Fill::NonZero, Some(stroke))
                    }
                    _ => unreachable!(),
                };
                emit(VectorDraw::Paint {
                    path: &path,
                    transform,
                    brush: &brush,
                    space,
                    fill,
                    stroke,
                });
                path.truncate(0);
            }
            VectorOp::Clip { even_odd } => {
                emit(VectorDraw::Push {
                    path: &path,
                    transform,
                    fill: rule(even_odd),
                    opacity: 1.,
                });
                path.truncate(0);
            }
            VectorOp::Opacity(opacity) => emit(VectorDraw::Push {
                path: &bounds,
                transform: viewport,
                fill: Fill::NonZero,
                opacity,
            }),
            VectorOp::Pop => emit(VectorDraw::Pop),
        }
    }
    emit(VectorDraw::Pop)
}
