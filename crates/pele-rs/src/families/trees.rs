use {
    super::*,
    crate::{drawing::*, metrics::width},
};

pub(super) fn parse(family: &str, statements: Vec<Statement>) -> Result<Diagram, Error> {
    let mut nodes: Vec<Node> = Vec::new();
    let mut stack: Vec<(usize, usize)> = Vec::new();
    let base = statements.get(1).map_or(0, |line| line.indent);
    for line in statements {
        let text = line.text.as_str();
        if family == "mindmap" && text.starts_with("::") {
            let last = nodes
                .last_mut()
                .ok_or_else(|| line.syntax("missing node before annotation"))?;
            if let Some(classes) = text.strip_prefix(":::") {
                last.class = classes.trim().into()
            } else if let Some(icon) = text
                .strip_prefix("::icon(")
                .and_then(|value| value.strip_suffix(')'))
            {
                last.icon = icon.into()
            } else {
                return Err(line.syntax("invalid node annotation"));
            }
            continue;
        }
        let level = if family != "ishikawa" {
            line.indent
        } else if nodes.is_empty() {
            0
        } else {
            line.indent.saturating_sub(base) + 1
        };
        while stack.last().is_some_and(|(indent, _)| *indent >= level) {
            stack.pop();
        }
        if family == "mindmap" && stack.is_empty() && !nodes.is_empty() {
            return Err(line.error(ErrorKind::Semantic, "mindmap requires a single root"));
        }
        let mut node = Node {
            parent: stack.last().map(|(_, index)| *index),
            depth: stack.len(),
            label: text.into(),
            ..Node::default()
        };
        if family == "mindmap" {
            for (open, close, shape) in [
                ("((", "))", "circle"),
                ("))", "((", "bang"),
                ("{{", "}}", "hex"),
                ("[", "]", "rect"),
                ("(", ")", "rounded"),
                (")", "(", "cloud"),
            ] {
                if let Some((id, body)) = text.split_once(open)
                    && let Some(label) = body.strip_suffix(close)
                {
                    node.shape = shape;
                    node.id = id.trim().into();
                    node.label = label.trim_matches(['"', '\x60']).replace("**", "");
                    break;
                }
            }
        } else if family == "treeView" {
            let (name, description) = text.split_once("##").unwrap_or((text, ""));
            node.description = description.trim().into();
            let name = if let Some((name, icon)) = name.trim().split_once(" icon(") {
                node.icon = icon
                    .strip_suffix(')')
                    .ok_or_else(|| line.syntax("unclosed icon"))?
                    .into();
                name
            } else {
                name
            };
            let (name, classes) = name.split_once(":::").unwrap_or((name, ""));
            node.label = name.trim().trim_matches('"').into();
            node.class = classes.trim().into();
        }
        if node.label.is_empty() {
            return Err(line.syntax("expected a node label"));
        }
        stack.push((level, nodes.len()));
        nodes.push(node);
    }
    Ok(match family {
        "treeView" => Diagram::TreeView(nodes),
        "mindmap" => Diagram::Mindmap(nodes),
        _ => Diagram::Ishikawa(nodes),
    })
}

pub(super) fn tree_view(nodes: &[Node]) -> Drawing {
    let mut drawing = Drawing::new("treeView");
    let mut right = 0_f64;
    for (index, node) in nodes.iter().enumerate() {
        let left = 16. + node.depth as f64 * 28.;
        let top = index as f64 * 28.;
        let advance = width(&node.label, 16.);
        if let Some(parent) = node.parent {
            drawing.line(
                "pele-tree-guides",
                [
                    [left - 20., parent as f64 * 28. + 26.],
                    [left - 20., top + 14.],
                    [left - 4., top + 14.],
                ],
                BORDER,
            );
        }
        if node
            .class
            .split_whitespace()
            .any(|name| name == "highlight")
        {
            drawing.rect(
                "pele-tree-highlight",
                [left - 4., top, advance + 8., 28.],
                4.,
                SURFACE,
            );
        }
        let label = drawing.text(
            "pele-label",
            left + advance / 2.,
            top + 19.,
            &node.label,
            16.,
            FG,
        );
        if !node.class.is_empty() {
            label.class.push(' ');
            label.class.push_str(&node.class)
        }
        let description = width(&node.description, 14.);
        if description > 0. {
            drawing.text(
                "pele-tree-description",
                left + advance + 16. + description / 2.,
                top + 19.,
                &node.description,
                14.,
                MUTED,
            );
        }
        right = right.max(left + advance + 16. + description);
    }
    drawing.bounds(right, nodes.len() as f64 * 28.);
    drawing
}

pub(super) fn mindmap(nodes: &[Node]) -> Drawing {
    let mut drawing = Drawing::new("mindmap");
    let mut centers = vec![0.; nodes.len()];
    let mut children = vec![None; nodes.len()];
    let mut branches = vec![0; nodes.len()];
    let mut branch = 0;
    let mut height = 0.;
    let mut right = 0_f64;
    let labels: Vec<_> = nodes.iter().map(|node| wrap(&node.label, 16)).collect();
    // Lay leaves out in source order. The reverse pass centers each parent
    // between its outer children without recursive traversal.
    for (index, node) in nodes.iter().enumerate() {
        if let Some(parent) = node.parent {
            if parent == 0 {
                branch += 1
            }
            branches[index] = branch;
            let (_, last) = children[parent].get_or_insert((index, index));
            *last = index;
        }
    }
    for (index, node) in nodes.iter().enumerate() {
        if children[index].is_none() {
            let size = if matches!(node.shape, "circle" | "bang" | "cloud") {
                188.
            } else {
                60.
            };
            let row = (labels[index].len() as f64 * 20. + 40.).max(size);
            centers[index] = height + row / 2.;
            height += row;
        }
    }
    for index in (0..nodes.len()).rev() {
        if let Some((first, last)) = children[index] {
            centers[index] = (centers[first] + centers[last]) / 2.;
        }
    }
    let extent = labels.iter().map(|lines| lines.len()).max().unwrap_or(0) as f64 * 20. + 32.;
    let inset = extent.max(96.);
    for (index, node) in nodes.iter().enumerate() {
        let center = 96. + node.depth as f64 * 236.;
        let middle = centers[index] + inset;
        let color = series(branches[index]);
        if let Some(parent) = node.parent {
            drawing.line(
                "pele-branch",
                [
                    [center - 236., centers[parent] + inset],
                    [center - 118., centers[parent] + inset],
                    [center - 118., middle],
                    [center, middle],
                ],
                color,
            );
        }
        right = right.max(center + 96.);
    }
    for (index, node) in nodes.iter().enumerate() {
        let center = 96. + node.depth as f64 * 236.;
        let middle = centers[index] + inset;
        let lines = &labels[index];
        let half = lines.len() as f64 * 10. + 10.;
        let geometry = match node.shape {
            "circle" => Geometry::Circle { radius: 88. },
            "hex" => Geometry::Path {
                points: vec![
                    [-92., 0.],
                    [-78., -half],
                    [78., -half],
                    [92., 0.],
                    [78., half],
                    [-78., half],
                ],
                closed: true,
            },
            "cloud" | "bang" => {
                let points = (0..60)
                    .map(|step| {
                        let angle = step as f64 * core::f64::consts::TAU / 60.;
                        let radius = if node.shape == "cloud" {
                            82. + 6. * (angle * 10.).cos()
                        } else if step % 2 == 0 {
                            90.
                        } else {
                            72.
                        };
                        [radius * angle.cos(), radius * angle.sin()]
                    })
                    .collect();
                Geometry::Path {
                    points,
                    closed: true,
                }
            }
            _ => Geometry::Rect {
                width: 176.,
                height: 2. * half,
                radius: if node.shape == "rect" {
                    0.
                } else if index == 0 {
                    half
                } else {
                    6.
                },
            },
        };
        let (left, top) = if matches!(geometry, Geometry::Rect { .. }) {
            (center - 88., middle - half)
        } else {
            (center, middle)
        };
        let element = drawing.add(
            "pele-node",
            left,
            top,
            geometry,
            Some(SURFACE),
            Some(series(branches[index])),
        );
        element.id = node.id.clone();
        if !node.class.is_empty() {
            element.class.push(' ');
            element.class.push_str(&node.class)
        }
        label(&mut drawing, lines, center, middle - half + 10.);
    }
    drawing.bounds(right, height + inset * 2.);
    drawing
}

pub(super) fn fishbone(nodes: &[Node]) -> Drawing {
    let mut drawing = Drawing::new("ishikawa");
    let Some(head) = nodes.first() else {
        return drawing;
    };
    let mut categories: Vec<Vec<&Node>> = Vec::new();
    for node in &nodes[1..] {
        if node.depth == 1 {
            categories.push(Vec::new())
        }
        categories.last_mut().unwrap().push(node);
    }
    let longest = categories.iter().map(Vec::len).max().unwrap_or(1) as f64;
    let middle = longest * 32. + 40.;
    let category_width = nodes
        .iter()
        .map(|node| width(&node.label, 14.) + node.depth as f64 * 16.)
        .fold(120., f64::max)
        + middle / 2.
        + 48.;
    let end = categories.len().div_ceil(2) as f64 * category_width + 30.;
    drawing.line("pele-ishikawa-spine", [[0., middle], [end, middle]], LINE);
    for (index, category) in categories.iter().enumerate() {
        let join = (index / 2 + 1) as f64 * category_width;
        let sign = if index % 2 == 0 { -1. } else { 1. };
        let extent = category.len() as f64 * 32.;
        let left = join - extent / 2.;
        let top = middle + sign * extent;
        drawing.line("pele-ishikawa-bones", [[left, top], [join, middle]], LINE);
        let advance = width(&category[0].label, 14.);
        drawing
            .rect(
                "pele-ishikawa-category",
                [left - advance - 10., top - 14., advance + 20., 28.],
                4.,
                SURFACE,
            )
            .stroke = Some(series(index));
        drawing.text(
            "pele-label",
            left - advance / 2.,
            top + 5.,
            &category[0].label,
            14.,
            FG,
        );
        for (row, cause) in category.iter().enumerate().skip(1) {
            let right = left + row as f64 * 16.;
            let baseline = top - sign * row as f64 * 32.;
            let stub = right - cause.depth as f64 * 16.;
            drawing.line(
                "pele-ishikawa-bones",
                [[stub, baseline], [right, baseline]],
                BORDER,
            );
            drawing.text(
                "pele-ishikawa-causes",
                stub - 5. - width(&cause.label, 14.) / 2.,
                baseline + 5.,
                &cause.label,
                14.,
                FG,
            );
        }
    }
    let advance = width(&head.label, 16.) + 24.;
    drawing
        .rect(
            "pele-ishikawa-head",
            [end, middle - 20., advance, 40.],
            6.,
            SURFACE,
        )
        .stroke = Some(LINE);
    drawing.text(
        "pele-label",
        end + advance / 2.,
        middle + 6.,
        &head.label,
        16.,
        FG,
    );
    drawing.bounds(end + advance, 2. * middle);
    drawing
}
