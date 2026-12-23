use {
    super::*,
    crate::{drawing::*, metrics::width},
    core::f64::consts::TAU,
    std::collections::BTreeMap,
};

#[derive(Clone, Debug, PartialEq)]
pub struct Curve {
    pub id: String,
    pub label: String,
    pub values: Vec<f64>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Radar {
    pub axes: Vec<(String, String)>,
    pub curves: Vec<Curve>,
    pub min: f64,
    pub max: Option<f64>,
    pub ticks: usize,
    pub polygon: bool,
    pub legend: bool,
    pub axis_scale: f64,
    pub tension: f64,
}

pub(super) fn radar(lines: Vec<Statement>, config: Config) -> Result<Diagram, Error> {
    let mut chart = Radar {
        axes: Vec::new(),
        curves: Vec::new(),
        min: 0.,
        max: None,
        ticks: 5,
        polygon: false,
        legend: true,
        axis_scale: config.radar_scale.unwrap_or(1.),
        tension: config.tension.unwrap_or(0.17),
    };
    let mut curves = Vec::new();
    for line in &lines {
        let (key, body) = line.parts();
        match key {
            "axis" => {
                for entry in list(body) {
                    let (id, label) = named(line, entry)?;
                    if id.contains(char::is_whitespace) {
                        return Err(line.syntax("expected comma between axes"));
                    }
                    chart.axes.push((id.into(), label.into()));
                }
            }
            "curve" => curves.push(line),
            "min" => chart.min = line.number(body)?,
            "max" => chart.max = Some(line.number(body)?),
            "ticks" => {
                chart.ticks = body
                    .parse::<usize>()
                    .map_err(|_| line.syntax("invalid tick count"))?
                    .min(32)
            }
            "graticule" if matches!(body, "circle" | "polygon") => {
                chart.polygon = body == "polygon"
            }
            "showLegend" => {
                chart.legend = body
                    .parse()
                    .map_err(|_| line.syntax("expected true or false"))?
            }
            _ => return Err(line.syntax("invalid radar statement")),
        }
    }
    for line in curves {
        let (name, body) = line
            .parts()
            .1
            .strip_suffix('}')
            .and_then(|text| text.split_once('{'))
            .ok_or_else(|| line.syntax("expected curve values in braces"))?;
        let (id, label) = named(line, name)?;
        let mut references = BTreeMap::new();
        let mut values = Vec::new();
        for entry in list(body) {
            if let Ok(value) = line.number(entry) {
                values.push(value)
            } else {
                let (axis, value) = entry
                    .split_once(':')
                    .or_else(|| entry.split_once(char::is_whitespace))
                    .ok_or_else(|| line.syntax("expected axis reference"))?;
                references.entry(axis.trim()).or_insert(line.number(value)?);
            }
        }
        if !references.is_empty() {
            if !values.is_empty() || chart.axes.is_empty() {
                return Err(line.syntax("expected one reference per axis"));
            }
            for (axis, _) in &chart.axes {
                values.push(
                    *references.get(axis.as_str()).ok_or_else(|| {
                        line.error(ErrorKind::Semantic, "missing radar axis value")
                    })?,
                );
            }
        }
        chart.curves.push(Curve {
            id: id.into(),
            label: label.into(),
            values,
        });
    }
    Ok(Diagram::Radar(chart))
}

fn legend(drawing: &mut Drawing, left: f64, top: f64, label: &str, ink: Ink) -> f64 {
    let advance = width(label, 14.);
    drawing.rect("pele-legend-item", [left, top, 12., 12.], 2., ink);
    drawing.text(
        "pele-label",
        left + 20. + advance / 2.,
        top + 11.,
        label,
        14.,
        FG,
    );
    left + 20. + advance
}

// Closed Catmull-Rom curve from Pele's circular graticule renderer.
fn rounded_curve(points: &[Point], tension: f64) -> Vec<Point> {
    let count = points.len();
    let mut path = vec![points[0]];
    for index in 0..count {
        let before = points[(index + count - 1) % count];
        let start = points[index];
        let end = points[(index + 1) % count];
        let after = points[(index + 2) % count];
        let first = core::array::from_fn(|axis| start[axis] + (end[axis] - before[axis]) * tension);
        let second = core::array::from_fn(|axis| end[axis] - (after[axis] - start[axis]) * tension);
        cubic(&mut path, first, second, end);
    }
    path
}

impl Radar {
    pub(super) fn draw(&self) -> Drawing {
        let mut drawing = Drawing::new("radar");
        let count = self.axes.len();
        let reach = 165. * self.axis_scale;
        let middle = 210_f64.max(reach + 10.);
        let center = 200_f64.max(reach + 10.)
            + self
                .axes
                .iter()
                .map(|(_, label)| width(label, 14.) / 2.)
                .fold(0., f64::max);
        let point = |index: usize, radius: f64| {
            let angle = TAU * index as f64 / count.max(1) as f64;
            [center + radius * angle.sin(), middle - radius * angle.cos()]
        };
        for tick in 1..=self.ticks.min(32) {
            let radius = 165. * tick as f64 / self.ticks as f64;
            if self.polygon && count >= 3 {
                drawing.add(
                    "pele-graticule",
                    0.,
                    0.,
                    Geometry::Path {
                        points: (0..count).map(|index| point(index, radius)).collect(),
                        closed: true,
                    },
                    None,
                    Some(BORDER),
                );
            } else {
                drawing.add(
                    "pele-graticule",
                    center,
                    middle,
                    Geometry::Circle { radius },
                    None,
                    Some(BORDER),
                );
            }
        }
        for (index, (id, label)) in self.axes.iter().enumerate() {
            drawing.line("pele-axis", [[center, middle], point(index, reach)], BORDER);
            let [x, y] = point(index, 190.);
            drawing
                .text("pele-axis-label", x, y + 5., label, 14., FG)
                .id = id.clone();
        }
        let max = self.max.unwrap_or_else(|| {
            self.curves
                .iter()
                .flat_map(|curve| curve.values.iter().copied())
                .fold(self.min, f64::max)
        });
        let mut right = center * 2.;
        for (index, curve) in self.curves.iter().enumerate() {
            if curve.values.len() != count || count < 2 {
                continue;
            }
            let ink = series(index);
            let points: Vec<Point> = curve
                .values
                .iter()
                .enumerate()
                .map(|(axis, value)| {
                    let ratio = if max > self.min {
                        ((value - self.min) / (max - self.min)).clamp(0., 1.)
                    } else {
                        0.
                    };
                    point(axis, 165. * ratio)
                })
                .collect();
            let points = if self.polygon || count < 3 {
                points
            } else {
                rounded_curve(&points, self.tension)
            };
            let element = drawing.add(
                "pele-curve",
                0.,
                0.,
                Geometry::Path {
                    points,
                    closed: true,
                },
                Some(translucent(ink, 42)),
                Some(ink),
            );
            element.stroke_width = 2.;
            element.id = curve.id.clone();
            if self.legend {
                right = right.max(legend(
                    &mut drawing,
                    center * 2. + 24.,
                    20. + index as f64 * 26.,
                    &curve.label,
                    ink,
                ))
            }
        }
        drawing.bounds(
            right,
            (middle * 2.).max(30. + self.curves.len() as f64 * 26.),
        );
        drawing
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Plot {
    pub bar: bool,
    pub name: String,
    pub data: Vec<(f64, String)>,
    pub ink: Ink,
}

#[derive(Clone, Debug, PartialEq)]
pub struct XyChart {
    pub horizontal: bool,
    pub categories: Vec<String>,
    pub x_title: String,
    pub y_title: String,
    pub range: [f64; 2],
    pub plots: Vec<Plot>,
    pub width: u32,
    pub height: u32,
    pub show_values: bool,
    pub outside: bool,
}

fn bracketed<'a>(line: &Statement, body: &'a str) -> Result<(&'a str, &'a str), Error> {
    body.strip_suffix(']')
        .and_then(|text| text.split_once('['))
        .map(|(name, text)| (unquote(name), text))
        .ok_or_else(|| line.syntax("expected bracketed data"))
}

pub(super) fn xy(
    lines: Vec<Statement>,
    horizontal: bool,
    config: Config,
    number: usize,
) -> Result<Diagram, Error> {
    let mut chart = XyChart {
        horizontal,
        categories: Vec::new(),
        x_title: String::new(),
        y_title: String::new(),
        range: [0., 0.],
        plots: Vec::new(),
        width: config.width.unwrap_or(700).max(240),
        height: config.height.unwrap_or(440).max(200),
        show_values: config.show_values,
        outside: config.outside,
    };
    let mut y_range = None;
    let mut x_range = None;
    let mut count = 0;
    for line in &lines {
        let (keyword, body) = line.parts();
        match keyword {
            "x-axis" if body.ends_with(']') => {
                let (title, labels) = bracketed(line, body)?;
                chart.x_title = title.into();
                chart.categories = list(labels).map(|label| unquote(label).into()).collect();
            }
            "x-axis" | "y-axis" => {
                let (name, range) = if let Some(stripped) = body.strip_prefix('"') {
                    let (name, range) = stripped
                        .split_once('"')
                        .ok_or_else(|| line.syntax("unclosed axis title"))?;
                    (name, range.trim())
                } else if body.contains("-->") {
                    ("", body)
                } else {
                    (body, "")
                };
                let axis = if keyword == "x-axis" {
                    chart.x_title = name.into();
                    &mut x_range
                } else {
                    chart.y_title = name.into();
                    &mut y_range
                };
                if !range.is_empty() {
                    let (low, high) = range
                        .split_once("-->")
                        .ok_or_else(|| line.syntax("expected axis range"))?;
                    let limits = [line.number(low)?, line.number(high)?];
                    if limits[0] >= limits[1] {
                        return Err(line.error(ErrorKind::Semantic, "axis must increase"));
                    }
                    *axis = Some(limits);
                }
            }
            "line" | "bar" => {
                let (name, entries) = bracketed(line, body)?;
                let mut data = Vec::new();
                for entry in list(entries) {
                    let (value, label) =
                        entry.split_once(char::is_whitespace).unwrap_or((entry, ""));
                    let value = line.number(value)?;
                    chart.range[0] = chart.range[0].min(value);
                    chart.range[1] = chart.range[1].max(value);
                    data.push((value, unquote(label).into()));
                }
                count = count.max(data.len());
                let index = chart.plots.len();
                let ink = config
                    .palette
                    .get(index)
                    .copied()
                    .unwrap_or_else(|| series(index));
                chart.plots.push(Plot {
                    bar: keyword == "bar",
                    name: name.into(),
                    data,
                    ink,
                });
            }
            _ => return Err(line.syntax("expected an axis, line or bar")),
        }
    }
    if count == 0 {
        return Err(Error {
            line: number,
            kind: ErrorKind::Semantic,
            message: "XY chart requires plot data",
        });
    }
    if chart.categories.is_empty() {
        let [first, last] = x_range.unwrap_or([1., count as f64]);
        chart.categories = (0..count)
            .map(|index| {
                format_number(first + (last - first) * (index as f64 / (count - 1).max(1) as f64))
            })
            .collect();
    }
    if let Some(range) = y_range {
        chart.range = range
    }
    if chart.range == [0., 0.] {
        chart.range[1] = 1.
    }
    Ok(Diagram::XyChart(chart))
}

fn format_number(value: f64) -> String {
    if value.abs() >= 1e7 || (value != 0. && value.abs() < 0.001) {
        format!("{value:.2e}")
    } else {
        format!("{:.3}", value)
            .trim_end_matches('0')
            .trim_end_matches('.')
            .into()
    }
}

// Pele's decimal 1/2/5 tick ladder.
fn ticks([low, high]: [f64; 2]) -> Vec<f64> {
    let raw = (high - low) / 5.;
    let power = 10_f64.powf(raw.log10().floor());
    let unit = raw / power;
    let step = power
        * if unit >= 7.07 {
            10.
        } else if unit >= 3.16 {
            5.
        } else if unit >= 1.41 {
            2.
        } else {
            1.
        };
    if step == 0. || !step.is_finite() {
        return vec![low, high];
    }
    (0..12)
        .map(|index| ((low / step).ceil() + f64::from(index)) * step)
        .take_while(|value| *value <= high + step * 1e-8)
        .collect()
}

impl XyChart {
    pub(super) fn draw(&self) -> Drawing {
        let mut drawing = Drawing::new("xychart");
        let width = f64::from(self.width);
        let height = f64::from(self.height);
        let left = if self.horizontal { 106. } else { 68. };
        let top = 42.;
        let span = width - left - 34.;
        let rise = height - top - 64.;
        let [low, high] = self.range;
        let point = |category: f64, value: f64| {
            let ratio = ((value - low) / (high - low)).clamp(0., 1.);
            if self.horizontal {
                [left + ratio * span, top + rise * category]
            } else {
                [left + span * category, top + rise * (1. - ratio)]
            }
        };
        let axis = |chart: &mut Drawing, ratio: f64, value: f64, name: &str| {
            let [x, y] = point(ratio, value);
            let [x, y] = if self.horizontal {
                [x - width_of(name) / 2. - 8., y + 5.]
            } else {
                [x, y + 20.]
            };
            chart.text("pele-axis-label", x, y, name, 12., FG);
        };
        for tick in ticks(self.range) {
            drawing.line("pele-grid", [point(0., tick), point(1., tick)], BORDER);
            let name = format_number(tick);
            let [x, y] = point(if self.horizontal { 1. } else { 0. }, tick);
            if self.horizontal {
                drawing.text("pele-axis-label", x, y + 20., name, 12., FG);
            } else {
                drawing.text(
                    "pele-axis-label",
                    x - width_of(&name) / 2. - 8.,
                    y + 5.,
                    name,
                    12.,
                    FG,
                );
            }
        }
        for (index, name) in self.categories.iter().enumerate() {
            axis(
                &mut drawing,
                (index as f64 + 0.5) / self.categories.len() as f64,
                low,
                name,
            );
        }
        let (upper, lower) = if self.horizontal {
            (&self.x_title, &self.y_title)
        } else {
            (&self.y_title, &self.x_title)
        };
        drawing.text("pele-axis-titles", width / 2., 16., upper, 14., FG);
        drawing.text("pele-axis-titles", width / 2., height - 8., lower, 14., FG);
        drawing.line(
            "pele-axes",
            [[left, top], [left, top + rise], [left + span, top + rise]],
            LINE,
        );
        let bars = self.plots.iter().filter(|plot| plot.bar).count().max(1);
        let mut bar_index = 0;
        let mut legend_top = 12.;
        let count = self.categories.len().max(1) as f64;
        let mut right = width;
        for plot in &self.plots {
            if !plot.name.is_empty() {
                right = right.max(legend(
                    &mut drawing,
                    width,
                    legend_top,
                    &plot.name,
                    plot.ink,
                ));
                legend_top += 26.;
            }
            let mut points = Vec::new();
            for (index, (value, label)) in plot.data.iter().take(self.categories.len()).enumerate()
            {
                let category = (index as f64 + 0.5) / count;
                let [mut x, mut y] = point(category, *value);
                let mut label_ink = plot.ink;
                if plot.bar {
                    let thickness = 0.76 / count / bars as f64;
                    let begin = category - 0.38 / count + bar_index as f64 * thickness;
                    let [first_x, first_y] = point(begin, 0.);
                    let [last_x, last_y] = point(begin + thickness, *value);
                    if first_x != last_x && first_y != last_y {
                        drawing.rect(
                            "pele-plot",
                            [
                                first_x.min(last_x),
                                first_y.min(last_y),
                                (first_x - last_x).abs(),
                                (first_y - last_y).abs(),
                            ],
                            0.,
                            plot.ink,
                        );
                    }
                    [x, y] = point(begin + thickness / 2., *value);
                    if !self.outside {
                        label_ink = BG;
                        if self.horizontal { x -= 18. } else { y += 24. }
                    }
                } else {
                    points.push([x, y]);
                    drawing.add(
                        "pele-point",
                        x,
                        y,
                        Geometry::Circle { radius: 3. },
                        Some(plot.ink),
                        None,
                    );
                }
                if !label.is_empty() || self.show_values {
                    let text = if label.is_empty() {
                        format_number(*value)
                    } else {
                        label.clone()
                    };
                    drawing.text("pele-data-labels", x, y - 6., text, 12., label_ink);
                }
            }
            if plot.bar {
                bar_index += 1
            } else if points.len() > 1 {
                drawing.line("pele-plot", points, plot.ink);
            }
        }
        drawing.bounds(right, height.max(legend_top));
        drawing
    }
}

fn width_of(label: &str) -> f64 {
    width(label, 12.)
}
