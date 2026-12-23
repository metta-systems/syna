use super::*;

fn identifier(input: &mut &str) -> String {
    let end = input
        .find(|character: char| {
            !character.is_alphanumeric() && !matches!(character, '_' | '-' | '.')
        })
        .unwrap_or(input.len());
    let id = input[..end].trim_end_matches(['-', '.']);
    *input = &input[id.len()..];
    id.into()
}

pub(super) fn properties(
    line: &Statement,
    input: &mut &str,
) -> Result<BTreeMap<String, String>, Error> {
    let mut quote = None;
    let mut escaped = false;
    let mut depth = 0;
    let mut cuts = Vec::new();
    for (index, character) in input.char_indices().skip(2) {
        if let Some(delimiter) = quote {
            if character == delimiter && !escaped {
                quote = None;
            }
            escaped = character == '\\' && !escaped;
            continue;
        }
        match character {
            '"' | '\'' => quote = Some(character),
            '{' | '[' => depth += 1,
            ']' | '}' if depth > 0 => depth -= 1,
            ',' | '\n' if depth == 0 => cuts.push(index),
            '}' if depth == 0 => {
                let body = &input[..index];
                *input = &input[index + 1..];
                let mut fields = BTreeMap::new();
                // Indented continuations belong to the preceding block value.
                let block = body[2..].starts_with('\n');
                let indent = body[2..]
                    .lines()
                    .find(|line| !line.trim().is_empty())
                    .map_or(0, |part| part.len() - part.trim_start().len());
                let mut start = 2;
                for cut in cuts.into_iter().chain([index]) {
                    let entry = &body[start..cut];
                    if entry.lines().any(|part| part.starts_with('\t')) {
                        return Err(line.syntax("tab indentation in metadata"));
                    }
                    if block && cut < index {
                        let next = body[cut + 1..].split('\n').next().unwrap();
                        let indented = next.len() - next.trim_start().len() > indent;
                        if indented || body.as_bytes()[cut] == b',' && entry.contains(": |") {
                            continue;
                        }
                    }
                    let entry = entry.trim();
                    if !entry.is_empty() && !entry.starts_with('#') {
                        if block && !entry.contains(':') && entry.starts_with('-') {
                            fields.insert("value".into(), entry.into());
                        } else {
                            metadata_entry(line, entry, &mut fields)?;
                        }
                    }
                    start = cut + 1;
                }
                return Ok(fields);
            }
            _ => {}
        }
    }
    Err(line.syntax("unclosed node metadata"))
}

fn metadata_entry(
    line: &Statement,
    entry: &str,
    fields: &mut BTreeMap<String, String>,
) -> Result<(), Error> {
    let invalid = || line.syntax("invalid graph metadata");
    let split = entry
        .char_indices()
        .find(|&(index, symbol)| {
            symbol == ':'
                && !entry[index + 1..].starts_with(':')
                && index > 0
                && !entry[..index].chars().all(|symbol| symbol == ':')
        })
        .map(|(index, _)| index)
        .ok_or_else(invalid)?;
    let key = entry[..split].trim();
    let value = entry[split + 1..].trim();
    if key.is_empty()
        || key.contains(char::is_whitespace)
        || key.starts_with('*')
        || value.starts_with('*')
        || value.starts_with("@{")
    {
        return Err(invalid());
    }
    let value = if let Some(block) = value.strip_prefix("|\n") {
        block.lines().map(str::trim).collect::<Vec<_>>().join("\n") + "\n"
    } else if value.starts_with('\'') && value.ends_with('\'') {
        value
            .trim_matches('\'')
            .split_whitespace()
            .collect::<Vec<_>>()
            .join(" ")
    } else {
        unquote(value).to_string()
    };
    fields.insert(key.into(), value);
    Ok(())
}

pub(super) fn shape(value: &str) -> Option<&str> {
    Some(match value {
        "rect" | "proc" | "process" | "rectangle" | "squareRect" => "rect",
        "rounded" | "event" | "roundedRect" => "rounded",
        "stadium" | "terminal" | "pill" => "stadium",
        "fr-rect" | "subprocess" | "subproc" | "framed-rectangle" | "subroutine" => "subroutine",
        "cyl" | "db" | "database" | "cylinder" => "database",
        "datastore" | "data-store" => "datastore",
        "folder" | "directory" => "folder",
        "bucket" => "bucket",
        "console" => "console",
        "browser" => "browser",
        "person" => "person",
        "circle" | "circ" => "circle",
        "bang" => "bang",
        "cloud" => "cloud",
        "diam" | "decision" | "diamond" | "question" => "diamond",
        "hex" | "hexagon" | "prepare" => "hexagon",
        "lean-r" | "lean-right" | "in-out" | "lean_right" => "//",
        "lean-l" | "lean-left" | "out-in" | "lean_left" => "\\\\",
        "trap-b" | "priority" | "trapezoid-bottom" | "trapezoid" => "/\\",
        "trap-t" | "manual" | "trapezoid-top" | "inv-trapezoid" | "inv_trapezoid" => "\\/",
        "dbl-circ" | "double-circle" | "doublecircle" => "double-circle",
        "text" => "text",
        "notch-rect" | "card" | "notched-rectangle" => "notch-rect",
        "lin-rect" | "lined-rectangle" | "lined-process" | "lin-proc" | "shaded-process" => {
            "lin-rect"
        }
        "sm-circ" | "start" | "small-circle" | "stateStart" => "sm-circ",
        "fr-circ" | "stop" | "framed-circle" | "stateEnd" => "double-circle",
        "fork" | "join" | "forkJoin" => "fork",
        "hourglass" | "collate" => "hourglass",
        "brace" | "comment" | "brace-l" => "brace",
        "brace-r" => "brace-r",
        "braces" => "braces",
        "bolt" | "com-link" | "lightning-bolt" => "bolt",
        "doc" | "document" => "doc",
        "delay" | "half-rounded-rectangle" => "delay",
        "h-cyl" | "das" | "horizontal-cylinder" => "das",
        "lin-cyl" | "disk" | "lined-cylinder" => "lin-cyl",
        "curv-trap" | "curved-trapezoid" | "display" => "curv-trap",
        "div-rect" | "div-proc" | "divided-rectangle" | "divided-process" => "div-rect",
        "tri" | "extract" | "triangle" => "tri",
        "win-pane" | "internal-storage" | "window-pane" => "win-pane",
        "f-circ" | "junction" | "filled-circle" => "f-circ",
        "notch-pent" | "loop-limit" | "notched-pentagon" => "notch-pent",
        "flip-tri" | "manual-file" | "flipped-triangle" => "flip-tri",
        "sl-rect" | "manual-input" | "sloped-rectangle" => "sl-rect",
        "docs" | "documents" | "st-doc" | "stacked-document" => "docs",
        "st-rect" | "procs" | "processes" | "stacked-rectangle" => "processes",
        "bow-rect" | "stored-data" | "bow-tie-rectangle" => "bow-rect",
        "cross-circ" | "summary" | "crossed-circle" => "cross-circ",
        "tag-doc" | "tagged-document" => "tag-doc",
        "tag-rect" | "tagged-rectangle" | "tag-proc" | "tagged-process" => "tag-rect",
        "flag" | "paper-tape" => "flag",
        "odd" | "rect_left_inv_arrow" => "asymmetric",
        "lin-doc" | "lined-document" => "lin-doc",
        _ => return None,
    })
}

impl Parser {
    pub(super) fn endpoints(
        &mut self,
        line: &Statement,
        input: &mut &str,
    ) -> Result<Vec<usize>, Error> {
        let mut result = Vec::new();
        loop {
            *input = input.trim_start();
            let original = *input;
            let mut item = block::node(line, input, true)?;
            let mut styled = false;
            let explicit = original[item.id.len()..].starts_with(['[', '(', '{', '>']);
            if input.starts_with("@{") {
                let fields = properties(line, input)?;
                if let Some(&index) = self.edge_ids.get(&item.id) {
                    self.graph.edges[index].properties.extend(fields);
                    return Ok(result);
                }
                let index = self.ensure(line, &item.id)?;
                let node = &mut self.graph.nodes[index];
                if let Some(value) = fields.get("shape") {
                    if node.shape == "group" {
                        return Err(line.syntax("cannot change the shape of a group"));
                    }
                    styled = true;
                    node.shape = if self.agent {
                        agent::shape(value)
                    } else {
                        shape(value)
                    }
                    .ok_or_else(|| line.syntax("unknown flowchart shape"))?
                    .into();
                }
                if let Some(value) = fields.get("label") {
                    node.label = caption(value);
                }
                node.properties.extend(fields);
            }
            let index = self.ensure(line, &item.id)?;
            let node = &mut self.graph.nodes[index];
            if self.global_scope.is_some() {
                self.globals.insert(index);
            }
            if explicit && node.shape != "group" {
                if !styled {
                    node.shape = core::mem::take(&mut item.shape);
                }
                node.label = caption(&item.label);
            }
            while let Some(tail) = input.strip_prefix(":::") {
                *input = tail;
                let class = identifier(input);
                if class.is_empty() {
                    return Err(line.syntax("empty graph class"));
                }
                node.classes.push(class);
            }
            result.push(index);
            *input = input.trim_start();
            let Some(rest) = input.strip_prefix('&') else {
                break;
            };
            *input = rest;
        }
        Ok(result)
    }

    pub(super) fn flow(&mut self, line: &Statement) -> Result<(), Error> {
        let mut input = line.text.as_str();
        let mut previous = self.endpoints(line, &mut input)?;
        while !input.is_empty() {
            if let Some(rest) = input.strip_prefix(';') {
                input = rest.trim_start();
                previous = self.endpoints(line, &mut input)?;
                continue;
            }
            let mut edge = connector(line, &mut input)?;
            let next = self.endpoints(line, &mut input)?;
            if previous.is_empty() || next.is_empty() {
                return Err(line.syntax("missing graph endpoint"));
            }
            let count = previous.len() * next.len();
            if count > 4096 || count * edge.label.len() > 1_000_000 {
                return Err(line.error(ErrorKind::Limit, "edge expansion limit"));
            }
            for &source in &previous {
                for &target in &next {
                    edge.source = source;
                    edge.target = target;
                    self.link(line, edge.clone())?;
                }
            }
            previous = next;
        }
        Ok(())
    }
}

fn connector(line: &Statement, input: &mut &str) -> Result<GraphEdge, Error> {
    let mut edge = GraphEdge::new(0, 0, String::new());
    let mut candidate = *input;
    let id = identifier(&mut candidate);
    if !id.is_empty()
        && let Some(rest) = candidate.strip_prefix('@')
    {
        edge.id = id;
        *input = rest;
    }
    let marker = |character| match character {
        '<' | '>' => Marker::Arrow,
        'o' => Marker::Circle,
        'x' => Marker::Cross,
        _ => Marker::None,
    };
    let first = input
        .chars()
        .next()
        .ok_or_else(|| line.syntax("missing edge"))?;
    if matches!(first, '<' | 'o' | 'x') {
        edge.markers[0] = marker(first);
        *input = &input[1..];
    }
    let take = |input: &mut &str| {
        let length = input
            .bytes()
            .take_while(|byte| matches!(byte, b'-' | b'.' | b'=' | b'~'))
            .count();
        *input = &input[length..];
        length
    };
    edge.dashed = input.starts_with("-.");
    edge.invisible = input.starts_with("~~~");
    if input.starts_with("==") {
        edge.style.stroke_width = Some(3.);
    }
    let mut length = take(input);
    if length < 2 {
        return Err(line.syntax("expected flowchart link"));
    }
    if length == 2 && !input.starts_with(['>', 'x', 'o']) {
        let separator = if edge.dashed {
            ".-"
        } else if edge.style.stroke_width.is_some() {
            "=="
        } else {
            "--"
        };
        let end = input
            .find(separator)
            .ok_or_else(|| line.syntax("missing link terminator"))?;
        edge.label = caption(&input[..end]);
        *input = &input[end..];
        length = take(input);
    }
    edge.markers[1] = marker(input.chars().next().unwrap_or(' '));
    if edge.markers[1] != Marker::None {
        *input = &input[1..];
    } else if length < 3 {
        return Err(line.syntax("incomplete graph link"));
    }
    edge.length = length
        .saturating_sub(usize::from(edge.markers[1] == Marker::None) + usize::from(edge.dashed) + 1)
        .clamp(1, 32);
    *input = input.trim_start();
    if let Some(text) = input.strip_prefix('|') {
        let (label, rest) = text
            .split_once('|')
            .ok_or_else(|| line.syntax("unclosed link label"))?;
        edge.label = caption(label);
        *input = rest;
    }
    Ok(edge)
}
