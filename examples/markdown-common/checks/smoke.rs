use super::Size;

pub(super) const TARGET: Size = Size {
    width: 520.,
    height: 600.,
};

pub(super) fn resized(size: Size, scale: f64) -> bool {
    // At fractional scale XWayland can round the requested extent down by a physical pixel.
    let close = |actual: f32, target: f32| (f64::from(actual - target) * scale).round().abs() <= 1.;
    close(size.width, TARGET.width) && close(size.height, TARGET.height)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn resize_accepts_pixel_rounding_but_rejects_stale_sizes() {
        let scale = 1.7;
        let actual = Size {
            width: 883. / scale,
            height: 1019. / scale,
        };
        assert!(resized(TARGET, 1.));
        assert!(resized(actual, scale.into()));
        assert!(!resized(
            Size {
                width: 800.,
                ..actual
            },
            scale.into()
        ));
        assert!(!resized(
            Size {
                height: 598.,
                ..actual
            },
            scale.into()
        ));
    }
}
