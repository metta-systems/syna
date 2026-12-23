use {
    super::*,
    crate::{drawing::*, metrics::width},
    std::collections::BTreeMap,
};

#[derive(Clone, Debug, PartialEq)]
pub struct FlowNode {
    pub name: String,
    pub layer: usize,
    pub value: f64,
    pub ink: Ink,
}

#[derive(Clone, Debug, PartialEq)]
pub struct FlowLink {
    pub source: usize,
    pub target: usize,
    pub weight: f64,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Sankey {
    pub nodes: Vec<FlowNode>,
    pub links: Vec<FlowLink>,
    pub show_values: bool,
    pub node_width: f64,
    pub padding: f64,
}

pub(super) fn parse(lines: Vec<Statement>, config: Config) -> Result<Diagram, Error> {
    let mut nodes = Vec::<FlowNode>::new();
    let mut links = Vec::new();
    let mut ids = BTreeMap::new();
    for line in &lines {
        let fields: Vec<_> = list(&line.text).collect();
        let [source, target, value] = fields.as_slice() else {
            return Err(line.syntax("expected source,target,value"));
        };
        let weight = line.number(unquote(value))?;
        if weight < 0. {
            return Err(line.error(ErrorKind::Semantic, "negative flow"));
        }
        let mut node = |raw: &str| {
            let name = unquote(raw).replace("\"\"", "\"");
            if name.is_empty() {
                return Err(line.syntax("empty flow endpoint"));
            }
            Ok(*ids.entry(name.clone()).or_insert_with(|| {
                let index = nodes.len();
                let ink = config
                    .node_colors
                    .get(&name)
                    .copied()
                    .unwrap_or_else(|| series(index));
                nodes.push(FlowNode {
                    name,
                    layer: 0,
                    value: 0.,
                    ink,
                });
                index
            }))
        };
        links.push(FlowLink {
            source: node(source)?,
            target: node(target)?,
            weight,
        });
    }
    // Longest path in topological order, with terminal nodes right-justified.
    let mut outgoing = vec![Vec::new(); nodes.len()];
    let mut pending = vec![0; nodes.len()];
    let mut totals = vec![0.; nodes.len()];
    for link in &links {
        outgoing[link.source].push(link.target);
        totals[link.source] += link.weight;
        nodes[link.target].value += link.weight;
        pending[link.target] += 1;
    }
    let mut queue: Vec<_> = (0..nodes.len())
        .filter(|&index| pending[index] == 0)
        .collect();
    let mut cursor = 0;
    while cursor < queue.len() {
        let index = queue[cursor];
        cursor += 1;
        nodes[index].value = nodes[index].value.max(totals[index]);
        for &target in &outgoing[index] {
            nodes[target].layer = nodes[target].layer.max(nodes[index].layer + 1);
            pending[target] -= 1;
            if pending[target] == 0 {
                queue.push(target)
            }
        }
    }
    if queue.len() != nodes.len() {
        let index = links
            .iter()
            .position(|link| pending[link.source] > 0)
            .unwrap();
        return Err(lines[index].error(ErrorKind::Semantic, "circular Sankey link"));
    }
    let last = nodes.iter().map(|node| node.layer).max().unwrap_or(0);
    for (node, targets) in nodes.iter_mut().zip(outgoing) {
        if targets.is_empty() {
            node.layer = last
        }
    }
    Ok(Diagram::Sankey(Sankey {
        nodes,
        links,
        show_values: config.sankey_values,
        node_width: f64::from(config.node_width.unwrap_or(12).min(100)),
        padding: f64::from(config.node_padding.unwrap_or(12).min(100)),
    }))
}

impl Sankey {
    pub(super) fn draw(&self) -> Drawing {
        let mut drawing = Drawing::new("sankey");
        let count = self.nodes.len();
        let last = self.nodes.iter().map(|node| node.layer).max().unwrap_or(0);
        let mut columns = vec![Vec::new(); last + 1];
        for (index, node) in self.nodes.iter().enumerate() {
            columns[node.layer].push(index)
        }
        let tallest = columns.iter().map(Vec::len).max().unwrap_or(0) as f64;
        let label_height = if self.show_values { 34. } else { 18. };
        let height = 480_f64.max(tallest * (label_height + self.padding + 10.));
        let step = 220_f64.max(760. / last.max(1) as f64);
        let x = |index: usize| self.nodes[index].layer as f64 * step;
        // A single scale preserves link thickness across every column.
        let mut scale = 1e100_f64;
        for column in &columns {
            let total: f64 = column.iter().map(|&index| self.nodes[index].value).sum();
            if total > 0. {
                scale = scale
                    .min((height - (self.padding + label_height) * column.len() as f64) / total)
            }
        }
        let size = |index: usize| (self.nodes[index].value * scale).max(0.5);
        let claim = |index: usize| size(index).max(label_height);
        let mut y = vec![0.; count];
        for column in &columns {
            let spare = height - column.iter().map(|&index| claim(index)).sum::<f64>();
            let gap = spare / (column.len() + 1) as f64;
            let mut cursor = gap;
            for &index in column {
                y[index] = cursor + claim(index) / 2.;
                cursor += gap + claim(index)
            }
        }
        let mut incoming = vec![Vec::new(); count];
        let mut outgoing = vec![Vec::new(); count];
        for (index, link) in self.links.iter().enumerate() {
            incoming[link.target].push(index);
            outgoing[link.source].push(index);
        }
        // Alternate pulls towards weighted neighbors and resolve collisions.
        for pass in 0..6 {
            for forward in [true, false] {
                for offset in 0..columns.len() {
                    let column = &mut columns[if forward { offset } else { last - offset }];
                    for &index in column.iter() {
                        let mut sum = 0.;
                        let mut total = 0.;
                        let neighbors = if forward {
                            &incoming[index]
                        } else {
                            &outgoing[index]
                        };
                        for &edge in neighbors {
                            let link = &self.links[edge];
                            sum += link.weight * y[if forward { link.source } else { link.target }];
                            total += link.weight;
                        }
                        if total > 0. {
                            y[index] += (sum / total - y[index]) * 0.85_f64.powi(pass)
                        }
                    }
                    column.sort_by(|&first, &second| y[first].total_cmp(&y[second]));
                    let mut floor = 0.;
                    for &index in column.iter() {
                        y[index] = y[index].max(floor + claim(index) / 2.);
                        floor = y[index] + claim(index) / 2. + self.padding;
                    }
                    let mut ceiling = height;
                    for &index in column.iter().rev() {
                        y[index] = y[index].min(ceiling - claim(index) / 2.);
                        ceiling = y[index] - claim(index) / 2. - self.padding;
                    }
                }
            }
        }
        let mut ports = vec![[0.; 2]; self.links.len()];
        for index in 0..count {
            for (side, edges) in [&mut outgoing[index], &mut incoming[index]]
                .into_iter()
                .enumerate()
            {
                let neighbor = |edge: usize| {
                    y[if side == 0 {
                        self.links[edge].target
                    } else {
                        self.links[edge].source
                    }]
                };
                edges.sort_by(|&first, &second| neighbor(first).total_cmp(&neighbor(second)));
                let mut top = y[index] - size(index) / 2.;
                for &edge in edges.iter() {
                    ports[edge][side] = top;
                    top += self.links[edge].weight * scale;
                }
            }
        }
        for (link, [start, end]) in self.links.iter().zip(ports) {
            if link.weight == 0. {
                continue;
            }
            let left = x(link.source) + self.node_width;
            let right = x(link.target);
            let middle = (left + right) / 2.;
            let thickness = link.weight * scale;
            let mut points = vec![[left, start]];
            cubic(&mut points, [middle, start], [middle, end], [right, end]);
            points.push([right, end + thickness]);
            cubic(
                &mut points,
                [middle, end + thickness],
                [middle, start + thickness],
                [left, start + thickness],
            );
            drawing.add(
                "pele-link",
                0.,
                0.,
                Geometry::Path {
                    points,
                    closed: true,
                },
                Some(translucent(self.nodes[link.source].ink, 105)),
                None,
            );
        }
        for (index, node) in self.nodes.iter().enumerate() {
            drawing
                .rect(
                    "pele-node",
                    [
                        x(index),
                        y[index] - size(index) / 2.,
                        self.node_width,
                        size(index),
                    ],
                    0.,
                    node.ink,
                )
                .id = node.name.clone();
            for (row, text) in core::iter::once(node.name.clone())
                .chain(self.show_values.then(|| format!("{:.2}", node.value)))
                .enumerate()
            {
                let half = width(&text, 13.) / 2.;
                let center = if node.layer == last {
                    x(index) - half - 6.
                } else {
                    x(index) + self.node_width + half + 6.
                };
                drawing.text(
                    "pele-label",
                    center,
                    y[index] + 5. + row as f64 * 15. - if self.show_values { 8. } else { 0. },
                    text,
                    13.,
                    FG,
                );
            }
        }
        drawing.bounds(step * last as f64 + self.node_width, height);
        drawing
    }
}
