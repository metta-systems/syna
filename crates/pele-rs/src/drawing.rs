//! Backend-neutral drawing commands in logical pixels, in painter's order.
use crate::{
    Diagram, Metadata, Model,
    metrics::{bold_width, width},
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Ink {
    pub variable: &'static str,
    pub rgba: u32,
}

impl Ink {
    const fn new(variable: &'static str, rgb: u32) -> Self {
        Self {
            variable,
            rgba: (rgb << 8) | 255,
        }
    }
}

pub const FG: Ink = Ink::new("--pele-fg", 0x1f1f1f);
pub const BG: Ink = Ink::new("--pele-bg", 0xffffff);
pub const LINE: Ink = Ink::new("--pele-line", 0x1f1f1f);
pub const BORDER: Ink = Ink::new("--pele-border", 0x8a8a8a);
pub const SURFACE: Ink = Ink::new("--pele-surface", 0xf3f3f3);
pub const MUTED: Ink = Ink::new("--pele-muted", 0x6e6e6e);

pub fn series(index: usize) -> Ink {
    const COLORS: [Ink; 8] = [
        Ink::new("--pele-series-1", 0x4c78a8),
        Ink::new("--pele-series-2", 0xf58518),
        Ink::new("--pele-series-3", 0x54a24b),
        Ink::new("--pele-series-4", 0xe45756),
        Ink::new("--pele-series-5", 0x72b7b2),
        Ink::new("--pele-series-6", 0xeeca3b),
        Ink::new("--pele-series-7", 0xb279a2),
        Ink::new("--pele-series-8", 0x9d755d),
    ];
    COLORS[index % 8]
}

#[derive(Clone, Debug, PartialEq)]
pub enum Geometry {
    Rect {
        width: f64,
        height: f64,
        radius: f64,
    },
    Circle {
        radius: f64,
    },
    /// Angles increase clockwise from twelve o'clock.
    Sector {
        outer: f64,
        inner: f64,
        start: f64,
        end: f64,
    },
    Path {
        points: Vec<[f64; 2]>,
        closed: bool,
    },
    /// Origin is the center of the text baseline.
    Text {
        value: String,
        size: f64,
        bold: bool,
    },
}

#[derive(Clone, Debug, PartialEq)]
pub struct Element {
    pub class: String,
    pub id: String,
    pub x: f64,
    pub y: f64,
    pub geometry: Geometry,
    pub fill: Option<Ink>,
    pub stroke: Option<Ink>,
    pub stroke_width: f64,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Drawing {
    pub family: &'static str,
    pub metadata: Metadata,
    pub width: u32,
    pub height: u32,
    pub elements: Vec<Element>,
}

impl Drawing {
    pub(crate) fn new(family: &'static str) -> Self {
        Self {
            family,
            metadata: Metadata::default(),
            width: 0,
            height: 0,
            elements: Vec::new(),
        }
    }

    pub(crate) fn add(
        &mut self,
        class: &str,
        x: f64,
        y: f64,
        geometry: Geometry,
        fill: Option<Ink>,
        stroke: Option<Ink>,
    ) -> &mut Element {
        self.elements.push(Element {
            class: class.into(),
            id: String::new(),
            x,
            y,
            geometry,
            fill,
            stroke,
            stroke_width: 1.,
        });
        self.elements.last_mut().unwrap()
    }

    pub(crate) fn rect(
        &mut self,
        class: &str,
        [x, y, width, height]: [f64; 4],
        radius: f64,
        fill: Ink,
    ) -> &mut Element {
        self.add(
            class,
            x,
            y,
            Geometry::Rect {
                width,
                height,
                radius,
            },
            Some(fill),
            None,
        )
    }

    pub(crate) fn line(&mut self, class: &str, points: impl Into<Vec<[f64; 2]>>, stroke: Ink) {
        self.add(
            class,
            0.,
            0.,
            Geometry::Path {
                points: points.into(),
                closed: false,
            },
            None,
            Some(stroke),
        );
    }

    pub(crate) fn text(
        &mut self,
        class: &str,
        x: f64,
        y: f64,
        value: impl Into<String>,
        size: f64,
        ink: Ink,
    ) -> &mut Element {
        self.add(
            class,
            x,
            y,
            Geometry::Text {
                value: value.into(),
                size,
                bold: class == "pele-title",
            },
            Some(ink),
            None,
        )
    }

    pub(crate) fn bounds(&mut self, width: f64, height: f64) {
        self.width = width.ceil() as u32;
        self.height = height.ceil() as u32;
    }
}

impl Model {
    pub fn drawing(&self) -> Drawing {
        let mut drawing = match &self.diagram {
            Diagram::Info => {
                let mut drawing = Drawing::new("info");
                let version = "Pele v1.13.0";
                let advance = width(version, 16.);
                drawing.text("pele-version", advance / 2., 18., version, 16., MUTED);
                drawing.bounds(advance, 24.);
                drawing
            }
            Diagram::Pie {
                sections,
                show_data,
            } => self.pie(sections, *show_data),
            other => crate::families::draw(other),
        };
        drawing.metadata = self.metadata.clone();
        let title = &self.metadata.title;
        let title_height = if title.is_empty() {
            0.
        } else if drawing.family == "info" {
            32.
        } else {
            40.
        };
        let total_width = (f64::from(drawing.width).max(bold_width(title, 16.)) + 16.).ceil();
        for element in &mut drawing.elements {
            element.x += (total_width - f64::from(drawing.width)) / 2.;
            element.y += 8. + title_height;
        }
        if !title.is_empty() {
            drawing.text("pele-title", total_width / 2., 26., title, 16., FG);
            drawing.elements.rotate_right(1);
        }
        drawing.bounds(total_width, f64::from(drawing.height) + title_height + 16.);
        drawing
    }
}
