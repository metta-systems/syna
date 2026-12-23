// Ported from Pele src/detect.ts. Keep the first-match order, especially for ELK.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Detected {
    pub diagram_type: &'static str,
    pub mermaid_type: &'static str,
}

pub(crate) fn detect(source: &str) -> Option<Detected> {
    let source = source.trim_start();
    for &(prefix, diagram_type, mermaid_type) in DETECTORS {
        let Some(head) = source.get(..prefix.len()) else {
            continue;
        };
        let matches = match diagram_type {
            "ishikawa" | "railroad" | "wardley" => head.eq_ignore_ascii_case(prefix),
            _ => head == prefix,
        };
        if !matches {
            continue;
        }
        let next = source[prefix.len()..].chars().next();
        let boundary = match diagram_type {
            "agentflow" | "swimlane" | "ishikawa" => {
                !next.is_some_and(|character| character.is_ascii_alphanumeric() || character == '_')
            }
            "cynefin" => next == Some(':') || next.is_none_or(char::is_whitespace),
            "usecase" => next.is_none_or(char::is_whitespace),
            _ => true,
        };
        if boundary {
            return Some(Detected {
                diagram_type,
                mermaid_type,
            });
        }
    }
    None
}

const DETECTORS: &[(&str, &str, &str)] = &[
    ("flowchart-elk", "flowchart", "flowchart-elk"),
    ("mindmap", "mindmap", "mindmap"),
    ("architecture", "architecture", "architecture"),
    ("agentflow-beta", "agentflow", "agentflow"),
    ("C4Context", "c4", "c4"),
    ("C4Container", "c4", "c4"),
    ("C4Component", "c4", "c4"),
    ("C4Dynamic", "c4", "c4"),
    ("C4Deployment", "c4", "c4"),
    ("kanban", "kanban", "kanban"),
    ("classDiagram", "class", "classDiagram"),
    ("erDiagram", "er", "er"),
    ("gantt", "gantt", "gantt"),
    ("info", "info", "info"),
    ("pie", "pie", "pie"),
    ("requirement", "requirement", "requirement"),
    ("sequenceDiagram", "sequence", "sequence"),
    ("swimlane-beta", "swimlane", "swimlane"),
    ("graph", "flowchart", "flowchart-v2"),
    ("flowchart", "flowchart", "flowchart-v2"),
    ("timeline", "timeline", "timeline"),
    ("gitGraph", "gitGraph", "gitGraph"),
    ("stateDiagram", "state", "stateDiagram"),
    ("journey", "journey", "journey"),
    ("quadrantChart", "quadrantChart", "quadrantChart"),
    ("sankey", "sankey", "sankey"),
    ("packet", "packet", "packet"),
    ("xychart", "xychart", "xychart"),
    ("block", "block", "block"),
    ("eventmodeling", "eventmodeling", "eventmodeling"),
    ("treeView-beta", "treeView", "treeView"),
    ("radar-beta", "radar", "radar"),
    ("ishikawa", "ishikawa", "ishikawa"),
    ("treemap", "treemap", "treemap"),
    ("railroad-beta", "railroad", "railroad"),
    ("railroad-ebnf-beta", "railroad", "railroadEbnf"),
    ("railroad-abnf-beta", "railroad", "railroadAbnf"),
    ("railroad-peg-beta", "railroad", "railroadPeg"),
    ("venn-beta", "venn", "venn"),
    ("wardley-beta", "wardley", "wardley"),
    ("cynefin-beta", "cynefin", "cynefin"),
    ("usecase-beta", "usecase", "usecase"),
];
