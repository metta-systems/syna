//! Native Rust port of Pele. Initial renderers cover all 33 Pele 1.13 families.
//!
//! ```
//! let chart = pele_rs::render("pie showData\n\"Cats\" : 2\n\"Dogs\" : 3")?;
//! assert!(chart.svg.contains("Cats [2]"));
//! # Ok::<(), pele_rs::Error>(())
//! ```

mod detect;
pub mod drawing;
mod families;
mod pie;
pub use families::*;
mod metrics;
mod parse;
mod svg;

use core::fmt;
pub use detect::Detected;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ErrorKind {
    UnsupportedDiagram,
    Syntax,
    Semantic,
    Limit,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Error {
    pub kind: ErrorKind,
    /// One-based source line, including front matter.
    pub line: usize,
    pub message: &'static str,
}

impl fmt::Display for Error {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(formatter, "line {}: {}", self.line, self.message)
    }
}

impl core::error::Error for Error {}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Metadata {
    pub title: String,
    pub acc_title: String,
    pub acc_descr: String,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Section {
    pub label: String,
    pub value: f64,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Diagram {
    Radar(Radar),
    Treemap(Treemap),
    Quadrant(Quadrant),
    XyChart(XyChart),
    Venn(Venn),
    Cynefin(Cynefin),
    EventModeling(EventModeling),
    GitGraph(GitGraph),
    Sankey(Sankey),
    Wardley(Wardley),
    Gantt(Gantt),
    Sequence(Sequence),
    Railroad(Railroad),
    Architecture(Architecture),
    Block(Block),
    Flowchart(LayeredGraph),
    Swimlane(LayeredGraph),
    Requirement(LayeredGraph),
    Er(LayeredGraph),
    State(LayeredGraph),
    Class(LayeredGraph),
    UseCase(LayeredGraph),
    AgentFlow(LayeredGraph),
    C4(C4),
    Packet(Packet),
    Kanban(Vec<Column>),
    Journey(Vec<Task>),
    Timeline {
        vertical: bool,
        periods: Vec<Period>,
    },
    TreeView(Vec<Node>),
    Mindmap(Vec<Node>),
    Ishikawa(Vec<Node>),
    Info,
    Pie {
        show_data: bool,
        sections: Vec<Section>,
    },
}

#[derive(Debug, Clone, PartialEq)]
pub struct Model {
    pub metadata: Metadata,
    pub diagram: Diagram,
    options: parse::PieOptions,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Rendered {
    pub svg: String,
    pub width: u32,
    pub height: u32,
}

pub fn detect_diagram(source: &str) -> Option<Detected> {
    detect::detect(&parse::prepare(source).body)
}

pub fn detect_type(source: &str) -> Option<&'static str> {
    detect_diagram(source).map(|detected| detected.diagram_type)
}

/// Whether this family has a renderer. Use parse to check syntax.
pub fn supports(source: &str) -> bool {
    detect_type(source)
        .is_some_and(|family| matches!(family, "pie" | "info") || families::supports(family))
}

pub use parse::parse;

pub fn render(source: &str) -> Result<Rendered, Error> {
    Ok(parse(source)?.render())
}
