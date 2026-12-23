use {
    super::*,
    crate::{drawing::*, metrics::width},
    std::collections::BTreeMap,
};

#[derive(Clone, Debug, PartialEq)]
pub struct MapNode {
    pub name: String,
    pub kind: String,
    /// Normalized evolution and visibility.
    pub position: [f64; 2],
    pub offset: [f64; 2],
    pub flags: Vec<String>,
    pub pipeline: Option<usize>,
    pub evolve: Option<f64>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct MapLink {
    pub source: usize,
    pub target: usize,
    pub flow: String,
    pub label: String,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Wardley {
    pub nodes: Vec<MapNode>,
    pub links: Vec<MapLink>,
    pub stages: Vec<(String, f64)>,
    pub size: [f64; 2],
    pub annotations: Vec<String>,
}

fn fraction(line: &Statement, text: &str) -> Result<f64, Error> {
    let value = line.number(text)?;
    if !(0. ..=100.).contains(&value) {
        return Err(line.error(ErrorKind::Semantic, "coordinate outside map"));
    }
    Ok(if value > 1. { value / 100. } else { value })
}

fn pair(line: &Statement, body: &str) -> Result<[f64; 2], Error> {
    let (first, second) = body
        .split_once(',')
        .ok_or_else(|| line.syntax("expected coordinate pair"))?;
    Ok([line.number(first)?, line.number(second)?])
}

pub(super) fn parse(lines: Vec<Statement>) -> Result<Diagram, Error> {
    let mut chart = Wardley {
        nodes: Vec::new(),
        links: Vec::new(),
        stages: ["Genesis", "Custom Built", "Product", "Commodity"]
            .into_iter()
            .enumerate()
            .map(|(index, name)| (name.into(), (index + 1) as f64 / 4.))
            .collect(),
        size: [900., 560.],
        annotations: Vec::new(),
    };
    let mut nodes = BTreeMap::new();
    let mut links = Vec::new();
    let mut pipeline: Option<usize> = None;
    for line in &lines {
        let (key, body) = line.parts();
        let bracket = |text: &str| {
            text.trim()
                .strip_prefix('[')
                .and_then(|value| value.strip_suffix(']'))
                .ok_or_else(|| line.syntax("expected bracketed coordinates"))
                .and_then(|value| pair(line, value))
        };
        match key {
            "size" => chart.size = bracket(body)?.map(|value| value.clamp(240., 4096.)),
            "evolution" => {
                let stages: Vec<_> = body.split("->").map(str::trim).collect();
                chart.stages.clear();
                for (index, stage) in stages.iter().enumerate() {
                    let (name, boundary) = if let Some((name, end)) = stage.split_once('@') {
                        (name, fraction(line, end)?)
                    } else {
                        (*stage, (index + 1) as f64 / stages.len() as f64)
                    };
                    chart.stages.push((unquote(name).into(), boundary));
                }
            }
            "pipeline" => {
                let name = unquote(
                    body.strip_suffix('{')
                        .ok_or_else(|| line.syntax("expected pipeline block"))?,
                );
                pipeline =
                    Some(*nodes.get(name).ok_or_else(|| {
                        line.error(ErrorKind::Semantic, "unknown pipeline parent")
                    })?);
            }
            "}" if pipeline.is_some() => pipeline = None,
            "anchor" | "component" | "note" | "annotation" | "accelerator" | "deaccelerator" => {
                let (name, rest) = body
                    .split_once('[')
                    .ok_or_else(|| line.syntax("missing map coordinates"))?;
                let (coords, tail) = rest
                    .split_once(']')
                    .ok_or_else(|| line.syntax("unclosed coordinates"))?;
                let name = unquote(name.trim_end_matches(','));
                let position = if let Some(parent) = pipeline {
                    [fraction(line, coords)?, chart.nodes[parent].position[1]]
                } else {
                    let (visibility, evolution) = coords
                        .split_once(',')
                        .ok_or_else(|| line.syntax("expected visibility, evolution"))?;
                    [fraction(line, evolution)?, fraction(line, visibility)?]
                };
                if key == "annotation" {
                    chart.annotations.push(format!("{name}. {}", unquote(tail)))
                }
                let offset = if let Some((_, rest)) = tail.split_once("label") {
                    let end = rest
                        .find(']')
                        .ok_or_else(|| line.syntax("invalid label offset"))?;
                    bracket(&rest[..=end])?
                } else {
                    [0., -13.]
                };
                let flags = tail
                    .split('(')
                    .skip(1)
                    .filter_map(|value| value.split_once(')').map(|(flag, _)| flag.into()))
                    .collect();
                if matches!(key, "anchor" | "component") {
                    nodes.insert(name, chart.nodes.len());
                }
                chart.nodes.push(MapNode {
                    name: name.into(),
                    kind: key.into(),
                    position,
                    offset,
                    flags,
                    pipeline,
                    evolve: None,
                });
            }
            "annotations" => {
                bracket(body)?;
            }
            _ => links.push(line),
        }
    }
    if pipeline.is_some() {
        return Err(lines.last().unwrap().syntax("unclosed pipeline"));
    }
    for line in links {
        let lookup = |name: &str| {
            nodes
                .get(unquote(name))
                .copied()
                .ok_or_else(|| line.error(ErrorKind::Semantic, "unknown map component"))
        };
        if let ("evolve", body) = line.parts() {
            let (name, value) = body
                .rsplit_once(char::is_whitespace)
                .ok_or_else(|| line.syntax("expected evolution target"))?;
            chart.nodes[lookup(name)?].evolve = Some(fraction(line, value)?);
        } else {
            let (source, rest) = line
                .text
                .split_once(" -> ")
                .map(|(source, target)| (source, ("", target)))
                .or_else(|| {
                    let (source, flow) = line.text.split_once(" +")?;
                    Some((source, flow.split_once(char::is_whitespace)?))
                })
                .ok_or_else(|| line.syntax("expected map link"))?;
            let (flow, target) = rest;
            let (label, flow) = flow
                .strip_prefix('\'')
                .and_then(|raw| raw.split_once('\''))
                .unwrap_or(("", flow));
            if !matches!(flow, "" | "<" | ">" | "<>") {
                return Err(line.syntax("invalid flow arrow"));
            }
            chart.links.push(MapLink {
                source: lookup(source)?,
                target: lookup(target)?,
                flow: flow.into(),
                label: label.into(),
            });
        }
    }
    Ok(Diagram::Wardley(chart))
}

impl Wardley {
    pub(super) fn draw(&self) -> Drawing {
        let mut drawing = Drawing::new("wardley");
        let [span, rise] = self.size;
        let point = |position: Point| {
            [
                54. + position[0] * (span - 104.),
                24. + (1. - position[1]) * (rise - 84.),
            ]
        };
        let mut previous = 0.;
        for (index, (stage, end)) in self.stages.iter().enumerate() {
            let [left, top] = point([previous, 1.]);
            let [right, bottom] = point([*end, 0.]);
            if right > left {
                drawing
                    .rect(
                        "pele-stage",
                        [left, top, right - left, bottom - top],
                        0.,
                        translucent(series(index), 16),
                    )
                    .stroke = Some(BORDER);
            }
            let lines = wrap(stage, 20);
            label(&mut drawing, &lines, (left + right) / 2., bottom + 4.);
            previous = *end;
        }
        drawing.text("pele-axis-label", 54., 14., "Visible", 12., FG);
        drawing.text("pele-axis-label", 27., rise - 60., "Hidden", 12., FG);
        let location = |index: usize| point(self.nodes[index].position);
        for link in &self.links {
            let start = location(link.source);
            let end = location(link.target);
            if link.flow.is_empty() {
                drawing.line("pele-edge", [start, end], BORDER)
            }
            for (direction, from, to) in [('>', start, end), ('<', end, start)] {
                if link.flow.contains(direction) {
                    let angle = (to[1] - from[1]).atan2(to[0] - from[0]);
                    arrow(
                        &mut drawing,
                        from,
                        [to[0] - 8. * angle.cos(), to[1] - 8. * angle.sin()],
                        LINE,
                    );
                }
            }
            if !link.label.is_empty() {
                drawing.text(
                    "pele-edge-label",
                    (start[0] + end[0]) / 2.,
                    (start[1] + end[1]) / 2. - 6.,
                    &link.label,
                    13.,
                    FG,
                );
            }
        }
        for (index, node) in self.nodes.iter().enumerate() {
            let [x, y] = location(index);
            if let Some(target) = node.evolve {
                arrow(
                    &mut drawing,
                    [x, y],
                    point([target, node.position[1]]),
                    series(3),
                )
            }
            if let Some(parent) = node.pipeline {
                drawing.line("pele-pipeline", [location(parent), [x, y]], series(0))
            }
            match node.kind.as_str() {
                "note" | "accelerator" | "deaccelerator" => {
                    let lines = wrap(&node.name, 24);
                    let center = x.clamp(110., span - 110.);
                    drawing.rect(
                        "pele-note",
                        [center - 106., y - 14., 212., lines.len() as f64 * 20. + 8.],
                        4.,
                        SURFACE,
                    );
                    label(&mut drawing, &lines, center, y - 10.);
                    if node.kind != "note" {
                        let sign = if node.kind == "accelerator" { 1. } else { -1. };
                        arrow(
                            &mut drawing,
                            [center - 34. * sign, y + 22.],
                            [center + 34. * sign, y + 22.],
                            series(1),
                        );
                    }
                }
                "annotation" => {
                    drawing.add(
                        "pele-annotation",
                        x,
                        y,
                        Geometry::Circle { radius: 10. },
                        Some(FG),
                        None,
                    );
                    drawing.text("pele-label", x, y + 4., &node.name, 12., BG);
                }
                _ => {
                    let fill = if node.kind == "anchor" {
                        FG
                    } else if node.pipeline.is_some() {
                        series(0)
                    } else {
                        BG
                    };
                    drawing
                        .add(
                            "pele-node",
                            x,
                            y,
                            Geometry::Circle { radius: 7. },
                            Some(fill),
                            Some(FG),
                        )
                        .id = node.name.clone();
                    let half = width(&node.name, 14.) / 2.;
                    drawing.text(
                        "pele-label",
                        (x + node.offset[0]).max(half).min(span - half),
                        y + node.offset[1],
                        &node.name,
                        14.,
                        FG,
                    );
                    for flag in &node.flags {
                        if flag == "inertia" {
                            drawing.rect(
                                "pele-inertia",
                                [x + 10., y - 12., 4., 24.],
                                0.,
                                series(3),
                            );
                        } else {
                            drawing.text("pele-strategy", x, y + 19., flag, 11., MUTED);
                        }
                    }
                }
            }
        }
        for (index, note) in self.annotations.iter().enumerate() {
            drawing.text(
                "pele-annotation-label",
                width(note, 14.) / 2.,
                rise + index as f64 * 22. + 16.,
                note,
                14.,
                FG,
            );
        }
        drawing.bounds(span, rise + self.annotations.len() as f64 * 22.);
        drawing
    }
}
