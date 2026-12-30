//! Fenwick tree. Each one-based slot stores the sum of its lowest set bit's
//! worth of rows, ending at that slot. Logical row indices are zero-based.
use alloc::vec::Vec;

#[derive(Default)]
pub struct Heights(Vec<f64>);

impl Heights {
    pub fn rebuild(&mut self, values: impl Iterator<Item = f64>) {
        self.0.clear();
        self.0.push(0.);
        self.0.extend(values);
        self.build();
    }

    fn build(&mut self) {
        for index in 1..self.0.len() {
            let parent = index + index.isolate_lowest_one();
            if parent < self.0.len() {
                self.0[parent] += self.0[index];
            }
        }
    }

    pub fn remove(&mut self, row: usize) {
        // Reverse the linear build in place to recover individual heights.
        for index in (1..self.0.len()).rev() {
            let parent = index + index.isolate_lowest_one();
            if parent < self.0.len() {
                self.0[parent] -= self.0[index];
            }
        }
        self.0.remove(row + 1);
        self.build();
    }

    pub fn prefix(&self, mut end: usize) -> f64 {
        let mut sum = 0.;
        while end != 0 {
            sum += self.0[end];
            end &= end - 1;
        }
        sum
    }

    pub fn add(&mut self, index: usize, delta: f64) {
        let mut slot = index + 1;
        while slot < self.0.len() {
            self.0[slot] += delta;
            slot += slot.isolate_lowest_one();
        }
    }

    /// Number of complete rows at or above the given vertical coordinate.
    pub fn index_at(&self, mut y: f64) -> usize {
        let mut index = 0;
        let mut step = self.0.len().next_power_of_two() >> 1;
        while step > 0 {
            let next = index + step;
            if next < self.0.len() && self.0[next] <= y {
                y -= self.0[next];
                index = next;
            }
            step >>= 1;
        }
        index
    }
}

#[test]
fn corrections_match_linear_prefixes_and_boundary_hits() {
    let mut heights = Heights::default();
    for count in 0..70 {
        let mut rows: Vec<_> = (0..count).map(|index| (index % 7 + 1) as f64).collect();
        heights.rebuild(rows.iter().copied());
        for index in (0..count).step_by(3) {
            rows[index] += 0.5;
            heights.add(index, 0.5);
        }
        let mut top = 0.;
        for (index, height) in rows.iter().enumerate() {
            assert_eq!(heights.prefix(index), top);
            assert_eq!(heights.index_at(top), index);
            top += height;
            assert_eq!(heights.index_at(top.next_down()), index);
        }
        assert_eq!(heights.index_at(top), count);
        while !rows.is_empty() {
            let middle = rows.len() / 2;
            heights.remove(middle);
            rows.remove(middle);
            assert_eq!(heights.prefix(rows.len()), rows.iter().sum::<f64>());
        }
    }
}

/// Indexed row extents. A new measurement revision invalidates rows without
/// discarding their previous estimates or walking the collection.
#[derive(Default)]
pub struct RowExtents {
    edges: Heights,
    measured: Vec<u64>,
}

impl RowExtents {
    pub fn rebuild(&mut self, values: impl Iterator<Item = f64>, revision: u64) {
        self.edges.rebuild(values);
        self.measured.clear();
        self.measured.resize(self.edges.0.len() - 1, revision);
    }

    pub fn remove(&mut self, index: usize) {
        self.edges.remove(index);
        self.measured.remove(index);
    }

    pub fn measured(&self, index: usize, revision: u64) -> bool {
        self.measured[index] == revision
    }

    pub fn prefix(&self, end: usize) -> f64 {
        self.edges.prefix(end)
    }
    pub fn index_at(&self, offset: f64) -> usize {
        self.edges.index_at(offset)
    }
    pub fn extent(&self, index: usize) -> f64 {
        self.prefix(index + 1) - self.prefix(index)
    }

    pub fn correct(&mut self, index: usize, extent: f32, revision: u64) -> f64 {
        assert!(extent.is_finite() && extent > 0.);
        self.measured[index] = revision;
        let delta = f64::from(extent) - self.extent(index);
        if delta != 0. {
            self.edges.add(index, delta);
        }
        delta
    }

    pub fn anchor(&self, offset: f64) -> (usize, f64) {
        let index = self.index_at(offset);
        (index, offset - self.prefix(index))
    }

    pub fn restore(&self, index: usize, local: f64) -> f64 {
        (self.prefix(index) + local).min(self.prefix(index + 1).next_down())
    }

    pub fn visible(&self, top: f64, bottom: f64) -> core::ops::Range<usize> {
        if bottom <= top || bottom <= 0. {
            return 0..0;
        }
        self.index_at(top)..(self.index_at(bottom.next_down()) + 1).min(self.measured.len())
    }
}
