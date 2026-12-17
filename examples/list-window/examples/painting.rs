//! Fixed document fixture. Pass --gpu for incremental Metal/wgpu checks.
use core::time::Duration;
use std::time::Instant;
use syna::{
    core::{Background, Label, Layout, PaintStyle, Rect as Bounds, Size, TextStyle, World},
    extract::Extractor,
    paint::{Affine, Brush, Layer, PathEl::*, Rect, Shape},
    scene::Scene,
    text::Text,
    wgpu::Gpu,
};

fn rounded(rect: Rect, radius: f64) -> Shape {
    Shape::Rounded { rect, radius }
}
fn panel(offset: f64) -> Vec<Layer> {
    let rect = Rect::new(44., 335., 556., 421.);
    vec![
        Layer::Shadow {
            rect: Rect::new(44., 341. + offset, 556., 427. + offset),
            radius: 14.,
            sigma: 6.,
            color: 0x172a3980,
        },
        Layer::Fill {
            shape: rounded(rect, 14.),
            brush: Brush::Linear {
                start: (44., 335.).into(),
                end: (556., 421.).into(),
                colors: [0x193448ff, 0x102336ff],
            },
        },
        Layer::Stroke {
            shape: rounded(rect, 14.),
            brush: Brush::Solid(0x478493ff),
            width: 2.,
        },
        Layer::Fill {
            shape: rounded(Rect::new(44., 273., 49., 308.), 2.5),
            brush: Brush::Solid(0x138379ff),
        },
    ]
}
fn landscape(offset: f64) -> Vec<Layer> {
    vec![
        Layer::Fill {
            shape: rounded(Rect::new(18., 80., 582., 266.), 0.),
            brush: Brush::Radial {
                center: (388. + offset, 195.).into(),
                radius: 340.,
                colors: [0xffdf8aff, 0xe37569ff],
            },
        },
        Layer::Fill {
            shape: rounded(Rect::new(362., 135., 414., 187.), 26.),
            brush: Brush::Solid(0xfff0b5ff),
        },
        Layer::Fill {
            shape: Shape::Path(
                [
                    MoveTo((20., 205.).into()),
                    LineTo((165., 130.).into()),
                    LineTo((317., 207.).into()),
                    QuadTo((402., 188.).into(), (503., 149.).into()),
                    LineTo((580., 195.).into()),
                    LineTo((580., 275.).into()),
                    LineTo((20., 275.).into()),
                    ClosePath,
                ]
                .into(),
            ),
            brush: Brush::Solid(0x485178ff),
        },
        Layer::Fill {
            shape: Shape::Path(
                [
                    MoveTo((10., 164.).into()),
                    CurveTo(
                        (150., 174.).into(),
                        (217., 251.).into(),
                        (571., 179.).into(),
                    ),
                    LineTo((580., 270.).into()),
                    LineTo((10., 270.).into()),
                    ClosePath,
                ]
                .into(),
            ),
            brush: Brush::Solid(0x193448ff),
        },
    ]
}

fn replay(scale: f32, use_gpu: bool) {
    let mut world = World::new();
    let mut layout = Layout::default();
    layout.set_text(
        Text::new([epaint_default_fonts::HACK_REGULAR.into()], 1024 * 1024).unwrap(),
        1.,
    );
    let bounds = Bounds {
        x: 0.,
        y: 0.,
        size: Size {
            width: 600.,
            height: 464.,
        },
    };
    let page = world.spawn();
    world
        .set(
            page,
            PaintStyle::BACKGROUND,
            Background {
                bounds: None,
                color: 0xfffaf0ff,
            },
        )
        .unwrap();
    let mask = world.spawn();
    let illustration = world.spawn();
    world.attach(mask, illustration).unwrap();
    let mut heading = None;
    for (x, y, size, color, text) in [
        (44., 24., 12., 0x12675fff, "FIELD NOTES   /   01"),
        (44., 45., 28., 0x193448ff, "The western ridge"),
        (
            65.,
            278.,
            16.,
            0x26485bff,
            "Follow the trail above the tree line.",
        ),
        (66., 351., 15., 0x85e2caff, "let sunset = light.at(18, 42);"),
        (66., 379., 15., 0xfaf7eaff, "route.return_before(sunset);"),
    ] {
        let label = world.spawn();
        if size == 28. {
            heading = Some(label);
        }
        world.insert(label, Label::new(text)).unwrap();
        world.set(label, TextStyle::SIZE, size).unwrap();
        world.set(label, TextStyle::COLOR, color).unwrap();
        world.set(label, PaintStyle::TRANSLATION, [x, y]).unwrap();
    }
    let width = (600. * scale) as u16;
    let height = (464. * scale) as u16;
    let mut gpu = use_gpu.then(|| Gpu::offscreen(width.into(), height.into()).unwrap());
    let mut extractor = Extractor::default();
    let mut scene = Scene::default();
    let mut shadows = Vec::new();
    let mut groups = Vec::new();
    let pivot = (300., 172.);
    let tilt = Affine::rotate_about(-0.055, pivot) * Affine::scale_about(0.94, pivot);
    for step in 0..210 {
        if !use_gpu && (5..105).contains(&step) {
            continue;
        }
        if !use_gpu && step >= 110 {
            break;
        }
        let start = Instant::now();
        match step {
            0 | 1 => {
                let offset = step as f64 * 8.;
                world
                    .set(page, PaintStyle::LAYERS, panel(offset).into())
                    .unwrap();
                world
                    .set(
                        mask,
                        PaintStyle::SHAPE_CLIP,
                        rounded(Rect::new(44., 96., 556., 247.), 18. + offset).into(),
                    )
                    .unwrap();
                world
                    .set(illustration, PaintStyle::LAYERS, landscape(offset).into())
                    .unwrap();
            }
            2 => {
                world
                    .set(
                        mask,
                        PaintStyle::SHAPE_CLIP,
                        Shape::Path(
                            [
                                MoveTo((44., 96.).into()),
                                LineTo((556., 96.).into()),
                                LineTo((456., 247.).into()),
                                LineTo((44., 247.).into()),
                                ClosePath,
                            ]
                            .into(),
                        )
                        .into(),
                    )
                    .unwrap();
            }
            3 => {
                world.clear(mask, PaintStyle::SHAPE_CLIP).unwrap();
            }
            4 => {
                world.clear(page, PaintStyle::LAYERS).unwrap();
                world.clear(illustration, PaintStyle::LAYERS).unwrap();
            }
            105 => {
                world
                    .set(page, PaintStyle::LAYERS, panel(0.).into())
                    .unwrap();
                world
                    .set(
                        mask,
                        PaintStyle::SHAPE_CLIP,
                        rounded(Rect::new(44., 96., 556., 247.), 18.).into(),
                    )
                    .unwrap();
                world.set(mask, PaintStyle::TRANSFORM, tilt).unwrap();
                world.set(mask, PaintStyle::GROUP_OPACITY, 0.8).unwrap();
                world
                    .set(illustration, PaintStyle::LAYERS, landscape(0.).into())
                    .unwrap();
                world
                    .set(
                        heading.unwrap(),
                        PaintStyle::TRANSFORM,
                        Affine::rotate(-0.025),
                    )
                    .unwrap();
            }
            106 => {
                world.set(mask, PaintStyle::GROUP_OPACITY, 0.5).unwrap();
            }
            107 => {
                world
                    .set(illustration, PaintStyle::GROUP_OPACITY, 0.65)
                    .unwrap();
            }
            108 => {
                world
                    .set(mask, PaintStyle::TRANSFORM, Affine::scale(0.))
                    .unwrap();
            }
            109 => {
                world.set(mask, PaintStyle::TRANSFORM, tilt).unwrap();
                world
                    .clear(illustration, PaintStyle::GROUP_OPACITY)
                    .unwrap();
            }
            110.. => {
                world
                    .set(
                        mask,
                        PaintStyle::GROUP_OPACITY,
                        0.55 + 0.004 * (step - 110) as f32,
                    )
                    .unwrap();
            }
            _ => {
                world
                    .set(page, PaintStyle::LAYERS, panel((step % 10) as f64).into())
                    .unwrap();
            }
        }
        let frame = layout.update(&mut world, bounds, Duration::ZERO).unwrap();
        let transaction = extractor.extract(&world, &layout, &frame).unwrap().unwrap();
        let damage = scene.apply(&transaction).unwrap();
        if let Some(gpu) = &mut gpu {
            gpu.draw_scaled(&scene, Some(&damage), scale).unwrap();
        }
        let elapsed = start.elapsed();
        extractor.retire_through(scene.epoch);
        if (5..105).contains(&step) || step >= 110 {
            if step < 105 {
                shadows.push(elapsed)
            } else {
                groups.push(elapsed)
            }
            if step != 104 && step != 209 {
                continue;
            }
        }
        println!("{scale}x step {step}: {} bytes", transaction.bytes());
        let cpu = |scene| syna::render::cpu_frame_scaled(scene, width, height, scale);
        let image = cpu(&scene);
        // Re-extract from the world without the previous scene or role cache.
        let mut reference = Extractor::default();
        reference.extract(&world, &layout, &frame).unwrap();
        let mut full = Scene::default();
        full.apply(&reference.scene().snapshot()).unwrap();
        assert!(cpu(&full).data_as_u8_slice() == image.data_as_u8_slice());
        if let Some(gpu) = &mut gpu {
            let retained = gpu.readback().unwrap();
            gpu.draw_scaled(&full, None, scale).unwrap();
            let fresh = gpu.readback().unwrap();
            let error = retained
                .iter()
                .zip(&fresh)
                .map(|(left, right)| left.abs_diff(*right))
                .max()
                .unwrap();
            assert!(error <= 1, "retained pixel error {error}");
            let different = fresh
                .as_chunks::<4>()
                .0
                .iter()
                .zip(image.data_as_u8_slice().as_chunks::<4>().0.iter())
                .filter(|(left, right)| left.iter().zip(*right).any(|(a, b)| a.abs_diff(*b) > 12))
                .count();
            println!("CPU/GPU pixels differing by >12 levels: {different}");
            assert!(different * 1000 < usize::from(width) * usize::from(height));
        }
        if step == 0 || step == 105 {
            let name = if step == 0 { "document" } else { "transformed" };
            std::fs::write(
                format!("target/{name}-{scale}.png"),
                image.into_png().unwrap(),
            )
            .unwrap();
        }
    }
    for (name, mut timings) in [("shadow", shadows), ("group", groups)] {
        if !use_gpu {
            break;
        }
        timings.sort_unstable();
        println!(
            "{scale}x {name} UI through GPU completion p50 {:?} p95 {:?} p99 {:?}",
            timings[49], timings[94], timings[98]
        );
    }
}
fn main() {
    let gpu = std::env::args().any(|arg| arg == "--gpu");
    for scale in [1., 1.5] {
        replay(scale, gpu);
    }
}
