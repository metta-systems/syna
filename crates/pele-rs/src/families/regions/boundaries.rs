//! Pele's seeded Cynefin fold, horizon and cliff. Sample each shared edge
//! once so neighboring domains use exactly the same vertices.
use super::*;

fn random(seed: u32) -> f64 {
    let mut state = seed.wrapping_add(0x6d2b79f5);
    state = (state ^ (state >> 15)).wrapping_mul(state | 1);
    state ^= state.wrapping_add((state ^ (state >> 7)).wrapping_mul(state | 61));
    f64::from(state ^ (state >> 14)) / 4294967296.
}

fn wave(from: f64, to: f64, center: f64, seed: u32, vertical: bool) -> Vec<Point> {
    let (point_step, control_step, shift) = if vertical { (17, 31, 7) } else { (23, 37, 11) };
    let position = |index: u32| from + (to - from) * f64::from(index) / 4.;
    let across = |index: u32| {
        if (from == 0. && index == 4) || (from != 0. && index == 0) {
            center
        } else {
            center + random(seed + index * point_step) * 16. - 8.
        }
    };
    let point = |along, cross| {
        if vertical {
            [cross, along]
        } else {
            [along, cross]
        }
    };
    let mut points = vec![point(from, across(0))];
    for index in 0..4 {
        let mid = (position(index) + position(index + 1)) / 2.;
        let offset =
            if index % 2 == 0 { 12. } else { -12. } * random(seed + index * control_step + shift);
        cubic(
            &mut points,
            point(mid, across(index) + offset),
            point(mid, across(index + 1) - offset),
            point(position(index + 1), across(index + 1)),
        );
    }
    points
}

pub(super) fn regions(drawing: &mut Drawing, half: f64) {
    let seed = "pele"
        .bytes()
        .fold(0u32, |hash, byte| hash * 31 + u32::from(byte));
    let fold = wave(0., half, 400., seed, true);
    let west = wave(0., 400., half, seed + 100, false);
    let east = wave(400., 800., half, seed + 200, false);
    let mut cliff = vec![[400., half]];
    cubic(
        &mut cliff,
        [424., 1.2 * half],
        [364., 1.55 * half],
        [412., 1.75 * half],
    );
    cubic(
        &mut cliff,
        [376., 1.85 * half],
        [407.2, 1.95 * half],
        [400., 2. * half],
    );
    let mut region = |index, corner, first: &[Point], second: &[Point]| {
        let mut points = vec![corner];
        points.extend(first);
        points.extend(second.iter().rev());
        drawing.add(
            "pele-cynefin-region",
            0.,
            0.,
            Geometry::Path {
                points,
                closed: true,
            },
            Some(translucent(series(index), 32)),
            Some(BORDER),
        );
    };
    let east: Vec<_> = east.into_iter().rev().collect();
    let cliff: Vec<_> = cliff.into_iter().rev().collect();
    region(0, [0., 0.], &fold, &west);
    region(1, [800., 0.], &east, &fold);
    region(2, [800., 2. * half], &cliff, &east);
    region(3, [0., 2. * half], &west, &cliff);
    drawing.line("pele-cynefin-cliff", cliff, LINE);
}
