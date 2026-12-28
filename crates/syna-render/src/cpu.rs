#[cfg(not(feature = "std"))]
use core_maths::CoreFloat;
use {
    alloc::{sync::Arc, vec::Vec},
    syna_scene::{Paint, Rect, Scene},
    vello_cpu::{
        Pixmap, RenderContext, Resources,
        kurbo::Shape,
        peniko::{Blob, FontData},
    },
};

/// Shared mapping from source pixels to snapped, unclipped physical bounds.
pub fn image_brush(
    width: u16,
    height: u16,
    pixels: &Arc<[u8]>,
    color: u32,
    bounds: vello_cpu::kurbo::Rect,
) -> (vello_cpu::peniko::ImageBrush, vello_cpu::kurbo::Affine) {
    image_brush_from_blob(
        width,
        height,
        Blob::new(Arc::new(pixels.clone())),
        color,
        bounds,
    )
}

/// Preserve a backend's blob identity when drawing multiple instances of one image.
pub fn image_brush_from_blob(
    width: u16,
    height: u16,
    data: Blob<u8>,
    color: u32,
    bounds: vello_cpu::kurbo::Rect,
) -> (vello_cpu::peniko::ImageBrush, vello_cpu::kurbo::Affine) {
    use vello_cpu::{
        kurbo::Affine,
        peniko::{ImageAlphaType, ImageBrush, ImageData, ImageFormat},
    };
    let image = ImageBrush::new(ImageData {
        width: width.into(),
        height: height.into(),
        data,
        format: ImageFormat::Rgba8,
        alpha_type: ImageAlphaType::Alpha,
    })
    .with_alpha((color & 255) as f32 / 255.);
    let transform = Affine::translate((bounds.x0, bounds.y0))
        * Affine::scale_non_uniform(
            bounds.width() / f64::from(width),
            bounds.height() / f64::from(height),
        );
    (image, transform)
}

pub fn font_data(bytes: &Arc<[u8]>) -> FontData {
    FontData::new(Blob::new(Arc::new(bytes.clone())), 0)
}

pub fn rectangle(rect: Rect) -> vello_cpu::kurbo::Rect {
    raster_rect(rect, 1.)
}

/// Round absolute edges together. Never round the origin and width independently.
pub fn raster_rect(rect: Rect, scale: f32) -> vello_cpu::kurbo::Rect {
    let edge = |value: f32| f64::from((value * scale).round());
    vello_cpu::kurbo::Rect::new(
        edge(rect.x),
        edge(rect.y),
        edge(rect.x + rect.size.width),
        edge(rect.y + rect.size.height),
    )
}

/// Preserve partial coverage on thin vector strokes while snapping hard clip edges.
pub fn raster_clip(item: &syna_scene::Item<'_>, scale: f32) -> Option<vello_cpu::kurbo::Rect> {
    if matches!(item.visual.paint, Paint::Clip(_) | Paint::Group(_)) {
        return None;
    }
    let area = item.bounds.intersect(item.clip)?;
    let pixels =
        if transformed(item) || matches!(item.visual.paint, Paint::Layer(_) | Paint::Vector(_)) {
            vello_cpu::kurbo::Rect::new(
                (area.x * scale).floor().into(),
                (area.y * scale).floor().into(),
                ((area.x + area.size.width) * scale).ceil().into(),
                ((area.y + area.size.height) * scale).ceil().into(),
            )
            .intersect(raster_rect(item.clip, scale))
        } else {
            raster_rect(area, scale)
        };
    (!pixels.is_zero_area()).then_some(pixels)
}

pub fn color(value: u32) -> vello_cpu::peniko::Color {
    let [red, green, blue, alpha] = value.to_be_bytes();
    vello_cpu::peniko::Color::from_rgba8(red, green, blue, alpha)
}

/// Enclose visible scene damage in one outward-rounded pixel rectangle
/// [left, top, width, height]. The first presentation needs the full surface.
pub fn damage_bounds(damage: &[Rect], width: u16, height: u16, scale: f32) -> Option<[usize; 4]> {
    assert!(scale.is_finite() && scale > 0.);
    let (width, height) = (usize::from(width), usize::from(height));
    let (mut left, mut top, mut right, mut bottom) = (width, height, 0, 0);
    for area in damage {
        let x = (area.x * scale).floor() as usize;
        let y = (area.y * scale).floor() as usize;
        let end_x = (((area.x + area.size.width) * scale).ceil() as usize).min(width);
        let end_y = (((area.y + area.size.height) * scale).ceil() as usize).min(height);
        if area.size.width > 0. && area.size.height > 0. && x < end_x && y < end_y {
            left = left.min(x);
            top = top.min(y);
            right = right.max(end_x);
            bottom = bottom.max(end_y);
        }
    }
    (left < right).then(|| [left, top, right - left, bottom - top])
}

/// Premultiplied RGBA8. Clips also constrain ink to declared damage bounds.
pub fn cpu_frame(scene: &Scene, width: u16, height: u16) -> Pixmap {
    cpu_frame_scaled(scene, width, height, 1.)
}

/// Width and height describe the physical output in pixels.
pub fn cpu_frame_scaled(scene: &Scene, width: u16, height: u16, scale: f32) -> Pixmap {
    assert!(scale.is_finite() && scale > 0.);
    let mut context = RenderContext::new(width, height);
    let mut resources = Resources::new();
    let mut groups = GroupStack::default();
    for item in scene.items() {
        let Some(clip) = raster_clip(&item, scale) else {
            continue;
        };
        let (close, open) = groups.transition(&item.groups);
        for _ in 0..close {
            context.pop_layer();
        }
        for &(_, opacity) in open {
            context.push_layer(None, None, Some(opacity), None, None);
        }
        for region in &item.clips {
            context.push_clip_layer(&clip_path(region, scale));
        }
        context.set_paint(color(item.visual.color));
        match &item.visual.paint {
            Paint::Clip(_) | Paint::Group(_) => unreachable!(),
            Paint::Vector(image) => {
                use crate::VectorDraw;
                context.push_clip_layer(&clip.to_path(0.1));
                crate::replay_vector(&item, image, scale, |operation| match operation {
                    VectorDraw::Push {
                        path,
                        transform,
                        fill,
                        opacity,
                    } => {
                        context.set_transform(transform);
                        context.set_fill_rule(fill);
                        context.push_layer(Some(path), None, Some(opacity), None, None);
                    }
                    VectorDraw::Pop => context.pop_layer(),
                    VectorDraw::Paint {
                        path,
                        transform,
                        brush,
                        space,
                        fill,
                        stroke,
                    } => {
                        context.set_transform(transform);
                        context.set_paint_transform(space);
                        context.set_fill_rule(fill);
                        match brush {
                            Brush::Solid(color) => context.set_paint(*color),
                            Brush::Gradient(gradient) => context.set_paint(gradient.clone()),
                            _ => unreachable!(),
                        }
                        if let Some(stroke) = stroke {
                            context.set_stroke(stroke);
                            context.stroke_path(path);
                        } else {
                            context.fill_path(path);
                        }
                    }
                });
                context.set_transform(Affine::IDENTITY);
                context.set_paint_transform(Affine::IDENTITY);
                context.set_fill_rule(vello_cpu::peniko::Fill::NonZero);
                context.pop_layer();
            }
            Paint::Layer(layer) => {
                context.push_clip_layer(&clip.to_path(0.1));
                context.set_transform(layer_transform(&item, scale));
                match layer.as_ref() {
                    Layer::Shadow {
                        rect,
                        radius,
                        sigma,
                        color,
                    } => {
                        context.set_paint(tinted(*color, item.visual.color));
                        context.fill_blurred_rounded_rect(rect, *radius as f32, *sigma as f32);
                    }
                    Layer::Fill { shape, brush } | Layer::Stroke { shape, brush, .. } => {
                        match layer_brush(*brush, item.visual.color) {
                            Brush::Solid(color) => context.set_paint(color),
                            Brush::Gradient(gradient) => context.set_paint(gradient),
                            _ => unreachable!(),
                        }
                        if let Layer::Stroke { width, .. } = layer.as_ref() {
                            context.set_stroke(stroke(*width));
                            context.stroke_path(&shape.path());
                        } else {
                            context.fill_path(&shape.path());
                        }
                    }
                }
                context.set_transform(Affine::IDENTITY);
                context.pop_layer();
            }
            Paint::Solid if transformed(&item) => {
                context.push_clip_layer(&clip.to_path(0.1));
                context.set_transform(pixel_mapping(&item, scale));
                context.fill_rect(&item.visual.bounds.outline());
                context.set_transform(Affine::IDENTITY);
                context.pop_layer();
            }
            // Both the fill and clip are axis-aligned with snapped edges.
            Paint::Solid => context.fill_rect(&clip),
            Paint::Image {
                width,
                height,
                pixels,
            } => {
                let (brush, transform) = image_brush(
                    *width,
                    *height,
                    pixels,
                    item.visual.color,
                    image_bounds(&item, scale),
                );
                context.set_paint(vello_cpu::Image {
                    image: vello_cpu::ImageSource::from_peniko_image_data(&brush.image),
                    sampler: brush.sampler,
                });
                if transformed(&item) {
                    context.push_clip_layer(&clip.to_path(0.1));
                    context.set_transform(pixel_mapping(&item, scale));
                    context.set_paint_transform(transform);
                    context.fill_rect(&item.visual.bounds.outline());
                    context.set_transform(Affine::IDENTITY);
                    context.pop_layer();
                } else {
                    context.set_paint_transform(transform);
                    context.fill_rect(&clip);
                }
                context.set_paint_transform(vello_cpu::kurbo::Affine::IDENTITY);
            }
            Paint::Glyphs { font, size, glyphs } => {
                // Bitmap glyphs supply their own paint. Fade the whole run once.
                let alpha = item.visual.color & 255;
                if alpha == 255 {
                    context.push_clip_layer(&clip.to_path(0.1));
                } else {
                    context.push_layer(
                        Some(&clip.to_path(0.1)),
                        None,
                        Some(alpha as f32 / 255.),
                        None,
                        None,
                    );
                    context.set_paint(color(item.visual.color | 255));
                }
                context.set_transform(layer_transform(&item, scale));
                let font = font_data(scene.font(*font));
                if let Err(error) = context
                    .glyph_run(&mut resources, &font)
                    .font_size(*size)
                    .hint(false)
                    .fill_glyphs(glyphs.iter().map(|glyph| vello_cpu::Glyph {
                        id: glyph.id,
                        x: glyph.x,
                        y: glyph.y,
                    }))
                {
                    log::error!("CPU glyph run: {error}");
                }
                context.set_transform(Affine::IDENTITY);
                context.pop_layer();
            }
        }
        for _ in &item.clips {
            context.pop_layer();
        }
    }
    for _ in 0..groups.depth() {
        context.pop_layer();
    }
    let mut image = Pixmap::new(width, height);
    context.flush();
    context.render(&mut image, &mut resources);
    image
}

use {
    syna_scene::{Layer, PositionedClip},
    vello_cpu::{
        kurbo::{Affine, Cap, Join, Stroke},
        peniko::{Brush, Gradient},
    },
};

use syna_scene::{Item, VisualId};

/// Maintain a common prefix of isolated groups across adjacent visible draws.
#[derive(Default)]
pub struct GroupStack(Vec<(VisualId, f32)>);

impl GroupStack {
    pub fn transition<'a>(
        &mut self,
        next: &'a [(VisualId, f32)],
    ) -> (usize, &'a [(VisualId, f32)]) {
        let common = self
            .0
            .iter()
            .zip(next)
            .take_while(|(left, right)| left == right)
            .count();
        let close = self.0.len() - common;
        self.0.truncate(common);
        self.0.extend_from_slice(&next[common..]);
        (close, &next[common..])
    }

    pub fn depth(&self) -> usize {
        self.0.len()
    }
}

pub fn transformed(item: &Item<'_>) -> bool {
    item.mapping.as_coeffs()[..4] != [1., 0., 0., 1.]
}

pub fn image_bounds(item: &Item<'_>, scale: f32) -> vello_cpu::kurbo::Rect {
    if transformed(item) {
        item.visual.bounds.outline()
    } else {
        raster_rect(item.bounds, scale)
    }
}

pub fn pixel_mapping(item: &Item<'_>, scale: f32) -> Affine {
    Affine::scale(scale.into()) * item.mapping
}

pub fn layer_transform(item: &Item<'_>, scale: f32) -> Affine {
    pixel_mapping(item, scale) * transform(item.origin, 1.)
}

pub fn transform(origin: [f32; 2], scale: f32) -> Affine {
    Affine::scale(scale.into()) * Affine::translate((origin[0] as f64, origin[1] as f64))
}

pub fn clip_path(region: &PositionedClip, scale: f32) -> vello_cpu::kurbo::BezPath {
    Affine::scale(scale.into()) * region.mapping * region.shape.path()
}

pub fn stroke(width: f64) -> Stroke {
    Stroke::new(width)
        .with_join(Join::Round)
        .with_caps(Cap::Round)
}

pub fn tinted(value: u32, tint: u32) -> vello_cpu::peniko::Color {
    color((value & 0xffffff00) | (((value & 255) * (tint & 255) + 127) / 255))
}

pub fn layer_brush(brush: syna_scene::Brush, tint: u32) -> Brush {
    let stops = |colors: [u32; 2]| colors.map(|value| tinted(value, tint));
    match brush {
        syna_scene::Brush::Solid(value) => Brush::Solid(tinted(value, tint)),
        syna_scene::Brush::Linear { start, end, colors } => {
            Brush::Gradient(Gradient::new_linear(start, end).with_stops(stops(colors)))
        }
        syna_scene::Brush::Radial {
            center,
            radius,
            colors,
        } => Brush::Gradient(Gradient::new_radial(center, radius).with_stops(stops(colors))),
    }
}

#[test]
fn damage_clips_before_union_and_rounds_outward() {
    let area = |x, y, width, height| Rect {
        x,
        y,
        size: syna_scene::Size { width, height },
    };
    let outside = [
        area(-8., 0., 1., 1.),
        area(7., 0., 1., 1.),
        area(2.5, 2., 0., 1.),
    ];
    assert_eq!(damage_bounds(&outside, 10, 10, 1.5), None);
    let visible = [outside[0], area(-1., 1.5, 3., 1.), area(4., 4., 1.5, 5.)];
    assert_eq!(damage_bounds(&visible, 10, 10, 1.5), Some([0, 2, 9, 8]));
}
