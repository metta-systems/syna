//! CPU canvas host for portable Syna applications.
#[cfg(target_arch = "wasm32")]
mod browser;
#[cfg(target_arch = "wasm32")]
pub use browser::*;

#[cfg(any(test, target_arch = "wasm32"))]
fn pixels(width: f64, height: f64, scale: f64) -> Result<[u16; 2], &'static str> {
    if !scale.is_finite() || scale <= 0. {
        return Err("invalid device scale");
    }
    let dimension = |size: f64| {
        let physical = (size * scale).round();
        if !(0.0..=f64::from(u16::MAX)).contains(&physical) || size < 0. {
            return Err("invalid canvas dimension");
        }
        Ok(if size == 0. {
            0
        } else {
            (physical as u16).max(1)
        })
    };
    let dimensions = [dimension(width)?, dimension(height)?];
    // Bound the framebuffer before allocating in the wasm32 address space.
    if u32::from(dimensions[0]) * u32::from(dimensions[1]) > 4096 * 4096 {
        return Err("canvas exceeds 16 megapixels");
    }
    Ok(dimensions)
}

#[test]
fn backing_size_handles_zoom_hidden_and_oversized_surfaces() {
    assert_eq!(pixels(320.5, 151., 1.5), Ok([481, 227]));
    assert_eq!(pixels(0., 20., 2.), Ok([0, 40]));
    assert!(pixels(1., 1., f64::NAN).is_err());
    assert!(pixels(8192., 8192., 2.).is_err());
    assert!(pixels(65536., 1., 1.).is_err());
}

// Canvas ImageData expects straight alpha. Convert the CPU buffer in place.
#[cfg(any(test, target_arch = "wasm32"))]
fn straight_alpha(pixels: &mut [u8]) {
    for pixel in pixels.as_chunks_mut::<4>().0 {
        let alpha = u16::from(pixel[3]);
        if alpha > 0 && alpha < 255 {
            for channel in &mut pixel[..3] {
                *channel = ((u16::from(*channel) * 255 + alpha / 2) / alpha) as u8;
            }
        }
    }
}

#[test]
fn canvas_colors_preserve_alpha_and_opaque_pixels() {
    let mut pixels = [0, 0, 0, 0, 128, 64, 32, 128, 12, 13, 14, 255];
    straight_alpha(&mut pixels);
    assert_eq!(pixels, [0, 0, 0, 0, 255, 128, 64, 128, 12, 13, 14, 255]);
}
