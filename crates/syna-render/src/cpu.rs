use std::sync::Arc;
use syna_scene::{Glyph, Paint, Rect, Scene};
use vello_cpu::{
    Pixmap, RenderContext, Resources,
    kurbo::Shape,
    peniko::{Blob, FontData},
};

pub fn counter_font() -> Arc<[u8]> {
    epaint_default_fonts::HACK_REGULAR.into()
}

/// The counter uses simple Latin glyphs with the phase 4 half-em advance.
pub fn glyph_run(font: u64, bytes: &[u8], text: &str, size: f32) -> Paint {
    let face = ttf_parser::Face::parse(bytes, 0).expect("counter font");
    let glyphs = text
        .chars()
        .enumerate()
        .map(|(index, character)| Glyph {
            id: face
                .glyph_index(character)
                .map_or(0, |glyph| glyph.0 as u32),
            x: index as f32 * size * 0.5,
            y: size * 0.8,
        })
        .collect();
    Paint::Glyphs {
        font,
        size: size * 0.82,
        glyphs,
    }
}

pub fn font_data(bytes: &Arc<[u8]>) -> FontData {
    FontData::new(Blob::new(Arc::new(bytes.clone())), 0)
}
pub fn rectangle(rect: Rect) -> vello_cpu::kurbo::Rect {
    vello_cpu::kurbo::Rect::new(
        rect.x.into(),
        rect.y.into(),
        (rect.x + rect.size.width).into(),
        (rect.y + rect.size.height).into(),
    )
}
pub fn color(value: u32) -> vello_cpu::peniko::Color {
    let [red, green, blue, alpha] = value.to_be_bytes();
    vello_cpu::peniko::Color::from_rgba8(red, green, blue, alpha)
}
/// Premultiplied RGBA8. Clips also constrain ink to declared damage bounds.
pub fn cpu_frame(scene: &Scene, width: u16, height: u16) -> Pixmap {
    let mut context = RenderContext::new(width, height);
    let mut resources = Resources::new();
    for item in scene.items() {
        let Some(clip) = item.bounds.intersect(item.clip) else {
            continue;
        };
        context.push_clip_layer(&rectangle(clip).to_path(0.1));
        context.set_paint(color(item.visual.color));
        match &item.visual.paint {
            Paint::Solid => context.fill_rect(&rectangle(item.bounds)),
            Paint::Glyphs { font, size, glyphs } => {
                let font = font_data(scene.font(*font));
                context
                    .glyph_run(&mut resources, &font)
                    .font_size(*size)
                    .hint(false)
                    .fill_glyphs(glyphs.iter().map(|glyph| vello_cpu::Glyph {
                        id: glyph.id,
                        x: glyph.x + item.bounds.x,
                        y: glyph.y + item.bounds.y,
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
