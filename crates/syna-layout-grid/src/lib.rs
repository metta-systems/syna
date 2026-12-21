//! Explicit zero-based grid cells. Size columns before measuring wrapped row heights.
use {
    core::ops::Range,
    syna_layout::{Constraints, Insets, LayoutAlgorithm, Measurement, Placement, Rect, Size},
};

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Track {
    Fixed(f32),
    Auto,
    Fraction(f32),
}

#[derive(Clone, Debug, PartialEq)]
pub struct Grid {
    pub columns: Vec<Track>,
    pub rows: Vec<Track>,
    pub gap: f32,
    pub padding: Insets,
}

impl Grid {
    pub fn new(columns: impl Into<Vec<Track>>, rows: impl Into<Vec<Track>>) -> Self {
        Self {
            columns: columns.into(),
            rows: rows.into(),
            gap: 0.,
            padding: Insets::default(),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct GridPlacement {
    pub row: usize,
    pub column: usize,
    pub row_span: usize,
    pub column_span: usize,
}

impl Default for GridPlacement {
    fn default() -> Self {
        Self::cell(0, 0)
    }
}

impl GridPlacement {
    pub const fn cell(row: usize, column: usize) -> Self {
        Self {
            row,
            column,
            row_span: 1,
            column_span: 1,
        }
    }
}

impl Placement for GridPlacement {
    fn valid(&self) -> bool {
        self.row_span > 0 && self.column_span > 0
    }
}

struct Tracks {
    edges: Vec<f32>,
    gap: f32,
}

impl Tracks {
    fn interval(&self, range: Range<usize>) -> (f32, f32) {
        if range.is_empty() {
            return (0., 0.);
        }
        let start = self.edges[range.start];
        (start, (self.edges[range.end] - self.gap - start).max(0.))
    }

    fn total(&self) -> f32 {
        self.edges.last().unwrap() - self.gap
    }
}

fn span(start: usize, length: usize, count: usize) -> Range<usize> {
    start.min(count)..start.saturating_add(length).min(count)
}

fn tracks(
    spec: &[Track],
    gap: f32,
    limit: f32,
    ranges: &[Range<usize>],
    mut measure: impl FnMut(usize) -> f32,
) -> Tracks {
    let mut sizes: Vec<f32> = spec
        .iter()
        .map(|track| {
            if let Track::Fixed(length) = track {
                *length
            } else {
                0.
            }
        })
        .collect();
    let flexible = |track: &Track| {
        matches!(track, Track::Auto) || (limit.is_infinite() && matches!(track, Track::Fraction(_)))
    };
    // Resolve short spans first so longer spans only contribute unmet demand.
    let mut ordered: Vec<_> = ranges
        .iter()
        .enumerate()
        .filter(|(_, range)| spec[(*range).clone()].iter().any(flexible))
        .collect();
    ordered.sort_by_key(|(_, range)| range.len());
    for (index, range) in ordered {
        let current = sizes[range.clone()].iter().sum::<f32>() + gap * (range.len() - 1) as f32;
        let count = range.clone().filter(|&cell| flexible(&spec[cell])).count();
        let delta = (measure(index) - current).max(0.) / count as f32;
        for cell in range.clone().filter(|&cell| flexible(&spec[cell])) {
            sizes[cell] += delta;
        }
    }
    if limit.is_finite() {
        let space =
            (limit - gap * spec.len().saturating_sub(1) as f32 - sizes.iter().sum::<f32>()).max(0.);
        let weight = spec
            .iter()
            .map(|track| {
                if let Track::Fraction(value) = track {
                    *value
                } else {
                    0.
                }
            })
            .sum::<f32>();
        for (size, track) in sizes.iter_mut().zip(spec) {
            if let Track::Fraction(value) = track {
                *size = space * (*value / weight);
            }
        }
    }
    let mut edges = vec![0.];
    for size in sizes {
        edges.push(edges.last().unwrap() + size + gap);
    }
    Tracks { edges, gap }
}

impl LayoutAlgorithm for Grid {
    const LOGICAL_HORIZONTAL: bool = true;
    type Item = GridPlacement;

    fn padding(&self) -> Insets {
        self.padding
    }

    fn valid(&self) -> bool {
        self.padding.valid()
            && self.gap.is_finite()
            && self.gap >= 0.
            && !self.columns.is_empty()
            && !self.rows.is_empty()
            && self
                .columns
                .iter()
                .chain(&self.rows)
                .all(|track| match track {
                    Track::Auto => true,
                    Track::Fixed(value) => value.is_finite() && *value >= 0.,
                    Track::Fraction(value) => value.is_finite() && *value > 0.,
                })
    }

    fn arrange(
        &self,
        constraints: Constraints,
        items: &[Self::Item],
        measure: &mut dyn FnMut(usize, Constraints) -> Measurement,
    ) -> (Measurement, Vec<Rect>) {
        let inner = constraints.deflate(self.padding).max();
        let mut horizontal = Vec::with_capacity(items.len());
        let mut vertical = Vec::with_capacity(items.len());
        for item in items {
            let columns = span(item.column, item.column_span, self.columns.len());
            let rows = span(item.row, item.row_span, self.rows.len());
            if columns.is_empty() || rows.is_empty() {
                horizontal.push(0..0);
                vertical.push(0..0);
            } else {
                horizontal.push(columns);
                vertical.push(rows);
            }
        }
        // Fractional rows are already determined when no auto row needs a
        // wrapped child height. Resolve them once before querying auto columns.
        let known_rows =
            (inner.height.is_finite() && !self.rows.contains(&Track::Auto)).then(|| {
                tracks(
                    &self.rows,
                    self.gap,
                    inner.height,
                    &vertical,
                    |_| unreachable!(),
                )
            });
        let columns = tracks(&self.columns, self.gap, inner.width, &horizontal, |index| {
            // A fixed row span can constrain aspect-dependent column demand.
            let rows = &self.rows[vertical[index].clone()];
            let height = known_rows
                .as_ref()
                .map(|tracks| tracks.interval(vertical[index].clone()).1)
                .or_else(|| {
                    rows.iter().try_fold(
                        self.gap * rows.len().saturating_sub(1) as f32,
                        |total, row| match row {
                            Track::Fixed(length) => Some(total + length),
                            _ => None,
                        },
                    )
                });
            measure(index, Constraints::default().tighten(None, height))
                .size
                .width
        });
        let rows = known_rows.unwrap_or_else(|| {
            tracks(&self.rows, self.gap, inner.height, &vertical, |index| {
                measure(
                    index,
                    Constraints::default()
                        .tighten(Some(columns.interval(horizontal[index].clone()).1), None),
                )
                .size
                .height
            })
        });
        let slots = horizontal
            .into_iter()
            .zip(vertical)
            .map(|(column, row)| {
                let (x, width) = columns.interval(column);
                let (y, height) = rows.interval(row);
                Rect {
                    x: x + self.padding.left,
                    y: y + self.padding.top,
                    size: Size { width, height },
                }
            })
            .collect();
        (
            Measurement {
                size: constraints.constrain(self.padding.outer(Size {
                    width: columns.total(),
                    height: rows.total(),
                })),
                baseline: None,
            },
            slots,
        )
    }
}

impl syna_contracts::ComponentContract for Grid {
    fn describe() -> syna_contracts::Descriptor {
        syna_contracts::Descriptor::new("grid")
            .children()
            .property("columns", syna_contracts::Kind::Tracks, true)
            .property("rows", syna_contracts::Kind::Tracks, true)
            .optional("gap", 0f32)
            .range("gap", 0.0..=100000.)
            .attached::<f32>("grid.column")
            .attached::<f32>("grid.row")
            .attached::<f32>("grid.row_span")
            .attached::<f32>("grid.column_span")
    }
}
