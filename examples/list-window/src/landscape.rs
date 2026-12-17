//! Two small, self-contained postcard attachments.
use syna::core::Bitmap;

pub fn postcard(night: bool) -> Bitmap {
    let (sky, horizon, ridge, shore, sun) = if night {
        (
            [32, 29, 86],
            [211, 135, 192],
            [88, 70, 141],
            [31, 31, 69],
            [255, 242, 210],
        )
    } else {
        (
            [228, 107, 105],
            [255, 207, 135],
            [158, 85, 107],
            [54, 46, 79],
            [255, 247, 190],
        )
    };
    let blend = |from: [u8; 3], to: [u8; 3], amount: f32| -> [u8; 3] {
        core::array::from_fn(|index| {
            (f32::from(from[index]) * (1. - amount) + f32::from(to[index]) * amount) as u8
        })
    };
    let mut pixels = Vec::new();
    let center = if night { 87 } else { 271 };
    for y in 0i32..96 {
        for x in 0i32..360 {
            let hash = (x * 729 + y * 139 + x * y * 43) % 401;
            let mut color = blend(sky, horizon, y as f32 / 96.);
            if (night && hash == 3) || (x - center).pow(2) + (y - 34).pow(2) < 16 * 16 {
                color = sun
            }
            for (layer, paint) in [blend(ridge, horizon, 0.36), ridge, shore]
                .into_iter()
                .enumerate()
            {
                let phase = x as f32 * 0.036 + layer as f32 * 4.;
                let crest = 49.
                    + layer as f32 * 11.
                    + phase.sin() * 10.
                    + (phase * 2.7).cos() * 4.
                    + (phase * 8.).sin() * 1.5;
                if y as f32 > crest {
                    color = paint
                }
            }
            if y >= 74 {
                color = blend(ridge, shore, (y - 74) as f32 / 24.);
                if (x - center).abs() < (y * 37) % 28 + 4 && y % 3 != 0 {
                    color = blend(sun, ridge, (y - 74) as f32 / 23.)
                } else if hash < 20 {
                    color = blend(color, horizon, 0.24)
                }
            }
            pixels.extend(color);
            pixels.push(255);
        }
    }
    Bitmap {
        width: 360,
        height: 96,
        pixels: pixels.into(),
    }
}
