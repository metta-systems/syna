use super::*;

impl Parser {
    fn state_node(&mut self, line: &Statement, spec: &str, initial: bool) -> Result<usize, Error> {
        let mut parts = spec.trim().split(":::");
        let id = parts.next().unwrap();
        let index = if id == "[*]" {
            let kind = if initial { "initial" } else { "final" };
            let scope = self.groups.last().copied().unwrap_or(usize::MAX);
            let index = self.ensure(line, &format!("$state-{kind}-{scope}"))?;
            self.graph.nodes[index].shape = kind.into();
            self.graph.nodes[index].label.clear();
            index
        } else {
            if id.contains(char::is_whitespace) || id.contains(['{', '}', '$']) {
                return Err(line.syntax("invalid state identifier"));
            }
            let index = self.ensure(line, id)?;
            if self.graph.nodes[index].shape == "rect" {
                self.graph.nodes[index].shape = "rounded".into();
            }
            index
        };
        self.graph.nodes[index]
            .classes
            .extend(parts.map(String::from));
        Ok(index)
    }

    fn in_region(&self) -> bool {
        self.groups.last().is_some_and(|&index| {
            self.graph.nodes[index]
                .properties
                .get("kind")
                .is_some_and(|kind| kind == "region")
        })
    }

    pub(super) fn state_line(&mut self, line: &Statement) -> Result<(), Error> {
        let (kind, body) = line.parts();
        match kind {
            "note" => return self.note(line, body, true),
            "}" => {
                if self.in_region() {
                    self.groups.pop();
                }
                self.groups
                    .pop()
                    .ok_or_else(|| line.syntax("unexpected state end"))?;
            }
            "--" => {
                let parent = *self
                    .groups
                    .last()
                    .ok_or_else(|| line.syntax("concurrency outside a state"))?;
                if self.in_region() {
                    self.groups.pop();
                } else {
                    // The first separator is the first evidence of concurrent regions.
                    let region = self.ensure(line, &format!("$first-{}", line.number))?;
                    self.graph.nodes[region].label.clear();
                    self.open_group(line, region, "region")?;
                    self.groups.pop();
                    for node in &mut self.graph.nodes[..region] {
                        if node.parent == Some(parent) {
                            node.parent = Some(region);
                        }
                    }
                }
                let index = self.ensure(line, &format!("$region-{}", line.number))?;
                self.graph.nodes[index].label.clear();
                self.open_group(line, index, "region")?;
            }
            "state" => {
                let open = body.ends_with('{');
                let spec = body.trim_end_matches('{').trim();
                let (name, stereotype) = spec.split_once("<<").unwrap_or((spec, ""));
                let (label, id) = name.trim().rsplit_once(" as ").unwrap_or(("", name));
                let index = self.state_node(line, id, false)?;
                if !label.is_empty() {
                    self.graph.nodes[index].label = caption(label);
                }
                if open {
                    self.open_group(line, index, "state")?;
                } else if !stereotype.is_empty() {
                    let shape = match stereotype {
                        "choice>>" => "diamond",
                        "fork>>" | "join>>" => "fork",
                        _ => return Err(line.syntax("unknown state stereotype")),
                    };
                    let node = &mut self.graph.nodes[index];
                    if node.shape == "group" {
                        return Err(line.syntax("invalid composite state shape"));
                    }
                    node.shape = shape.into();
                    node.stereotypes
                        .push(stereotype.trim_end_matches(">>").into());
                    node.label.clear();
                }
            }
            _ => {
                let (source, rest) = line
                    .text
                    .split_once("-->")
                    .map_or((None, line.text.as_str()), |(source, rest)| {
                        (Some(source), rest)
                    });
                let split = rest.char_indices().find(|&(index, symbol)| {
                    symbol == ':'
                        && !rest[..index].ends_with(':')
                        && !rest[index + 1..].starts_with(':')
                });
                let (name, label) = split.map_or((rest, ""), |(index, _)| {
                    (&rest[..index], &rest[index + 1..])
                });
                if let Some(source) = source {
                    let from = self.state_node(line, source, true)?;
                    let to = self.state_node(line, name, false)?;
                    self.link(line, GraphEdge::new(from, to, caption(label)))?;
                } else {
                    let index = self.state_node(line, name, false)?;
                    if !label.is_empty() {
                        let node = &mut self.graph.nodes[index];
                        if node.label == node.id {
                            node.label = caption(label);
                        } else {
                            node.fields.push(caption(label));
                        }
                    }
                }
            }
        }
        Ok(())
    }
}
