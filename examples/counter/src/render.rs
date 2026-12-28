//! Exercise the same synchronous CPU path on desktop and Vesper.
pub const SIZE: [u16; 2] = [super::widgets::WIDTH, super::widgets::HEIGHT];
use {
    super::widgets::{HEIGHT, WIDTH, replay_observed},
    syna_extract::Extractor,
    syna_scene::{Paint, Scene},
    syna_text::Text,
};

/// Fold each complete RGBA frame into the guest log in presentation order.
pub fn replay(sans: &[u8], tamil: &[u8]) -> u64 {
    replay_presented(sans, tamil, |_, _| {})
}

/// Present the full first frame and the bounding rectangle of changed
/// pixels thereafter. Damage is [left, top, width, height] in pixels.
pub fn replay_presented(
    sans: &[u8],
    tamil: &[u8],
    mut present: impl FnMut(&[[u8; 4]], [usize; 4]),
) -> u64 {
    let text = Text::new([sans.into(), tamil.into()], 128 * 1024).unwrap();
    let mut extractor = Extractor::default();
    let mut scene = Scene::default();
    let mut previous = alloc::vec::Vec::new();
    let mut signature = 0xcbf29ce484222325u64;
    let mut frames = 0;
    let mut idle = false;
    replay_observed(Some(text), |ui, frame| {
        let transaction = extractor.extract(&ui.world, &ui.layout, frame).unwrap();
        if frame.passes == [0; 7] {
            assert!(transaction.is_none());
            idle = true;
            return;
        }
        let transaction = transaction.unwrap();
        let damage = scene.apply(&transaction).unwrap();
        assert!(!damage.is_empty());
        assert!(scene.items().iter().any(|item| matches!(
            &item.visual.paint, Paint::Glyphs { glyphs, .. } if !glyphs.is_empty()
        )));
        let image = syna_render::cpu_frame(&scene, WIDTH, HEIGHT);
        let pixels = image.data_as_u8_slice().as_chunks::<4>().0;
        let [width, height] = SIZE.map(usize::from);
        let mut left = width;
        let mut top = height;
        let mut right = 0;
        let mut bottom = 0;
        let mut ink = false;
        for (index, pixel) in pixels.iter().enumerate() {
            let x = (index % usize::from(WIDTH)) as f32;
            let y = (index / usize::from(WIDTH)) as f32;
            // The first line contains only the heading on a transparent surface.
            ink |= y < 20. && pixel[3] != 0;
            if previous.get(index).is_some_and(|prior| prior != pixel) {
                left = left.min(index % width);
                top = top.min(index / width);
                right = right.max(index % width + 1);
                bottom = bottom.max(index / width + 1);
                assert!(
                    damage.iter().any(|area| {
                        x + 1. > area.x
                            && x < area.x + area.size.width
                            && y + 1. > area.y
                            && y < area.y + area.size.height
                    }),
                    "pixel outside damage at {index}"
                );
            }
            signature =
                (signature ^ u64::from(u32::from_le_bytes(*pixel))).wrapping_mul(0x100000001b3);
        }
        assert!(ink);
        let region = if previous.is_empty() {
            [0, 0, width, height]
        } else {
            assert!(left < right && top < bottom);
            [left, top, right - left, bottom - top]
        };
        present(pixels, region);
        previous.clear();
        previous.extend_from_slice(pixels);
        extractor.retire_through(transaction.epoch);
        frames += 1;
    });
    assert_eq!(frames, 6);
    assert!(idle);
    signature
}

#[test]
fn raster_replay_is_deterministic() {
    let run = || {
        replay(
            include_bytes!("../../common/fonts/DejaVuSans.ttf"),
            include_bytes!("../../common/fonts/NotoSansTamil.ttf"),
        )
    };
    assert_eq!(run(), run());
}

#[test]
fn bounded_updates_reconstruct_each_frame() {
    let [width, height] = SIZE.map(usize::from);
    let mut surface = alloc::vec![[255; 4]; width * height];
    let mut frames = 0;
    replay_presented(
        include_bytes!("../../common/fonts/DejaVuSans.ttf"),
        include_bytes!("../../common/fonts/NotoSansTamil.ttf"),
        |pixels, [left, top, columns, rows]| {
            assert_eq!(columns * rows == width * height, frames == 0);
            for row in top..top + rows {
                let start = row * width + left;
                surface[start..start + columns].copy_from_slice(&pixels[start..start + columns]);
            }
            assert_eq!(surface, pixels);
            frames += 1;
        },
    );
    assert_eq!(frames, 6);
}
