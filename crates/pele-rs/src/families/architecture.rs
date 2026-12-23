use {
    super::{placement::*, *},
    crate::drawing::*,
    std::collections::{BTreeMap, BTreeSet, VecDeque},
};

#[derive(Clone, Debug, PartialEq)]
pub struct ArchitectureNode {
    pub id: String,
    pub kind: String,
    pub icon: String,
    pub label: String,
    pub parent: Option<usize>,
    pub frame: FrameBox,
}

#[derive(Clone, Debug, PartialEq)]
pub struct ArchitectureEdge {
    pub endpoints: [usize; 2],
    pub ports: [char; 2],
    pub heads: [bool; 2],
    pub label: String,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Architecture {
    pub nodes: Vec<ArchitectureNode>,
    pub edges: Vec<ArchitectureEdge>,
}

fn direction(side: char) -> [i32; 2] {
    match side {
        'R' => [1, 0],
        'L' => [-1, 0],
        'T' => [0, -1],
        _ => [0, 1],
    }
}

pub(super) fn parse(lines: Vec<Statement>) -> Result<Diagram, Error> {
    let mut nodes = Vec::<ArchitectureNode>::new();
    let mut edges = Vec::new();
    let mut ids = BTreeMap::new();
    let mut depths = Vec::new();
    for line in &lines {
        let (kind, body) = line.parts();
        if !matches!(kind, "service" | "group" | "junction") {
            continue;
        }
        let (body, parent) = match body.rsplit_once(" in ") {
            Some((body, group)) if !group.contains(']') => {
                let parent = ids
                    .get(group.trim())
                    .copied()
                    .filter(|&index: &usize| nodes[index].kind == "group")
                    .ok_or_else(|| line.error(ErrorKind::Semantic, "unknown architecture group"))?;
                (body.trim(), Some(parent))
            }
            _ => (body, None),
        };
        let (spec, label) = if body.contains('[') {
            named(line, body)?
        } else {
            (body, "")
        };
        let (id, icon) = if let Some((id, icon)) = spec.split_once('(') {
            (
                id.trim(),
                icon.strip_suffix(')')
                    .ok_or_else(|| line.syntax("unclosed icon"))?,
            )
        } else {
            (spec, "")
        };
        if id.is_empty()
            || id.contains(char::is_whitespace)
            || ids.insert(id, nodes.len()).is_some()
        {
            return Err(line.error(ErrorKind::Semantic, "invalid or duplicate architecture id"));
        }
        let depth = parent.map_or(0, |index| depths[index] + 1);
        if depth > 16 {
            return Err(line.error(ErrorKind::Limit, "group nesting limit"));
        }
        depths.push(depth);
        nodes.push(ArchitectureNode {
            id: id.into(),
            kind: kind.into(),
            icon: icon.into(),
            label: label.into(),
            parent,
            frame: FrameBox::default(),
        });
    }
    let mut neighbors = vec![Vec::new(); nodes.len()];
    let mut alignments = Vec::new();
    for line in &lines {
        let resolve = |name: &str| {
            let index = *ids
                .get(name.trim_end_matches("{group}"))
                .ok_or_else(|| line.error(ErrorKind::Semantic, "unknown service"))?;
            if name.ends_with("{group}") {
                nodes[index]
                    .parent
                    .ok_or_else(|| line.error(ErrorKind::Semantic, "missing enclosing group"))
            } else {
                Ok(index)
            }
        };
        let (kind, body) = line.parts();
        match kind {
            "group" | "service" | "junction" => continue,
            "align" => {
                let mut words = body.split_whitespace();
                let step = match words.next() {
                    Some("row") => [1, 0],
                    Some("column") => [0, 1],
                    _ => return Err(line.syntax("expected row or column")),
                };
                let members = words.map(resolve).collect::<Result<Vec<_>, _>>()?;
                if members.len() < 2 {
                    return Err(line.syntax("expected alignment members"));
                }
                for pair in members.windows(2) {
                    neighbors[pair[0]].push((pair[1], step));
                    neighbors[pair[1]].push((pair[0], [-step[0], -step[1]]));
                }
                alignments.push((line, members, step[0] as usize));
            }
            _ => {
                let (left, rest) = line
                    .text
                    .split_once(':')
                    .ok_or_else(|| line.syntax("expected source port"))?;
                let (middle, right) = rest
                    .rsplit_once(':')
                    .ok_or_else(|| line.syntax("expected target port"))?;
                let mut symbols = middle.trim().chars();
                let port = |value: Option<char>| {
                    value
                        .filter(|side| "LRTB".contains(*side))
                        .ok_or_else(|| line.syntax("invalid architecture port"))
                };
                let ports = [port(symbols.next())?, port(symbols.next_back())?];
                let connector = symbols.as_str().trim();
                let heads = [connector.starts_with('<'), connector.ends_with('>')];
                let connector = connector
                    .trim_start_matches('<')
                    .trim_end_matches('>')
                    .trim();
                let label = if connector == "--" {
                    ""
                } else {
                    connector
                        .strip_prefix("-[")
                        .and_then(|label| label.strip_suffix("]-"))
                        .ok_or_else(|| line.syntax("invalid architecture link"))?
                };
                let endpoints = [resolve(left.trim())?, resolve(right.trim())?];
                edges.push(ArchitectureEdge {
                    endpoints,
                    ports,
                    heads,
                    label: unquote(label).into(),
                });
            }
        }
    }
    // Place aligned chains first. Port directions then guide unplaced peers.
    for edge in &edges {
        for side in 0..2 {
            let leaf = |index: usize| {
                nodes
                    .iter()
                    .position(|node| node.parent == Some(index))
                    .unwrap_or(index)
            };
            neighbors[leaf(edge.endpoints[side])]
                .push((leaf(edge.endpoints[1 - side]), direction(edge.ports[side])));
        }
    }
    let mut occupied = BTreeSet::new();
    let mut locations = vec![None; nodes.len()];
    let mut next = 0;
    for root in 0..nodes.len() {
        if nodes[root].kind == "group" || locations[root].is_some() {
            continue;
        }
        let mut queue = VecDeque::from([(root, [next, 0], [1, 0])]);
        while let Some((index, mut cell, step)) = queue.pop_front() {
            if locations[index].is_some() {
                continue;
            }
            while !occupied.insert(cell) {
                cell[usize::from(step[0] != 0)] += 1;
            }
            next = next.max(cell[0] + 1);
            locations[index] = Some(cell);
            for &(target, delta) in &neighbors[index] {
                queue.push_back((target, [cell[0] + delta[0], cell[1] + delta[1]], delta));
            }
        }
    }
    for (line, members, axis) in alignments {
        let coordinate =
            locations[members[0]].ok_or_else(|| line.syntax("cannot align an empty group"))?[axis];
        for index in members {
            let cell = locations[index]
                .as_mut()
                .ok_or_else(|| line.syntax("cannot align group"))?;
            occupied.remove(cell);
            cell[axis] = coordinate;
            while !occupied.insert(*cell) {
                cell[1 - axis] += 1;
            }
        }
    }
    let depth = depths.into_iter().max().unwrap_or_default() as f64;
    let captions: Vec<_> = nodes.iter().map(|node| wrap(&node.label, 18)).collect();
    let stride_x = 150.
        + depth * 40.
        + captions
            .iter()
            .map(|lines| text_width(lines))
            .fold(0., f64::max);
    let stride_y =
        142. + depth * 64. + captions.iter().map(Vec::len).max().unwrap_or_default() as f64 * 20.;
    for index in (0..nodes.len()).rev() {
        let frame = if nodes[index].kind == "group" {
            let mut children = nodes
                .iter()
                .enumerate()
                .filter(|(_, node)| node.parent == Some(index))
                .map(|(child, node)| {
                    let mut bounds = node.frame;
                    if node.kind == "service" {
                        let width = bounds.width.max(text_width(&captions[child]));
                        bounds.left -= (width - bounds.width) / 2.;
                        bounds.width = width;
                        bounds.height += 4. + captions[child].len() as f64 * 20.;
                    }
                    bounds
                });
            let mut bounds = children.next().unwrap_or_else(|| {
                next += 1;
                FrameBox {
                    left: next as f64 * stride_x,
                    width: 100.,
                    height: 36.,
                    ..Default::default()
                }
            });
            for child in children {
                let right = (bounds.left + bounds.width).max(child.left + child.width);
                let bottom = (bounds.top + bounds.height).max(child.top + child.height);
                bounds.left = bounds.left.min(child.left);
                bounds.top = bounds.top.min(child.top);
                bounds.width = right - bounds.left;
                bounds.height = bottom - bounds.top;
            }
            let heading = 20. + captions[index].len() as f64 * 20.;
            FrameBox {
                left: bounds.left - 18.,
                top: bounds.top - heading,
                width: bounds.width.max(text_width(&captions[index])) + 36.,
                height: bounds.height + heading + 18.,
            }
        } else {
            let [column, row] = locations[index].unwrap();
            let size = if nodes[index].kind == "junction" {
                10.
            } else {
                54.
            };
            FrameBox {
                left: column as f64 * stride_x - size / 2.,
                top: row as f64 * stride_y - size / 2.,
                width: size,
                height: size,
            }
        };
        nodes[index].frame = frame;
    }
    let left = nodes.iter().map(|node| node.frame.left).fold(0., f64::min) - stride_x / 2.;
    let top = nodes.iter().map(|node| node.frame.top).fold(0., f64::min) - 24.;
    for node in &mut nodes {
        node.frame.left -= left;
        node.frame.top -= top;
    }
    Ok(Diagram::Architecture(Architecture { nodes, edges }))
}

impl Architecture {
    pub(super) fn draw(&self) -> Drawing {
        let mut drawing = Drawing::new("architecture");
        let mut width = 40_f64;
        let mut height = 40_f64;
        for node in &self.nodes {
            let frame = node.frame;
            let [x, y] = frame.center();
            let lines = wrap(&node.label, 18);
            let mut top = frame.top + frame.height + 4.;
            match node.kind.as_str() {
                "group" => {
                    top = frame.top + 4.;
                    let element = drawing.rect("pele-group", frame.bounds(), 10., BG);
                    element.stroke = Some(BORDER);
                    element.id = node.id.clone();
                }
                "junction" => {
                    drawing
                        .add(
                            "pele-junction",
                            x,
                            y,
                            Geometry::Circle { radius: 5. },
                            Some(LINE),
                            None,
                        )
                        .id = node.id.clone()
                }
                _ => {
                    let element = drawing.rect("pele-service", frame.bounds(), 10., SURFACE);
                    element.id = node.id.clone();
                    element.stroke = Some(BORDER);
                    match node.icon.as_str() {
                        "server" | "database" | "disk" => {
                            for row in [-10., 0., 10.] {
                                drawing.rect(
                                    "pele-icon",
                                    [x - 16., y + row - 4., 32., 8.],
                                    if node.icon == "server" { 1. } else { 4. },
                                    series(0),
                                );
                                drawing.line(
                                    "pele-icon",
                                    [[x - 12., y + row], [x - 8., y + row]],
                                    BG,
                                );
                            }
                        }
                        "cloud" => {
                            for (offset, radius) in [(-10., 9.), (0., 14.), (11., 8.)] {
                                drawing.add(
                                    "pele-icon",
                                    x + offset,
                                    y + 5. - radius / 2.,
                                    Geometry::Circle { radius },
                                    Some(series(0)),
                                    None,
                                );
                            }
                        }
                        "internet" => {
                            drawing.add(
                                "pele-icon",
                                x,
                                y,
                                Geometry::Circle { radius: 17. },
                                None,
                                Some(LINE),
                            );
                            for offset in [-8., 0., 8.] {
                                drawing.line(
                                    "pele-icon",
                                    [[x - 15., y + offset], [x + 15., y + offset]],
                                    LINE,
                                );
                            }
                            drawing.line("pele-icon", [[x, y - 17.], [x, y + 17.]], LINE);
                        }
                        _ => {
                            drawing.text(
                                "pele-icon",
                                x,
                                y + 5.,
                                node.icon
                                    .rsplit(':')
                                    .next()
                                    .unwrap_or("")
                                    .chars()
                                    .take(6)
                                    .collect::<String>(),
                                12.,
                                FG,
                            );
                        }
                    }
                }
            }
            label(&mut drawing, &lines, x, top);
            width = width
                .max(frame.left + frame.width + 24.)
                .max(x + text_width(&lines) / 2. + 24.);
            height = height
                .max(frame.top + frame.height + 52.)
                .max(top + lines.len() as f64 * 20. + 24.);
        }
        for edge in &self.edges {
            let [from, to] = core::array::from_fn(|side| {
                let node = &self.nodes[edge.endpoints[side]];
                let mut point = node.frame.port(edge.ports[side]);
                if node.kind == "service" && edge.ports[side] == 'B' {
                    point[1] += 4. + wrap(&node.label, 18).len() as f64 * 20.;
                }
                point
            });
            let mid = [(from[0] + to[0]) / 2., (from[1] + to[1]) / 2.];
            let [start, end] = core::array::from_fn(|side| {
                let point = [from, to][side];
                let delta = direction(edge.ports[side]);
                [
                    point[0] + 14. * f64::from(delta[0]),
                    point[1] + 14. * f64::from(delta[1]),
                ]
            });
            let horizontal = |side: usize| "LR".contains(edge.ports[side]);
            let bends = match (horizontal(0), horizontal(1)) {
                (true, true) => [[mid[0], start[1]], [mid[0], end[1]]],
                (false, false) => [[start[0], mid[1]], [end[0], mid[1]]],
                (true, false) => [[end[0], start[1]], end],
                (false, true) => [[start[0], end[1]], end],
            };
            drawing.line(
                "pele-edge",
                [from, start, bends[0], bends[1], end, to],
                LINE,
            );
            if edge.heads[0] {
                arrow(&mut drawing, start, from, LINE);
            }
            if edge.heads[1] {
                arrow(&mut drawing, end, to, LINE);
            }
            if !edge.label.is_empty() {
                drawing.text("pele-edge-label", mid[0], mid[1] - 6., &edge.label, 13., FG);
            }
        }
        drawing.bounds(width, height);
        drawing
    }
}
