//! Axis-independent geometry. Only visible items need an ECS owner.
#![no_std]
extern crate alloc;

use {alloc::vec::Vec, core_maths::CoreFloat};

mod carousel;
mod heights;
mod pan_zoom;
pub use pan_zoom::PanZoom;

use core::ops::Range;
pub use {carousel::Carousel, heights::Heights};

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Run {
    pub count: usize,
    pub lanes: usize,
    pub extent: f32,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Section {
    Items(Run),
    Header { min: f32, max: f32 },
    Fill { minimum: f32 },
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Padding {
    pub before: f32,
    pub after: f32,
    pub start: f32,
    pub end: f32,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Constraints {
    pub offset: f32,
    pub remaining: f32,
    pub cross: f32,
    pub overlap: f32,
}

#[derive(Clone, Copy, Debug)]
pub struct Geometry {
    pub position: f32,
    pub extent: f32,
    pub constraints: Constraints,
}

#[derive(Default)]
pub struct Viewport {
    edges: Heights,
    sections: Vec<(Section, Padding)>,
    runs: Vec<Run>,
    offset: f64,
    length: f64,
}

impl Viewport {
    pub fn offset(&self) -> f64 {
        self.offset
    }

    pub fn scroll(&mut self, delta: f64) -> bool {
        if !delta.is_finite() {
            return false;
        }
        let previous = self.offset;
        self.offset = (self.offset + delta).clamp(
            0.,
            (self.edges.prefix(self.runs.len()) - self.length).max(0.),
        );
        previous != self.offset
    }

    pub fn arrange(&mut self, length: f32, runs: Vec<Run>) {
        self.layout(
            length,
            runs.into_iter()
                .map(|run| (Section::Items(run), Padding::default()))
                .collect(),
        );
    }

    /// Keep a leading item's local offset across lane changes. A header consumes
    /// its expanded extent once, then obscures the leading edge of later runs.
    pub fn layout(&mut self, length: f32, sections: Vec<(Section, Padding)>) {
        assert!(length.is_finite() && length >= 0.);
        if self.length == f64::from(length) && self.sections == sections {
            return;
        }
        let section = self.edges.index_at(self.offset);
        let anchor = self.runs.get(section).map(|run| {
            let local = self.offset
                - self.edges.prefix(section)
                - f64::from(self.sections[section].1.before);
            let row = if run.extent > 0. {
                CoreFloat::floor(local / f64::from(run.extent)) as usize
            } else {
                0
            };
            (row * run.lanes, local - row as f64 * f64::from(run.extent))
        });
        self.length = length.into();
        self.runs.clear();
        let mut total = 0.;
        self.edges.rebuild(sections.iter().map(|&(kind, padding)| {
            assert!(
                [padding.before, padding.after, padding.start, padding.end]
                    .into_iter()
                    .all(|value| value.is_finite() && value >= 0.)
            );
            let single = |extent| Run {
                count: 1,
                lanes: 1,
                extent,
            };
            let run = match kind {
                Section::Items(run) => run,
                Section::Header { min, max } => {
                    assert!(min >= 0. && min <= max);
                    single(max)
                }
                Section::Fill { minimum } => {
                    assert!(minimum.is_finite() && minimum >= 0.);
                    single((length - total as f32 - padding.before - padding.after).max(minimum))
                }
            };
            assert!(
                run.lanes > 0
                    && run.extent.is_finite()
                    && (run.extent > 0. || matches!(kind, Section::Fill { .. }))
            );
            let span = run.count.div_ceil(run.lanes) as f64 * f64::from(run.extent)
                + f64::from(padding.before + padding.after);
            self.runs.push(run);
            total += span;
            span
        }));
        self.sections = sections;
        if let Some((index, local)) = anchor
            && let Some(run) = self.runs.get(section)
        {
            self.offset = self.edges.prefix(section)
                + f64::from(self.sections[section].1.before)
                + (index / run.lanes) as f64 * f64::from(run.extent)
                + local;
        }
        self.scroll(0.);
    }

    /// Visit only mounted slots in section order. The caller maps main and
    /// cross coordinates to its chosen axis. Clip the leading overlap.
    pub fn visit(
        &self,
        cross: f32,
        gap: f32,
        mut place: impl FnMut(usize, usize, Geometry, f32, f32),
    ) {
        assert!(cross.is_finite() && cross >= 0. && gap.is_finite() && gap >= 0.);
        let mut overlap = 0.;
        for (section, &(kind, padding)) in self.sections.iter().enumerate() {
            let lanes = self.runs[section].lanes;
            for index in self.visible_after(section, overlap) {
                let mut geometry = self.geometry(section, index, cross, overlap);
                let breadth = (geometry.constraints.cross + gap) / lanes as f32;
                let side = padding.start + (index % lanes) as f32 * breadth;
                if matches!(kind, Section::Items(_)) {
                    geometry.extent = (geometry.extent - gap).max(0.);
                }
                if matches!(kind, Section::Header { .. }) && geometry.position <= overlap {
                    overlap = geometry.position + geometry.extent;
                }
                place(section, index, geometry, side, (breadth - gap).max(0.));
            }
        }
    }

    pub fn run(&self, section: usize) -> Run {
        self.runs[section]
    }

    pub fn visible(&self, section: usize) -> Range<usize> {
        self.visible_after(section, 0.)
    }

    pub fn visible_after(&self, section: usize, overlap: f32) -> Range<usize> {
        let run = self.runs[section];
        if run.extent == 0. || f64::from(overlap) >= self.length {
            return 0..0;
        }
        let top =
            self.offset - self.edges.prefix(section) - f64::from(self.sections[section].1.before);
        if matches!(self.sections[section].0, Section::Header { .. }) {
            return 0..usize::from(top + self.length > 0.);
        }
        let index = |row: f64| (row as usize).saturating_mul(run.lanes).min(run.count);
        index(CoreFloat::floor(
            (top + f64::from(overlap)) / f64::from(run.extent),
        ))..index(CoreFloat::ceil((top + self.length) / f64::from(run.extent)))
    }

    pub fn position(&self, section: usize, index: usize) -> f32 {
        let run = self.runs[section];
        (self.edges.prefix(section)
            + f64::from(self.sections[section].1.before)
            + (index / run.lanes) as f64 * f64::from(run.extent)
            - self.offset) as f32
    }

    pub fn geometry(&self, section: usize, index: usize, cross: f32, overlap: f32) -> Geometry {
        let start = self.position(section, index);
        let (kind, padding) = self.sections[section];
        let (position, extent) = match kind {
            Section::Header { min, max } => (
                start.max(overlap),
                (max + (start - overlap).min(0.)).max(min),
            ),
            _ => (start, self.runs[section].extent),
        };
        Geometry {
            position,
            extent,
            constraints: Constraints {
                offset: (overlap - start).max(0.),
                remaining: (self.length as f32 - position.max(overlap)).max(0.),
                cross: (cross - padding.start - padding.end).max(0.),
                overlap,
            },
        }
    }
}

#[cfg(test)]
mod tests;
