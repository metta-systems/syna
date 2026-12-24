use {
    crate::ImageSource,
    alloc::{
        format,
        string::{String, ToString},
        sync::Arc,
        vec::Vec,
    },
    resvg::usvg::{self, roxmltree, tiny_skia_path::PathSegment},
    syna_core::painting::{Affine, Cap, Join, PathEl, Point, Spread, VectorImage, VectorOp},
};

/// Import a self-contained SVG. The returned source is independent of the
/// parser, viewport and display scale. No file or network resolution occurs.
pub fn decode_svg(bytes: &[u8]) -> Result<ImageSource, String> {
    if bytes.len() > 1024 * 1024 {
        return Err("SVG exceeds 1 MiB".into());
    }
    let text = core::str::from_utf8(bytes).map_err(|error| error.to_string())?;
    let document = roxmltree::Document::parse_with_options(
        text,
        roxmltree::ParsingOptions {
            nodes_limit: 16384,
            ..Default::default()
        },
    )
    .map_err(|error| error.to_string())?;
    // Check before usvg can discard unsupported nodes or expand references.
    for node in document.descendants().filter(|node| node.is_element()) {
        if node.ancestors().count() > 64 {
            return Err("SVG nesting exceeds 64".into());
        }
        match node.tag_name().name() {
            "svg" | "g" | "path" | "rect" | "circle" | "ellipse" | "polygon" | "polyline"
            | "line" | "defs" | "clipPath" | "linearGradient" | "radialGradient" | "stop"
            | "title" | "desc" | "metadata" => {}
            name => return Err(format!("unsupported SVG element <{name}>")),
        }
        for attribute in node.attributes() {
            let value = attribute.value();
            if attribute.name() == "href"
                || value
                    .split("url(")
                    .skip(1)
                    .any(|url| !url.trim_start().starts_with('#'))
            {
                return Err("unsupported SVG resource reference".into());
            }
            if matches!(
                attribute.name(),
                "mask" | "filter" | "vector-effect" | "marker-start" | "marker-mid" | "marker-end"
            ) && value != "none"
            {
                return Err(format!("unsupported SVG attribute {}", attribute.name()));
            }
        }
    }
    let tree = usvg::Tree::from_xmltree(&document, &super::svg_options())
        .map_err(|error| error.to_string())?;
    let mut commands = Vec::new();
    group(tree.root(), &mut commands)?;
    if !commands
        .iter()
        .any(|op| matches!(op, VectorOp::Fill { .. } | VectorOp::Stroke { .. }))
    {
        return Err("SVG has no drawable paths".into());
    }
    let image = VectorImage {
        width: tree.size().width(),
        height: tree.size().height(),
        commands: commands.into(),
    };
    if !image.valid() {
        return Err("invalid vector geometry, gradient or layer depth".into());
    }
    Ok(ImageSource::Vector(Arc::new(image)))
}

fn affine(matrix: usvg::Transform) -> Affine {
    Affine::new(
        [
            matrix.sx, matrix.ky, matrix.kx, matrix.sy, matrix.tx, matrix.ty,
        ]
        .map(f64::from),
    )
}

fn geometry(
    path: &usvg::tiny_skia_path::Path,
    transform: Affine,
    commands: &mut Vec<VectorOp>,
) -> Result<(), String> {
    let point = |point: usvg::tiny_skia_path::Point| Point::new(point.x.into(), point.y.into());
    commands.push(VectorOp::Transform(transform));
    for element in path.segments() {
        if commands.len() >= VectorImage::MAX_COMMANDS {
            return Err("SVG path budget exceeded".into());
        }
        commands.push(VectorOp::Path(match element {
            PathSegment::MoveTo(end) => PathEl::MoveTo(point(end)),
            PathSegment::LineTo(end) => PathEl::LineTo(point(end)),
            PathSegment::QuadTo(control, end) => PathEl::QuadTo(point(control), point(end)),
            PathSegment::CubicTo(first, second, end) => {
                PathEl::CurveTo(point(first), point(second), point(end))
            }
            PathSegment::Close => PathEl::ClosePath,
        }));
    }
    Ok(())
}

fn group(group_node: &usvg::Group, commands: &mut Vec<VectorOp>) -> Result<(), String> {
    if group_node.blend_mode() != usvg::BlendMode::Normal
        || group_node.mask().is_some()
        || !group_node.filters().is_empty()
    {
        return Err("unsupported SVG compositing".into());
    }
    let mut layers = 0;
    if let Some(clip) = group_node.clip_path() {
        let [usvg::Node::Path(path)] = clip.root().children() else {
            return Err("SVG clipPath needs a single path or shape".into());
        };
        if clip.clip_path().is_some() {
            return Err("chained SVG clipPath references are unsupported".into());
        }
        geometry(
            path.data(),
            affine(group_node.abs_transform())
                * affine(clip.transform())
                * affine(path.abs_transform()),
            commands,
        )?;
        commands.push(VectorOp::Clip {
            even_odd: path
                .fill()
                .is_some_and(|fill| fill.rule() == usvg::FillRule::EvenOdd),
        });
        layers += 1;
    }
    if group_node.opacity().get() < 1. {
        commands.push(VectorOp::Opacity(group_node.opacity().get()));
        layers += 1;
    }
    for child in group_node.children() {
        match child {
            usvg::Node::Group(nested) => group(nested, commands)?,
            usvg::Node::Path(path) if path.is_visible() => {
                let stroke_first = path.paint_order() == usvg::PaintOrder::StrokeAndFill;
                for stroke in [stroke_first, !stroke_first] {
                    let dashed;
                    let mut data = path.data();
                    let operation = if stroke {
                        let Some(style) = path.stroke() else { continue };
                        if let Some(pattern) = style.dasharray() {
                            let dash = usvg::tiny_skia_path::StrokeDash::new(
                                pattern.to_vec(),
                                style.dashoffset(),
                            )
                            .ok_or("invalid SVG dash pattern")?;
                            dashed = data.dash(&dash, 4.).ok_or("SVG dash expansion failed")?;
                            data = &dashed;
                        }
                        brush(style.paint(), style.opacity().get(), commands)?;
                        VectorOp::Stroke {
                            width: style.width().get().into(),
                            miter: style.miterlimit().get().into(),
                            cap: match style.linecap() {
                                usvg::LineCap::Butt => Cap::Butt,
                                usvg::LineCap::Round => Cap::Round,
                                usvg::LineCap::Square => Cap::Square,
                            },
                            join: match style.linejoin() {
                                usvg::LineJoin::Bevel => Join::Bevel,
                                usvg::LineJoin::Round => Join::Round,
                                usvg::LineJoin::Miter => Join::Miter,
                                usvg::LineJoin::MiterClip => {
                                    return Err("unsupported SVG miter-clip".into());
                                }
                            },
                        }
                    } else {
                        let Some(style) = path.fill() else { continue };
                        brush(style.paint(), style.opacity().get(), commands)?;
                        VectorOp::Fill {
                            even_odd: style.rule() == usvg::FillRule::EvenOdd,
                        }
                    };
                    geometry(data, affine(path.abs_transform()), commands)?;
                    commands.push(operation);
                }
            }
            usvg::Node::Path(_) => {}
            _ => return Err("unsupported SVG content".into()),
        }
    }
    commands.extend(core::iter::repeat_n(VectorOp::Pop, layers));
    Ok(())
}

fn rgba(color: usvg::Color, opacity: f32) -> u32 {
    u32::from_be_bytes([
        color.red,
        color.green,
        color.blue,
        (opacity * 255. + 0.5) as u8,
    ])
}

fn brush(paint: &usvg::Paint, opacity: f32, commands: &mut Vec<VectorOp>) -> Result<(), String> {
    let point = |x: f32, y: f32| Point::new(x.into(), y.into());
    let gradient: &usvg::BaseGradient = match paint {
        usvg::Paint::Color(color) => {
            commands.push(VectorOp::Solid(rgba(*color, opacity)));
            return Ok(());
        }
        usvg::Paint::LinearGradient(linear) => {
            commands.push(VectorOp::Linear(
                point(linear.x1(), linear.y1()),
                point(linear.x2(), linear.y2()),
            ));
            linear
        }
        usvg::Paint::RadialGradient(radial) => {
            commands.push(VectorOp::Radial(
                point(radial.fx(), radial.fy()),
                radial.fr().get(),
                point(radial.cx(), radial.cy()),
                radial.r().get(),
            ));
            radial
        }
        _ => return Err("unsupported SVG paint".into()),
    };
    if gradient.stops().len() > 1024 {
        return Err("SVG gradient exceeds 1024 stops".into());
    }
    commands.push(VectorOp::GradientSpace(
        affine(gradient.transform()),
        match gradient.spread_method() {
            usvg::SpreadMethod::Pad => Spread::Pad,
            usvg::SpreadMethod::Reflect => Spread::Reflect,
            usvg::SpreadMethod::Repeat => Spread::Repeat,
        },
    ));
    for stop in gradient.stops() {
        commands.push(VectorOp::Stop(
            stop.offset().get(),
            rgba(stop.color(), opacity * stop.opacity().get()),
        ));
    }
    Ok(())
}
