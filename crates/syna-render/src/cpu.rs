use alloc::sync::Arc;
use syna_scene::{Paint, Rect, Scene};
use vello_cpu::{
    Pixmap, RenderContext, Resources,
    kurbo::Shape,
    peniko::{Blob, FontData},
};

/// Shared mapping from source pixels to snapped, unclipped physical bounds.
pub fn image_brush(
    width: u16,
    height: u16,
    pixels: &Arc<[u8]>,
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
        data: Blob::new(Arc::new(pixels.clone())),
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
pub fn color(value: u32) -> vello_cpu::peniko::Color {
    let [red, green, blue, alpha] = value.to_be_bytes();
    vello_cpu::peniko::Color::from_rgba8(red, green, blue, alpha)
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
    for item in scene.items() {
        let Some(clip) = item.bounds.intersect(item.clip) else {
            continue;
        };
        let clip = raster_rect(clip, scale);
        context.set_paint(color(item.visual.color));
        match &item.visual.paint {
            // Both the fill and clip are axis-aligned with snapped edges.
            Paint::Solid => context.fill_rect(&clip),
            Paint::Image {
                width,
                height,
                pixels,
            } => {
                if clip.is_zero_area() {
                    continue;
                }
                let (brush, transform) = image_brush(
                    *width,
                    *height,
                    pixels,
                    item.visual.color,
                    raster_rect(item.bounds, scale),
                );
                context.set_paint(vello_cpu::Image {
                    image: vello_cpu::ImageSource::from_peniko_image_data(&brush.image),
                    sampler: brush.sampler,
                });
                context.set_paint_transform(transform);
                context.fill_rect(&clip);
                context.set_paint_transform(vello_cpu::kurbo::Affine::IDENTITY);
            }
            Paint::Glyphs { font, size, glyphs } => {
                context.push_clip_layer(&clip.to_path(0.1));
                let font = font_data(scene.font(*font));
                context
                    .glyph_run(&mut resources, &font)
                    .font_size(*size * scale)
                    .hint(false)
                    .fill_glyphs(glyphs.iter().map(|glyph| vello_cpu::Glyph {
                        id: glyph.id,
                        x: (glyph.x + item.bounds.x) * scale,
                        y: (glyph.y + item.bounds.y) * scale,
                    }));
                context.pop_layer();
            }
        }
    }
    let mut image = Pixmap::new(width, height);
    context.flush();
    context.render(&mut image, &mut resources);
    image
}
