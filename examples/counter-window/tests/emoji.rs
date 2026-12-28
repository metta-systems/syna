use {
    std::{sync::Arc, time::Duration},
    syna::{
        core::{Label, Layout, PaintStyle, Rect, Size, TextStyle, World},
        extract::Extractor,
        render::cpu_frame_scaled,
        scene::Scene,
        text::Text,
        wgpu::Gpu,
    },
};

const WIDTH: usize = 360;
const HEIGHT: usize = 108;

fn colors(data: &[u8], straight_alpha: bool, opacity: f32) -> [usize; 5] {
    let peak = data.iter().skip(3).step_by(4).max().copied().unwrap();
    assert!(
        peak.abs_diff((opacity * 255.).round() as u8) <= 2,
        "{peak} at {opacity}"
    );
    let mut bounds = [WIDTH, HEIGHT, 0, 0, 0];
    for (i, [r, g, b, a]) in data.as_chunks::<4>().0.iter().enumerate() {
        // Vello's wgpu output uses straight alpha, CPU pixmaps use premultiplied RGBA.
        let chroma = u16::from(r.max(g).max(b) - r.min(g).min(b));
        let alpha = if straight_alpha { u16::from(*a) } else { 255 };
        if chroma * alpha > 40 * 255 {
            bounds[0] = bounds[0].min(i % WIDTH);
            bounds[1] = bounds[1].min(i / WIDTH);
            bounds[2] = bounds[2].max(i % WIDTH);
            bounds[3] = bounds[3].max(i / WIDTH);
            bounds[4] += 1;
        }
    }
    bounds
}

#[test]
fn retained_color_emoji() {
    replay(None);
}

#[test]
#[ignore = "requires a wgpu adapter"]
fn offscreen_color_emoji() {
    replay(Some(Gpu::offscreen(WIDTH as u32, HEIGHT as u32).unwrap()));
}

fn replay(mut gpu: Option<Gpu>) {
    let mut retained = Scene::default();
    let mut world = World::new();
    let label = world.spawn();
    world.insert(label, Label::new("")).unwrap();
    let mut layout = Layout::default();
    let mut extractor = Extractor::default();
    let viewport = Rect {
        x: 0.,
        y: 0.,
        size: Size {
            width: WIDTH as f32,
            height: HEIGHT as f32,
        },
    };
    let mut stack: Vec<Arc<[u8]>> = vec![dejavu::sans::regular().into()];
    for fallback in [false, true] {
        if fallback {
            stack.push(
                include_bytes!("../../../crates/syna-text/tests/fonts/noto-emoji-subset.ttf")
                    .as_slice()
                    .into(),
            );
        }
        layout.set_text(Text::new(stack.clone(), 100_000).unwrap(), 1.);
        for scale in [1., 1.5, 2.] {
            world.set(label, TextStyle::SIZE, 16.).unwrap();
            let sample = "A🦀❤️😀👩‍💻\n🇺🇦👍🏽1️⃣";
            for (text, opacity, color) in [
                (sample, 1., 0xffffffff),
                (sample, 1., 0x666666ff),
                (sample, 0.5, 0x666666ff),
                (sample, 0., 0x666666ff),
                ("A❤︎", 1., 0xffffffff),
            ] {
                world.set(label, PaintStyle::OPACITY, opacity).unwrap();
                world.set(label, Label::TEXT, text.to_owned()).unwrap();
                world.set(label, TextStyle::COLOR, color).unwrap();
                let stats = layout.update(&mut world, viewport, Duration::ZERO).unwrap();
                let transaction = extractor.extract(&world, &layout, &stats).unwrap().unwrap();
                let damage = retained.apply(&transaction).unwrap();
                let scene = &retained;
                let pixels = cpu_frame_scaled(scene, WIDTH as u16, HEIGHT as u16, scale);
                let cpu = colors(pixels.data_as_u8_slice(), false, opacity);
                if std::env::var_os("SYNA_CAPTURE_EMOJI").is_some()
                    && text.contains('🦀')
                    && scale == 2.
                    && color == 0xffffffff
                    && gpu.is_none()
                {
                    std::fs::write(
                        format!("../../target/emoji-{fallback}.png"),
                        pixels.into_png().unwrap(),
                    )
                    .unwrap();
                }
                let colorful = fallback && text.contains('🦀') && opacity > 0.;
                assert_eq!(cpu[4] > 100, colorful, "{cpu:?} opacity {opacity}");
                if let Some(renderer) = gpu.as_mut() {
                    renderer.draw_scaled(scene, Some(&damage), scale).unwrap();
                    let actual = colors(&renderer.readback().unwrap(), true, opacity);
                    assert!(
                        actual[4].abs_diff(cpu[4]) <= cpu[4] / 10,
                        "{actual:?} vs {cpu:?}"
                    );
                    assert_eq!(actual[4] > 100, colorful);
                    for i in 0..4 {
                        assert!(actual[i].abs_diff(cpu[i]) <= 2);
                    }
                }
            }
        }
    }
}
