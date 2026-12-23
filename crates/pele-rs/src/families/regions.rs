use {
    super::*,
    crate::{drawing::*, metrics::width},
    std::collections::BTreeMap,
};

mod boundaries;
mod venn;
pub(super) use venn::parse as venn;
pub use venn::*;

#[derive(Clone, Debug, PartialEq)]
pub struct QuadrantPoint {
    pub label: String,
    pub class: String,
    pub position: [f64; 2],
    pub style: ChartStyle,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Quadrant {
    pub axes: [[String; 2]; 2],
    pub titles: [String; 4],
    pub points: Vec<QuadrantPoint>,
    pub width: u32,
    pub height: u32,
}

pub(super) fn quadrant(lines: Vec<Statement>, config: Config) -> Result<Diagram, Error> {
    let mut chart = Quadrant {
        width: config.quadrant_width.unwrap_or(500).max(160),
        height: config.quadrant_height.unwrap_or(500).max(160),
        ..Quadrant::default()
    };
    let mut classes = BTreeMap::<&str, ChartStyle>::new();
    for line in &lines {
        if let ("classDef", body) = line.parts() {
            let (class, attributes) = body
                .split_once(char::is_whitespace)
                .ok_or_else(|| line.syntax("missing class style"))?;
            classes.entry(class).or_default().update(line, attributes)?;
        }
    }
    for line in &lines {
        let (key, body) = line.parts();
        match key {
            "classDef" => continue,
            "x-axis" | "y-axis" => {
                let (low, high) = body.split_once("-->").unwrap_or((body, ""));
                chart.axes[usize::from(key == "y-axis")] =
                    [unquote(low).into(), unquote(high).into()];
            }
            "quadrant-1" | "quadrant-2" | "quadrant-3" | "quadrant-4" => {
                chart.titles[(key.as_bytes()[9] - b'1') as usize] = unquote(body).into()
            }
            _ => {
                let invalid = || line.syntax("expected label: [x, y]");
                let (name, rest) = line.text.split_once('[').ok_or_else(invalid)?;
                let name = name.trim().strip_suffix(':').ok_or_else(invalid)?;
                let (label, class) = name.split_once(":::").unwrap_or((name, ""));
                let (pair, attributes) = rest.split_once(']').ok_or_else(invalid)?;
                let (x, y) = pair.split_once(',').ok_or_else(invalid)?;
                let mut style = classes.get(class).cloned().unwrap_or_default();
                style.update(line, attributes.trim())?;
                chart.points.push(QuadrantPoint {
                    label: unquote(label).into(),
                    class: class.into(),
                    position: [line.number(x)?, line.number(y)?],
                    style,
                });
            }
        }
    }
    Ok(Diagram::Quadrant(chart))
}

impl Quadrant {
    pub(super) fn draw(&self) -> Drawing {
        let mut drawing = Drawing::new("quadrantChart");
        let span = f64::from(self.width);
        let rise = f64::from(self.height);
        let left = self.axes[1]
            .iter()
            .map(|text| width(text, 14.) + 12.)
            .fold(20., f64::max);
        let top = 20.;
        for (index, (column, row)) in [(1., 0.), (0., 0.), (0., 1.), (1., 1.)]
            .into_iter()
            .enumerate()
        {
            let x = left + column * span / 2.;
            let y = top + row * rise / 2.;
            drawing
                .rect(
                    "pele-quadrant",
                    [x, y, span / 2., rise / 2.],
                    0.,
                    translucent(series(index), 42),
                )
                .stroke = Some(BORDER);
            let center = if self.points.is_empty() {
                rise / 4. + 5.
            } else {
                22.
            };
            drawing.text(
                "pele-label",
                x + span / 4.,
                y + center,
                &self.titles[index],
                15.,
                FG,
            );
        }
        for index in 0..2 {
            drawing.text(
                "pele-axis-label",
                left + (index as f64 + 0.5) * span / 2.,
                top + rise + 26.,
                &self.axes[0][index],
                14.,
                FG,
            );
            drawing.text(
                "pele-axis-label",
                left / 2.,
                top + (1.5 - index as f64) * rise / 2.,
                &self.axes[1][index],
                14.,
                FG,
            );
        }
        let mut occupied = Vec::<(f64, f64, f64)>::new();
        for point in &self.points {
            let [x, y] = point.position;
            if !(0. ..=1.).contains(&x) || !(0. ..=1.).contains(&y) {
                continue;
            }
            let x = left + span * x;
            let y = top + rise * (1. - y);
            let radius = point.style.radius.unwrap_or(5.);
            let element = drawing.add(
                "pele-point",
                x,
                y,
                Geometry::Circle { radius },
                Some(point.style.color.unwrap_or(FG)),
                point.style.stroke,
            );
            element.stroke_width = point.style.stroke_width.unwrap_or(1.);
            element.id = point.label.clone();
            if !point.class.is_empty() {
                element.class.push(' ');
                element.class.push_str(&point.class)
            }
            let half = width(&point.label, 13.) / 2.;
            let label_x = x.max(left + half).min(left + span - half);
            let above = y - radius - 6.;
            let below = y + radius + 16.;
            let label_y = if above < top + 12.
                || (occupied.len() < 300
                    && occupied.iter().any(|&(other_x, other_y, other_half)| {
                        (other_x - label_x).abs() < half + other_half + 4.
                            && (other_y - above).abs() < 16.
                    })) {
                below
            } else {
                above
            };
            occupied.push((label_x, label_y, half));
            drawing.text("pele-point-labels", label_x, label_y, &point.label, 13., FG);
        }
        drawing.bounds(left + span + 20., top + rise + 40.);
        drawing
    }
}

// Order follows Pele's four quadrants clockwise, then the central domain.
const DOMAINS: [(&str, &str, &str); 5] = [
    ("complex", "Probe → Sense → Respond", "Emergent Practices"),
    ("complicated", "Sense → Analyse → Respond", "Good Practices"),
    ("clear", "Sense → Categorise → Respond", "Best Practices"),
    ("chaotic", "Act → Sense → Respond", "Novel Practices"),
    ("confusion", "", "Disorder"),
];

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Cynefin {
    pub items: [Vec<String>; 5],
    pub transitions: Vec<Transition>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Transition {
    pub from: usize,
    pub to: usize,
    pub label: String,
}

pub(super) fn cynefin(lines: Vec<Statement>) -> Result<Diagram, Error> {
    let mut chart = Cynefin::default();
    let mut current: Option<usize> = None;
    for line in &lines {
        let domain = |name: &str| {
            DOMAINS
                .iter()
                .position(|(id, _, _)| *id == name.trim())
                .ok_or_else(|| line.syntax("unknown Cynefin domain"))
        };
        if line.text.starts_with('"') && line.text.ends_with('"') {
            let index = current.ok_or_else(|| line.syntax("item needs a domain"))?;
            chart.items[index].push(unquote(&line.text).into());
        } else if let Some((from, rest)) = line.text.split_once("-->") {
            let (to, label) = rest.split_once(':').unwrap_or((rest, ""));
            let (from, to) = (domain(from)?, domain(to)?);
            if from != to {
                chart.transitions.push(Transition {
                    from,
                    to,
                    label: unquote(label).into(),
                })
            }
            current = None;
        } else {
            let index = domain(line.text.trim_end_matches(':'))?;
            chart.items[index].clear();
            current = Some(index);
        }
    }
    Ok(Diagram::Cynefin(chart))
}

impl Cynefin {
    pub(super) fn draw(&self) -> Drawing {
        let mut drawing = Drawing::new("cynefin");
        let rows = self
            .items
            .iter()
            .map(|items| items.iter().map(|text| wrap(text, 24).len()).sum::<usize>())
            .max()
            .unwrap_or(0);
        let half = 190. + rows as f64 * 40.;
        let centers = [
            [164., half * 0.5],
            [636., half * 0.5],
            [636., half * 1.5],
            [164., half * 1.5],
            [400., half],
        ];
        boundaries::regions(&mut drawing, half);
        for (index, [x, y]) in centers.into_iter().enumerate() {
            if index == 4 {
                let radius = 74.
                    + self.items[4]
                        .iter()
                        .take(3)
                        .map(|name| wrap(name, 24).len() as f64 * 12.)
                        .sum::<f64>();
                drawing
                    .rect(
                        "pele-cynefin-region",
                        [280., half - radius, 240., radius * 2.],
                        64.,
                        BG,
                    )
                    .stroke = Some(series(4));
            }
            let (name, decision, practice) = DOMAINS[index];
            let mut title = name.to_owned();
            title[..1].make_ascii_uppercase();
            let mut top = y - if index == 4 { 40. } else { half * 0.37 };
            drawing
                .text("pele-cynefin-domain", x, top, title, 18., FG)
                .id = name.into();
            for subtitle in [decision, practice] {
                if !subtitle.is_empty() {
                    top += 20.;
                    drawing.text("pele-cynefin-subtitle", x, top, subtitle, 13., MUTED);
                }
            }
            top += 10.;
            for item in self.items[index]
                .iter()
                .take(if index == 4 { 3 } else { usize::MAX })
            {
                let lines = wrap(item, 24);
                let height = 8. + lines.len() as f64 * 20.;
                drawing.rect("pele-node", [x - 106., top, 212., height], 4., SURFACE);
                label(&mut drawing, &lines, x, top + 4.);
                top += height + 6.;
            }
        }
        for transition in &self.transitions {
            let [start_x, start_y] = centers[transition.from];
            let [end_x, end_y] = centers[transition.to];
            let length = (end_x - start_x).hypot(end_y - start_y);
            let (dx, dy) = ((end_x - start_x) / length, (end_y - start_y) / length);
            let inset = (length * 0.35).min(124.);
            let (x, y) = (end_x - inset * dx, end_y - inset * dy);
            drawing.line(
                "pele-edge",
                [[start_x + inset * dx, start_y + inset * dy], [x, y]],
                LINE,
            );
            drawing.add(
                "pele-edge",
                x,
                y,
                Geometry::Path {
                    points: vec![
                        [0., 0.],
                        [-10. * dx + 4. * dy, -10. * dy - 4. * dx],
                        [-10. * dx - 4. * dy, -10. * dy + 4. * dx],
                    ],
                    closed: true,
                },
                Some(LINE),
                None,
            );
            drawing.text(
                "pele-edge-label",
                (start_x + end_x) / 2.,
                (start_y + end_y) / 2. - 7.,
                &transition.label,
                12.,
                FG,
            );
        }
        drawing.bounds(800., half * 2.);
        drawing
    }
}
