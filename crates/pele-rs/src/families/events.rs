use {super::*, crate::drawing::*, std::collections::BTreeMap};

#[derive(Clone, Debug, PartialEq)]
pub struct Frame {
    pub id: String,
    pub kind: String,
    pub name: String,
    pub reset: bool,
    pub lane: usize,
    pub data: String,
    pub sources: Vec<usize>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct EventModeling {
    pub lanes: Vec<String>,
    pub frames: Vec<Frame>,
}

fn contents(text: &str) -> Option<&str> {
    text.split_once('{')?.1.strip_suffix('}').map(str::trim)
}

pub(super) fn parse(lines: Vec<Statement>) -> Result<Diagram, Error> {
    let mut data = BTreeMap::new();
    for line in &lines {
        if let ("data", body) = line.parts() {
            let name = body.split('{').next().unwrap().trim();
            data.insert(
                name,
                contents(body).ok_or_else(|| line.syntax("expected data block"))?,
            );
        }
    }
    let mut chart = EventModeling::default();
    let mut ids = BTreeMap::new();
    let mut lanes = BTreeMap::new();
    let mut order = Vec::new();
    let mut expanded = 0;
    for line in &lines {
        let (key, body) = line.parts();
        let reset = match key {
            "data" => continue,
            "tf" | "timeframe" => false,
            "rf" | "resetframe" => true,
            _ => return Err(line.syntax("expected timeframe, resetframe or data")),
        };
        let mut words = body.split_whitespace();
        let id = words
            .next()
            .ok_or_else(|| line.syntax("missing frame id"))?;
        let index = chart.frames.len();
        if ids.insert(id, index).is_some() {
            return Err(line.error(ErrorKind::Semantic, "duplicate frame id"));
        }
        let (kind, group) = match words.next() {
            Some("ui") => ("ui", 0),
            Some("processor" | "pcr") => ("processor", 0),
            Some("cmd" | "command") => ("command", 1),
            Some("rmo" | "readmodel") => ("readmodel", 1),
            Some("evt" | "event") => ("event", 2),
            _ => return Err(line.syntax("unknown entity kind")),
        };
        let entity = words
            .next()
            .ok_or_else(|| line.syntax("missing frame entity"))?;
        let (namespace, name) = entity
            .split_once('.')
            .filter(|(_, name)| !name.contains('.'))
            .unwrap_or(("", entity));
        let lane = *lanes.entry((group, namespace)).or_insert_with(|| {
            let lane = chart.lanes.len();
            let label = if namespace.is_empty() {
                ["UI/Automation", "Command/Read Model", "Events"][group].into()
            } else {
                format!("{}: {namespace}", ["UI/A", "C/RM", "Stream"][group])
            };
            chart.lanes.push(label);
            order.push((group, !namespace.is_empty(), lane));
            lane
        });
        let value = if let Some((_, reference)) = body.split_once("[[") {
            let (reference, _) = reference
                .split_once("]]")
                .ok_or_else(|| line.syntax("unclosed data reference"))?;
            data.get(reference).copied().unwrap_or("")
        } else {
            contents(body).unwrap_or("")
        };
        expanded += value.len();
        if expanded > 1_000_000 {
            return Err(line.error(ErrorKind::Limit, "event data expansion limit"));
        }
        let mut sources = Vec::new();
        if body.contains("->>") {
            for reference in body.split("->>").skip(1) {
                if let Some(source) = ids.get(reference.trim()) {
                    sources.push(*source)
                }
            }
            sources.sort_unstable();
            sources.dedup();
        } else if !reset
            && let Some(source) = chart.frames.iter().rposition(|frame| frame.lane != lane)
        {
            sources.push(source)
        }
        chart.frames.push(Frame {
            id: id.into(),
            kind: kind.into(),
            name: name.into(),
            reset,
            lane,
            data: value.into(),
            sources,
        });
    }
    order.sort_unstable();
    let mut positions = vec![0; order.len()];
    chart.lanes = order
        .into_iter()
        .enumerate()
        .map(|(index, (_, _, lane))| {
            positions[lane] = index;
            chart.lanes[lane].clone()
        })
        .collect();
    for frame in &mut chart.frames {
        frame.lane = positions[frame.lane]
    }
    Ok(Diagram::EventModeling(chart))
}

impl EventModeling {
    pub(super) fn draw(&self) -> Drawing {
        let mut drawing = Drawing::new("eventmodeling");
        let labels: Vec<_> = self
            .frames
            .iter()
            .map(|frame| wrap(&format!("{}\n{}", frame.name, frame.data), 19))
            .collect();
        let row = labels.iter().map(|lines| lines.len()).max().unwrap_or(1) as f64 * 20. + 74.;
        let width = 180. + self.frames.len() as f64 * 200.;
        for (index, lane) in self.lanes.iter().enumerate() {
            let top = index as f64 * row;
            drawing
                .rect(
                    "pele-lane",
                    [0., top, width, row],
                    0.,
                    translucent(series(index), 18),
                )
                .stroke = Some(BORDER);
            label(&mut drawing, &wrap(lane, 18), 84., top + 12.);
        }
        let center = |index: usize| {
            [
                280. + index as f64 * 200.,
                (self.frames[index].lane as f64 + 0.5) * row,
            ]
        };
        for (index, frame) in self.frames.iter().enumerate() {
            let [x, y] = center(index);
            for &source in &frame.sources {
                let [start, top] = center(source);
                drawing.line(
                    "pele-edge",
                    [[start + 84., top], [x - 100., top], [x - 100., y]],
                    LINE,
                );
                arrow(&mut drawing, [x - 100., y], [x - 84., y], LINE);
            }
        }
        for (index, frame) in self.frames.iter().enumerate() {
            let [x, y] = center(index);
            let ink = series(match frame.kind.as_str() {
                "command" => 0,
                "event" => 1,
                "readmodel" => 2,
                "processor" => 6,
                _ => 4,
            });
            let element = drawing.rect(
                "pele-node",
                [x - 84., y - row / 2. + 12., 168., row - 24.],
                5.,
                translucent(ink, 62),
            );
            element.stroke = Some(ink);
            element.id = frame.id.clone();
            drawing.text(
                "pele-frame",
                x,
                y - row / 2. + 32.,
                format!("{} · {}", frame.id, frame.kind),
                13.,
                FG,
            );
            label(&mut drawing, &labels[index], x, y - row / 2. + 42.);
        }
        drawing.bounds(width, row * self.lanes.len() as f64);
        drawing
    }
}
