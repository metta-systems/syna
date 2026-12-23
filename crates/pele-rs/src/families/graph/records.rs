use super::*;

pub(super) fn field(node: &mut GraphNode, line: &Statement, family: &str) -> Result<(), Error> {
    if family == "er" {
        let (data_type, body) = line.parts();
        let (attribute, comment) = if let Some((attribute, quoted)) = body.split_once('"') {
            (
                attribute.trim(),
                quoted
                    .strip_suffix('"')
                    .ok_or_else(|| line.syntax("unclosed attribute comment"))?,
            )
        } else {
            (body, "")
        };
        let (name, keys) = attribute
            .split_once(char::is_whitespace)
            .unwrap_or((attribute, ""));
        let keys: Vec<_> = list(keys)
            .filter(|key| !key.is_empty())
            .map(str::to_uppercase)
            .collect();
        if name.is_empty()
            || keys
                .iter()
                .any(|key| !matches!(key.as_str(), "PK" | "FK" | "UK"))
        {
            return Err(line.syntax("expected attribute type, name and optional keys"));
        }
        node.attributes.push(EntityAttribute {
            data_type: data_type.into(),
            name: name.into(),
            keys,
            comment: comment.into(),
        });
    } else {
        let (key, value) = line
            .text
            .split_once(':')
            .ok_or_else(|| line.syntax("missing requirement property value"))?;
        let key = key.trim().to_ascii_lowercase();
        let value = unquote(value);
        let valid = match key.as_str() {
            "type" | "docref" => node.shape == "element",
            "risk" => matches!(
                value.to_ascii_lowercase().as_str(),
                "low" | "medium" | "high"
            ),
            "verifymethod" => matches!(
                value.to_ascii_lowercase().as_str(),
                "analysis" | "inspection" | "test" | "demonstration"
            ),
            "id" | "text" => true,
            _ => false,
        };
        if !valid || value.is_empty() {
            return Err(line.syntax("invalid requirement property"));
        }
        node.properties.insert(key, value.into());
    }
    Ok(())
}

fn cardinality(value: &str) -> Option<Marker> {
    Some(match value.trim().to_ascii_lowercase().as_str() {
        "||" | "one" | "only one" | "1" => Marker::OnlyOne,
        "o|" | "|o" | "zero or one" | "one or zero" | "0..1" => Marker::ZeroOrOne,
        "}|" | "|{" | "one or many" | "one or more" | "many(1)" | "1+" => Marker::OneOrMore,
        "}o" | "o{" | "many" | "zero or many" | "zero or more" | "many(0)" | "0+" => {
            Marker::ZeroOrMore
        }
        _ => return None,
    })
}

impl Parser {
    fn record(&mut self, line: &Statement, text: &str, kind: &str) -> Result<usize, Error> {
        let mut parts = text.trim().split(":::");
        let spec = parts.next().unwrap();
        let (id, label) = named(line, spec)?;
        let index = self.ensure(line, id)?;
        let node = &mut self.graph.nodes[index];
        if node.shape != "group" {
            if kind != "entity" && node.shape != "rect" {
                return Err(line.error(ErrorKind::Semantic, "duplicate requirement"));
            }
            node.shape = kind.into();
            if label != id {
                node.label = caption(label);
            }
        }
        node.classes.extend(parts.map(String::from));
        Ok(index)
    }

    pub(super) fn requirement(&mut self, line: &Statement) -> Result<usize, Error> {
        let (kind, body) = line.parts();
        if !matches!(
            kind.to_ascii_lowercase().as_str(),
            "requirement"
                | "functionalrequirement"
                | "performancerequirement"
                | "interfacerequirement"
                | "physicalrequirement"
                | "designconstraint"
                | "element"
        ) {
            return Err(line.syntax("unknown requirement kind"));
        }
        self.record(line, body.trim_end_matches('{'), kind)
    }

    pub(super) fn relation(&mut self, line: &Statement) -> Result<(), Error> {
        let (source, kind, target) = if let Some((source, rest)) = line.text.split_once(" - ")
            && let Some((kind, target)) = rest.split_once(" -> ")
        {
            (source, kind, target)
        } else if let Some((target, rest)) = line.text.split_once(" <- ")
            && let Some((kind, source)) = rest.split_once(" - ")
        {
            (source, kind, target)
        } else {
            return Err(line.syntax("invalid requirement relation"));
        };
        let kind = kind.trim().to_ascii_lowercase();
        if !matches!(
            kind.as_str(),
            "contains" | "copies" | "derives" | "satisfies" | "verifies" | "refines" | "traces"
        ) {
            return Err(line.syntax("unknown relationship"));
        }
        let resolve = |name: &str| {
            self.ids
                .get(unquote(name))
                .copied()
                .ok_or_else(|| line.error(ErrorKind::Semantic, "unknown requirement reference"))
        };
        let mut edge = GraphEdge::new(resolve(source)?, resolve(target)?, kind);
        if edge.label == "contains" {
            edge.markers = [Marker::Parent, Marker::None];
        } else {
            edge.dashed = true;
        }
        self.link(line, edge)
    }

    pub(super) fn entity(&mut self, line: &Statement) -> Result<Option<usize>, Error> {
        let text = line.text.as_str();
        if let Some(name) = text.strip_suffix('{') {
            return self.record(line, name, "entity").map(Some);
        }
        let mut quoted = false;
        let mut split = None;
        for (index, character) in text.char_indices() {
            if character == '"' {
                quoted = !quoted;
            }
            if !quoted
                && character == ':'
                && !text[..index].ends_with(':')
                && !text[index + 1..].starts_with(':')
            {
                split = Some(index);
                break;
            }
        }
        let Some(index) = split else {
            if text.contains("--") || text.contains("..") {
                return Err(line.syntax("missing relationship role"));
            }
            self.record(line, text, "entity")?;
            return Ok(None);
        };
        let role = caption(&text[index + 1..]);
        let relation = &text[..index];
        let (left, right, dashed) = ["--", "..", " optionally to ", " to "]
            .into_iter()
            .find_map(|separator| {
                relation.split_once(separator).map(|(left, right)| {
                    (
                        left.trim(),
                        right.trim(),
                        matches!(separator, ".." | " optionally to "),
                    )
                })
            })
            .ok_or_else(|| line.syntax("invalid ER relationship"))?;
        let invalid = || line.syntax("invalid ER cardinality");
        let (source, start) = left
            .char_indices()
            .rev()
            .take(20)
            .filter(|(index, _)| *index > 0)
            .filter_map(|(index, _)| {
                cardinality(&left[index..]).map(|marker| (&left[..index], marker))
            })
            .last()
            .ok_or_else(invalid)?;
        let (target, end) = right
            .char_indices()
            .skip(1)
            .take(20)
            .filter_map(|(index, _)| {
                cardinality(&right[..index]).map(|marker| (&right[index..], marker))
            })
            .last()
            .ok_or_else(invalid)?;
        let source = self.record(line, source, "entity")?;
        let target = self.record(line, target, "entity")?;
        let mut edge = GraphEdge::new(source, target, role);
        edge.markers = [start, end];
        edge.dashed = dashed;
        self.link(line, edge)?;
        Ok(None)
    }
}
