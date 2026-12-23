use {
    super::*,
    crate::{drawing::*, metrics::width},
    std::collections::BTreeMap,
};

#[derive(Clone, Debug, PartialEq)]
pub struct Participant {
    pub id: String,
    pub label: String,
    pub kind: String,
    pub links: Vec<String>,
    pub created: Option<usize>,
    pub destroyed: Option<usize>,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Interaction {
    Message {
        from: usize,
        to: usize,
        arrow: String,
        label: String,
        number: Option<usize>,
        ports: [bool; 2],
    },
    Note {
        first: usize,
        last: usize,
        side: String,
        label: String,
    },
    Frame {
        kind: String,
        label: String,
        depth: usize,
        end: usize,
    },
    Divider(String),
    End,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Sequence {
    pub participants: Vec<Participant>,
    pub interactions: Vec<Interaction>,
    pub activations: Vec<(usize, usize, usize, usize)>,
    pub groups: Vec<(usize, usize, String)>,
}

struct Actors {
    ids: BTreeMap<String, usize>,
    open: Vec<Vec<usize>>,
}

impl Actors {
    fn get(&mut self, chart: &mut Sequence, line: &Statement, name: &str) -> Result<usize, Error> {
        let id = name.trim();
        if id.is_empty() {
            return Err(line.syntax("empty participant"));
        }
        if let Some(&index) = self.ids.get(id) {
            return Ok(index);
        }
        let index = chart.participants.len();
        self.ids.insert(id.into(), index);
        self.open.push(Vec::new());
        chart.participants.push(Participant {
            id: id.into(),
            label: id.into(),
            kind: "participant".into(),
            links: Vec::new(),
            created: None,
            destroyed: None,
        });
        Ok(index)
    }

    fn activation(
        &mut self,
        chart: &mut Sequence,
        line: &Statement,
        index: usize,
        start: bool,
    ) -> Result<(), Error> {
        let stack = &mut self.open[index];
        let row = chart.interactions.len();
        if start {
            stack.push(row)
        } else {
            let begin = stack
                .pop()
                .ok_or_else(|| line.error(ErrorKind::Semantic, "participant is not active"))?;
            chart.activations.push((index, begin, row, stack.len()))
        }
        Ok(())
    }
}

pub(super) fn message_text(text: &str) -> String {
    let mut result = String::new();
    let mut rest = text.trim();
    while let Some((before, after)) = rest.split_once('#') {
        result.push_str(before);
        if let Some((entity, tail)) = after.split_once(';')
            && let Some(symbol) = match entity {
                "quot" => Some('"'),
                "infin" => Some('∞'),
                "amp" => Some('&'),
                "lt" => Some('<'),
                "gt" => Some('>'),
                _ => entity.parse().ok().and_then(char::from_u32),
            }
        {
            result.push(symbol);
            rest = tail;
        } else {
            result.push('#');
            rest = after
        }
    }
    result.push_str(rest);
    result
}

pub(super) fn parse(lines: Vec<Statement>) -> Result<Diagram, Error> {
    let mut chart = Sequence::default();
    let mut actors = Actors {
        ids: BTreeMap::new(),
        open: Vec::new(),
    };
    let mut frames = Vec::<usize>::new();
    let mut group = None;
    let mut numbering = None::<usize>;
    let mut creation = None;
    let mut destruction = None;
    for line in &lines {
        let (key, body) = line.parts();
        let row = chart.interactions.len();
        match key.to_ascii_lowercase().as_str() {
            "autonumber" => {
                numbering = if body == "off" {
                    None
                } else {
                    Some(
                        body.split_whitespace()
                            .next()
                            .and_then(|value| value.parse().ok())
                            .unwrap_or(1),
                    )
                };
            }
            "participant" | "actor" | "create" => {
                let create = key.eq_ignore_ascii_case("create");
                let (kind, body) = if create {
                    body.split_once(char::is_whitespace)
                        .ok_or_else(|| line.syntax("expected participant"))?
                } else {
                    (key, body)
                };
                let (name, alias) = body
                    .split_once(" as ")
                    .or_else(|| body.split_once(" AS "))
                    .map_or((body, None), |(name, label)| (name, Some(label)));
                let (id, config) = name.split_once("@{").unwrap_or((name, ""));
                if create && actors.ids.contains_key(id.trim()) {
                    return Err(line.error(ErrorKind::Semantic, "duplicate participant"));
                }
                let index = actors.get(&mut chart, line, id)?;
                let participant = &mut chart.participants[index];
                participant.kind = kind.into();
                if create {
                    participant.created = Some(row);
                    creation = Some(index)
                }
                if !config.is_empty() {
                    let text = config
                        .strip_suffix('}')
                        .ok_or_else(|| line.syntax("unclosed participant options"))?;
                    for entry in list(text) {
                        let (name, value) = entry
                            .split_once(':')
                            .ok_or_else(|| line.syntax("invalid participant option"))?;
                        match unquote(name) {
                            "type" => participant.kind = unquote(value).into(),
                            "alias" => participant.label = unquote(value).into(),
                            _ => {}
                        }
                    }
                }
                if let Some(alias) = alias {
                    participant.label = alias.trim().into()
                }
            }
            "destroy" => {
                let index = actors.get(&mut chart, line, body)?;
                chart.participants[index].destroyed = Some(row);
                destruction = Some(index);
            }
            "link" | "links" => {
                let (name, links) = body
                    .split_once(':')
                    .ok_or_else(|| line.syntax("invalid participant link"))?;
                let index = actors.get(&mut chart, line, name)?;
                chart.participants[index].links.push(links.trim().into());
            }
            "activate" | "deactivate" => {
                let index = actors.get(&mut chart, line, body)?;
                actors.activation(
                    &mut chart,
                    line,
                    index,
                    key.eq_ignore_ascii_case("activate"),
                )?;
            }
            "note" => {
                let (placement, label) = body
                    .split_once(':')
                    .ok_or_else(|| line.syntax("expected note text"))?;
                let (side, names) = placement
                    .split_once(char::is_whitespace)
                    .ok_or_else(|| line.syntax("invalid note placement"))?;
                let names = names.trim().strip_prefix("of ").unwrap_or(names);
                let (first, last) = names.split_once(',').unwrap_or((names, names));
                let first = actors.get(&mut chart, line, first)?;
                let last = actors.get(&mut chart, line, last)?;
                chart.interactions.push(Interaction::Note {
                    first,
                    last,
                    side: side.to_ascii_lowercase(),
                    label: message_text(label),
                });
            }
            "box" => group = Some((chart.participants.len(), body.to_owned())),
            "rect" | "alt" | "par" | "par_over" | "loop" | "opt" | "critical" | "break" => {
                chart.interactions.push(Interaction::Frame {
                    kind: key.into(),
                    label: body.into(),
                    depth: frames.len(),
                    end: row,
                });
                frames.push(row);
            }
            "and" | "else" | "option" => {
                if frames.is_empty() {
                    return Err(line.syntax("separator outside frame"));
                }
                chart
                    .interactions
                    .push(Interaction::Divider(line.text.clone()))
            }
            "end" => {
                if let Some(start) = frames.pop() {
                    if let Interaction::Frame { end, .. } = &mut chart.interactions[start] {
                        *end = row
                    }
                    chart.interactions.push(Interaction::End)
                } else if let Some((start, label)) = group.take() {
                    chart.groups.push((start, chart.participants.len(), label))
                } else {
                    return Err(line.syntax("unmatched end"));
                }
            }
            _ => {
                let (edge, label) = line
                    .text
                    .split_once(':')
                    .ok_or_else(|| line.syntax("expected message"))?;
                let (from, arrow, to) = [
                    "<<-->>", "<<->>", "-->>", "->>", "--x", "-x", "--)", "-)", "-->", "->",
                ]
                .iter()
                .find_map(|&arrow| {
                    edge.split_once(arrow)
                        .map(|(from, to)| (from.trim(), arrow, to.trim()))
                })
                .ok_or_else(|| line.syntax("unknown message arrow"))?;
                let ports = [from.ends_with("()"), to.starts_with("()")];
                let from = actors.get(&mut chart, line, from.trim_end_matches("()"))?;
                let to = to.trim_start_matches("()");
                let activate = to.starts_with('+');
                let deactivate = to.starts_with('-');
                let to = actors.get(&mut chart, line, to.trim_start_matches(['+', '-']))?;
                if creation.take().is_some_and(|actor| actor != to)
                    || destruction
                        .take()
                        .is_some_and(|actor| actor != to && actor != from)
                {
                    return Err(line.error(
                        ErrorKind::Semantic,
                        "message does not match participant lifetime",
                    ));
                }
                chart.interactions.push(Interaction::Message {
                    from,
                    to,
                    arrow: arrow.into(),
                    label: message_text(label),
                    number: numbering,
                    ports,
                });
                if let Some(number) = &mut numbering {
                    *number = number.saturating_add(1)
                }
                if activate || deactivate {
                    actors.activation(
                        &mut chart,
                        line,
                        if activate { to } else { from },
                        activate,
                    )?
                }
            }
        }
    }
    if !frames.is_empty() || group.is_some() || creation.is_some() || destruction.is_some() {
        return Err(lines
            .last()
            .unwrap()
            .syntax("incomplete sequence block or participant lifetime"));
    }
    for (actor, open) in actors.open.iter().enumerate() {
        for (depth, &start) in open.iter().enumerate() {
            chart
                .activations
                .push((actor, start, chart.interactions.len(), depth))
        }
    }
    Ok(Diagram::Sequence(chart))
}

fn dashed(drawing: &mut Drawing, from: Point, to: Point) {
    let length = (to[0] - from[0]).hypot(to[1] - from[1]);
    let steps = ((length / 9.).ceil() as usize).clamp(1, 48);
    let at = |index: f64| {
        [
            from[0] + (to[0] - from[0]) * index / steps as f64,
            from[1] + (to[1] - from[1]) * index / steps as f64,
        ]
    };
    for step in 0..steps {
        drawing.line(
            "pele-dash",
            [at(step as f64), at(step as f64 + 0.52)],
            BORDER,
        );
    }
}

fn actor(drawing: &mut Drawing, participant: &Participant, x: f64, y: f64) {
    if participant.kind == "actor" {
        drawing.add(
            "pele-actor",
            x,
            y - 14.,
            Geometry::Circle { radius: 6. },
            Some(BG),
            Some(FG),
        );
        drawing.line("pele-actor", [[x, y - 8.], [x, y + 6.]], LINE);
        drawing.line("pele-actor", [[x - 9., y - 3.], [x + 9., y - 3.]], LINE);
        drawing.line(
            "pele-actor",
            [[x - 7., y + 12.], [x, y + 6.], [x + 7., y + 12.]],
            LINE,
        );
        drawing.text("pele-label", x, y + 28., &participant.label, 13., FG);
    } else {
        let element = drawing.rect(
            &format!("pele-actor pele-{}", participant.kind),
            [x - 80., y - 24., 160., 48.],
            5.,
            SURFACE,
        );
        element.id = participant.id.clone();
        element.stroke = Some(BORDER);
        let lines = wrap(&participant.label, 17);
        label(drawing, &lines, x, y - lines.len() as f64 * 10.);
    }
}

impl Sequence {
    pub(super) fn draw(&self) -> Drawing {
        let mut drawing = Drawing::new("sequence");
        let center = |index: usize| 180. + index as f64 * 236.;
        let span = center(self.participants.len().saturating_sub(1)) + 180.;
        let mut positions = vec![92.];
        let mut labels = Vec::new();
        for interaction in &self.interactions {
            let (text, extra) = match interaction {
                Interaction::Message {
                    from,
                    to,
                    label,
                    number,
                    ..
                } => (
                    if let Some(number) = number {
                        format!("{number}. {label}")
                    } else {
                        label.clone()
                    },
                    if from == to { 48. } else { 24. },
                ),
                Interaction::Note { label, .. } => (label.clone(), 34.),
                Interaction::Frame { kind, label, .. } => (
                    if kind == "rect" {
                        String::new()
                    } else {
                        format!("{kind} {label}")
                    },
                    20.,
                ),
                Interaction::Divider(text) => (text.clone(), 24.),
                Interaction::End => (String::new(), 16.),
            };
            let lines = wrap(&text, 22);
            positions.push(positions.last().unwrap() + lines.len() as f64 * 20. + extra);
            labels.push(lines);
        }
        let bottom = *positions.last().unwrap() + 20.;
        for (first, end, name) in &self.groups {
            if end <= first {
                continue;
            }
            let left = center(*first) - 100.;
            let right = center(end - 1) + 100.;
            drawing.rect(
                "pele-box",
                [left, 0., right - left, bottom + 64.],
                0.,
                translucent(series(*first), 32),
            );
            drawing.text("pele-label", (left + right) / 2., 14., name, 12., FG);
        }
        for (row, interaction) in self.interactions.iter().enumerate() {
            if let Interaction::Frame {
                depth,
                end,
                kind,
                label,
                ..
            } = interaction
            {
                let inset = (8. + *depth as f64 * 9.).min(110.);
                let fill = if kind == "rect" {
                    let channels: Vec<_> = label
                        .trim_start_matches("rgb(")
                        .trim_end_matches(')')
                        .split(',')
                        .filter_map(|value| value.trim().parse::<u8>().ok())
                        .collect();
                    if let [red, green, blue] = channels[..] {
                        Ink {
                            variable: "",
                            rgba: u32::from_be_bytes([red, green, blue, 150]),
                        }
                    } else {
                        SURFACE
                    }
                } else {
                    translucent(BG, 0)
                };
                drawing
                    .rect(
                        "pele-frame",
                        [
                            inset,
                            positions[row],
                            span - 2. * inset,
                            positions[*end] - positions[row],
                        ],
                        2.,
                        fill,
                    )
                    .stroke = Some(BORDER);
            }
        }
        for (index, participant) in self.participants.iter().enumerate() {
            let x = center(index);
            let top = participant.created.map_or(48., |row| positions[row] + 12.);
            let end = participant
                .destroyed
                .map_or(bottom + 24., |row| positions[row + 1] - 12.);
            dashed(&mut drawing, [x, top], [x, end]);
            actor(&mut drawing, participant, x, top);
            if participant.destroyed.is_none() {
                actor(&mut drawing, participant, x, end)
            }
        }
        for &(index, start, end, depth) in &self.activations {
            drawing
                .rect(
                    "pele-activation",
                    [
                        center(index) - 5. + depth as f64 * 4.,
                        positions[start] - 12.,
                        10.,
                        (positions[end] - positions[start]).max(12.),
                    ],
                    0.,
                    BG,
                )
                .stroke = Some(FG);
        }
        for (index, interaction) in self.interactions.iter().enumerate() {
            let top = positions[index];
            let lines = &labels[index];
            let y = top + lines.len() as f64 * 20. + 8.;
            match interaction {
                Interaction::Message {
                    from,
                    to,
                    arrow: style,
                    ports,
                    ..
                } => {
                    let start = center(*from);
                    let end = center(*to);
                    let self_call = from == to;
                    let tip = if self_call { y + 22. } else { y };
                    let direction = if self_call {
                        -1.
                    } else {
                        (end - start).signum()
                    };
                    if self_call {
                        drawing.line(
                            "pele-message",
                            [
                                [start, y],
                                [start + 32., y],
                                [start + 32., tip],
                                [start, tip],
                            ],
                            LINE,
                        );
                    } else if style.contains("--") {
                        dashed(&mut drawing, [start, y], [end, y])
                    } else {
                        drawing.line("pele-message", [[start, y], [end, y]], LINE);
                    }
                    if style.ends_with(">>") {
                        arrow(&mut drawing, [end - direction * 10., tip], [end, tip], LINE);
                    }
                    if style.starts_with("<<") {
                        arrow(&mut drawing, [start + direction * 10., y], [start, y], LINE);
                    }
                    if style.ends_with(')') {
                        drawing.line(
                            "pele-arrow",
                            [
                                [end - direction * 9., tip - 4.],
                                [end, tip],
                                [end - direction * 9., tip + 4.],
                            ],
                            LINE,
                        );
                    }
                    if style.ends_with('x') {
                        for sign in [-1., 1.] {
                            drawing.line(
                                "pele-cross",
                                [[end - 5., tip - 5. * sign], [end + 5., tip + 5. * sign]],
                                LINE,
                            );
                        }
                    }
                    for (port, x) in ports.iter().zip([start, end]) {
                        if *port {
                            drawing.add(
                                "pele-port",
                                x,
                                y,
                                Geometry::Circle { radius: 4. },
                                Some(BG),
                                Some(FG),
                            );
                        }
                    }
                    label(&mut drawing, lines, (start + end) / 2., top + 2.);
                }
                Interaction::Note {
                    first, last, side, ..
                } => {
                    let x = match side.as_str() {
                        "left" => center(*first) - 92.,
                        "right" => center(*first) + 92.,
                        _ => (center(*first) + center(*last)) / 2.,
                    };
                    let half = lines
                        .iter()
                        .map(|line| width(line, 14.) / 2.)
                        .fold(26., f64::max)
                        + 10.;
                    let x = x.max(half).min(span - half);
                    drawing
                        .rect(
                            "pele-note",
                            [x - half, top, 2. * half, y - top + 8.],
                            2.,
                            translucent(series(5), 140),
                        )
                        .stroke = Some(BORDER);
                    label(&mut drawing, lines, x, top + 7.);
                }
                Interaction::Frame { .. } | Interaction::Divider(_) => {
                    if matches!(interaction, Interaction::Divider(_)) {
                        dashed(&mut drawing, [20., top], [span - 20., top])
                    }
                    label(&mut drawing, lines, span / 2., top + 4.);
                }
                Interaction::End => {}
            }
        }
        drawing.bounds(span, bottom + 62.);
        drawing
    }
}
