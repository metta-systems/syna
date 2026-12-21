//! A series of uniform runs. Index sections, not individual tiles.
use {super::Heights, core::ops::Range};

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Run {
    pub count: usize,
    pub lanes: usize,
    pub extent: f32,
}

impl Run {
    fn rows(self) -> usize {
        self.count.div_ceil(self.lanes)
    }
}

#[derive(Default)]
pub struct Viewport {
    edges: Heights,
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
        self.offset = (previous + delta).clamp(
            0.,
            (self.edges.prefix(self.runs.len()) - self.length).max(0.),
        );
        previous != self.offset
    }

    /// Keep the leading tile and its local offset when lane counts change.
    pub fn arrange(&mut self, length: f32, runs: Vec<Run>) {
        assert!(length.is_finite() && length >= 0.);
        self.length = length.into();
        if self.runs != runs {
            let section = self.edges.index_at(self.offset);
            let anchor = self.runs.get(section).map(|run| {
                let local = self.offset - self.edges.prefix(section);
                (
                    (local / run.extent as f64).floor() as usize * run.lanes,
                    local % run.extent as f64,
                )
            });
            for run in &runs {
                assert!(run.lanes > 0 && run.extent.is_finite() && run.extent > 0.)
            }
            self.edges
                .rebuild(runs.iter().map(|run| run.rows() as f64 * run.extent as f64));
            self.runs = runs;
            if let Some((index, local)) = anchor
                && let Some(run) = self.runs.get(section)
            {
                self.offset = self.edges.prefix(section)
                    + (index / run.lanes) as f64 * run.extent as f64
                    + local;
            }
        }
        self.scroll(0.);
    }

    pub fn visible(&self, section: usize) -> Range<usize> {
        let run = self.runs[section];
        let top = self.offset - self.edges.prefix(section);
        let index = |row: f64| (row as usize).saturating_mul(run.lanes).min(run.count);
        index((top / run.extent as f64).floor())
            ..index(((top + self.length) / run.extent as f64).ceil())
    }

    pub fn position(&self, section: usize, index: usize) -> f32 {
        let run = self.runs[section];
        (self.edges.prefix(section) + (index / run.lanes) as f64 * run.extent as f64 - self.offset)
            as f32
    }
}

#[test]
fn resizing_reflows_only_the_visible_range_and_anchors_the_leading_tile() {
    let mut viewport = Viewport::default();
    for count in [1000, 10000, 100000] {
        let sections = |lanes| {
            vec![
                Run {
                    count: 1,
                    lanes: 1,
                    extent: 120.,
                },
                Run {
                    count,
                    lanes,
                    extent: 50.,
                },
            ]
        };
        viewport.arrange(150., sections(3));
        viewport.scroll(327. - viewport.offset());
        assert_eq!(viewport.visible(1), 12..24);
        viewport.arrange(150., sections(2));
        assert_eq!(viewport.visible(1), 12..20);
        assert_eq!(viewport.position(1, 12), -7.);
    }
}
