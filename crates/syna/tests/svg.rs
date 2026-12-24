#![cfg(feature = "svg")]

use {
    std::{sync::Arc, time::Duration},
    syna::{
        assets::{Assets, decode_svg, decode_svg_icon},
        core::{ImageSource, Layout, Rect, Size, World},
        extract::Extractor,
        scene::{Ids, Op, Paint, Scene, Transaction, Visual},
    },
    syna_render::cpu_frame_scaled,
};

const OPEN: &[u8] = include_bytes!("../../../doc/icons/open-lift.svg");
const SAMPLE: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" width="64" height="64" viewBox="5 5 32 32">
<defs>
<linearGradient id="line" gradientTransform="rotate(15 .5 .5)">
<stop stop-color="#f00"/><stop offset=".45" stop-color="#0f0"/><stop offset="1" stop-color="#00f"/>
</linearGradient>
<radialGradient id="spot"><stop stop-color="#fff"/><stop offset="1" stop-color="#111"/></radialGradient>
<clipPath id="crop"><circle cx="21" cy="21" r="13"/></clipPath>
</defs>
<g opacity=".8" clip-path="url(#crop)">
<rect x="5" y="5" width="32" height="32" fill="url(#line)"/>
<path fill="url(#spot)" fill-rule="evenodd" d="M12 12H30V30H12Z M18 18H24V24H18Z"/>
<path transform="translate(2 1)" d="M8 11L20 27L30 12" stroke="#fff" stroke-width="1.5" stroke-linejoin="round" fill="none"/>
</g></svg>"##;

fn frame(bytes: &[u8], side: f32) -> Scene {
    let ImageSource::Vector(image) = decode_svg(bytes).unwrap() else {
        panic!()
    };
    let bounds = Rect {
        size: Size {
            width: side,
            height: side,
        },
        ..Default::default()
    };
    let visual = Visual {
        parent: None,
        order: 0,
        bounds,
        clip: bounds,
        translation: [0.; 2],
        color: 0xffffffff,
        paint: Paint::Vector(image),
    };
    let mut scene = Scene::default();
    scene
        .apply(&Transaction {
            base: None,
            epoch: 1,
            ops: vec![Op::Create(Ids::default().allocate(), visual)],
        })
        .unwrap();
    scene
}

fn reference(bytes: &[u8], side: u16, actual: &[u8]) {
    let bitmap = decode_svg_icon(bytes, side).unwrap();
    assert_eq!(actual.len(), bitmap.pixels.len());
    let mut error = 0u64;
    let mut outliers = 0;
    for (expected, observed) in bitmap
        .pixels
        .as_chunks::<4>()
        .0
        .iter()
        .zip(actual.as_chunks::<4>().0.iter())
    {
        let mut delta = 0;
        for channel in 0..4 {
            let value = if channel == 3 {
                expected[3]
            } else {
                ((u16::from(expected[channel]) * u16::from(expected[3]) + 127) / 255) as u8
            };
            let difference = value.abs_diff(observed[channel]);
            delta = delta.max(difference);
            error += u64::from(difference);
        }
        if delta > 48 {
            outliers += 1
        }
    }
    let mean = error as f64 / actual.len() as f64;
    let fraction = outliers as f64 * 4. / actual.len() as f64;
    eprintln!("{side}px mean {mean:.3} outliers {fraction:.4}");
    assert!(mean < 4. && fraction < 0.035);
}

#[test]
fn cpu_matches_reference_at_fractional_zoom() {
    for bytes in [SAMPLE, OPEN] {
        let scene = frame(bytes, 80.);
        for scale in [1., 1.5, 2.] {
            let side = (80. * scale) as u16;
            reference(
                bytes,
                side,
                cpu_frame_scaled(&scene, side, side, scale).data_as_u8_slice(),
            );
        }
    }
}

#[cfg(feature = "wgpu")]
#[test]
#[ignore = "requires a GPU"]
fn gpu_matches_reference_and_damaged_repaint() {
    // Vello readback is straight RGBA. The CPU reference uses premultiplied channels.
    let premultiply = |mut pixels: Vec<u8>| {
        for pixel in pixels.as_chunks_mut::<4>().0 {
            let alpha = u16::from(pixel[3]);
            for channel in &mut pixel[..3] {
                *channel = ((u16::from(*channel) * alpha + 127) / 255) as u8;
            }
        }
        pixels
    };
    let mut gpu = syna::wgpu::Gpu::offscreen(80, 80).unwrap();
    for scale in [1., 1.5, 2.] {
        let side = (80. * scale) as u16;
        gpu.resize(side.into(), side.into());
        let mut scene = frame(SAMPLE, 80.);
        gpu.draw_scaled(&scene, None, scale).unwrap();
        reference(SAMPLE, side, &premultiply(gpu.readback().unwrap()));
        let replacement = frame(OPEN, 80.);
        let visual = replacement.items()[0].visual.clone();
        let damage = scene
            .apply(&Transaction {
                base: Some(1),
                epoch: 2,
                ops: vec![Op::Set(Ids::default().allocate(), visual)],
            })
            .unwrap();
        gpu.draw_scaled(&scene, Some(&damage), scale).unwrap();
        let partial = gpu.readback().unwrap();
        reference(OPEN, side, &premultiply(partial.clone()));
        gpu.draw_scaled(&scene, None, scale).unwrap();
        // Discard invisible RGB at zero alpha and allow one quantization step.
        let full = premultiply(gpu.readback().unwrap());
        let delta = premultiply(partial)
            .iter()
            .zip(full)
            .map(|(value, expected)| value.abs_diff(expected))
            .max()
            .unwrap();
        assert!(delta <= 1, "damaged repaint differs by {delta}");
    }
}

#[test]
fn replacement_preserves_old_scene_and_shares_geometry() {
    let mut world = World::new();
    let mut assets = Assets::default();
    let mut layout = Layout::default();
    let mut extractor = Extractor::default();
    let mut scene = Scene::default();
    let handle = assets.image(&mut world, "art", decode_svg(SAMPLE).unwrap());
    let first = world.spawn();
    let second = world.spawn();
    handle.bind(&mut world, first).unwrap();
    handle.bind(&mut world, second).unwrap();
    let mut update = |world: &mut World, scene: &mut Scene, width| {
        let bounds = Rect {
            size: Size {
                width,
                height: 160.,
            },
            ..Default::default()
        };
        let stats = layout.update(world, bounds, Duration::ZERO).unwrap();
        let journal = extractor.extract(world, &layout, &stats).unwrap().unwrap();
        scene.apply(&journal).unwrap()
    };
    update(&mut world, &mut scene, 80.);
    let previous = scene.clone();
    assert_eq!(previous.items()[0].visual.bounds.size.width, 80.);
    assert_eq!(scene.items().len(), 2);
    let ImageSource::Vector(source) = handle.source(&world).clone() else {
        panic!()
    };
    for item in scene.items() {
        let Paint::Vector(image) = &item.visual.paint else {
            panic!()
        };
        assert!(Arc::ptr_eq(image, &source));
    }
    assert!(decode_svg(b"<svg><text/></svg>").is_err());
    assert_eq!(handle.revision(&world), 1);
    handle
        .replace(&mut world, decode_svg(OPEN).unwrap())
        .unwrap();
    assert!(!update(&mut world, &mut scene, 80.).is_empty());
    assert_ne!(previous, scene);
    let before = cpu_frame_scaled(&previous, 80, 160, 1.);
    let after = cpu_frame_scaled(&scene, 80, 160, 1.);
    assert_ne!(before.data_as_u8_slice(), after.data_as_u8_slice());
    world.despawn(first);
    update(&mut world, &mut scene, 100.);
    assert_eq!(scene.items().len(), 1);
    assert_eq!(scene.items()[0].visual.bounds.size.width, 100.);
    world.despawn(second);
    update(&mut world, &mut scene, 100.);
    assert!(scene.items().is_empty());
}

#[test]
fn rejects_unsupported_and_excessive_input() {
    for source in [
        "<text>no</text>",
        "<image href='file:///absent'/>",
        "<filter/>",
        "<mask/>",
        "<script/>",
        "<path fill='url(https://example.org)'/>",
    ] {
        let svg = format!("<svg xmlns='http://www.w3.org/2000/svg'>{source}</svg>");
        assert!(
            decode_svg(svg.as_bytes())
                .unwrap_err()
                .contains("unsupported")
        );
    }
    assert!(decode_svg(&vec![0; 1024 * 1024 + 1]).is_err());
    assert!(decode_svg(b"<svg").is_err());
    assert!(
        decode_svg(br#"<svg xmlns="http://www.w3.org/2000/svg"><path d="broken"/></svg>"#).is_err()
    );
    let deep = format!("<svg>{}{}</svg>", "<g>".repeat(70), "</g>".repeat(70));
    assert!(decode_svg(deep.as_bytes()).unwrap_err().contains("nesting"));
}

#[test]
fn intrinsic_dimensions_and_nested_clips_survive_letterboxing() {
    let source = decode_svg(
        br##"<svg xmlns="http://www.w3.org/2000/svg" width="60" height="30" viewBox="5 5 20 10">
    <defs>
      <clipPath id="left"><rect x="5" y="5" width="10" height="10"/></clipPath>
      <clipPath id="bottom"><rect x="5" y="10" width="20" height="5"/></clipPath>
    </defs>
    <g clip-path="url(#left)"><g clip-path="url(#bottom)">
      <rect x="5" y="5" width="20" height="10" fill="#ff0000"/>
    </g></g></svg>"##,
    )
    .unwrap();
    let mut world = World::new();
    let owner = world.spawn();
    world
        .set(owner, syna::PaintStyle::IMAGE, source.clone())
        .unwrap();
    let mut layout = Layout::default();
    let mut extractor = Extractor::default();
    for width in [80., 120.] {
        let bounds = Rect {
            size: Size {
                width,
                height: width,
            },
            ..Default::default()
        };
        let stats = layout.update(&mut world, bounds, Duration::ZERO).unwrap();
        assert_eq!(
            layout.window_size(&world, owner).unwrap().preferred,
            Size {
                width: 60.,
                height: 30.
            }
        );
        assert!(layout.label(owner).is_none());
        extractor.extract(&world, &layout, &stats).unwrap();
        let side = width as u16;
        let pixels = cpu_frame_scaled(extractor.scene(), side, side, 1.);
        for (index, pixel) in pixels
            .data_as_u8_slice()
            .as_chunks::<4>()
            .0
            .iter()
            .enumerate()
        {
            let row = index / usize::from(side);
            let col = index % usize::from(side);
            let inside = col < usize::from(side) / 2
                && (usize::from(side) / 2..usize::from(side) * 3 / 4).contains(&row);
            assert_eq!(pixel[3], if inside { 255 } else { 0 }, "at {col},{row}");
        }
    }
}

#[test]
fn invalid_command_stream_cannot_replace_a_live_source_or_scene() {
    use syna::paint::{VectorImage, VectorOp};
    let mut world = World::new();
    let mut assets = Assets::default();
    let source = decode_svg(OPEN).unwrap();
    let handle = assets.image(&mut world, "open", source.clone());
    let mut scene = frame(OPEN, 80.);
    let original = scene.clone();
    let id = Ids::default().allocate();
    let invalid = Arc::new(VectorImage {
        width: 64.,
        height: 64.,
        commands: [VectorOp::Pop].into(),
    });
    assert!(
        handle
            .replace(&mut world, ImageSource::Vector(invalid.clone()))
            .is_err()
    );
    assert_eq!(handle.source(&world), &source);
    assert_eq!(handle.revision(&world), 1);
    let visual = Visual {
        paint: Paint::Vector(invalid),
        ..scene.visual(id).unwrap().clone()
    };
    assert!(
        scene
            .apply(&Transaction {
                base: Some(1),
                epoch: 2,
                ops: vec![Op::Set(id, visual)]
            })
            .is_err()
    );
    assert_eq!(scene, original);
}

#[cfg(feature = "reload")]
#[test]
fn svg_reload_keeps_last_valid_geometry_until_recovery() {
    use syna::{
        Ui,
        host::{Development, reload::Snapshot},
    };
    let mut ui = Ui::default();
    let owner = ui.world.spawn();
    let image = ui
        .assets
        .image(&mut ui.world, "art", decode_svg_icon(OPEN, 64).unwrap());
    image.bind(&mut ui.world, owner).unwrap();
    let mut dev = Development::new(owner, |ui: &mut Ui| ui);
    dev.image("art.svg", image);
    for (revision, bytes, expected) in [
        (1, SAMPLE, SAMPLE),
        (2, b"<svg><mask/></svg>", SAMPLE),
        (3, OPEN, OPEN),
    ] {
        let snapshot = Snapshot {
            revision,
            changed: vec!["art.svg".into()],
            files: vec![("art.svg".into(), Ok(bytes.to_vec()))],
        };
        assert!(dev.apply_snapshot(&mut ui, snapshot));
        ui.world.commit().unwrap();
        let actual = ui
            .world
            .resolve(owner, syna::PaintStyle::IMAGE)
            .unwrap()
            .value;
        assert_eq!(actual, decode_svg(expected).unwrap());
    }
    assert_eq!(image.revision(&ui.world), 3);
}
