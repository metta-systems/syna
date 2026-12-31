//! Single-row selection for a set of keyed tables sharing keyboard focus.

/// Row selection is independent of the accessibility cursor inside a cell.
/// Clear it when leaving the table or replacing its data.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct RowSelection(Option<(u64, usize)>);

impl RowSelection {
    pub fn selected(self, table: u64) -> Option<usize> {
        self.0.filter(|&(key, _)| key == table).map(|(_, row)| row)
    }

    /// Enter at the near edge, preserving selection when returning from a cell.
    pub fn enter(&mut self, table: u64, rows: usize, reverse: bool) {
        if rows == 0 {
            self.0 = None;
        } else if self.selected(table).is_none_or(|row| row >= rows) {
            self.0 = Some((table, if reverse { rows - 1 } else { 0 }));
        }
    }

    /// Return None at an edge so the enclosing document can take over.
    pub fn step(&mut self, table: u64, rows: usize, forward: bool) -> Option<usize> {
        let current = self.selected(table)?;
        let next = current.checked_add_signed(if forward { 1 } else { -1 })?;
        if next >= rows {
            return None;
        }
        self.0 = Some((table, next));
        Some(next)
    }
}
