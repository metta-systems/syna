use {
    super::{placement::*, *},
    crate::drawing::*,
    std::collections::BTreeMap,
};

mod agent;
mod flow;
mod layout;
mod records;
mod render;
mod routing;
mod state;
mod uml;
mod usecase;

#[derive(Clone, Debug, Default, PartialEq)]
pub struct LayeredGraph {
    pub direction: String,
    pub nodes: Vec<GraphNode>,
    pub edges: Vec<GraphEdge>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct GraphNode {
    pub id: String,
    pub label: String,
    pub shape: String,
    pub parent: Option<usize>,
    pub direction: Option<String>,
    pub classes: Vec<String>,
    pub style: ChartStyle,
    pub properties: BTreeMap<String, String>,
    pub attributes: Vec<EntityAttribute>,
    pub fields: Vec<String>,
    pub methods: Vec<String>,
    pub stereotypes: Vec<String>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct EntityAttribute {
    pub data_type: String,
    pub name: String,
    pub keys: Vec<String>,
    pub comment: String,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Marker {
    #[default]
    None,
    Arrow,
    Circle,
    Cross,
    OnlyOne,
    ZeroOrOne,
    OneOrMore,
    ZeroOrMore,
    Parent,
    Inheritance,
    Composition,
    Aggregation,
    Interface,
    OpenArrow,
}

#[derive(Clone, Debug, PartialEq)]
pub struct GraphEdge {
    pub id: String,
    pub source: usize,
    pub target: usize,
    pub label: String,
    pub multiplicities: [String; 2],
    pub markers: [Marker; 2],
    pub dashed: bool,
    pub invisible: bool,
    pub length: usize,
    pub style: ChartStyle,
    pub properties: BTreeMap<String, String>,
}

impl GraphEdge {
    fn new(source: usize, target: usize, label: String) -> Self {
        Self {
            id: String::new(),
            source,
            target,
            label,
            multiplicities: Default::default(),
            markers: [Marker::None, Marker::Arrow],
            dashed: false,
            invisible: false,
            length: 1,
            style: ChartStyle::default(),
            properties: BTreeMap::new(),
        }
    }
}

#[derive(Default)]
struct Parser {
    graph: LayeredGraph,
    agent: bool,
    globals: std::collections::BTreeSet<usize>,
    global_scope: Option<usize>,
    namespaces: Vec<usize>,
    ids: BTreeMap<String, usize>,
    groups: Vec<usize>,
    classes: BTreeMap<String, ChartStyle>,
    expanded_bytes: usize,
    edge_ids: BTreeMap<String, usize>,
}

impl GraphNode {
    fn collapsed(&self) -> bool {
        self.properties
            .get("view")
            .is_some_and(|view| view == "collapsed")
    }
}

fn direction(value: &str) -> Option<&str> {
    match value {
        "TD" => Some("TB"),
        "TB" | "BT" | "LR" | "RL" => Some(value),
        _ => None,
    }
}

pub(super) fn header(header: &str) -> Option<&str> {
    let mut parts = header.trim_end_matches(';').split_whitespace();
    let default = match parts.next()? {
        "swimlane-beta" => "LR",
        "graph" | "flowchart" | "flowchart-elk" | "agentflow-beta" => "TB",
        _ => return None,
    };
    let axis = direction(parts.next().unwrap_or(default))?;
    parts.next().is_none().then_some(axis)
}

fn caption(text: &str) -> String {
    sequence::message_text(unquote(text).trim_matches('`'))
}

impl Parser {
    fn ensure(&mut self, line: &Statement, id: &str) -> Result<usize, Error> {
        if id.is_empty() {
            return Err(line.syntax("empty graph identifier"));
        }
        let parent = self.groups.last().copied();
        if let Some(&index) = self.ids.get(id) {
            let existing = &mut self.graph.nodes[index];
            if existing.parent.is_none()
                && existing.shape != "group"
                && !self.globals.contains(&index)
            {
                existing.parent = parent;
            }
            return Ok(index);
        }
        let index = self.graph.nodes.len();
        if index >= 2048 {
            return Err(line.error(ErrorKind::Limit, "graph node limit"));
        }
        self.ids.insert(id.into(), index);
        self.graph.nodes.push(GraphNode {
            id: id.into(),
            label: caption(id),
            shape: "rect".into(),
            parent,
            ..Default::default()
        });
        Ok(index)
    }

    fn reserve_expansion(&mut self, line: &Statement, bytes: usize) -> Result<(), Error> {
        self.expanded_bytes += bytes;
        if self.expanded_bytes > 1_000_000 {
            return Err(line.error(ErrorKind::Limit, "graph expansion limit"));
        }
        Ok(())
    }

    fn link(&mut self, line: &Statement, edge: GraphEdge) -> Result<(), Error> {
        self.reserve_expansion(line, edge.label.len() + edge.id.len())?;
        if self.graph.edges.len() >= 4096 {
            return Err(line.error(ErrorKind::Limit, "graph edge limit"));
        }
        if !edge.id.is_empty()
            && self
                .edge_ids
                .insert(edge.id.clone(), self.graph.edges.len())
                .is_some()
        {
            return Err(line.error(ErrorKind::Semantic, "duplicate edge id"));
        }
        self.graph.edges.push(edge);
        Ok(())
    }

    fn style(&mut self, line: &Statement) -> Result<(), Error> {
        let (kind, body) = line.parts();
        let (targets, properties) = body
            .split_once(char::is_whitespace)
            .ok_or_else(|| line.syntax("missing graph style"))?;
        let (targets, properties) = if kind == "class" {
            body.rsplit_once(char::is_whitespace)
                .unwrap_or((targets, properties))
        } else {
            (targets, properties)
        };
        let mut style = ChartStyle::default();
        if kind == "class" {
            style = self
                .classes
                .get(properties.trim())
                .cloned()
                .unwrap_or_default();
        } else {
            apply(&mut style, line, properties)?;
        }
        for name in list(targets) {
            if kind == "linkStyle" {
                if name == "default" {
                    for edge in &mut self.graph.edges {
                        overlay(&mut edge.style, &style);
                    }
                } else {
                    let edge = name
                        .parse::<usize>()
                        .ok()
                        .and_then(|index| self.graph.edges.get_mut(index))
                        .ok_or_else(|| line.syntax("unknown edge index"))?;
                    overlay(&mut edge.style, &style);
                }
            } else if let Some(&index) = self.edge_ids.get(name) {
                overlay(&mut self.graph.edges[index].style, &style);
            } else if let Some(&index) = self.ids.get(name) {
                if kind == "class" {
                    self.reserve_expansion(line, properties.len())?;
                    self.graph.nodes[index]
                        .classes
                        .extend(list(properties).map(String::from));
                } else {
                    overlay(&mut self.graph.nodes[index].style, &style);
                }
            }
        }
        Ok(())
    }
}

fn overlay(style: &mut ChartStyle, overrides: &ChartStyle) {
    style.color = overrides.color.or(style.color);
    style.fill = overrides.fill.or(style.fill);
    style.stroke = overrides.stroke.or(style.stroke);
    style.stroke_width = overrides.stroke_width.or(style.stroke_width);
    style.radius = overrides.radius.or(style.radius);
}

fn apply(style: &mut ChartStyle, line: &Statement, properties: &str) -> Result<(), Error> {
    for property in list(properties) {
        if let Some((name, _)) = property.split_once(':')
            && matches!(
                name.trim(),
                "color" | "fill" | "stroke" | "stroke-width" | "radius"
            )
        {
            style.update(line, property)?;
        }
    }
    Ok(())
}

pub(super) fn parse(
    mut lines: Vec<Statement>,
    header_text: &str,
    family: &str,
    config: Config,
) -> Result<Diagram, Error> {
    let mut parser = Parser {
        agent: family == "agentflow",
        ..Default::default()
    };
    parser.graph.direction = header(header_text).unwrap_or("TB").into();
    let mut current: Option<usize> = None;
    let mut styles = Vec::new();
    let mut relations = Vec::new();
    for line in &mut lines {
        if let Some(rest) = line.text.strip_prefix("cssClass ") {
            line.text = format!("class {}", rest.replace('"', ""));
        }
        line.text
            .truncate(line.text.trim_end_matches(';').trim_end().len());
    }
    for line in &lines {
        let (kind, body) = line.parts();
        if let Some(index) = current {
            if line.text == "}" {
                current = None;
            } else {
                if family == "class" {
                    uml::member(&mut parser.graph.nodes[index], &line.text);
                } else {
                    records::field(&mut parser.graph.nodes[index], line, family)?;
                }
            }
            continue;
        }
        match kind {
            "direction" => {
                let value =
                    direction(body).ok_or_else(|| line.syntax("invalid graph direction"))?;
                if let Some(&group) = parser.groups.last() {
                    parser.graph.nodes[group].direction = Some(value.into());
                } else {
                    parser.graph.direction = value.into();
                }
            }
            "subgraph" if family != "requirement" => {
                if parser.groups.len() >= 32 {
                    return Err(line.error(ErrorKind::Limit, "group nesting limit"));
                }
                let (id, label) = named(line, body)?;
                let index = parser.ensure(line, id)?;
                if parser.graph.nodes[index].shape == "group" {
                    return Err(line.error(ErrorKind::Semantic, "duplicate group"));
                }
                let node = &mut parser.graph.nodes[index];
                node.shape = "group".into();
                node.label = caption(label);
                parser.groups.push(index);
            }
            "end" if !body.is_empty() => return Err(line.syntax("unexpected content after end")),
            "end" if parser.global_scope == Some(parser.groups.len()) => parser.global_scope = None,
            "end" => {
                parser
                    .groups
                    .pop()
                    .ok_or_else(|| line.syntax("unexpected group end"))?;
            }
            "classDef" => {
                let (names, properties) = body
                    .split_once(char::is_whitespace)
                    .ok_or_else(|| line.syntax("expected class definition"))?;
                let mut style = ChartStyle::default();
                apply(&mut style, line, properties)?;
                for name in list(names) {
                    parser.classes.insert(name.into(), style.clone());
                }
            }
            "class" if family == "class" => current = parser.declare_class(line, body)?,
            "style" | "class" | "linkStyle" | "cssClass" => styles.push(line),
            "click" | "callback" | "link" => {
                let (name, action) = body
                    .split_once(char::is_whitespace)
                    .ok_or_else(|| line.syntax("missing click target"))?;
                let index = parser.ensure(line, name)?;
                parser.graph.nodes[index]
                    .properties
                    .insert(kind.into(), action.into());
            }
            _ if family == "requirement" => {
                if line.text.ends_with('{') {
                    current = Some(parser.requirement(line)?);
                } else {
                    relations.push(line);
                }
            }
            _ if family == "er" => current = parser.entity(line)?,
            _ if family == "class" => parser.class_line(line, config.flat_namespaces)?,
            _ if family == "state" => parser.state_line(line)?,
            _ if family == "usecase" => parser.usecase(line)?,
            _ if family == "agentflow" => parser.agent_line(line)?,
            _ => parser.flow(line)?,
        }
    }
    if current.is_some() || !parser.groups.is_empty() || parser.global_scope.is_some() {
        return Err(lines.last().unwrap().syntax("unclosed graph block"));
    }
    if family == "usecase" {
        parser.finish_usecases(&lines)?;
    }
    for line in relations {
        parser.relation(line)?;
    }
    for line in &styles {
        if line.parts().0 == "class" {
            parser.style(line)?;
        }
    }
    for node in &mut parser.graph.nodes {
        for name in core::iter::once("default").chain(node.classes.iter().map(String::as_str)) {
            if let Some(properties) = parser.classes.get(name) {
                overlay(&mut node.style, properties);
            }
        }
    }
    for line in styles {
        if line.parts().0 != "class" {
            parser.style(line)?;
        }
    }
    if parser.agent {
        parser.finish_agents(&lines)?;
    }
    if family == "class" && config.hide_empty_members {
        for node in &mut parser.graph.nodes {
            node.properties
                .insert("hideEmptyMembersBox".into(), "true".into());
        }
    }
    let mut graph = parser.graph;
    // Forward references can acquire an owner after their first use.
    // Validate the resolved paths before the layout walks them.
    for node in &graph.nodes {
        let mut parent = node.parent;
        let mut depth = 0;
        while let Some(index) = parent {
            depth += 1;
            if depth > 32 {
                return Err(lines
                    .last()
                    .unwrap()
                    .error(ErrorKind::Limit, "cyclic or deeply nested graph"));
            }
            parent = graph.nodes[index].parent;
        }
    }
    if family == "swimlane"
        && graph
            .nodes
            .iter()
            .any(|node| node.parent.is_none() && node.shape != "group")
    {
        let lane = graph.nodes.len();
        for node in &mut graph.nodes {
            if node.parent.is_none() && node.shape != "group" {
                node.parent = Some(lane);
            }
        }
        graph.nodes.push(GraphNode {
            shape: "group".into(),
            ..Default::default()
        });
    }
    Ok(match family {
        "requirement" => Diagram::Requirement(graph),
        "er" => Diagram::Er(graph),
        "class" => Diagram::Class(graph),
        "state" => Diagram::State(graph),
        "agentflow" => Diagram::AgentFlow(graph),
        "usecase" => Diagram::UseCase(graph),
        "swimlane" => Diagram::Swimlane(graph),
        _ => Diagram::Flowchart(graph),
    })
}
