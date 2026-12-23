//! Draw a Pele diagram directly into an independent Syna scene.
use {
    core::f64::consts::{FRAC_PI_2, TAU},
    kurbo::{Arc, Point},
    pele::drawing::{Drawing, Geometry, Ink},
    std::collections::BTreeSet,
    syna_scene::{
        Brush, Glyph, Ids, Layer, Op, Paint, PathEl, Rect, Shape, Size, Transaction, Visual,
    },
    syna_text::{FaceStyle, StyledRange, Text},
};
pub use {pele_rs as pele, syna_style_css::vector::Sheet};

fn sector(outer: f64, inner: f64, start: f64, end: f64) -> Shape {
    let mut path = Vec::new();
    let full = end - start >= TAU - 1e-9;
    let mut arc = |radius: f64, angle: f64, sweep: f64, first: bool| {
        let angle = angle - FRAC_PI_2;
        let origin = Point::new(angle.cos() * radius, angle.sin() * radius);
        path.push(if first || full {
            PathEl::MoveTo(origin)
        } else {
            PathEl::LineTo(origin)
        });
        Arc::new(Point::ORIGIN, (radius, radius), angle, sweep, 0.).to_cubic_beziers(
            0.01,
            |control1, control2, finish| {
                path.push(PathEl::CurveTo(control1, control2, finish));
            },
        );
        if full {
            path.push(PathEl::ClosePath)
        }
    };
    arc(outer, start, end - start, true);
    if inner > 0. {
        arc(inner, end, start - end, false)
    } else if !full {
        path.push(PathEl::LineTo(Point::ORIGIN))
    }
    if !full {
        path.push(PathEl::ClosePath)
    }
    Shape::Path(path.into())
}

fn shape(geometry: &Geometry, override_radius: Option<f32>) -> Shape {
    match geometry {
        Geometry::Rect {
            width,
            height,
            radius,
        } => Shape::Rounded {
            rect: kurbo::Rect::new(0., 0., *width, *height),
            radius: override_radius
                .map_or(*radius, f64::from)
                .min(width.min(*height) / 2.),
        },
        Geometry::Circle { radius } => sector(*radius, 0., 0., TAU),
        Geometry::Sector {
            outer,
            inner,
            start,
            end,
        } => sector(*outer, *inner, *start, *end),
        Geometry::Path { points, closed } => {
            let mut path: Vec<_> = points
                .iter()
                .enumerate()
                .map(|(index, &[x, y])| {
                    if index == 0 {
                        PathEl::MoveTo(Point::new(x, y))
                    } else {
                        PathEl::LineTo(Point::new(x, y))
                    }
                })
                .collect();
            if *closed {
                path.push(PathEl::ClosePath)
            }
            Shape::Path(path.into())
        }
        Geometry::Text { .. } => unreachable!("labels are shaped separately"),
    }
}

/// Produce an authoritative snapshot for a dedicated scene at the requested
/// epoch. Retain the drawing when changing the stylesheet to reuse layout.
pub fn snapshot(drawing: &Drawing, text: &mut Text, sheet: &Sheet, epoch: u64) -> Transaction {
    let root = format!("pele pele-{}", drawing.family);
    let mut fonts = BTreeSet::new();
    let mut ids = Ids::default();
    let mut visuals = Vec::new();
    let clip = Rect {
        x: 0.,
        y: 0.,
        size: Size {
            width: drawing.width as f32,
            height: drawing.height as f32,
        },
    };
    let mut emit = |paint: Paint, color: u32, bounds: Rect| {
        let order = visuals.len() as u64;
        visuals.push(Op::Create(
            ids.allocate(),
            Visual {
                parent: None,
                order,
                bounds,
                clip,
                translation: [0., 0.],
                color,
                paint,
            },
        ));
    };
    for element in &drawing.elements {
        let style = resolve(sheet, &root, element);
        let x = element.x as f32;
        let y = element.y as f32;
        if let Geometry::Text { value, size, bold } = &element.geometry {
            let Some(color) = style.fill else { continue };
            let size = style.font_size.unwrap_or(*size as f32);
            let strong = [StyledRange {
                range: 0..value.len(),
                style: FaceStyle::Strong,
            }];
            let paragraph = text
                .styled(
                    value,
                    size,
                    1.,
                    1_000_000.,
                    if *bold { &strong } else { &[] },
                )
                .paragraph;
            let baseline = paragraph.lines.first().map_or(0., |line| line.baseline);
            for line in &paragraph.lines {
                let left = x - line.advance / 2.;
                for run in &line.runs {
                    if run.glyphs.is_empty() {
                        continue;
                    }
                    fonts.insert(run.font);
                    let glyphs = run
                        .glyphs
                        .iter()
                        .map(|glyph| Glyph {
                            id: glyph.id,
                            x: glyph.x + left,
                            y: glyph.y + y - baseline,
                        })
                        .collect();
                    emit(
                        Paint::Glyphs {
                            font: run.font as u64 + 1,
                            size: run.size,
                            glyphs,
                        },
                        color,
                        clip,
                    );
                }
            }
        } else {
            let shape = shape(&element.geometry, style.radius);
            let bounds = Rect { x, y, ..clip };
            if let Some(color) = style.fill
                && shape.valid(true)
            {
                emit(
                    Paint::Layer(
                        Layer::Fill {
                            shape: shape.clone(),
                            brush: Brush::Solid(color),
                        }
                        .into(),
                    ),
                    color,
                    bounds,
                );
            }
            if let Some(color) = style.stroke {
                emit(
                    Paint::Layer(
                        Layer::Stroke {
                            shape,
                            brush: Brush::Solid(color),
                            width: element.stroke_width,
                        }
                        .into(),
                    ),
                    color,
                    bounds,
                );
            }
        }
    }
    let mut ops: Vec<_> = fonts
        .into_iter()
        .map(|index| {
            Op::Load(
                index as u64 + 1,
                text.font(index).expect("shaped font").clone(),
            )
        })
        .collect();
    ops.extend(visuals);
    Transaction {
        base: None,
        epoch,
        ops,
    }
}

fn resolve(
    sheet: &Sheet,
    root: &str,
    element: &pele::drawing::Element,
) -> syna_style_css::vector::Style {
    // Match SVG fill-opacity and stroke-opacity even when CSS changes the color.
    let token = |ink: Ink| (ink.variable, ink.rgba | 255);
    let mut style = sheet.resolve(
        root,
        &element.class,
        element.fill.map(token),
        element.stroke.map(token),
    );
    for (paint, ink) in [
        (&mut style.fill, element.fill),
        (&mut style.stroke, element.stroke),
    ] {
        if let (Some(value), Some(ink)) = (paint, ink) {
            let alpha = ((*value & 255) * (ink.rgba & 255) + 127) / 255;
            *value = (*value & !255) | alpha;
        }
    }
    style
}

mod embedded;
pub use embedded::Embedded;
