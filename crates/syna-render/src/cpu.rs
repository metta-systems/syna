use alloc::sync::Arc;
use syna_scene::{Paint, Rect, Scene};
use vello_cpu::{
    Pixmap, RenderContext, Resources,
    kurbo::Shape,
    peniko::{Blob, FontData},
};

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
        context.push_clip_layer(&raster_rect(clip, scale).to_path(0.1));
        context.set_paint(color(item.visual.color));
        match &item.visual.paint {
            Paint::Solid => context.fill_rect(&raster_rect(item.bounds, scale)),
            Paint::Glyphs { font, size, glyphs } => {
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
            }
        }
        context.pop_layer();
    }
    let mut image = Pixmap::new(width, height);
    context.flush();
    context.render(&mut image, &mut resources);
    image
}
