use super::*;

pub(super) fn shape(value: &str) -> Option<&str> {
    match value {
        "task" => Some("rounded"),
        "tool" => Some("subroutine"),
        "input" => Some("//"),
        "refdoc" => Some("lin-doc"),
        "action" => Some("hexagon"),
        "connector" => Some("connector"),
        "round" | "icon" | "ellipse" | "typeDeclaration" => Some("rect"),
        _ => flow::shape(value),
    }
}

impl Parser {
    pub(super) fn agent_line(&mut self, line: &Statement) -> Result<(), Error> {
        let (kind, body) = line.parts();
        match kind {
            "global" => {
                if !body.is_empty() || self.global_scope.is_some() {
                    return Err(line.syntax("invalid global scope"));
                }
                self.global_scope = Some(self.groups.len());
            }
            "flow" | "connector" => {
                if body.split_once('[').is_some_and(|(_, text)| {
                    !text.starts_with('"') && text.split(']').next().unwrap().contains('"')
                }) {
                    return Err(line.syntax("mixed quoted and unquoted flow label"));
                }
                let mut input = body;
                let index = if input.is_empty() && kind == "flow" {
                    let index = self.ensure(line, &format!("$flow-{}", line.number))?;
                    self.graph.nodes[index].label.clear();
                    index
                } else {
                    let members = self.endpoints(line, &mut input)?;
                    if members.len() != 1 || !input.is_empty() {
                        return Err(line.syntax("expected a single flow or connector"));
                    }
                    members[0]
                };
                if kind == "flow" {
                    self.open_group(line, index, "flow")?;
                } else {
                    let node = &mut self.graph.nodes[index];
                    if node.shape == "group" {
                        return Err(line.syntax("flow cannot become a connector"));
                    }
                    node.shape = "connector".into();
                    node.properties.insert("kind".into(), "connector".into());
                }
            }
            _ => {
                let before = self.graph.edges.len();
                self.flow(line)?;
                for edge in &mut self.graph.edges[before..] {
                    let semantic = if edge.markers[1] == Marker::Cross {
                        "failure"
                    } else if edge.dashed && edge.markers == [Marker::None; 2] {
                        "reference"
                    } else {
                        "sequence"
                    };
                    edge.properties.insert("semantic".into(), semantic.into());
                }
            }
        }
        Ok(())
    }

    pub(super) fn finish_agents(&mut self, lines: &[Statement]) -> Result<(), Error> {
        for index in &self.globals {
            self.graph.nodes[*index].parent = None;
        }
        for index in 0..self.graph.nodes.len() {
            let node = &self.graph.nodes[index];
            if let Some(reference) = node.properties.get("connectorRef") {
                let name = reference.split('.').next().unwrap();
                if self
                    .ids
                    .get(name)
                    .is_none_or(|&target| self.graph.nodes[target].shape != "connector")
                {
                    let line = lines
                        .iter()
                        .find(|line| line.text.contains(reference))
                        .unwrap_or(&lines[0]);
                    return Err(line.error(ErrorKind::Semantic, "unresolved connector reference"));
                }
            }
        }
        Ok(())
    }
}
