// Syna's read-only Markdown tables have explicit zero-based coordinates.
// Resolve IDs under the consumer tree lock, never retaining rows after an update.
use super::{Error, FullNodeId, NodeRef, NodeWrapper, PlatformNode, Result, Role, filter};

pub(super) fn dimensions(table: NodeRef<'_>) -> Option<(i32, i32)> {
    if table.role() != Role::Table || !table.data().is_read_only() {
        return None;
    }
    Some((
        table.data().row_count()?.try_into().ok()?,
        table.data().column_count()?.try_into().ok()?,
    ))
}

pub struct TableCell {
    pub id: FullNodeId,
    pub table: FullNodeId,
    pub row: i32,
    pub column: i32,
    pub rows: i32,
    pub columns: i32,
    pub selected: bool,
}

pub(super) fn cell(node: NodeRef<'_>) -> Option<TableCell> {
    if !matches!(
        node.role(),
        Role::Cell | Role::ColumnHeader | Role::RowHeader
    ) {
        return None;
    }
    let row = node.filtered_parent(&filter)?;
    if row.role() != Role::Row {
        return None;
    }
    let table = row.filtered_parent(&filter)?;
    let (height, width) = dimensions(table)?;
    let data = node.data();
    let result = TableCell {
        id: node.id(),
        table: table.id(),
        row: data.row_index()?.try_into().ok()?,
        column: data.column_index()?.try_into().ok()?,
        rows: data.row_span().unwrap_or(1).try_into().ok()?,
        columns: data.column_span().unwrap_or(1).try_into().ok()?,
        selected: node.is_selected().or(row.is_selected()).unwrap_or(false),
    };
    (result.rows > 0
        && result.columns > 0
        && result.row.checked_add(result.rows)? <= height
        && result.column.checked_add(result.columns)? <= width)
        .then_some(result)
}

fn cells(table: NodeRef<'_>) -> impl Iterator<Item = NodeRef<'_>> {
    table
        .filtered_children(filter)
        .filter(|row| row.role() == Role::Row)
        .flat_map(|row| row.filtered_children(filter))
}

impl PlatformNode {
    pub fn table_dimensions(&self) -> Result<(i32, i32)> {
        self.resolve(|n| dimensions(n).ok_or(Error::UnsupportedInterface))
    }

    pub fn table_cell(&self) -> Result<TableCell> {
        self.resolve(|n| cell(n).ok_or(Error::UnsupportedInterface))
    }

    pub fn table_cell_at(&self, row: i32, column: i32) -> Result<Option<TableCell>> {
        self.resolve(|table| {
            let (height, width) = dimensions(table).ok_or(Error::UnsupportedInterface)?;
            if !(0..height).contains(&row) || !(0..width).contains(&column) {
                return Ok(None);
            }
            Ok(cells(table).filter_map(cell).find(|c| {
                (c.row..c.row + c.rows).contains(&row)
                    && (c.column..c.column + c.columns).contains(&column)
            }))
        })
    }

    pub fn selected_table_rows(&self) -> Result<Vec<i32>> {
        self.resolve(|table| {
            let (height, _) = dimensions(table).ok_or(Error::UnsupportedInterface)?;
            Ok(table
                .filtered_children(filter)
                .filter(|row| row.role() == Role::Row && row.is_selected() == Some(true))
                .filter_map(|row| i32::try_from(row.data().row_index()?).ok())
                .filter(|index| *index < height)
                .collect())
        })
    }

    // Table queries pass an index. A TableCell query uses its own position.
    pub fn table_headers(
        &self,
        by_column: bool,
        index: Option<i32>,
    ) -> Result<Vec<(FullNodeId, String)>> {
        self.resolve(|node| {
            let (table, index) = match index {
                Some(index) => (node, index),
                None => {
                    let c = cell(node).ok_or(Error::UnsupportedInterface)?;
                    let table = node
                        .filtered_parent(&filter)
                        .and_then(|row| row.filtered_parent(&filter))
                        .ok_or(Error::UnsupportedInterface)?;
                    (table, if by_column { c.column } else { c.row })
                }
            };
            dimensions(table).ok_or(Error::UnsupportedInterface)?;
            let role = if by_column {
                Role::ColumnHeader
            } else {
                Role::RowHeader
            };
            Ok(cells(table)
                .filter(|h| h.role() == role && h.id() != node.id())
                .filter_map(|h| {
                    let c = cell(h)?;
                    let (start, span) = if by_column {
                        (c.column, c.columns)
                    } else {
                        (c.row, c.rows)
                    };
                    if !(start..start + span).contains(&index) {
                        return None;
                    }
                    let name = NodeWrapper(&h)
                        .name()
                        .or_else(|| {
                            h.filtered_children(filter)
                                .find_map(|child| NodeWrapper(&child).name())
                        })
                        .unwrap_or_default();
                    Some((h.id(), name))
                })
                .collect())
        })
    }
}
