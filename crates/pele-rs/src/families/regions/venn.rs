use {
    super::*,
    core::f64::consts::{PI, TAU},
};

#[derive(Clone, Debug, PartialEq)]
pub struct Region {
    pub sets: Vec<String>,
    pub label: String,
    pub size: f64,
    pub text: Vec<(String, String)>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Venn {
    pub regions: Vec<Region>,
    pub styles: BTreeMap<String, ChartStyle>,
}

pub(in crate::families) fn parse(lines: Vec<Statement>) -> Result<Diagram, Error> {
    let mut chart = Venn::default();
    let mut ids = BTreeMap::new();
    for line in &lines {
        let (key, body) = line.parts();
        match key {
            "set" | "union" => {
                let (body, size) = match body.rsplit_once(':') {
                    Some((name, size)) if !size.contains(']') => (name, Some(line.number(size)?)),
                    _ => (body, None),
                };
                let (members, label) = named(line, body)?;
                let sets: Vec<_> = list(members)
                    .map(|name| unquote(name).to_string())
                    .collect();
                if (key == "set" && sets.len() != 1)
                    || (key == "union" && sets.len() < 2)
                    || sets.iter().any(String::is_empty)
                {
                    return Err(line.error(ErrorKind::Semantic, "invalid Venn membership"));
                }
                if key == "set" {
                    ids.insert(sets[0].clone(), ());
                }
                if ids.len() > 64 || sets.len() > 64 || chart.regions.len() >= 512 {
                    return Err(line.error(ErrorKind::Limit, "Venn layout limit exceeded"));
                }
                let size = size.unwrap_or(10. / (sets.len() as f64).powi(2));
                let label = if key == "union" && !body.contains('[') {
                    ""
                } else {
                    label
                };
                chart.regions.push(Region {
                    sets,
                    label: label.into(),
                    size,
                    text: Vec::new(),
                });
            }
            "text" => {
                let region = chart
                    .regions
                    .last_mut()
                    .ok_or_else(|| line.error(ErrorKind::Semantic, "text requires a set"))?;
                let (id, label) = named(line, body)?;
                region.text.push((id.into(), label.into()));
            }
            "style" => {
                let (id, style) = body
                    .split_once(char::is_whitespace)
                    .ok_or_else(|| line.syntax("missing Venn style"))?;
                chart
                    .styles
                    .entry(id.into())
                    .or_default()
                    .update(line, style)?;
            }
            _ => return Err(line.syntax("expected set, union, text or style")),
        }
    }
    for (region, line) in chart.regions.iter().zip(
        lines
            .iter()
            .filter(|line| matches!(line.parts().0, "set" | "union")),
    ) {
        if region.sets.iter().any(|name| !ids.contains_key(name)) {
            return Err(line.error(ErrorKind::Semantic, "unknown Venn set"));
        }
    }
    Ok(Diagram::Venn(chart))
}

#[derive(Clone, Copy)]
struct Circle {
    x: f64,
    y: f64,
    radius: f64,
}

// Pele layout.ts inverts the circular lens area with bounded bisection.
fn distance(first: f64, second: f64, area: f64) -> f64 {
    let mut low = (first - second).abs();
    let mut high = first + second;
    if area <= 0. {
        return high;
    }
    if area >= PI * first.min(second).powi(2) {
        return low;
    }
    for _ in 0..48 {
        let middle = (low + high) / 2.;
        let sector = |radius: f64, other: f64| {
            let cosine =
                (middle * middle + radius * radius - other * other) / (2. * middle * radius);
            radius * radius * cosine.clamp(-1., 1.).acos()
        };
        let triangle = ((first + second - middle)
            * (middle + first - second)
            * (middle - first + second)
            * (middle + first + second))
            .max(0.)
            .sqrt()
            / 2.;
        if sector(first, second) + sector(second, first) - triangle > area {
            low = middle
        } else {
            high = middle
        }
    }
    (low + high) / 2.
}

// Maximize clearance from the outlines, inside the chosen sets and outside
// all others. Start on a grid in the smallest circle, then refine locally.
fn spot(circles: &[Circle], members: &[usize]) -> (f64, f64, f64) {
    let mut inside = vec![false; circles.len()];
    let mut smallest = circles[members[0]];
    let (mut center_x, mut center_y) = (0., 0.);
    for &index in members {
        inside[index] = true;
        let circle = circles[index];
        if circle.radius < smallest.radius {
            smallest = circle
        }
        center_x += circle.x / members.len() as f64;
        center_y += circle.y / members.len() as f64;
    }
    let margin = |x: f64, y: f64| {
        circles
            .iter()
            .zip(&inside)
            .map(|(circle, member)| {
                let clearance = circle.radius - (x - circle.x).hypot(y - circle.y);
                if *member { clearance } else { -clearance }
            })
            .fold(f64::INFINITY, f64::min)
    };
    let mut best = (center_x, center_y, margin(center_x, center_y));
    let mut step = smallest.radius / 10.;
    for row in -10..=10 {
        for column in -10..=10 {
            if row * row + column * column > 100 {
                continue;
            }
            let x = smallest.x + f64::from(column) * step;
            let y = smallest.y + f64::from(row) * step;
            let score = margin(x, y);
            if score > best.2 {
                best = (x, y, score)
            }
        }
    }
    for _ in 0..40 {
        let before = best.2;
        for direction in 0..8 {
            let angle = f64::from(direction) * TAU / 8.;
            let x = best.0 + step * angle.cos();
            let y = best.1 + step * angle.sin();
            let score = margin(x, y);
            if score > best.2 {
                best = (x, y, score)
            }
        }
        if before == best.2 {
            step /= 2.
        }
        if step < smallest.radius * 1e-6 {
            break;
        }
    }
    best
}

fn layout(sizes: &[f64], members: &[Vec<usize>], regions: &[Region]) -> Vec<Circle> {
    let count = sizes.len();
    let largest = sizes.iter().copied().fold(0., f64::max);
    let scale = 10000. * PI
        / if largest > 0. {
            largest.max(1e-200)
        } else {
            10.
        };
    let mut circles: Vec<_> = sizes
        .iter()
        .map(|size| Circle {
            x: 0.,
            y: 0.,
            radius: (size.max(0.) * scale / PI).sqrt().max(30.),
        })
        .collect();
    let mut overlaps = vec![vec![None; count]; count];
    for (indices, region) in members.iter().zip(regions) {
        for (position, &first) in indices.iter().enumerate() {
            for &second in &indices[position + 1..] {
                let target = &mut overlaps[first.min(second)][first.max(second)];
                if indices.len() == 2 {
                    *target = Some(region.size)
                } else {
                    target.get_or_insert(sizes[first].min(sizes[second]) / 4.);
                }
            }
        }
    }
    let mut desired = vec![vec![0.; count]; count];
    for first in 0..count {
        for second in first + 1..count {
            let (left, right) = (circles[first].radius, circles[second].radius);
            desired[first][second] = overlaps[first][second].map_or(left + right + 15., |area| {
                distance(left, right, area * scale)
            });
        }
    }
    if count == 2 {
        circles[1].x = desired[0][1]
    }
    if count == 3 {
        let triple = members.iter().any(|indices| indices.len() == 3);
        let mut base = desired[0][1];
        let mut left = desired[0][2];
        let mut right = desired[1][2];
        for _ in 0..40 {
            let x = if base > 0. {
                (base * base + left * left - right * right) / (2. * base)
            } else {
                0.
            };
            circles[1].x = base;
            circles[2].x = x.clamp(-left, left);
            circles[2].y = (left * left - x * x).max(0.).sqrt();
            if !triple || spot(&circles, &[0, 1, 2]).2 > 12. {
                break;
            }
            base *= 0.94;
            left *= 0.94;
            right *= 0.94;
        }
    }
    if count > 3 {
        let ring = circles
            .iter()
            .map(|circle| 2. * circle.radius + 15.)
            .sum::<f64>()
            / TAU;
        for (index, circle) in circles.iter_mut().enumerate() {
            let angle = TAU * index as f64 / count as f64;
            circle.x = ring * angle.sin();
            circle.y = -ring * angle.cos();
        }
        let mut shifts = vec![(0., 0., 0u32); count];
        for _ in 0..300 {
            shifts.fill((0., 0., 0));
            for first in 0..count {
                for second in first + 1..count {
                    let dx = circles[second].x - circles[first].x;
                    let dy = circles[second].y - circles[first].y;
                    let length = dx.hypot(dy).max(1e-9);
                    let target = desired[first][second];
                    if overlaps[first][second].is_none() && length >= target {
                        continue;
                    }
                    let factor = (length - target) / (2. * length);
                    for (index, sign) in [(first, 1.), (second, -1.)] {
                        shifts[index].0 += sign * factor * dx;
                        shifts[index].1 += sign * factor * dy;
                        shifts[index].2 += 1;
                    }
                }
            }
            for (circle, &(dx, dy, pulls)) in circles.iter_mut().zip(&shifts) {
                if pulls > 0 {
                    circle.x += dx / f64::from(pulls);
                    circle.y += dy / f64::from(pulls)
                }
            }
        }
    }
    circles
}

impl Venn {
    pub(in crate::families) fn draw(&self) -> Drawing {
        let mut drawing = Drawing::new("venn");
        let mut ids = BTreeMap::new();
        let mut sizes = Vec::new();
        for region in &self.regions {
            for id in &region.sets {
                let index = *ids.entry(id).or_insert_with(|| {
                    sizes.push(10.);
                    sizes.len() - 1
                });
                if region.sets.len() == 1 {
                    sizes[index] = region.size
                }
            }
        }
        let members: Vec<Vec<_>> = self
            .regions
            .iter()
            .map(|region| region.sets.iter().map(|id| ids[id]).collect())
            .collect();
        let mut circles = layout(&sizes, &members, &self.regions);
        let left = circles
            .iter()
            .map(|circle| circle.x - circle.radius)
            .fold(0., f64::min);
        let top = circles
            .iter()
            .map(|circle| circle.y - circle.radius)
            .fold(0., f64::min);
        let mut right = 0_f64;
        let mut bottom = 0_f64;
        for (index, circle) in circles.iter_mut().enumerate() {
            circle.x -= left;
            circle.y -= top;
            right = right.max(circle.x + circle.radius);
            bottom = bottom.max(circle.y + circle.radius);
            let name = ids.iter().find(|(_, value)| **value == index).unwrap().0;
            let style = self.styles.get(*name).cloned().unwrap_or_default();
            let ink = style.fill.unwrap_or_else(|| series(index));
            let element = drawing.add(
                "pele-venn-set",
                circle.x,
                circle.y,
                Geometry::Circle {
                    radius: circle.radius,
                },
                Some(translucent(ink, 51)),
                Some(style.stroke.unwrap_or(ink)),
            );
            element.id = (*name).clone();
            element.stroke_width = style.stroke_width.unwrap_or(1.);
        }
        for (region, indices) in self.regions.iter().zip(members) {
            if region.label.is_empty() && region.text.is_empty() {
                continue;
            }
            let (x, y, margin) = spot(&circles, &indices);
            let id = region.sets.join(",");
            let color = self
                .styles
                .get(&id)
                .and_then(|style| style.color)
                .unwrap_or(FG);
            let size = if width(&region.label, 14.) > 2. * margin {
                11.
            } else {
                14.
            };
            let top = y + 5. - region.text.len() as f64 * 8.;
            drawing
                .text("pele-venn-region", x, top, &region.label, size, color)
                .id = id;
            for (index, (name, label)) in region.text.iter().enumerate() {
                let ink = self
                    .styles
                    .get(name)
                    .and_then(|style| style.color)
                    .unwrap_or(MUTED);
                drawing
                    .text(
                        "pele-venn-text",
                        x,
                        top + 16. * (index + 1) as f64,
                        label,
                        12.,
                        ink,
                    )
                    .id = name.clone();
            }
        }
        drawing.bounds(right, bottom);
        drawing
    }
}
