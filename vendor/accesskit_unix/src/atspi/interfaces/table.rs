// AT-SPI mapping for explicitly indexed, read-only AccessKit tables.
use accesskit_atspi_common::{FullNodeId, PlatformNode, TableCell};
use zbus::{fdo, interface, names::OwnedUniqueName};

use crate::atspi::{ObjectId, OwnedObjectAddress};

pub(crate) struct TableInterface {
    bus_name: OwnedUniqueName,
    node: PlatformNode,
}

impl TableInterface {
    pub fn new(bus_name: OwnedUniqueName, node: PlatformNode) -> Self {
        Self { bus_name, node }
    }

    fn map_error(&self) -> impl '_ + FnOnce(accesskit_atspi_common::Error) -> fdo::Error {
        |error| crate::util::map_error_from_node(&self.node, error)
    }

    fn address(&self, node: FullNodeId) -> OwnedObjectAddress {
        ObjectId::Node {
            adapter: self.node.adapter_id(),
            node,
        }
        .to_address(&self.bus_name)
    }

    fn dimensions(&self) -> fdo::Result<(i32, i32)> {
        self.node.table_dimensions().map_err(self.map_error())
    }

    fn at(&self, row: i32, column: i32) -> fdo::Result<Option<TableCell>> {
        self.node
            .table_cell_at(row, column)
            .map_err(self.map_error())
    }

    fn coordinates(&self, index: i32) -> fdo::Result<(i32, i32)> {
        let (height, width) = self.dimensions()?;
        if index < 0 || width == 0 || index / width >= height {
            return Ok((-1, -1));
        }
        Ok((index / width, index % width))
    }

    fn header(&self, by_column: bool, index: i32) -> fdo::Result<(OwnedObjectAddress, String)> {
        let headers = self
            .node
            .table_headers(by_column, Some(index))
            .map_err(self.map_error())?;
        Ok(match headers.into_iter().next() {
            Some((id, name)) => (self.address(id), name),
            None => (OwnedObjectAddress::null(), String::new()),
        })
    }
}

#[interface(name = "org.a11y.atspi.Table")]
impl TableInterface {
    #[zbus(property)]
    fn n_rows(&self) -> fdo::Result<i32> {
        Ok(self.dimensions()?.0)
    }
    #[zbus(property)]
    fn n_columns(&self) -> fdo::Result<i32> {
        Ok(self.dimensions()?.1)
    }
    #[zbus(property)]
    fn caption(&self) -> OwnedObjectAddress {
        OwnedObjectAddress::null()
    }
    #[zbus(property)]
    fn summary(&self) -> OwnedObjectAddress {
        OwnedObjectAddress::null()
    }

    fn get_accessible_at(&self, row: i32, column: i32) -> fdo::Result<(OwnedObjectAddress,)> {
        Ok((self
            .at(row, column)?
            .map_or_else(OwnedObjectAddress::null, |c| self.address(c.id)),))
    }

    fn get_index_at(&self, row: i32, column: i32) -> fdo::Result<i32> {
        let (height, width) = self.dimensions()?;
        if !(0..height).contains(&row) || !(0..width).contains(&column) {
            return Ok(-1);
        }
        Ok(row
            .checked_mul(width)
            .and_then(|i| i.checked_add(column))
            .unwrap_or(-1))
    }

    fn get_row_at_index(&self, index: i32) -> fdo::Result<i32> {
        Ok(self.coordinates(index)?.0)
    }
    fn get_column_at_index(&self, index: i32) -> fdo::Result<i32> {
        Ok(self.coordinates(index)?.1)
    }

    fn get_row_column_extents_at_index(
        &self,
        index: i32,
    ) -> fdo::Result<(bool, i32, i32, i32, i32, bool)> {
        let (row, column) = self.coordinates(index)?;
        Ok(match self.at(row, column)? {
            Some(c) => (true, c.row, c.column, c.rows, c.columns, c.selected),
            None => (false, -1, -1, 0, 0, false),
        })
    }

    fn get_row_extent_at(&self, row: i32, column: i32) -> fdo::Result<i32> {
        Ok(self.at(row, column)?.map_or(0, |c| c.rows))
    }

    fn get_column_extent_at(&self, row: i32, column: i32) -> fdo::Result<i32> {
        Ok(self.at(row, column)?.map_or(0, |c| c.columns))
    }

    fn get_row_header(&self, row: i32) -> fdo::Result<(OwnedObjectAddress,)> {
        Ok((self.header(false, row)?.0,))
    }
    fn get_column_header(&self, column: i32) -> fdo::Result<(OwnedObjectAddress,)> {
        Ok((self.header(true, column)?.0,))
    }
    fn get_row_description(&self, row: i32) -> fdo::Result<String> {
        Ok(self.header(false, row)?.1)
    }
    fn get_column_description(&self, column: i32) -> fdo::Result<String> {
        Ok(self.header(true, column)?.1)
    }

    #[zbus(property)]
    fn n_selected_rows(&self) -> fdo::Result<i32> {
        Ok(self.get_selected_rows()?.len() as i32)
    }
    #[zbus(property)]
    fn n_selected_columns(&self) -> i32 {
        0
    }
    fn get_selected_rows(&self) -> fdo::Result<Vec<i32>> {
        self.node.selected_table_rows().map_err(self.map_error())
    }
    fn get_selected_columns(&self) -> Vec<i32> {
        Vec::new()
    }
    fn is_selected(&self, row: i32, column: i32) -> fdo::Result<bool> {
        Ok(self.at(row, column)?.is_some_and(|c| c.selected))
    }
    fn is_row_selected(&self, row: i32) -> fdo::Result<bool> {
        Ok(self.get_selected_rows()?.contains(&row))
    }
    fn is_column_selected(&self, _column: i32) -> bool {
        false
    }
    fn add_column_selection(&self, _column: i32) -> bool {
        false
    }
    fn add_row_selection(&self, _row: i32) -> bool {
        false
    }
    fn remove_column_selection(&self, _column: i32) -> bool {
        false
    }
    fn remove_row_selection(&self, _row: i32) -> bool {
        false
    }
}

pub(crate) struct TableCellInterface(TableInterface);

impl TableCellInterface {
    pub fn new(bus_name: OwnedUniqueName, node: PlatformNode) -> Self {
        Self(TableInterface::new(bus_name, node))
    }

    fn cell(&self) -> fdo::Result<TableCell> {
        self.0.node.table_cell().map_err(self.0.map_error())
    }

    fn headers(&self, by_column: bool) -> fdo::Result<Vec<OwnedObjectAddress>> {
        Ok(self
            .0
            .node
            .table_headers(by_column, None)
            .map_err(self.0.map_error())?
            .into_iter()
            .map(|(id, _)| self.0.address(id))
            .collect())
    }
}

#[interface(name = "org.a11y.atspi.TableCell")]
impl TableCellInterface {
    #[zbus(property)]
    fn position(&self) -> fdo::Result<(i32, i32)> {
        let c = self.cell()?;
        Ok((c.row, c.column))
    }
    #[zbus(property)]
    fn table(&self) -> fdo::Result<OwnedObjectAddress> {
        Ok(self.0.address(self.cell()?.table))
    }
    #[zbus(property)]
    fn row_span(&self) -> fdo::Result<i32> {
        Ok(self.cell()?.rows)
    }
    #[zbus(property)]
    fn column_span(&self) -> fdo::Result<i32> {
        Ok(self.cell()?.columns)
    }
    // libatspi expects four integers, despite the extra boolean in atspi-common 0.13 XML.
    fn get_row_column_span(&self) -> fdo::Result<(i32, i32, i32, i32)> {
        let c = self.cell()?;
        Ok((c.row, c.column, c.rows, c.columns))
    }
    fn get_column_header_cells(&self) -> fdo::Result<Vec<OwnedObjectAddress>> {
        self.headers(true)
    }
    fn get_row_header_cells(&self) -> fdo::Result<Vec<OwnedObjectAddress>> {
        self.headers(false)
    }
}
