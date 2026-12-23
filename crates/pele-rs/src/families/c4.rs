use {
    super::{placement::*, *},
    crate::drawing::*,
    std::collections::BTreeMap,
};

#[derive(Clone, Debug, PartialEq)]
pub struct C4Element {
    pub id: String,
    pub kind: String,
    pub parent: Option<usize>,
    pub boundary: bool,
    pub label: String,
    pub technology: String,
    pub description: String,
    pub style: ChartStyle,
}

#[derive(Clone, Debug, PartialEq)]
pub struct C4Relation {
    pub kind: String,
    pub source: usize,
    pub target: usize,
    pub label: String,
    pub technology: String,
    pub offset: Point,
    pub line: Ink,
    pub text: Ink,
}

#[derive(Clone, Debug, PartialEq)]
pub struct C4 {
    pub kind: String,
    pub elements: Vec<C4Element>,
    pub relations: Vec<C4Relation>,
    pub shapes_per_row: usize,
    pub boundaries_per_row: usize,
}

pub(super) fn parse(lines: Vec<Statement>, header: &str) -> Result<Diagram, Error> {
    let mut chart = C4 {
        kind: header.into(),
        elements: vec![],
        relations: vec![],
        shapes_per_row: 4,
        boundaries_per_row: 2,
    };
    let mut stack = Vec::new();
    let mut ids = BTreeMap::new();
    let mut deferred = Vec::new();
    for line in &lines {
        if line.text == "}" {
            stack
                .pop()
                .ok_or_else(|| line.syntax("unexpected C4 boundary end"))?;
            continue;
        }
        let opens = line.text.ends_with('{');
        let (kind, arguments) = line
            .text
            .trim_end_matches('{')
            .trim_end()
            .strip_suffix(')')
            .and_then(|call| call.split_once('('))
            .ok_or_else(|| line.syntax("expected C4 call"))?;
        let kind = kind.trim();
        let mut values = Vec::new();
        let mut options = BTreeMap::new();
        for field in list(arguments) {
            if let Some((key, value)) = field
                .strip_prefix('$')
                .and_then(|field| field.split_once('='))
            {
                options.insert(key.trim(), unquote(value));
            } else {
                if field.starts_with('"') && (field.len() < 2 || !field.ends_with('"')) {
                    return Err(line.syntax("unclosed argument"));
                }
                values.push(unquote(field));
            }
        }
        if kind == "UpdateLayoutConfig" {
            for (name, target) in [
                ("c4ShapeInRow", &mut chart.shapes_per_row),
                ("c4BoundaryInRow", &mut chart.boundaries_per_row),
            ] {
                if let Some(value) = options.get(name) {
                    *target = value
                        .parse()
                        .ok()
                        .filter(|count| (1..=512).contains(count))
                        .ok_or_else(|| line.syntax("invalid row count"))?;
                }
            }
            continue;
        }
        if kind == "RelIndex" && !values.is_empty() {
            values.remove(0);
        }
        if matches!(
            kind,
            "Rel"
                | "BiRel"
                | "RelIndex"
                | "Rel_Up"
                | "Rel_U"
                | "Rel_Down"
                | "Rel_D"
                | "Rel_Left"
                | "Rel_L"
                | "Rel_Right"
                | "Rel_R"
                | "Rel_Back"
                | "UpdateElementStyle"
                | "UpdateRelStyle"
        ) {
            deferred.push((line, kind, values, options));
            continue;
        }
        let boundary = matches!(
            kind,
            "Boundary"
                | "System_Boundary"
                | "Enterprise_Boundary"
                | "Container_Boundary"
                | "Deployment_Node"
                | "Node"
                | "Node_L"
                | "Node_R"
        );
        let base = kind
            .trim_end_matches("_Ext")
            .trim_end_matches("Db")
            .trim_end_matches("Queue");
        if opens != boundary
            || !(boundary || matches!(base, "Person" | "System" | "Component" | "Container"))
            || values.len() < 2
            || values[0].is_empty()
        {
            return Err(line.syntax("invalid C4 element or boundary"));
        }
        let index = chart.elements.len();
        if ids.insert(values[0], index).is_some() {
            return Err(line.error(ErrorKind::Semantic, "duplicate C4 identifier"));
        }
        let technical = boundary || matches!(base, "Component" | "Container");
        let attribute = |name: &str, index| {
            options
                .get(name)
                .or(values.get(index))
                .copied()
                .unwrap_or("")
                .to_owned()
        };
        chart.elements.push(C4Element {
            id: values[0].into(),
            label: values[1].into(),
            parent: stack.last().map(|&(index, _)| index),
            kind: kind.into(),
            boundary,
            description: attribute("descr", if technical { 3 } else { 2 }),
            technology: if technical {
                attribute("techn", 2)
            } else {
                String::new()
            },
            style: ChartStyle::default(),
        });
        if boundary {
            stack.push((index, line));
        }
    }
    if let Some((_, line)) = stack.last() {
        return Err(line.syntax("unclosed boundary"));
    }
    for (line, kind, values, options) in deferred {
        let resolve = |index: usize| {
            values
                .get(index)
                .and_then(|name| ids.get(name))
                .copied()
                .ok_or_else(|| line.error(ErrorKind::Semantic, "unknown C4 identifier"))
        };
        let source = resolve(0)?;
        let ink = |name: &str| {
            options.get(name).and_then(|value| {
                if *value == "grey" {
                    color("#808080")
                } else {
                    color(value)
                }
            })
        };
        if kind == "UpdateElementStyle" {
            let style = &mut chart.elements[source].style;
            style.fill = ink("bgColor").or(style.fill);
            style.stroke = ink("borderColor").or(style.stroke);
            style.color = ink("fontColor").or(style.color);
            continue;
        }
        let target = resolve(1)?;
        if kind != "UpdateRelStyle" {
            chart.relations.push(C4Relation {
                kind: kind.into(),
                source,
                target,
                label: values
                    .get(2)
                    .ok_or_else(|| line.syntax("missing relation label"))?
                    .to_string(),
                technology: values.get(3).unwrap_or(&"").to_string(),
                offset: [0.; 2],
                line: LINE,
                text: FG,
            });
        }
        let relation = chart
            .relations
            .iter_mut()
            .rev()
            .find(|relation| relation.source == source && relation.target == target)
            .ok_or_else(|| line.error(ErrorKind::Semantic, "unknown relation"))?;
        relation.line = ink("lineColor").unwrap_or(relation.line);
        relation.text = ink("textColor").unwrap_or(relation.text);
        for (axis, name) in ["offsetX", "offsetY"].iter().enumerate() {
            if let Some(value) = options.get(name) {
                relation.offset[axis] = line.number(value)?.clamp(-4096., 4096.);
            }
        }
    }
    Ok(Diagram::C4(chart))
}

impl C4 {
    pub(super) fn draw(&self) -> Drawing {
        let mut drawing = Drawing::new("c4");
        let mut frames = vec![FrameBox::default(); self.elements.len()];
        let mut children = vec![[Vec::new(), Vec::new()]; frames.len() + 1];
        let mut captions = Vec::new();
        for (index, element) in self.elements.iter().enumerate() {
            children[element.parent.unwrap_or(frames.len())][usize::from(element.boundary)]
                .push((index, 1));
            let mut lines = wrap(&element.label, 26);
            lines.extend(wrap(
                &format!(
                    "[{}]",
                    if element.technology.is_empty() {
                        &element.kind
                    } else {
                        &element.technology
                    }
                ),
                26,
            ));
            lines.extend(wrap(&element.description, 26));
            frames[index].width = (text_width(&lines) + 28.).max(200.);
            frames[index].height = lines.len() as f64 * 20. + 32.;
            captions.push(lines);
        }
        let root = frames.len();
        // Parents precede children in the source. Measure the synthetic root last.
        for index in (0..root).rev().chain([root]) {
            if index < frames.len() && !self.elements[index].boundary {
                continue;
            }
            let mut size = frames.get(index).copied().unwrap_or_default();
            for (items, columns) in children[index]
                .iter()
                .zip([self.shapes_per_row, self.boundaries_per_row])
            {
                if items.is_empty() {
                    continue;
                }
                let group = grid(
                    &mut frames,
                    items,
                    columns.min(items.len()),
                    96.,
                    22.,
                    size.height,
                );
                size.width = size.width.max(group.width);
                size.height = group.height + 32.;
            }
            if index == frames.len() {
                position(
                    &mut drawing,
                    &mut frames,
                    self.elements.iter().map(|element| element.parent),
                    size,
                );
            } else {
                frames[index] = size;
            }
        }
        for (index, element) in self.elements.iter().enumerate() {
            let frame = frames[index];
            let style = &element.style;
            let surface = if element.boundary {
                BG
            } else if element.kind.ends_with("_Ext") {
                SURFACE
            } else {
                translucent(series(0), 44)
            };
            let shape = drawing.rect(
                &format!("pele-c4 pele-{}", element.kind),
                frame.bounds(),
                if element.kind.starts_with("Person") {
                    30.
                } else {
                    5.
                },
                style.fill.unwrap_or(surface),
            );
            shape.stroke = Some(style.stroke.unwrap_or(BORDER));
            shape.id = element.id.clone();
            for (row, line) in captions[index].iter().enumerate() {
                drawing.text(
                    if row == 0 { "pele-title" } else { "pele-label" },
                    frame.center()[0],
                    frame.top + 26. + row as f64 * 20.,
                    line,
                    14.,
                    style.color.unwrap_or(FG),
                );
            }
        }
        for (index, relation) in self.relations.iter().enumerate() {
            let mut text = relation.label.clone();
            if self.kind == "C4Dynamic" {
                text = format!("{}. {text}", index + 1);
            }
            if !relation.technology.is_empty() {
                text.push_str(&format!("\n[{}]", relation.technology));
            }
            connect(
                &mut drawing,
                frames[relation.source],
                frames[relation.target],
                [
                    matches!(relation.kind.as_str(), "BiRel" | "Rel_Back"),
                    relation.kind != "Rel_Back",
                ],
                &text,
                [relation.line, relation.text],
                relation.offset,
            );
        }
        drawing
    }
}
