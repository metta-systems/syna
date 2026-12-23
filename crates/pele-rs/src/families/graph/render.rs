use super::*;

struct Caption {
    title: Vec<String>,
    rows: Vec<Vec<Vec<String>>>,
    widths: Vec<f64>,
    size: FrameBox,
}

impl Caption {
    fn measure(node: &GraphNode, family: &str) -> Self {
        let mut title = wrap(&node.label, 28);
        let mut rows: Vec<Vec<Vec<String>>> = Vec::new();
        if node.shape == "class" {
            title = wrap(&generic_label(&node.label), 28);
            for entries in [&node.fields, &node.methods] {
                if !entries.is_empty() || !node.properties.contains_key("hideEmptyMembersBox") {
                    rows.push(vec![wrap(&generic_label(&entries.join("\n")), 36)]);
                }
            }
        } else if family == "state" {
            if !node.fields.is_empty() {
                rows.push(vec![wrap(&node.fields.join("\n"), 30)]);
            }
        } else if family == "agentflow" && node.shape != "group" {
            if let Some(kind) = node.properties.get("shape") {
                title.insert(0, format!("«{kind}»"));
            }
            if node.shape == "connector" {
                title.insert(0, "«connector»".into());
            }
        }
        if family != "state" {
            for annotation in node.stereotypes.iter().rev() {
                title.insert(0, format!("«{annotation}»"));
            }
        }
        if family == "requirement" {
            title.insert(0, format!("«{}»", node.shape));
            for (key, name) in [
                ("id", "ID"),
                ("text", "Text"),
                ("risk", "Risk"),
                ("verifymethod", "Verification"),
                ("type", "Type"),
                ("docref", "Document"),
            ] {
                if let Some(value) = node.properties.get(key) {
                    rows.push(vec![wrap(&format!("{name}: {value}"), 34)]);
                }
            }
        }
        let keys = node.attributes.iter().any(|field| !field.keys.is_empty());
        let comments = node
            .attributes
            .iter()
            .any(|field| !field.comment.is_empty());
        for field in &node.attributes {
            let mut cells = vec![wrap(&field.data_type, 16), wrap(&field.name, 24)];
            if keys {
                cells.push(wrap(&field.keys.join(", "), 10));
            }
            if comments {
                cells.push(wrap(&field.comment, 28));
            }
            rows.push(cells);
        }
        let mut widths = vec![0_f64; rows.first().map_or(0, Vec::len)];
        let mut height = title.len() as f64 * 20. + 24.;
        for row in &rows {
            for (width, cell) in widths.iter_mut().zip(row) {
                *width = width.max(text_width(cell) + 20.);
            }
            height += row_height(row);
        }
        let mut width = (text_width(&title) + 40.).max(68.).max(widths.iter().sum());
        if !widths.is_empty() {
            widths[0] = width - widths.iter().skip(1).sum::<f64>();
        }
        match node.shape.as_str() {
            "initial" | "final" => {
                width = 26.;
                height = 26.;
            }
            "actor" => {
                height += 54.;
                width = width.max(84.);
            }
            "ellipse" => {
                height *= 1.35;
                width *= 1.25;
            }
            "fork" if family == "state" => {
                height = 12.;
                width = 90.;
            }
            "circle" | "double-circle" => {
                width = width.max(height) + 10.;
                height = width;
            }
            "diamond" | "tri" | "flip-tri" => {
                width *= 1.6;
                height *= 1.7;
            }
            "fork" | "hourglass" | "bolt" | "cross-circ" | "f-circ" | "sm-circ" => height += 32.,
            "doc" | "docs" | "lin-doc" | "flag" | "tag-doc" => height += 14.,
            _ => {}
        }
        Self {
            title,
            rows,
            widths,
            size: FrameBox {
                width,
                height,
                ..Default::default()
            },
        }
    }

    fn paint(&self, drawing: &mut Drawing, node: &GraphNode, frame: FrameBox, band: Option<bool>) {
        let mut title_box = frame;
        let mut class = if node.shape == "group" {
            "pele-cluster".to_owned()
        } else {
            "pele-node".to_owned()
        };
        for name in &node.classes {
            class.push(' ');
            class.push_str(name);
        }
        let ink = node.style.color.unwrap_or(FG);
        let border = node.style.stroke.unwrap_or(BORDER);
        if node.shape == "group" {
            if band.is_some() {
                class.push_str(" pele-lane");
            }
            let outline = drawing.rect(&class, frame.bounds(), 4., node.style.fill.unwrap_or(BG));
            outline.stroke = Some(border);
            outline.id = node.id.clone();
            outline.stroke_width = node.style.stroke_width.unwrap_or(1.);
            if band == Some(true) {
                title_box.width = self.size.width;
            } else {
                title_box.height = self.size.height;
            }
            if band.is_some() {
                drawing
                    .rect("pele-lane-title", title_box.bounds(), 0., SURFACE)
                    .stroke = Some(border);
            }
        } else if node.shape != "text" {
            node.paint_shape(drawing, frame, &class);
            match node.shape.as_str() {
                "actor" => title_box.top += 27.,
                "tri" => title_box.top += frame.height * 0.19,
                "flip-tri" => title_box.top -= frame.height * 0.19,
                "fork" | "hourglass" | "bolt" | "cross-circ" | "f-circ" | "sm-circ" => {
                    title_box.top += 18.
                }
                _ => {}
            }
            if !self.rows.is_empty() {
                title_box.height = self.title.len() as f64 * 20. + 24.;
            }
        }
        let [x, y] = title_box.center();
        for (index, line) in self.title.iter().enumerate() {
            drawing.text(
                if node.shape == "group" {
                    "pele-cluster-label"
                } else {
                    "pele-label"
                },
                x,
                y + 5. + (index as f64 - (self.title.len() as f64 - 1.) / 2.) * 20.,
                line,
                14.,
                ink,
            );
        }
        let mut top = title_box.top + title_box.height;
        for row in &self.rows {
            let height = row_height(row);
            drawing.line(
                "pele-divider",
                [[frame.left, top], [frame.left + frame.width, top]],
                border,
            );
            let mut left = frame.left;
            for (column, (cell, &width)) in row.iter().zip(&self.widths).enumerate() {
                if column > 0 {
                    drawing.line("pele-divider", [[left, top], [left, top + height]], border);
                }
                for (index, line) in cell.iter().enumerate() {
                    drawing.text(
                        "pele-field",
                        left + width / 2.,
                        top + 20. + 20. * index as f64,
                        line,
                        14.,
                        ink,
                    );
                }
                left += width;
            }
            top += height;
        }
    }
}

fn row_height(row: &[Vec<String>]) -> f64 {
    row.iter().map(Vec::len).max().unwrap_or(1) as f64 * 20. + 10.
}

impl LayeredGraph {
    pub(crate) fn draw(&self, family: &'static str) -> Drawing {
        let mut drawing = Drawing::new(family);
        let mut captions: Vec<_> = self
            .nodes
            .iter()
            .map(|node| Caption::measure(node, family))
            .collect();
        let mut frames: Vec<_> = captions.iter().map(|caption| caption.size).collect();
        let swimlane = family == "swimlane";
        let size = self.layout(&mut frames, swimlane);
        let mut visible = Vec::new();
        let mut owners = Vec::new();
        let mut heading = 0_f64;
        for (index, node) in self.nodes.iter().enumerate() {
            let mut depth = 0;
            let mut parent = node.parent;
            let mut owner = index;
            while let Some(group) = parent {
                depth += 1;
                if self.nodes[group].collapsed() {
                    owner = group;
                }
                parent = self.nodes[group].parent;
            }
            if depth == 0 && swimlane {
                heading = heading.max(if matches!(self.direction.as_str(), "LR" | "RL") {
                    captions[index].size.width
                } else {
                    captions[index].size.height
                });
            }
            owners.push(owner);
            if owner == index {
                visible.push((depth, index));
            }
        }
        let margin = 64.;
        for frame in &mut frames {
            frame.left += margin;
            frame.top += margin;
        }
        visible.sort_unstable();
        for (depth, index) in visible {
            let band =
                (swimlane && depth == 0).then_some(matches!(self.direction.as_str(), "LR" | "RL"));
            if let Some(horizontal) = band {
                if horizontal {
                    captions[index].size.width = heading;
                } else {
                    captions[index].size.height = heading;
                }
            }
            captions[index].paint(&mut drawing, &self.nodes[index], frames[index], band);
        }
        drawing.bounds(size.width + 2. * margin, size.height + 2. * margin);
        self.route(&mut drawing, &frames, &owners);
        drawing
    }
}

impl GraphNode {
    fn paint_shape(&self, drawing: &mut Drawing, frame: FrameBox, class: &str) {
        let shape = self.shape.as_str();
        let [x, y, width, height] = frame.bounds();
        let right = x + width;
        let bottom = y + height;
        let [middle, center] = frame.center();
        let fill = self.style.fill.unwrap_or(SURFACE);
        let stroke = self.style.stroke.unwrap_or(BORDER);
        let outline = format!("{class} pele-{shape}");
        if self.uml_shape(drawing, frame, &outline) {
            return;
        }
        let mut points = match shape {
            "tri" => vec![[x, bottom], [middle, y], [right, bottom]],
            "flip-tri" => vec![[x, y], [middle, bottom], [right, y]],
            "notch-rect" => vec![
                [x, y + 14.],
                [x + 14., y],
                [right, y],
                [right, bottom],
                [x, bottom],
            ],
            "notch-pent" => vec![
                [x, y + 14.],
                [x + 14., y],
                [right - 14., y],
                [right, y + 14.],
                [right, bottom],
                [x, bottom],
            ],
            "sl-rect" => vec![[x, y + 14.], [right, y], [right, bottom], [x, bottom]],
            "bolt" => vec![
                [middle, y + 2.],
                [middle + 12., y + 2.],
                [middle + 3., y + 13.],
                [middle + 10., y + 13.],
                [middle - 9., y + 30.],
                [middle - 2., y + 17.],
                [middle - 10., y + 17.],
            ],
            "hourglass" => vec![
                [middle - 14., y + 3.],
                [middle + 14., y + 3.],
                [middle - 14., y + 30.],
                [middle + 14., y + 30.],
            ],
            _ => Vec::new(),
        };
        if matches!(shape, "docs" | "processes") {
            for offset in [8., 4.] {
                drawing
                    .rect(
                        "pele-stack",
                        [x + offset, y - offset, width, height],
                        0.,
                        fill,
                    )
                    .stroke = Some(stroke);
            }
        }
        match shape {
            "doc" | "docs" | "flag" | "tag-doc" | "lin-doc" => {
                points.push([x, y + 7.]);
                if shape == "flag" {
                    cubic(
                        &mut points,
                        [x + width / 3., y - 10.],
                        [right - width / 3., y + 24.],
                        [right, y + 7.],
                    );
                } else {
                    points.push([right, y + 7.]);
                }
                points.push([right, bottom - 7.]);
                cubic(
                    &mut points,
                    [right - width / 3., bottom - 24.],
                    [x + width / 3., bottom + 10.],
                    [x, bottom - 7.],
                );
            }
            "delay" | "das" | "curv-trap" | "bow-rect" => {
                points.extend([[x + 14., y], [right - 14., y]]);
                let edge = if shape == "bow-rect" {
                    right - 32.
                } else {
                    right + 4.
                };
                cubic(
                    &mut points,
                    [edge, y],
                    [edge, bottom],
                    [right - 14., bottom],
                );
                points.push([x + 14., bottom]);
                if shape == "curv-trap" {
                    points.push([x, center]);
                } else if shape != "delay" {
                    cubic(&mut points, [x - 4., bottom], [x - 4., y], [x + 14., y]);
                }
            }
            "brace" | "brace-r" | "braces" => {
                for (side, sign) in [(x, 1.), (right, -1.)] {
                    if shape == "brace" && sign < 0. || shape == "brace-r" && sign > 0. {
                        continue;
                    }
                    drawing.line(
                        &outline,
                        [
                            [side + sign * 14., y],
                            [side + sign * 7., y],
                            [side + sign * 7., center - 5.],
                            [side, center],
                            [side + sign * 7., center + 5.],
                            [side + sign * 7., bottom],
                            [side + sign * 14., bottom],
                        ],
                        stroke,
                    );
                    drawing.elements.last_mut().unwrap().id = self.id.clone();
                }
                return;
            }
            "fork" => {
                drawing
                    .rect(
                        &outline,
                        [x, y + 10., width, 10.],
                        2.,
                        self.style.fill.unwrap_or(FG),
                    )
                    .id = self.id.clone();
                return;
            }
            "cross-circ" | "sm-circ" | "f-circ" => {
                drawing
                    .add(
                        &outline,
                        middle,
                        y + 16.,
                        Geometry::Circle { radius: 12. },
                        Some(if shape == "f-circ" { stroke } else { fill }),
                        Some(stroke),
                    )
                    .id = self.id.clone();
                if shape == "cross-circ" {
                    for offset in [-8., 8.] {
                        drawing.line(
                            "pele-cross",
                            [[middle - offset, y + 8.], [middle + offset, y + 24.]],
                            stroke,
                        );
                    }
                }
                return;
            }
            _ => {}
        }
        if points.is_empty() {
            let block = BlockNode {
                id: self.id.clone(),
                shape: if shape == "lin-cyl" {
                    "database".into()
                } else {
                    shape.into()
                },
                style: self.style.clone(),
                ..Default::default()
            };
            block.paint(drawing, frame, class);
        } else {
            let element = drawing.add(
                &outline,
                0.,
                0.,
                Geometry::Path {
                    points,
                    closed: true,
                },
                Some(fill),
                Some(stroke),
            );
            element.stroke_width = self.style.stroke_width.unwrap_or(1.);
            element.id = self.id.clone();
        }
        if matches!(shape, "win-pane" | "lin-rect" | "lin-doc" | "datastore") {
            drawing.line(
                "pele-divider",
                [
                    [x + 10., y + if shape == "lin-doc" { 7. } else { 0. }],
                    [x + 10., bottom - if shape == "lin-doc" { 5. } else { 0. }],
                ],
                stroke,
            );
        }
        if matches!(shape, "div-rect" | "win-pane" | "lin-cyl") {
            drawing.line("pele-divider", [[x, y + 9.], [right, y + 9.]], stroke);
        }
        if matches!(shape, "tag-rect" | "tag-doc") {
            drawing.line(
                "pele-tag",
                [[right - 14., bottom - 5.], [right, bottom - 19.]],
                stroke,
            );
        }
    }
}

// Mermaid uses tildes as paired generic delimiters, including nested lists.
fn generic_label(value: &str) -> String {
    let mut result = String::new();
    let mut depth = 0;
    let mut characters = value.chars().peekable();
    while let Some(character) = characters.next() {
        if character != '~' {
            result.push(character);
        } else if depth > 0 && characters.peek().is_none_or(|next| !next.is_alphanumeric()) {
            result.push('>');
            depth -= 1;
        } else {
            result.push('<');
            depth += 1;
        }
    }
    result
}

impl GraphNode {
    fn uml_shape(&self, drawing: &mut Drawing, frame: FrameBox, class: &str) -> bool {
        let [x, y] = frame.center();
        let [left, top, width, height] = frame.bounds();
        let stroke = self.style.stroke.unwrap_or(LINE);
        let fill = self.style.fill.unwrap_or(SURFACE);
        let element = match self.shape.as_str() {
            "initial" | "final" => {
                if self.shape == "final" {
                    drawing.add(
                        "pele-final-ring",
                        x,
                        y,
                        Geometry::Circle { radius: 12. },
                        Some(BG),
                        Some(stroke),
                    );
                }
                drawing.add(
                    class,
                    x,
                    y,
                    Geometry::Circle {
                        radius: if self.shape == "final" { 8. } else { 11. },
                    },
                    Some(stroke),
                    None,
                )
            }
            "fork" if height <= 12. => drawing.rect(class, frame.bounds(), 2., stroke),
            "actor" => {
                let hollow = self
                    .properties
                    .get("type")
                    .is_some_and(|kind| kind == "hollow");
                drawing.line("pele-actor-body", [[x, top + 22.], [x, top + 44.]], stroke);
                drawing.line(
                    "pele-actor-body",
                    [[x - 17., top + 30.], [x + 17., top + 30.]],
                    stroke,
                );
                drawing.line(
                    "pele-actor-body",
                    [[x - 13., top + 58.], [x, top + 44.], [x + 13., top + 58.]],
                    stroke,
                );
                drawing.add(
                    class,
                    x,
                    top + 14.,
                    Geometry::Circle { radius: 8. },
                    Some(if hollow { BG } else { fill }),
                    Some(stroke),
                )
            }
            "ellipse" => {
                let points = (0..64)
                    .map(|index| {
                        let angle = f64::from(index) * core::f64::consts::TAU / 64.;
                        [width * 0.5 * angle.cos(), height * 0.5 * angle.sin()]
                    })
                    .collect();
                drawing.add(
                    class,
                    x,
                    y,
                    Geometry::Path {
                        points,
                        closed: true,
                    },
                    Some(fill),
                    Some(stroke),
                )
            }
            "connector" => {
                let element = drawing.rect(class, frame.bounds(), height / 2., fill);
                element.stroke = Some(stroke);
                element
            }
            "note" => {
                let right = left + width;
                let bottom = top + height;
                drawing.line(
                    "pele-fold",
                    [
                        [right - 12., top],
                        [right - 12., top + 12.],
                        [right, top + 12.],
                    ],
                    stroke,
                );
                let points = vec![
                    [left, top],
                    [right - 12., top],
                    [right, top + 12.],
                    [right, bottom],
                    [left, bottom],
                ];
                drawing.add(
                    class,
                    0.,
                    0.,
                    Geometry::Path {
                        points,
                        closed: true,
                    },
                    Some(fill),
                    Some(stroke),
                )
            }
            _ => return false,
        };
        element.id = self.id.clone();
        element.stroke_width = self.style.stroke_width.unwrap_or(1.);
        if self
            .properties
            .get("business")
            .is_some_and(|value| value == "true")
        {
            drawing.line(
                "pele-business",
                [[left + width - 24., top + 18.], [left + width - 6., top]],
                stroke,
            );
        }
        true
    }
}
