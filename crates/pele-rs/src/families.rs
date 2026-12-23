//! Diagram parsers and layout. Source lines retain indentation and original diagnostic positions.
use crate::{Diagram, Error, ErrorKind, Metadata, drawing::Drawing};

mod graph;
pub use graph::*;
mod architecture;
mod block;
mod c4;
mod placement;
mod railroad;
pub use {architecture::*, block::*, c4::*, placement::FrameBox, railroad::*};
mod charts;
mod events;
mod gantt;
mod git;
mod sankey;
mod sequence;
mod wardley;
pub use {events::*, gantt::*, git::*, sankey::*, sequence::*, wardley::*};
mod plots;
mod regions;
mod treemap;
pub use {plots::*, regions::*, treemap::*};
mod trees;

#[derive(Clone, Debug, PartialEq)]
pub struct Packet {
    pub bits_per_row: u32,
    pub descending: bool,
    pub show_bits: bool,
    pub fields: Vec<Field>,
}

impl Default for Packet {
    fn default() -> Self {
        Self {
            bits_per_row: 32,
            descending: false,
            show_bits: true,
            fields: Vec::new(),
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Field {
    pub start: u32,
    pub end: u32,
    pub label: String,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Card {
    pub id: String,
    pub label: String,
    pub ticket: String,
    pub assigned: String,
    pub priority: String,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Column {
    pub header: Card,
    pub cards: Vec<Card>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Task {
    pub section: String,
    pub label: String,
    pub score: f64,
    pub actors: Vec<String>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Period {
    pub section: String,
    pub label: String,
    pub events: Vec<String>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Node {
    pub parent: Option<usize>,
    pub depth: usize,
    pub id: String,
    pub label: String,
    pub class: String,
    pub icon: String,
    pub description: String,
    pub shape: &'static str,
}

struct Statement {
    number: usize,
    indent: usize,
    text: String,
}

impl Statement {
    fn error(&self, kind: ErrorKind, message: &'static str) -> Error {
        Error {
            kind,
            line: self.number,
            message,
        }
    }

    fn syntax(&self, message: &'static str) -> Error {
        self.error(ErrorKind::Syntax, message)
    }
}

pub(crate) fn supports(name: &str) -> bool {
    matches!(
        name,
        "packet"
            | "journey"
            | "kanban"
            | "timeline"
            | "mindmap"
            | "treeView"
            | "ishikawa"
            | "radar"
            | "treemap"
            | "quadrantChart"
            | "xychart"
            | "venn"
            | "cynefin"
            | "eventmodeling"
            | "gitGraph"
            | "sankey"
            | "wardley"
            | "gantt"
            | "sequence"
            | "railroad"
            | "flowchart"
            | "swimlane"
            | "requirement"
            | "er"
            | "state"
            | "class"
            | "usecase"
            | "agentflow"
            | "block"
            | "architecture"
            | "c4"
    )
}

pub(crate) fn parse<'a>(
    family: &str,
    number: usize,
    header: &str,
    mut lines: impl Iterator<Item = (usize, &'a str)>,
    metadata: &mut Metadata,
    config: Config,
) -> Result<Diagram, Error> {
    let header = header.split("%%").next().unwrap().trim();
    let (header, inline) = if matches!(family, "flowchart" | "swimlane") {
        header
            .split_once(';')
            .map_or((header, ""), |(prefix, rest)| (prefix.trim(), rest.trim()))
    } else {
        (header, "")
    };
    let valid = match family {
        "class" => matches!(header, "classDiagram" | "classDiagram-v2"),
        "state" => matches!(header, "stateDiagram" | "stateDiagram-v2"),
        "usecase" => header == "usecase-beta",
        "flowchart" | "swimlane" | "agentflow" => graph::header(header).is_some(),
        "er" => header == "erDiagram",
        "requirement" => matches!(header, "requirement" | "requirementDiagram"),
        "gitGraph" => matches!(
            header
                .trim_end_matches(':')
                .split_whitespace()
                .collect::<Vec<_>>()
                .as_slice(),
            ["gitGraph"] | ["gitGraph", "LR" | "TB" | "BT"]
        ),
        "sankey" => matches!(header, "sankey" | "sankey-beta"),
        "wardley" => header.eq_ignore_ascii_case("wardley-beta"),
        "architecture" => matches!(header, "architecture" | "architecture-beta"),
        "block" => matches!(header, "block" | "block-beta"),
        "c4" => matches!(
            header,
            "C4Context" | "C4Container" | "C4Component" | "C4Deployment" | "C4Dynamic"
        ),
        "railroad" => matches!(
            header.to_ascii_lowercase().as_str(),
            "railroad-beta" | "railroad-ebnf-beta" | "railroad-abnf-beta" | "railroad-peg-beta"
        ),
        "sequence" => header == "sequenceDiagram",
        "radar" => header == "radar-beta",
        "venn" => header == "venn-beta",
        "cynefin" => matches!(header, "cynefin-beta" | "cynefin-beta:"),
        "treemap" => matches!(header, "treemap" | "treemap-beta"),
        "xychart" => matches!(
            header.split_whitespace().collect::<Vec<_>>().as_slice(),
            ["xychart" | "xychart-beta"] | ["xychart" | "xychart-beta", "horizontal" | "vertical"]
        ),
        "packet" => matches!(header, "packet" | "packet-beta"),
        "timeline" => matches!(header, "timeline" | "timeline TD" | "timeline LR"),
        "treeView" => header == "treeView-beta",
        "ishikawa" => {
            header.eq_ignore_ascii_case("ishikawa-beta") || header.eq_ignore_ascii_case("ishikawa")
        }
        _ => header == family,
    };
    if !valid {
        return Err(Error {
            kind: ErrorKind::Syntax,
            line: number,
            message: "invalid diagram header",
        });
    }
    let mut statements = Vec::new();
    if !inline.is_empty() {
        statements.push(Statement {
            number,
            indent: 0,
            text: inline.into(),
        });
    }
    while let Some((index, line)) = lines.next() {
        let raw = line.trim();
        // A graph vertex named "title" may start a relationship.
        let title_node = matches!(
            family,
            "agentflow" | "flowchart" | "swimlane" | "class" | "usecase" | "state" | "er"
        ) && raw.strip_prefix("title ").is_some_and(|tail| {
            ["--", "==", "-.", "..", "<|"]
                .iter()
                .any(|prefix| tail.trim_start().starts_with(prefix))
        });
        if raw.is_empty()
            || raw.starts_with("%%")
            || !title_node && metadata.consume(raw, &mut lines, index + 1)?
        {
            continue;
        }
        let mut indent = line.len() - line.trim_start().len();
        let mut text = raw.to_owned();
        if matches!(
            family,
            "gantt"
                | "wardley"
                | "gitGraph"
                | "eventmodeling"
                | "architecture"
                | "block"
                | "c4"
                | "flowchart"
                | "swimlane"
                | "requirement"
                | "er"
                | "state"
                | "class"
                | "usecase"
                | "agentflow"
        ) {
            let mut quoted = false;
            let mut escaped = false;
            for (offset, character) in raw.char_indices() {
                if !quoted && raw[offset..].starts_with("%%") {
                    text.truncate(raw[..offset].trim_end().len());
                    break;
                }
                if character == '"' && !escaped {
                    quoted = !quoted;
                }
                escaped = character == '\\' && !escaped;
            }
        }
        if family == "agentflow"
            && !text.contains("@{")
            && let Some(open) = text.find(['[', '('])
        {
            let close = if text.as_bytes()[open] == b'[' {
                ']'
            } else {
                ')'
            };
            if !text[open..].contains(close) {
                loop {
                    let (_, continuation) = lines.next().ok_or(Error {
                        kind: ErrorKind::Syntax,
                        line: index + 1,
                        message: "unclosed agent label",
                    })?;
                    text.push('\n');
                    text.push_str(continuation.trim());
                    if continuation.contains(close) {
                        break;
                    }
                }
            }
        }
        if family == "state" && text.starts_with("note ") && !text.contains(':') {
            text.push_str(" : ");
            loop {
                let (_, continuation) = lines.next().ok_or(Error {
                    kind: ErrorKind::Syntax,
                    line: index + 1,
                    message: "unclosed state note",
                })?;
                if continuation.trim() == "end note" {
                    break;
                }
                text.push_str(continuation.trim());
                text.push('\n');
            }
        }
        if matches!(family, "agentflow" | "usecase")
            && let Some((_, body)) = text.split_once("@{")
        {
            let mut depth = 1_i32;
            let mut quoted = false;
            let mut escaped = false;
            let mut scan = |part: &str| {
                for character in part.chars() {
                    match character {
                        '"' if !escaped => quoted = !quoted,
                        '{' if !quoted => depth += 1,
                        '}' if !quoted => depth -= 1,
                        _ => {}
                    }
                    escaped = character == '\\' && !escaped;
                }
                depth
            };
            let mut balance = scan(body);
            while balance > 0 {
                let (_, continuation) = lines.next().ok_or(Error {
                    kind: ErrorKind::Syntax,
                    line: index + 1,
                    message: "unclosed graph metadata",
                })?;
                balance = scan(continuation);
                text.push('\n');
                text.push_str(continuation.trim_end());
            }
        }
        if family == "eventmodeling" && text.contains('{') && !text.ends_with('}') {
            while !text.ends_with('}') {
                let (_, continuation) = lines.next().ok_or(Error {
                    kind: ErrorKind::Syntax,
                    line: index + 1,
                    message: "unclosed data block",
                })?;
                text.push('\n');
                text.push_str(continuation.trim());
            }
        }
        if family == "radar" && text.starts_with("curve ") && text.contains('{') {
            while !text.ends_with('}') {
                let (_, continuation) = lines.next().ok_or(Error {
                    kind: ErrorKind::Syntax,
                    line: index + 1,
                    message: "unclosed curve",
                })?;
                text.push(' ');
                text.push_str(continuation.trim());
            }
        }
        if family == "treeView" {
            let prefix =
                line.trim_start_matches([' ', '\t', '│', '┃', '├', '└', '┗', '┣', '─', '━']);
            indent = line[..line.len() - prefix.len()].chars().count();
            let prefix = prefix.trim_end();
            if prefix.is_empty() {
                continue;
            }
            text = prefix.to_owned();
        }
        if matches!(
            family,
            "mindmap" | "flowchart" | "swimlane" | "usecase" | "agentflow"
        ) && text.contains("\"`")
            && !text.contains("`\"")
        {
            loop {
                let (_, continuation) = lines.next().ok_or(Error {
                    kind: ErrorKind::Syntax,
                    line: index + 1,
                    message: "unclosed Markdown label",
                })?;
                text.push('\n');
                text.push_str(continuation.trim());
                if continuation.contains("`\"") {
                    break;
                }
            }
        }
        statements.push(Statement {
            number: index + 1,
            indent,
            text,
        });
    }
    match family {
        "eventmodeling" => events::parse(statements),
        "gitGraph" => git::parse(statements, header, config),
        "sankey" => sankey::parse(statements, config),
        "wardley" => wardley::parse(statements),
        "gantt" => gantt::parse(statements, config),
        "flowchart" | "swimlane" | "requirement" | "er" | "state" | "class" | "usecase"
        | "agentflow" => graph::parse(statements, header, family, config),
        "architecture" => architecture::parse(statements),
        "block" => block::parse(statements),
        "c4" => c4::parse(statements, header),
        "railroad" => {
            metadata.title = unquote(&metadata.title).into();
            railroad::parse(statements, header)
        }
        "sequence" => sequence::parse(statements),
        "radar" => plots::radar(statements, config),
        "xychart" => {
            metadata.title = unquote(&metadata.title).into();
            plots::xy(statements, header.ends_with("horizontal"), config, number)
        }
        "treemap" => treemap::parse(statements, config),
        "quadrantChart" => regions::quadrant(statements, config),
        "cynefin" => regions::cynefin(statements),
        "venn" => regions::venn(statements),
        "packet" => charts::packet(config.packet, statements),
        "kanban" => charts::kanban(statements),
        "journey" | "timeline" => {
            charts::periods(statements, family == "journey", header.ends_with(" TD"))
        }
        _ => trees::parse(family, statements),
    }
}

pub(crate) fn draw(diagram: &Diagram) -> Drawing {
    match diagram {
        Diagram::Radar(chart) => chart.draw(),
        Diagram::XyChart(chart) => chart.draw(),
        Diagram::Quadrant(chart) => chart.draw(),
        Diagram::Treemap(chart) => chart.draw(),
        Diagram::Venn(chart) => chart.draw(),
        Diagram::Cynefin(chart) => chart.draw(),
        Diagram::EventModeling(chart) => chart.draw(),
        Diagram::GitGraph(chart) => chart.draw(),
        Diagram::Sankey(chart) => chart.draw(),
        Diagram::Wardley(chart) => chart.draw(),
        Diagram::Gantt(chart) => chart.draw(),
        Diagram::Architecture(chart) => chart.draw(),
        Diagram::Flowchart(chart) => chart.draw("flowchart"),
        Diagram::Swimlane(chart) => chart.draw("swimlane"),
        Diagram::Requirement(chart) => chart.draw("requirement"),
        Diagram::State(chart) => chart.draw("state"),
        Diagram::Class(chart) => chart.draw("class"),
        Diagram::UseCase(chart) => chart.draw("usecase"),
        Diagram::AgentFlow(chart) => chart.draw("agentflow"),
        Diagram::Er(chart) => chart.draw("er"),
        Diagram::Block(chart) => chart.draw(),
        Diagram::C4(chart) => chart.draw(),
        Diagram::Railroad(chart) => chart.draw(),
        Diagram::Sequence(chart) => chart.draw(),
        Diagram::Packet(packet) => charts::draw_packet(packet),
        Diagram::Kanban(columns) => charts::board(columns),
        Diagram::Journey(tasks) => charts::journey(tasks),
        Diagram::Timeline { vertical, periods } => charts::timeline(*vertical, periods),
        Diagram::Mindmap(nodes) => trees::mindmap(nodes),
        Diagram::TreeView(nodes) => trees::tree_view(nodes),
        Diagram::Ishikawa(nodes) => trees::fishbone(nodes),
        _ => unreachable!("pie and info have dedicated renderers"),
    }
}

// Split labels before placing boxes so both renderers use identical line breaks.
fn wrap(text: &str, columns: usize) -> Vec<String> {
    let mut lines = Vec::new();
    for paragraph in text
        .replace("<br/>", "\n")
        .replace("<br>", "\n")
        .replace("<br />", "\n")
        .lines()
    {
        let mut line = String::new();
        let mut length = 0;
        for word in paragraph.split_whitespace() {
            let count = word.chars().count();
            if length > 0 && length + 1 + count > columns {
                lines.push(core::mem::take(&mut line));
                length = 0
            }
            if length > 0 {
                line.push(' ');
                length += 1;
            }
            for character in word.chars() {
                if length == columns {
                    lines.push(core::mem::take(&mut line));
                    length = 0
                }
                line.push(character);
                length += 1;
            }
        }
        lines.push(line);
    }
    lines
}

fn label(drawing: &mut Drawing, lines: &[String], center: f64, top: f64) {
    for (index, line) in lines.iter().enumerate() {
        drawing.text(
            "pele-label",
            center,
            top + 16. + index as f64 * 20.,
            line,
            14.,
            crate::drawing::FG,
        );
    }
}

use crate::drawing::Ink;

#[derive(Default)]
pub(crate) struct Config {
    pub flat_namespaces: bool,
    pub hide_empty_members: bool,
    pub main_branch: String,
    pub main_order: Option<usize>,
    pub hide_branches: bool,
    pub hide_commits: bool,
    pub parallel: bool,
    pub sankey_values: bool,
    pub node_width: Option<u32>,
    pub node_padding: Option<u32>,
    pub node_colors: std::collections::BTreeMap<String, Ink>,
    pub compact: bool,
    pub packet: Packet,
    pub radar_scale: Option<f64>,
    pub tension: Option<f64>,
    pub width: Option<u32>,
    pub height: Option<u32>,
    pub quadrant_width: Option<u32>,
    pub quadrant_height: Option<u32>,
    pub show_values: bool,
    pub outside: bool,
    pub padding: u32,
    pub value_format: String,
    pub palette: Vec<Ink>,
}

fn unquote(text: &str) -> &str {
    let text = text.trim();
    text.strip_prefix('"')
        .and_then(|body| body.strip_suffix('"'))
        .unwrap_or(text)
}

fn list(text: &str) -> impl Iterator<Item = &str> {
    let mut quoted = false;
    text.split(move |character| {
        if character == '"' {
            quoted = !quoted
        }
        character == ',' && !quoted
    })
    .map(str::trim)
}

fn named<'a>(line: &Statement, text: &'a str) -> Result<(&'a str, &'a str), Error> {
    let (id, label) = if let Some((id, label)) = text.trim().split_once('[') {
        (
            id.trim(),
            unquote(
                label
                    .strip_suffix(']')
                    .ok_or_else(|| line.syntax("unclosed label"))?,
            ),
        )
    } else {
        let id = unquote(text);
        (id, id)
    };
    if id.is_empty() {
        return Err(line.syntax("empty identifier"));
    }
    Ok((id, label))
}

impl Statement {
    fn number(&self, value: &str) -> Result<f64, Error> {
        value
            .trim()
            .parse::<f64>()
            .ok()
            .filter(|number| number.is_finite() && number.abs() <= 1e100)
            .ok_or_else(|| self.syntax("expected finite chart number"))
    }

    fn parts(&self) -> (&str, &str) {
        self.text
            .split_once(char::is_whitespace)
            .map_or((&self.text, ""), |(keyword, body)| (keyword, body.trim()))
    }
}

pub(crate) fn color(text: &str) -> Option<Ink> {
    let value = match text.trim() {
        "red" => 0xff0000,
        "blue" => 0x0000ff,
        "yellow" => 0xffff00,
        "green" => 0x008000,
        "black" => 0,
        "white" => 0xffffff,
        hex => {
            let hex = hex.trim_start_matches('#');
            if !hex.bytes().all(|byte| byte.is_ascii_hexdigit()) {
                return None;
            }
            match hex.len() {
                6 => u32::from_str_radix(hex, 16).ok()?,
                3 => hex.bytes().fold(0, |value, byte| {
                    (value << 8) + char::from(byte).to_digit(16).unwrap() * 17
                }),
                _ => return None,
            }
        }
    };
    Some(Ink {
        variable: "",
        rgba: value << 8 | 255,
    })
}

fn translucent(mut ink: Ink, alpha: u8) -> Ink {
    ink.rgba = ink.rgba & !255 | u32::from(alpha);
    ink
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct ChartStyle {
    pub fill: Option<Ink>,
    pub color: Option<Ink>,
    pub stroke: Option<Ink>,
    pub radius: Option<f64>,
    pub stroke_width: Option<f64>,
}

impl ChartStyle {
    fn update(&mut self, line: &Statement, attributes: &str) -> Result<(), Error> {
        for entry in attributes
            .trim_end_matches(';')
            .split(',')
            .filter(|entry| !entry.trim().is_empty())
        {
            let (property, value) = entry
                .split_once(':')
                .ok_or_else(|| line.syntax("expected property: value"))?;
            let ink = || color(value).ok_or_else(|| line.syntax("invalid chart color"));
            let length = || {
                line.number(value.trim().trim_end_matches("px"))
                    .and_then(|value| {
                        if value > 0. && value <= 512. {
                            Ok(value)
                        } else {
                            Err(line.syntax("invalid length"))
                        }
                    })
            };
            match property.trim() {
                "color" => self.color = Some(ink()?),
                "fill" => self.fill = Some(ink()?),
                "stroke" | "stroke-color" => self.stroke = Some(ink()?),
                "stroke-width" => self.stroke_width = Some(length()?),
                "radius" => self.radius = Some(length()?),
                _ => return Err(line.syntax("unsupported chart style")),
            }
        }
        Ok(())
    }
}

type Point = [f64; 2];

fn cubic(points: &mut Vec<Point>, first: Point, second: Point, end: Point) {
    let start = *points.last().unwrap();
    for index in 1..=16 {
        let fraction = f64::from(index) / 16.;
        let rest = 1. - fraction;
        points.push(core::array::from_fn(|axis| {
            start[axis] * rest.powi(3)
                + 3. * first[axis] * fraction * rest * rest
                + 3. * second[axis] * fraction * fraction * rest
                + end[axis] * fraction.powi(3)
        }));
    }
}

fn arrow(drawing: &mut Drawing, from: Point, to: Point, ink: Ink) {
    drawing.line("pele-edge", [from, to], ink);
    let angle = (to[1] - from[1]).atan2(to[0] - from[0]);
    let wing = |offset: f64| [-10. * (angle + offset).cos(), -10. * (angle + offset).sin()];
    drawing.add(
        "pele-arrow",
        to[0],
        to[1],
        crate::drawing::Geometry::Path {
            points: vec![[0., 0.], wing(0.42), wing(-0.42)],
            closed: true,
        },
        Some(ink),
        None,
    );
}
