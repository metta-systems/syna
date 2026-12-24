//! Compare a bitmap and a vector source with the same retained image binding.
//! Run with cargo run --release -p syna --example image [--features svg].
use {
    std::{
        hint::black_box,
        time::{Duration, Instant},
    },
    syna::{
        assets::{Assets, ImageSource},
        core::{Layout, Rect, Size, World},
        extract::Extractor,
    },
    syna_render::cpu_frame,
};

#[cfg(feature = "svg")]
fn source() -> ImageSource {
    syna::assets::decode_svg(include_bytes!("../../../doc/icons/open-lift.svg")).unwrap()
}

#[cfg(not(feature = "svg"))]
fn source() -> ImageSource {
    syna::core::Bitmap {
        width: 64,
        height: 64,
        pixels: vec![255; 64 * 64 * 4].into(),
    }
    .into()
}

fn main() {
    let start = Instant::now();
    for _ in 0..100 {
        black_box(source());
    }
    println!("Mean import {:?}", start.elapsed() / 100);
    #[cfg(feature = "svg")]
    {
        println!("Cached raster");
        measure(
            syna::assets::decode_svg_icon(include_bytes!("../../../doc/icons/open-lift.svg"), 64)
                .unwrap()
                .into(),
        );
        println!("Retained vector");
    }
    measure(source());
}

fn measure(source: ImageSource) {
    let mut world = World::new();
    let mut assets = Assets::default();
    let image = assets.image(&mut world, "open", source);
    let owner = world.spawn();
    image.bind(&mut world, owner).unwrap();
    let mut layout = Layout::default();
    let mut extractor = Extractor::default();
    let viewport = Rect {
        size: Size {
            width: 256.,
            height: 256.,
        },
        ..Default::default()
    };
    let stats = layout.update(&mut world, viewport, Duration::ZERO).unwrap();
    extractor.extract(&world, &layout, &stats).unwrap();
    let render = || cpu_frame(extractor.scene(), 256, 256);
    assert!(render().data_as_u8_slice().iter().any(|&byte| byte != 0));
    let mut samples = Vec::new();
    for _ in 0..200 {
        let start = Instant::now();
        black_box(render());
        samples.push(start.elapsed());
    }
    samples.sort_unstable();
    println!("CPU frames p50 {:?}, p95 {:?}", samples[99], samples[189]);
}
