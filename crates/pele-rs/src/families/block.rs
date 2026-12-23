use {
    super::{placement::*, *},
    crate::drawing::*,
    std::collections::BTreeMap,
};

#[derive(Clone, Debug, Default, PartialEq)]
pub struct BlockNode {
    pub id: String,
    pub label: String,
    pub parent: Option<usize>,
    pub shape: String,
    pub span: usize,
    pub columns: Option<usize>,
    pub directions: Vec<String>,
    pub style: ChartStyle,
}

#[derive(Clone, Debug, PartialEq)]
pub struct BlockLink {
    pub source: usize,
    pub target: usize,
    pub label: String,
    pub heads: [bool; 2],
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Block {
    pub nodes: Vec<BlockNode>,
    pub links: Vec<BlockLink>,
    pub columns: Option<usize>,
}

fn count(line: &Statement, text: &str) -> Result<usize, Error> {
    text.parse()
        .ok()
        .filter(|count| (1..=512).contains(count))
        .ok_or_else(|| line.syntax("invalid block span or column count"))
}

pub(super) fn node(line: &Statement, input: &mut &str, flow: bool) -> Result<BlockNode, Error> {
    let end = input
        .find(|character: char| {
            !character.is_alphanumeric()
                && !matches!(character, '_' | '-')
                && !(flow && matches!(character, '.' | '$' | '&'))
        })
        .unwrap_or(input.len());
    let end = if flow {
        input[..end].find("--").unwrap_or(end)
    } else {
        end
    };
    let end = if flow {
        input[..end].find("-.").unwrap_or(end)
    } else {
        end
    };
    let end = if flow {
        input[..end]
            .char_indices()
            .find(|&(index, symbol)| index > 0 && symbol == '&')
            .map_or(end, |(index, _)| index)
    } else {
        end
    };
    let id = input[..end].trim_end_matches('-');
    if id.is_empty() {
        return Err(line.syntax("expected block id"));
    }
    *input = &input[id.len()..];
    let mut node = BlockNode {
        id: id.into(),
        label: id.into(),
        shape: "rect".into(),
        span: 1,
        ..Default::default()
    };
    if !flow && id == "space" {
        node.shape = "space".into();
    }
    for (open, close, shape) in [
        ("(((", ")))", "double-circle"),
        ("((", "))", "circle"),
        ("([", "])", "stadium"),
        ("[[", "]]", "subroutine"),
        ("[(", ")]", "database"),
        ("{{", "}}", "hexagon"),
        ("<[", "]>", "arrow"),
        ("[/", "]", "slant"),
        ("[\\", "]", "slant"),
        ("[", "]", "rect"),
        ("(", ")", "rounded"),
        ("{", "}", "diamond"),
        (">", "]", "asymmetric"),
    ] {
        let Some(rest) = input.strip_prefix(open) else {
            continue;
        };
        let (body, tail) = if let Some(quoted) = rest.strip_prefix('"') {
            let (label, suffix) = quoted
                .split_once('"')
                .ok_or_else(|| line.syntax("unclosed block text"))?;
            (label, suffix)
        } else {
            let end = rest
                .find(close)
                .ok_or_else(|| line.syntax("unclosed block"))?;
            rest.split_at(if shape == "slant" && rest[..end].ends_with(['/', '\\']) {
                end - 1
            } else {
                end
            })
        };
        node.label = body.replace("&nbsp;", " ");
        node.shape = shape.into();
        let mut tail = tail;
        if shape == "slant" {
            let side = tail
                .chars()
                .next()
                .filter(|side| matches!(side, '/' | '\\'))
                .ok_or_else(|| line.syntax("invalid slanted block"))?;
            node.shape = format!("{}{side}", &open[1..]);
            tail = &tail[1..];
        }
        *input = tail
            .strip_prefix(close)
            .ok_or_else(|| line.syntax("missing block delimiter"))?;
        if shape == "arrow" {
            let (directions, rest) = input
                .strip_prefix('(')
                .and_then(|text| text.split_once(')'))
                .ok_or_else(|| line.syntax("missing arrow directions"))?;
            for direction in list(directions) {
                if !matches!(direction, "left" | "right" | "up" | "down" | "x" | "y") {
                    return Err(line.syntax("invalid arrow direction"));
                }
                node.directions.push(direction.into());
            }
            *input = rest;
        }
        break;
    }
    if !flow && let Some(rest) = input.strip_prefix(':') {
        let length = rest.bytes().take_while(u8::is_ascii_digit).count();
        node.span = count(line, &rest[..length])?;
        *input = &rest[length..];
    }
    Ok(node)
}

pub(super) fn parse(lines: Vec<Statement>) -> Result<Diagram, Error> {
    let mut chart = Block::default();
    let mut stack = Vec::<usize>::new();
    let mut ids = BTreeMap::new();
    let mut classes = BTreeMap::new();
    let mut styles = Vec::new();
    let mut total_span = 0;
    for line in &lines {
        let (kind, body) = line.parts();
        let parent = stack.last().copied();
        match kind {
            "end" => {
                stack.pop().ok_or_else(|| line.syntax("unexpected end"))?;
            }
            "columns" => {
                let columns = if body == "auto" {
                    None
                } else {
                    Some(count(line, body)?)
                };
                if let Some(index) = parent {
                    chart.nodes[index].columns = columns;
                } else {
                    chart.columns = columns;
                }
            }
            "classDef" | "style" | "class" => {
                let (names, attributes) = body
                    .trim_end_matches(';')
                    .split_once(char::is_whitespace)
                    .ok_or_else(|| line.syntax("missing block style"))?;
                if kind == "classDef" {
                    classes.insert(names, attributes);
                } else {
                    styles.push((line, kind, names, attributes));
                }
            }
            _ if kind == "block" || kind.starts_with("block:") => {
                let mut parts = kind.split(':').skip(1);
                let id = parts.next().unwrap_or("").to_owned();
                let span = parts
                    .next()
                    .map(|value| count(line, value))
                    .transpose()?
                    .unwrap_or(1);
                let index = chart.nodes.len();
                if !id.is_empty() && ids.insert(id.clone(), index).is_some() {
                    return Err(line.error(ErrorKind::Semantic, "duplicate block group"));
                }
                total_span += span;
                if total_span > 16384 {
                    return Err(line.error(ErrorKind::Limit, "block grid too large"));
                }
                stack.push(index);
                chart.nodes.push(BlockNode {
                    id,
                    span,
                    shape: "group".into(),
                    parent,
                    ..Default::default()
                });
            }
            _ => {
                let mut input = line.text.trim_end_matches(';');
                let mut pending = None;
                while !input.is_empty() {
                    let mut item = node(line, &mut input, false)?;
                    item.parent = parent;
                    let index = if item.shape != "space"
                        && let Some(&index) = ids.get(&item.id)
                    {
                        if item.label != item.id || item.shape != "rect" {
                            let existing = &mut chart.nodes[index];
                            existing.label = item.label;
                            existing.shape = item.shape;
                            existing.directions = item.directions;
                        }
                        index
                    } else {
                        let index = chart.nodes.len();
                        if item.shape != "space" {
                            ids.insert(item.id.clone(), index);
                        }
                        total_span += item.span;
                        if total_span > 16384 {
                            return Err(line.error(ErrorKind::Limit, "block grid too large"));
                        }
                        chart.nodes.push(item);
                        index
                    };
                    if let Some((source, label, heads)) = pending.take() {
                        chart.links.push(BlockLink {
                            source,
                            target: index,
                            label,
                            heads,
                        });
                    }
                    input = input.trim_start();
                    if input.starts_with("--") || input.starts_with("<--") {
                        let back = input.starts_with('<');
                        input = input
                            .trim_start_matches('<')
                            .trim_start_matches('-')
                            .trim_start();
                        let mut text = String::new();
                        if let Some(rest) = input.strip_prefix('"') {
                            let (label, suffix) = rest
                                .split_once('"')
                                .ok_or_else(|| line.syntax("unclosed edge label"))?;
                            text = label.into();
                            input = suffix.trim_start().trim_start_matches('-');
                        }
                        let forward = input.starts_with('>');
                        input = input.trim_start_matches('>').trim_start();
                        pending = Some((index, text, [back, forward]));
                    }
                }
                if pending.is_some() {
                    return Err(line.syntax("missing block link target"));
                }
            }
        }
    }
    if !stack.is_empty() {
        return Err(lines.last().unwrap().syntax("unclosed block"));
    }
    for (line, kind, names, attributes) in styles {
        let properties = if kind == "class" {
            *classes
                .get(attributes.trim())
                .ok_or_else(|| line.syntax("unknown block class"))?
        } else {
            attributes
        };
        for id in list(names) {
            let index = *ids
                .get(id)
                .ok_or_else(|| line.error(ErrorKind::Semantic, "unknown block style target"))?;
            for property in list(properties) {
                // Pele ignores malformed declarations in the documentation's negative example.
                if property.contains(':') && !property.starts_with("stroke-dasharray:") {
                    chart.nodes[index].style.update(line, property)?;
                }
            }
        }
    }
    Ok(Diagram::Block(chart))
}

impl Block {
    pub(super) fn draw(&self) -> Drawing {
        let mut drawing = Drawing::new("block");
        let captions: Vec<_> = self
            .nodes
            .iter()
            .map(|item| wrap(&item.label, 30))
            .collect();
        let mut frames = vec![FrameBox::default(); self.nodes.len()];
        let root = frames.len();
        let mut children = vec![Vec::new(); root + 1];
        for (index, item) in self.nodes.iter().enumerate() {
            children[item.parent.unwrap_or(root)].push((index, item.span));
            let width = (text_width(&captions[index]) + 48.).max(78.);
            let height = 48. + 20. * captions[index].len() as f64;
            let size = if item.shape.contains("circle") {
                [width.max(height); 2]
            } else if item.shape == "diamond" {
                [width * 1.6, height * 1.6]
            } else {
                [width, height]
            };
            frames[index].width = size[0];
            frames[index].height = size[1];
        }
        // Parents precede children in the source. Measure the synthetic root last.
        for index in (0..root).rev().chain([root]) {
            if children[index].is_empty() {
                continue;
            }
            let columns = self
                .nodes
                .get(index)
                .map_or(self.columns, |node| node.columns)
                .unwrap_or_else(|| children[index].iter().map(|item| item.1).sum());
            let size = grid(&mut frames, &children[index], columns, 34., 14., 0.);
            if index == root {
                position(
                    &mut drawing,
                    &mut frames,
                    self.nodes.iter().map(|item| item.parent),
                    size,
                );
            } else {
                frames[index] = size;
            }
        }
        for (index, item) in self.nodes.iter().enumerate() {
            if item.shape == "space" {
                continue;
            }
            let frame = frames[index];
            item.paint(&mut drawing, frame, "pele-block");
            let [x, y] = frame.center();
            for (row, line) in captions[index].iter().enumerate() {
                drawing.text(
                    "pele-label",
                    x,
                    y + 5. + 20. * (row as f64 - (captions[index].len() as f64 - 1.) / 2.),
                    line,
                    14.,
                    item.style.color.unwrap_or(FG),
                );
            }
        }
        for link in &self.links {
            connect(
                &mut drawing,
                frames[link.source],
                frames[link.target],
                link.heads,
                &link.label,
                [LINE, FG],
                [0.; 2],
            );
        }
        drawing
    }
}

impl BlockNode {
    pub(super) fn paint(&self, drawing: &mut Drawing, frame: FrameBox, class: &str) {
        let [x, y] = frame.center();
        let half_width = frame.width / 2.;
        let half_height = frame.height / 2.;
        let fill = self
            .style
            .fill
            .unwrap_or(if self.shape == "group" { BG } else { SURFACE });
        let stroke = self.style.stroke.unwrap_or(BORDER);
        let class = format!(
            "{class} pele-{}",
            if self.shape.contains(['/', '\\']) {
                "slant"
            } else {
                &self.shape
            }
        );
        let polygon = match self.shape.as_str() {
            "diamond" => vec![
                [0., -half_height],
                [half_width, 0.],
                [0., half_height],
                [-half_width, 0.],
            ],
            "hexagon" | "asymmetric" => {
                let cut = if self.shape == "hexagon" { 14. } else { -14. };
                vec![
                    [-half_width + 14., -half_height],
                    [half_width - 14., -half_height],
                    [half_width, 0.],
                    [half_width - 14., half_height],
                    [-half_width + 14., half_height],
                    [-half_width + 14. - cut, 0.],
                ]
            }
            "//" | "\\\\" | "/\\" | "\\/" => {
                let left = if self.shape.starts_with('/') {
                    10.
                } else {
                    -10.
                };
                let right = if self.shape.ends_with('/') { 10. } else { -10. };
                vec![
                    [-half_width + 10. + left, -half_height],
                    [half_width - 10. + right, -half_height],
                    [half_width - 10. - right, half_height],
                    [-half_width + 10. - left, half_height],
                ]
            }
            "arrow" => {
                let mut points = Vec::new();
                for (side, axis) in [("up", "y"), ("right", "x"), ("down", "y"), ("left", "x")] {
                    let (along, across) = if axis == "y" {
                        (half_width, half_height)
                    } else {
                        (half_height, half_width)
                    };
                    let mut add = |position, depth: f64| {
                        points.push(match side {
                            "up" => [position, -depth],
                            "right" => [depth, position],
                            "down" => [-position, depth],
                            _ => [-depth, -position],
                        })
                    };
                    add(12. - along, across - 12.);
                    if self
                        .directions
                        .iter()
                        .any(|value| value == side || value == axis)
                    {
                        add(12. - along, across - 5.);
                        add(0., across);
                        add(along - 12., across - 5.);
                    }
                }
                points
            }
            _ => vec![],
        };
        let element = if !polygon.is_empty() {
            drawing.add(
                &class,
                x,
                y,
                Geometry::Path {
                    points: polygon,
                    closed: true,
                },
                Some(fill),
                Some(stroke),
            )
        } else if self.shape.contains("circle") {
            let radius = half_width.min(half_height);
            if self.shape == "double-circle" {
                drawing.add(
                    "pele-ring",
                    x,
                    y,
                    Geometry::Circle { radius },
                    None,
                    Some(stroke),
                );
            }
            drawing.add(
                &class,
                x,
                y,
                Geometry::Circle {
                    radius: radius
                        - if self.shape == "double-circle" {
                            5.
                        } else {
                            0.
                        },
                },
                Some(fill),
                Some(stroke),
            )
        } else {
            let radius = match self.shape.as_str() {
                "stadium" => half_height,
                "database" | "rounded" => 10.,
                _ => 0.,
            };
            drawing.rect(
                &class,
                frame.bounds(),
                self.style.radius.unwrap_or(radius),
                fill,
            )
        };
        element.stroke = Some(stroke);
        element.stroke_width = self.style.stroke_width.unwrap_or(1.);
        element.id = self.id.clone();
        if self.shape == "subroutine" {
            for side in [-1., 1.] {
                let edge = x + side * (half_width - 7.);
                drawing.line(
                    "pele-divider",
                    [[edge, frame.top], [edge, y + half_height]],
                    stroke,
                );
            }
        } else if self.shape == "database" {
            let mut rim = vec![[frame.left, frame.top + 10.]];
            cubic(
                &mut rim,
                [frame.left, frame.top + 22.],
                [x + half_width, frame.top + 22.],
                [x + half_width, frame.top + 10.],
            );
            drawing.line("pele-rim", rim, stroke);
        }
    }
}
