//! Axis-independent geometry. Only visible items need an ECS owner.
#![no_std]
extern crate alloc;

use {alloc::vec::Vec, core_maths::CoreFloat};

mod carousel;
mod heights;
mod pan_zoom;
pub use pan_zoom::PanZoom;

use core::ops::Range;
pub use {
    carousel::Carousel,
    heights::{Heights, RowExtents},
};

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Run {
    pub count: usize,
    pub lanes: usize,
    pub extent: f32,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Section {
    Items(Run),
    /// The run extent estimates the row stride until cells are measured.
    Variable(Run),
    Header {
        min: f32,
        max: f32,
    },
    Fill {
        minimum: f32,
    },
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

#[derive(Clone, Copy, Debug, PartialEq)]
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
    rows: Vec<Option<RowExtents>>,
    headers: Vec<usize>,
    fills: Vec<usize>,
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
        let anchor = self.anchor();
        self.rows.resize_with(sections.len(), || None);
        for (index, &(kind, _)) in sections.iter().enumerate() {
            if self.sections.get(index).map(|section| section.0) == Some(kind) {
                continue;
            }
            self.rows[index] = if let Section::Variable(run) = kind {
                assert!(run.lanes > 0 && run.extent.is_finite() && run.extent > 0.);
                let mut rows = RowExtents::default();
                rows.rebuild(
                    core::iter::repeat_n(f64::from(run.extent), run.count.div_ceil(run.lanes)),
                    0,
                );
                Some(rows)
            } else {
                None
            };
        }
        self.length = length.into();
        self.runs.clear();
        self.headers.clear();
        self.fills.clear();
        let mut total = 0.;
        self.edges.rebuild(
            sections
                .iter()
                .enumerate()
                .map(|(index, &(kind, padding))| {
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
                        Section::Items(run) | Section::Variable(run) => run,
                        Section::Header { min, max } => {
                            self.headers.push(index);
                            assert!(min >= 0. && min <= max);
                            single(max)
                        }
                        Section::Fill { minimum } => {
                            self.fills.push(index);
                            assert!(minimum.is_finite() && minimum >= 0.);
                            single(
                                (length - total as f32 - padding.before - padding.after)
                                    .max(minimum),
                            )
                        }
                    };
                    assert!(
                        run.lanes > 0
                            && run.extent.is_finite()
                            && (run.extent > 0. || matches!(kind, Section::Fill { .. }))
                    );
                    let count = run.count.div_ceil(run.lanes);
                    let span = self.rows[index].as_ref().map_or_else(
                        || count as f64 * f64::from(run.extent),
                        |rows| rows.prefix(count),
                    ) + f64::from(padding.before + padding.after);
                    self.runs.push(run);
                    total += span;
                    span
                }),
        );
        self.sections = sections;
        self.restore(anchor);
    }

    pub fn content_extent(&self) -> f64 {
        self.edges.prefix(self.runs.len())
    }

    // Anchor at the first exposed pixel, even when a collapsed header
    // covers several complete rows.
    fn anchor(&self) -> Option<(usize, usize, f64, f64)> {
        let mut overlap = 0.;
        for &header in &self.headers {
            let geometry = self.geometry(header, 0, 0., overlap);
            if geometry.position > overlap {
                break;
            }
            overlap += geometry.extent;
        }
        let inset = f64::from(overlap).min(self.length);
        let section = self.edges.index_at(self.offset + inset);
        let run = self.runs.get(section)?;
        let local = self.offset + inset
            - self.edges.prefix(section)
            - f64::from(self.sections[section].1.before);
        let (row, delta) = if let Some(rows) = &self.rows[section] {
            rows.anchor(local)
        } else {
            let row = if run.extent > 0. {
                CoreFloat::floor(local / f64::from(run.extent)) as usize
            } else {
                0
            };
            (row, local - row as f64 * f64::from(run.extent))
        };
        Some((section, row.saturating_mul(run.lanes), delta, inset))
    }

    fn restore(&mut self, anchor: Option<(usize, usize, f64, f64)>) {
        if let Some((section, index, local, inset)) = anchor
            && let Some(run) = self.runs.get(section)
        {
            let row = index.min(run.count) / run.lanes;
            let position = match &self.rows[section] {
                Some(rows) if index < run.count => rows.restore(row, local),
                Some(rows) => rows.prefix(run.count.div_ceil(run.lanes)) + local,
                None => row as f64 * f64::from(run.extent) + local,
            };
            self.offset =
                self.edges.prefix(section) + f64::from(self.sections[section].1.before) + position
                    - inset;
        }
        self.scroll(0.);
    }

    /// Correct a row stride (including gap) while keeping the leading item fixed.
    pub fn set_row_extent(
        &mut self,
        section: usize,
        row: usize,
        extent: f32,
        revision: u64,
    ) -> bool {
        let anchor = self.anchor();
        let delta = self.rows[section]
            .as_mut()
            .expect("variable section")
            .correct(row, extent, revision);
        if delta == 0. {
            return false;
        }
        self.edges.add(section, delta);
        for &next in &self.fills {
            if next <= section {
                continue;
            }
            if let (Section::Fill { minimum }, padding) = self.sections[next] {
                let extent = (self.length as f32
                    - self.edges.prefix(next) as f32
                    - padding.before
                    - padding.after)
                    .max(minimum);
                self.edges
                    .add(next, f64::from(extent) - f64::from(self.runs[next].extent));
                self.runs[next].extent = extent;
            }
        }
        self.restore(anchor);
        true
    }

    /// Resolve whole visible rows, including partial final grids. The callback
    /// returns cell content extent without the gap. Advance revision (nonzero)
    /// on model or measurement changes. Unmounted widgets can return None.
    pub fn measure_visible(
        &mut self,
        cross: f32,
        gap: f32,
        revision: u64,
        mut measure: impl FnMut(usize, usize, f32) -> Option<f32>,
    ) -> bool {
        assert!(revision > 0 && cross >= 0. && cross.is_finite() && gap >= 0. && gap.is_finite());
        let mut changed = false;
        loop {
            let mut corrected = false;
            let mut overlap = 0.;
            for section in 0..self.runs.len() {
                if matches!(self.sections[section].0, Section::Header { .. }) {
                    let header = self.geometry(section, 0, cross, overlap);
                    if header.position <= overlap {
                        overlap += header.extent;
                    }
                }
                if self.rows[section].is_none() {
                    continue;
                }
                let run = self.runs[section];
                let padding = self.sections[section].1;
                let width = (((cross - padding.start - padding.end).max(0.) + gap)
                    / run.lanes as f32
                    - gap)
                    .max(0.);
                let visible = self.visible_after(section, overlap);
                for first in visible.step_by(run.lanes) {
                    // Earlier corrections can push the rest of the estimate
                    // outside the window before we reach those cells.
                    if corrected && f64::from(self.position(section, first)) >= self.length {
                        break;
                    }
                    let row = first / run.lanes;
                    if self.rows[section].as_ref().unwrap().measured(row, revision) {
                        continue;
                    }
                    let mut cells = first..first.saturating_add(run.lanes).min(run.count);
                    let height = cells.try_fold(0_f32, |height, index| {
                        let value = measure(section, index, width)?;
                        assert!(value.is_finite() && value >= 0.);
                        Some(value.max(height))
                    });
                    if let Some(height) = height {
                        let stride = height + gap;
                        corrected |= self.set_row_extent(
                            section,
                            row,
                            if stride > 0. { stride } else { 1. },
                            revision,
                        );
                    }
                }
            }
            if !corrected {
                return changed;
            }
            changed = true;
        }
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
                if matches!(kind, Section::Items(_) | Section::Variable(_)) {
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
        if let Some(rows) = &self.rows[section] {
            let range = rows.visible(top + f64::from(overlap), top + self.length);
            return index(range.start as f64)..index(range.end as f64);
        }
        index(CoreFloat::floor(
            (top + f64::from(overlap)) / f64::from(run.extent),
        ))..index(CoreFloat::ceil((top + self.length) / f64::from(run.extent)))
    }

    pub fn position(&self, section: usize, index: usize) -> f32 {
        let run = self.runs[section];
        (self.edges.prefix(section)
            + f64::from(self.sections[section].1.before)
            + self.rows[section].as_ref().map_or_else(
                || (index / run.lanes) as f64 * f64::from(run.extent),
                |rows| rows.prefix(index / run.lanes),
            )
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
            Section::Variable(run) => (
                start,
                self.rows[section]
                    .as_ref()
                    .unwrap()
                    .extent(index / run.lanes) as f32,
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
