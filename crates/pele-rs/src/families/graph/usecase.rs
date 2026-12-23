use super::*;

// Keep JSON table rows in source order. Nested values stay together in
// one cell, so an array of objects does not become a graph of its own.
fn json_value(
    line: &Statement,
    input: &mut &str,
    depth: usize,
    rows: &mut Vec<EntityAttribute>,
) -> Result<(), Error> {
    if depth > 32 {
        return Err(line.error(ErrorKind::Limit, "JSON nesting limit"));
    }
    *input = input.trim_start();
    let invalid = || line.syntax("invalid JSON value");
    match input.chars().next().ok_or_else(invalid)? {
        '"' => {
            let mut escaped = false;
            for (index, character) in input.char_indices().skip(1) {
                if character == '"' && !escaped {
                    *input = &input[index + 1..];
                    return Ok(());
                }
                if character.is_control() {
                    return Err(invalid());
                }
                escaped = character == '\\' && !escaped;
            }
            return Err(invalid());
        }
        open @ ('{' | '[') => {
            let closing = if open == '{' { '}' } else { ']' };
            *input = input[1..].trim_start();
            if !input.starts_with(closing) {
                loop {
                    let mut key = "";
                    if open == '{' {
                        let before = *input;
                        if !before.starts_with('"') {
                            return Err(invalid());
                        }
                        json_value(line, input, depth + 1, rows)?;
                        key = &before[1..before.len() - input.len() - 1];
                        *input = input
                            .trim_start()
                            .strip_prefix(':')
                            .ok_or_else(invalid)?
                            .trim_start();
                    }
                    let before = *input;
                    json_value(line, input, depth + 1, rows)?;
                    if depth == 0 {
                        rows.push(EntityAttribute {
                            data_type: key.into(),
                            name: before[..before.len() - input.len()].into(),
                            ..Default::default()
                        });
                    }
                    *input = input.trim_start();
                    let Some(rest) = input.strip_prefix(',') else {
                        break;
                    };
                    *input = rest.trim_start();
                }
            }
            *input = input.strip_prefix(closing).ok_or_else(invalid)?;
        }
        _ => {
            let end = input.find([',', ']', '}']).ok_or_else(invalid)?;
            let scalar = input[..end].trim();
            if !matches!(scalar, "true" | "false" | "null")
                && !scalar.parse::<f64>().is_ok_and(f64::is_finite)
            {
                return Err(invalid());
            }
            *input = &input[end..];
        }
    }
    Ok(())
}

impl Parser {
    fn usecase_link(&mut self, line: &Statement, source: &str, rest: &str) -> Result<(), Error> {
        let (id, operator) = rest
            .split_once('@')
            .filter(|(id, _)| !id.contains(char::is_whitespace))
            .unwrap_or(("", rest));
        let mut edge = GraphEdge::new(self.ensure(line, source)?, 0, String::new());
        edge.id = id.into();
        let target = if let Some(role) = operator.strip_prefix("..>") {
            let (kind, target) = role
                .trim_start()
                .strip_prefix(':')
                .and_then(|text| text.trim_start().split_once(char::is_whitespace))
                .ok_or_else(|| line.syntax("missing use case dependency type"))?;
            if !matches!(kind, "include" | "extend") {
                return Err(line.syntax("invalid use case dependency"));
            }
            edge.dashed = true;
            edge.markers = [Marker::None, Marker::OpenArrow];
            edge.label = format!("«{kind}»");
            edge.properties.insert("kind".into(), kind.into());
            target
        } else {
            let (mut symbol, mut target) = operator
                .split_once(char::is_whitespace)
                .ok_or_else(|| line.syntax("missing use case target"))?;
            if symbol == "--"
                && let Some((label, end)) = target
                    .rsplit_once(" -->")
                    .or_else(|| target.rsplit_once(" --->"))
            {
                edge.label = caption(label);
                target = end;
                symbol = "-->";
            }
            use Marker::*;
            edge.markers = match symbol {
                "-->" | "--->" => [None, OpenArrow],
                "<--" => [OpenArrow, None],
                "--" => [None, None],
                "--o" => [None, Circle],
                "o--" => [Circle, None],
                "--x" => [None, Cross],
                "x--" => [Cross, None],
                "--|>" => [None, Inheritance],
                "<|--" => [Inheritance, None],
                _ => return Err(line.syntax("unknown use case relation")),
            };
            target
        };
        let target = target.trim();
        if target.contains(char::is_whitespace) {
            return Err(line.syntax("invalid target id"));
        }
        edge.target = self.ensure(line, target)?;
        self.link(line, edge)
    }

    pub(super) fn usecase(&mut self, line: &Statement) -> Result<(), Error> {
        let (keyword, body) = line.parts();
        if keyword == "note" {
            return self.note(line, body, false);
        }
        let boundary = keyword == "systemBoundary";
        let actor = keyword == "actor";
        let json = keyword == "json";
        let mut spec = if boundary || actor || json {
            body
        } else {
            line.text.as_str()
        };
        let mut label = None;
        let mut rectangle = false;
        let id = if let Some(quoted) = spec.strip_prefix('"') {
            let (name, tail) = quoted
                .split_once('"')
                .ok_or_else(|| line.syntax("unclosed use case label"))?;
            label = Some(name);
            spec = tail;
            name.replace(' ', "_")
        } else {
            let end = spec
                .find(|c: char| c.is_whitespace() || matches!(c, '[' | '(' | ':' | '@'))
                .unwrap_or(spec.len());
            let id = spec[..end].to_owned();
            spec = &spec[end..];
            if spec.starts_with(['[', '(']) {
                rectangle = spec.starts_with('[');
                let close = if rectangle { ']' } else { ')' };
                let (text, tail) = spec[1..]
                    .split_once(close)
                    .ok_or_else(|| line.syntax("missing use case label delimiter"))?;
                label = Some(text);
                spec = tail;
            }
            id
        };
        spec = spec.trim();
        if !spec.is_empty()
            && !spec.starts_with("@{")
            && !spec.starts_with(":::")
            && !spec.starts_with("<<")
        {
            return self.usecase_link(line, &id, spec);
        }
        if let Some(&edge) = self.edge_ids.get(&id)
            && spec.starts_with("@{")
        {
            self.graph.edges[edge]
                .properties
                .extend(flow::properties(line, &mut spec)?);
            return Ok(());
        }
        let index = self.ensure(line, &id)?;
        if boundary {
            self.open_group(line, index, "boundary")?;
        }
        let node = &mut self.graph.nodes[index];
        if let Some(name) = label {
            node.label = caption(name);
        }
        if !boundary && node.shape != "group" {
            if actor {
                node.shape = "actor".into();
            } else if json {
                node.shape = "json".into();
                spec = spec
                    .strip_prefix('@')
                    .filter(|rest| rest.starts_with('{'))
                    .ok_or_else(|| line.syntax("expected JSON object"))?;
                json_value(line, &mut spec, 0, &mut node.attributes)?;
            } else if rectangle {
                node.shape = "usecase-rect".into();
            } else if node.shape == "rect" {
                node.shape = "ellipse".into();
            }
        }
        while !spec.trim().is_empty() {
            spec = spec.trim();
            if spec.starts_with("@{") {
                node.properties.extend(flow::properties(line, &mut spec)?);
            } else if let Some(rest) = spec.strip_prefix(":::") {
                let end = rest.find(char::is_whitespace).unwrap_or(rest.len());
                node.classes.push(rest[..end].into());
                spec = &rest[end..];
            } else if let Some(rest) = spec.strip_prefix("<<") {
                let (name, tail) = rest
                    .split_once(">>")
                    .ok_or_else(|| line.syntax("unclosed stereotype"))?;
                node.stereotypes.push(name.into());
                spec = tail;
            } else {
                return Err(line.syntax("unexpected use case suffix"));
            }
        }
        Ok(())
    }

    pub(super) fn finish_usecases(&mut self, lines: &[Statement]) -> Result<(), Error> {
        for node in &mut self.graph.nodes {
            if node.shape == "rect" {
                node.shape = "ellipse".into();
            }
        }
        for edge in &self.graph.edges {
            let source = &self.graph.nodes[edge.source];
            let target = &self.graph.nodes[edge.target];
            let category = |node: &GraphNode| match node.shape.as_str() {
                "ellipse" | "usecase-rect" => 0,
                "actor" => 1,
                _ => 2,
            };
            if edge.properties.contains_key("kind")
                && (category(source) != 0 || category(target) != 0)
                || edge.markers.contains(&Marker::Inheritance)
                    && (category(source) != category(target) || category(source) == 2)
            {
                let line = lines
                    .iter()
                    .find(|line| line.text.contains(&source.id) && line.text.contains(&target.id))
                    .unwrap_or(&lines[0]);
                return Err(line.error(ErrorKind::Semantic, "incompatible use case relationship"));
            }
        }
        Ok(())
    }
}
