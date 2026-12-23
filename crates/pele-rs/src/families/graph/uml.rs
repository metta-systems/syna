use super::*;

pub(super) fn member(node: &mut GraphNode, text: &str) {
    if let Some(annotation) = text
        .strip_prefix("<<")
        .and_then(|value| value.strip_suffix(">>"))
    {
        node.stereotypes.push(annotation.trim().into());
    } else if text.contains('(') && text.contains(')') {
        node.methods.push(text.into());
    } else {
        node.fields.push(text.into());
    }
}

fn class_endpoint(
    line: &Statement,
    text: &str,
    first: bool,
) -> Result<(String, String, Marker), Error> {
    let mut endpoint = text;
    let mut marker = Marker::None;
    for (left, right, kind) in [
        ("<|", "|>", Marker::Inheritance),
        ("()", "()", Marker::Interface),
        ("*", "*", Marker::Composition),
        ("o", "o", Marker::Aggregation),
        ("<", ">", Marker::OpenArrow),
    ] {
        if let Some(rest) = if first {
            endpoint.strip_suffix(left)
        } else {
            endpoint.strip_prefix(right)
        } {
            if !rest.trim().is_empty() {
                endpoint = rest;
                marker = kind;
            }
            break;
        }
    }
    endpoint = endpoint.trim();
    let mut multiplicity = "";
    if first && let Some(rest) = endpoint.strip_suffix('"') {
        (endpoint, multiplicity) = rest
            .rsplit_once('"')
            .ok_or_else(|| line.syntax("missing multiplicity quote"))?;
    } else if !first && let Some(rest) = endpoint.strip_prefix('"') {
        (multiplicity, endpoint) = rest
            .split_once('"')
            .ok_or_else(|| line.syntax("missing multiplicity quote"))?;
    }
    let id = endpoint.trim();
    if id.is_empty() || id.contains(char::is_whitespace) && !id.starts_with('`') {
        return Err(line.syntax("invalid class endpoint"));
    }
    Ok((id.trim_matches('`').into(), multiplicity.into(), marker))
}

impl Parser {
    pub(super) fn open_group(
        &mut self,
        line: &Statement,
        index: usize,
        kind: &str,
    ) -> Result<(), Error> {
        if self.groups.len() >= 32 {
            return Err(line.error(ErrorKind::Limit, "group nesting limit"));
        }
        if self.groups.contains(&index) {
            return Err(line.error(ErrorKind::Semantic, "recursive group"));
        }
        let node = &mut self.graph.nodes[index];
        if node.shape == "group" && kind != "namespace" {
            return Err(line.error(ErrorKind::Semantic, "duplicate group"));
        }
        node.shape = "group".into();
        node.properties.insert("kind".into(), kind.into());
        self.groups.push(index);
        Ok(())
    }

    pub(super) fn note(&mut self, line: &Statement, body: &str, state: bool) -> Result<(), Error> {
        let mut side = "right";
        let (target, text) = if state {
            let (spec, text) = body
                .split_once(':')
                .ok_or_else(|| line.syntax("missing note body"))?;
            let (position, name) = spec
                .split_once(" of ")
                .ok_or_else(|| line.syntax("invalid state note"))?;
            if !matches!(position, "left" | "right") {
                return Err(line.syntax("invalid note position"));
            }
            side = position;
            (Some(name.trim()), text)
        } else if let Some(rest) = body.strip_prefix("for ") {
            let (target, text) = rest
                .split_once(char::is_whitespace)
                .ok_or_else(|| line.syntax("missing note text"))?;
            (Some(target), text)
        } else {
            (None, body)
        };
        let index = self.ensure(line, &format!("$note-{}", line.number))?;
        let node = &mut self.graph.nodes[index];
        node.shape = "note".into();
        node.label = caption(text);
        node.properties.insert("side".into(), side.into());
        if let Some(target) = target {
            let target = self.ensure(line, target.trim_matches('`'))?;
            let mut edge = GraphEdge::new(target, index, String::new());
            edge.dashed = true;
            edge.markers = [Marker::None; 2];
            self.link(line, edge)?;
        }
        Ok(())
    }

    fn class_node(&mut self, line: &Statement, spec: &str) -> Result<usize, Error> {
        let (id, annotation) = spec
            .split_once("<<")
            .map_or((spec, None), |(id, annotation)| {
                (id.trim(), Some(annotation))
            });
        let mut parts = id.split(":::");
        let (id, label) = named(line, parts.next().unwrap())?;
        let (name, generic) = if let Some((name, rest)) = id.split_once('~') {
            (
                name,
                Some(
                    rest.strip_suffix('~')
                        .ok_or_else(|| line.syntax("unclosed class generic"))?,
                ),
            )
        } else {
            (id, None)
        };
        let index = self.ensure(line, name.trim_matches('`'))?;
        let node = &mut self.graph.nodes[index];
        if node.shape != "group" {
            node.shape = "class".into();
        }
        if label != id || generic.is_some() {
            node.label = caption(label);
        }
        if let Some(value) = generic {
            node.properties.insert("generic".into(), value.into());
        }
        if let Some(annotation) = annotation {
            node.stereotypes.push(
                annotation
                    .strip_suffix(">>")
                    .ok_or_else(|| line.syntax("unclosed annotation"))?
                    .into(),
            );
        }
        node.classes.extend(parts.map(String::from));
        Ok(index)
    }

    pub(super) fn declare_class(
        &mut self,
        line: &Statement,
        body: &str,
    ) -> Result<Option<usize>, Error> {
        let (spec, block) = body.split_once('{').map_or((body, None), |(name, fields)| {
            (name.trim(), Some(fields.trim()))
        });
        let index = self.class_node(line, spec)?;
        if let Some(fields) = block {
            if let Some(content) = fields.strip_suffix('}') {
                for field in content
                    .split(';')
                    .map(str::trim)
                    .filter(|field| !field.is_empty())
                {
                    member(&mut self.graph.nodes[index], field);
                }
            } else if fields.is_empty() {
                return Ok(Some(index));
            } else {
                return Err(line.syntax("unclosed class body"));
            }
        }
        Ok(None)
    }

    pub(super) fn class_line(&mut self, line: &Statement, flat: bool) -> Result<(), Error> {
        let (kind, body) = line.parts();
        if kind == "note" {
            return self.note(line, body, false);
        }
        if kind == "namespace" {
            let spec = body
                .strip_suffix('{')
                .ok_or_else(|| line.syntax("expected namespace block"))?
                .trim();
            let (id, label) = named(line, spec)?;
            self.namespaces.push(self.groups.len());
            let mut path = self
                .groups
                .last()
                .map(|&parent| self.graph.nodes[parent].id.clone())
                .unwrap_or_default();
            for part in id.splitn(if flat { 1 } else { usize::MAX }, '.') {
                if part.is_empty() {
                    return Err(line.syntax("empty namespace"));
                }
                if !path.is_empty() {
                    path.push('.');
                }
                path.push_str(part);
                let index = self.ensure(line, &path)?;
                self.graph.nodes[index].label = part.into();
                self.open_group(line, index, "namespace")?;
            }
            if label != id {
                self.graph.nodes[*self.groups.last().unwrap()].label = caption(label);
            }
            return Ok(());
        }
        if kind == "}" {
            self.groups.truncate(
                self.namespaces
                    .pop()
                    .ok_or_else(|| line.syntax("unexpected namespace end"))?,
            );
            return Ok(());
        }
        if let Some(annotation) = kind
            .strip_prefix("<<")
            .and_then(|name| name.strip_suffix(">>"))
        {
            let index = self.class_node(line, body)?;
            self.graph.nodes[index].stereotypes.push(annotation.into());
            return Ok(());
        }
        let (spec, label) = line.text.split_once(':').unwrap_or((&line.text, ""));
        let mut quoted = None;
        for (index, character) in spec.char_indices() {
            if let Some(delimiter) = quoted {
                if character == delimiter {
                    quoted = None;
                }
            } else if matches!(character, '"' | '`') {
                quoted = Some(character);
            } else if spec[index..].starts_with("--") || spec[index..].starts_with("..") {
                let (from, start, first) = class_endpoint(line, &spec[..index], true)?;
                let (to, end, last) = class_endpoint(line, &spec[index + 2..], false)?;
                let source = self.class_node(line, &from)?;
                let target = self.class_node(line, &to)?;
                let mut edge = GraphEdge::new(source, target, caption(label));
                edge.dashed = character == '.';
                edge.markers = [first, last];
                edge.multiplicities = [start, end];
                return self.link(line, edge);
            }
        }
        if label.trim().is_empty() {
            return Err(line.syntax("expected class declaration, member or relation"));
        }
        let index = self.class_node(line, spec.trim())?;
        member(&mut self.graph.nodes[index], label.trim());
        Ok(())
    }
}
