use super::*;

fn marker(drawing: &mut Drawing, kind: Marker, point: Point, side: char, ink: Ink) {
    let at = |back: f64, offset: f64| match side {
        'L' => [point[0] - back, point[1] + offset],
        'R' => [point[0] + back, point[1] + offset],
        'T' => [point[0] + offset, point[1] - back],
        _ => [point[0] + offset, point[1] + back],
    };
    let ring = |drawing: &mut Drawing, back, radius| {
        let [x, y] = at(back, 0.);
        drawing.add(
            "pele-marker",
            x,
            y,
            Geometry::Circle { radius },
            Some(BG),
            Some(ink),
        );
    };
    let bar = |drawing: &mut Drawing, back| {
        drawing.line("pele-marker", [at(back, -5.), at(back, 5.)], ink)
    };
    match kind {
        Marker::None => {}
        Marker::Arrow => arrow(drawing, at(10., 0.), point, ink),
        Marker::Circle => ring(drawing, 5., 5.),
        Marker::Cross => {
            for offset in [-5., 5.] {
                drawing.line("pele-marker", [at(0., offset), at(10., -offset)], ink);
            }
        }
        Marker::OpenArrow => drawing.line("pele-marker", [at(11., -5.), point, at(11., 5.)], ink),
        Marker::Inheritance | Marker::Composition | Marker::Aggregation => {
            let mut points = vec![point, at(13., -6.)];
            if kind != Marker::Inheritance {
                points.push(at(24., 0.));
            }
            points.push(at(13., 6.));
            drawing.add(
                "pele-marker",
                0.,
                0.,
                Geometry::Path {
                    points,
                    closed: true,
                },
                Some(if kind == Marker::Composition { ink } else { BG }),
                Some(ink),
            );
        }
        Marker::Interface => ring(drawing, 7., 7.),
        Marker::Parent => {
            ring(drawing, 6., 6.);
            bar(drawing, 6.);
            drawing.line("pele-marker", [point, at(12., 0.)], ink);
        }
        Marker::OnlyOne | Marker::ZeroOrOne | Marker::OneOrMore | Marker::ZeroOrMore => {
            if matches!(kind, Marker::OneOrMore | Marker::ZeroOrMore) {
                drawing.line("pele-marker", [at(0., -6.), at(10., 0.), at(0., 6.)], ink);
            } else {
                bar(drawing, 6.);
            }
            if matches!(kind, Marker::ZeroOrOne | Marker::ZeroOrMore) {
                ring(drawing, 14., 3.5);
            } else {
                bar(drawing, 14.);
            }
        }
    }
}

fn intersects(frame: FrameBox, start: Point, end: Point) -> bool {
    start[0].min(end[0]) < frame.left + frame.width + 4.
        && start[0].max(end[0]) > frame.left - 4.
        && start[1].min(end[1]) < frame.top + frame.height + 4.
        && start[1].max(end[1]) > frame.top - 4.
}

fn distance(start: Point, end: Point) -> f64 {
    (start[0] - end[0]).abs() + (start[1] - end[1]).abs()
}

fn distributed_port(frame: FrameBox, side: char, fraction: f64, diamond: bool) -> Point {
    let axis = usize::from(matches!(side, 'L' | 'R'));
    let dimensions = [frame.width, frame.height];
    let length = dimensions[axis];
    let offset = (fraction - 0.5) * (length - 10.).max(0.);
    let mut point = frame.port(side);
    point[axis] += offset;
    if diamond && length > 0. {
        // Follow the sloped edge back from the bounding rectangle.
        point = step(point, side, -offset.abs() * dimensions[1 - axis] / length);
    }
    point
}

fn step(mut point: Point, side: char, length: f64) -> Point {
    match side {
        'R' => point[0] += length,
        'L' => point[0] -= length,
        'B' => point[1] += length,
        _ => point[1] -= length,
    }
    point
}

// Prefer a single shared gap. If another rank blocks it, try a channel
// alongside the first obstacle and finally the outside of the diagram.
fn path(
    start: Point,
    end: Point,
    sides: [char; 2],
    obstacles: &[FrameBox],
    extent: Point,
) -> Vec<Point> {
    if sides[0] == sides[1] {
        let outside = step(start, sides[0], 26.);
        let corner = step(end, sides[1], 26.);
        return vec![start, outside, corner, end];
    }
    let axis = usize::from(matches!(sides[0], 'T' | 'B'));
    let mid = (start[axis] + end[axis]) / 2.;
    let mut first = start;
    let mut second = end;
    first[axis] = mid;
    second[axis] = mid;
    let direct = vec![start, first, second, end];
    let Some(blocked) = obstacles.iter().find(|frame| {
        direct
            .windows(2)
            .any(|segment| intersects(**frame, segment[0], segment[1]))
    }) else {
        return direct;
    };
    let from = step(start, sides[0], 24.);
    let to = step(end, sides[1], 24.);
    let cross = 1 - axis;
    let low = [blocked.left, blocked.top][cross];
    let high = low + [blocked.width, blocked.height][cross];
    let mut best = direct;
    let mut score = f64::INFINITY;
    for channel in [low - 16., high + 16., 30., extent[cross] - 30.] {
        let mut enter = from;
        let mut leave = to;
        enter[cross] = channel;
        leave[cross] = channel;
        let route = [start, from, enter, leave, to, end];
        let cost = route
            .windows(2)
            .map(|pair| {
                distance(pair[0], pair[1])
                    + 100_000.
                        * obstacles
                            .iter()
                            .filter(|frame| intersects(**frame, pair[0], pair[1]))
                            .count() as f64
            })
            .sum::<f64>();
        if cost < score {
            score = cost;
            best = route.to_vec();
        }
    }
    best
}

fn sides(source: FrameBox, target: FrameBox, horizontal: bool) -> [char; 2] {
    let right = source.left + source.width <= target.left;
    let left = target.left + target.width <= source.left;
    let below = source.top + source.height <= target.top;
    let above = target.top + target.height <= source.top;
    if (horizontal || !(above || below)) && (right || left) {
        if right { ['R', 'L'] } else { ['L', 'R'] }
    } else if below {
        ['B', 'T']
    } else if above {
        ['T', 'B']
    } else {
        ['R', 'R']
    }
}

fn stroke(drawing: &mut Drawing, edge: &GraphEdge, points: &[Point], ink: Ink, budget: &mut usize) {
    let width = edge.style.stroke_width.unwrap_or(1.5);
    let mut draw = |points: Vec<Point>| {
        let element = drawing.add(
            "pele-edge",
            0.,
            0.,
            Geometry::Path {
                points,
                closed: false,
            },
            None,
            Some(ink),
        );
        element.stroke_width = width;
        element.id = edge.id.clone();
    };
    if !edge.dashed {
        draw(points.to_vec());
        return;
    }
    for pair in points.windows(2) {
        let [start, end] = [pair[0], pair[1]];
        let length = distance(start, end);
        if length == 0. {
            continue;
        }
        let count = (length / 10.).ceil() as usize;
        if count > *budget {
            draw(vec![start, end]);
            continue;
        }
        *budget -= count;
        let point = |offset: f64| {
            core::array::from_fn(|axis| {
                start[axis] + (end[axis] - start[axis]) * offset.min(length) / length
            })
        };
        for index in 0..count {
            let offset = index as f64 * 10.;
            draw(vec![point(offset), point(offset + 5.)]);
        }
    }
}

impl LayeredGraph {
    pub(super) fn route(&self, drawing: &mut Drawing, frames: &[FrameBox], owners: &[usize]) {
        let horizontal = matches!(self.direction.as_str(), "LR" | "RL");
        let mut ports = BTreeMap::<(usize, char), Vec<(usize, usize)>>::new();
        let mut links = Vec::new();
        let mut ends = vec![[[0.; 2]; 2]; self.edges.len()];
        for (index, edge) in self.edges.iter().enumerate() {
            let source = owners[edge.source];
            let target = owners[edge.target];
            if edge.invisible || source == target && edge.source != edge.target {
                continue;
            }
            let sides = sides(frames[source], frames[target], horizontal);
            ports
                .entry((source, sides[0]))
                .or_default()
                .push((index, 0));
            ports
                .entry((target, sides[1]))
                .or_default()
                .push((index, 1));
            links.push((index, source, target, sides));
        }
        for ((index, side), mut connections) in ports {
            let frame = frames[index];
            let axis = usize::from(matches!(side, 'L' | 'R'));
            connections.sort_by(|&(left, first), &(right, second)| {
                let coordinate = |number: usize, end| {
                    let edge = &self.edges[number];
                    frames[owners[if end == 0 { edge.target } else { edge.source }]].center()[axis]
                };
                coordinate(left, first).total_cmp(&coordinate(right, second))
            });
            let count = connections.len() as f64;
            for (slot, (edge, end)) in connections.into_iter().enumerate() {
                let fraction = (slot as f64 + 1.) / (count + 1.);
                ends[edge][end] =
                    distributed_port(frame, side, fraction, self.nodes[index].shape == "diamond");
            }
        }
        let mut dash_budget = 32_768;
        let mut labels = Vec::new();
        let extent = [f64::from(drawing.width), f64::from(drawing.height)];
        for (index, source, target, sides) in links {
            let edge = &self.edges[index];
            let obstacles: Vec<_> = frames
                .iter()
                .enumerate()
                .filter(|(other, _)| {
                    *other != source
                        && *other != target
                        && owners[*other] == *other
                        && self.nodes[*other].shape != "group"
                })
                .map(|(_, frame)| *frame)
                .collect();
            let [start, end] = ends[index];
            let points = path(start, end, sides, &obstacles, extent);
            let ink = edge.style.stroke.unwrap_or(LINE);
            stroke(drawing, edge, &points, ink, &mut dash_budget);
            for side in 0..2 {
                let value = &edge.multiplicities[side];
                if !value.is_empty() {
                    let [mut x, mut y] = step(ends[index][side], sides[side], 26.);
                    if matches!(sides[side], 'L' | 'R') {
                        y -= 7.;
                    } else {
                        x += crate::metrics::width(value, 12.) / 2. + 6.;
                    }
                    drawing.text("pele-multiplicity", x, y, value, 12., ink);
                }
                marker(
                    drawing,
                    edge.markers[side],
                    ends[index][side],
                    sides[side],
                    ink,
                );
            }
            if !edge.label.is_empty() {
                let lines = wrap(&edge.label, 20);
                let width = text_width(&lines) + 10.;
                let height = lines.len() as f64 * 16. + 4.;
                let mut best = FrameBox::default();
                let mut score = f64::INFINITY;
                for pair in points.windows(2) {
                    for fraction in [0.5, 0.35, 0.65] {
                        let center = |axis: usize| {
                            pair[0][axis] * (1. - fraction) + pair[1][axis] * fraction
                        };
                        let frame = FrameBox {
                            left: (center(0) - width / 2.).clamp(0., (extent[0] - width).max(0.)),
                            top: (center(1) - height / 2.).clamp(0., (extent[1] - height).max(0.)),
                            width,
                            height,
                        };
                        let overlaps = |other: FrameBox| {
                            intersects(
                                other,
                                [frame.left, frame.top],
                                [frame.left + width, frame.top + height],
                            )
                        };
                        let cost = 100_000.
                            * (obstacles
                                .iter()
                                .copied()
                                .filter(|other| overlaps(*other))
                                .count()
                                + usize::from(overlaps(frames[source]))
                                + usize::from(overlaps(frames[target]))
                                + labels
                                    .iter()
                                    .filter(|(prior, _, _)| overlaps(*prior))
                                    .count()) as f64
                            - distance(pair[0], pair[1]);
                        if cost < score {
                            score = cost;
                            best = frame;
                        }
                    }
                }
                labels.push((best, lines, edge.style.color.unwrap_or(FG)));
            }
        }
        for (frame, lines, ink) in labels {
            drawing.rect("pele-edge-bg", frame.bounds(), 3., BG);
            for (index, line) in lines.iter().enumerate() {
                drawing.text(
                    "pele-edge-label",
                    frame.center()[0],
                    frame.top + 14. + index as f64 * 16.,
                    line,
                    13.,
                    ink,
                );
            }
        }
    }
}

#[test]
fn split_connectors_meet_the_diamond_outline() {
    let frame = FrameBox {
        left: 12.,
        top: 24.,
        width: 150.,
        height: 60.,
    };
    for side in ['L', 'R', 'T', 'B'] {
        for fraction in [1. / 3., 2. / 3.] {
            let [x, y] = distributed_port(frame, side, fraction, true);
            let [center_x, center_y] = frame.center();
            let radius = (x - center_x).abs() / frame.width + (y - center_y).abs() / frame.height;
            assert!((radius - 0.5).abs() < 1e-10);
        }
    }
}
