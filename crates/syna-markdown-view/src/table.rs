//! One virtual row for the whole grid. Reuse Grid's slots for hit testing
//! before the visible subtree has been mounted or laid out.
use {
    super::*,
    syna_edit::Movement,
    syna_layout::{LayoutAlgorithm, Measurement},
    syna_markdown::Alignment,
};

pub(super) enum Shape {
    Text(Shaped),
    Table(TableLayout),
}

struct Cell {
    range: Range<usize>,
    spans: Vec<StyledRange>,
    layout: Flex,
    slot: Rect,
    origin: [f32; 2],
    text: Shaped,
}

impl Cell {
    fn local(&self, caret: Caret) -> Caret {
        Caret {
            byte: caret.byte.clamp(self.range.start, self.range.end) - self.range.start,
            ..caret
        }
    }

    fn hit(&self, x: f32, y: f32) -> Caret {
        let mut hit = self.text.hit(x - self.origin[0], y - self.origin[1]);
        hit.byte += self.range.start;
        hit
    }

    fn translate(&self, mut rect: Rect) -> Rect {
        rect.x += self.origin[0];
        rect.y += self.origin[1];
        rect
    }
}

pub(super) struct TableLayout {
    grid: Grid,
    cells: Vec<Cell>,
    height: f32,
}

impl TableLayout {
    pub fn new(ui: &mut Ui, block: &Block, width: f32, size: f32) -> Self {
        let Kind::Table { alignments, cells } = &block.kind else {
            unreachable!()
        };
        let columns = alignments.len();
        let mut grid = Grid::new(
            vec![Track::Fraction(1.); columns],
            vec![Track::Auto; cells.len().div_ceil(columns)],
        );
        let placements: Vec<_> = (0..cells.len())
            .map(|index| GridPlacement::cell(index / columns, index % columns))
            .collect();
        let styles = styles(block);
        let mut measured = Vec::with_capacity(cells.len());
        let cell_width = width / columns as f32;
        let inset = 10_f32.min(cell_width * 0.1);
        for (index, cell) in cells.iter().enumerate() {
            let range = cell.display.clone();
            let spans: Vec<_> = styles
                .iter()
                .filter(|span| range.contains(&span.range.start))
                .map(|span| StyledRange {
                    range: span.range.start - range.start..span.range.end - range.start,
                    style: span.style,
                })
                .collect();
            let text = ui
                .layout
                .shape_styled(
                    &block.text[range.clone()],
                    size,
                    (cell_width - 2. * inset).max(1.),
                    &spans,
                )
                .unwrap();
            let vertical = if index < columns { 12. } else { 7. };
            let layout = Flex {
                align: match alignments[index % columns] {
                    Alignment::Left => Align::Stretch,
                    Alignment::Center => Align::Center,
                    Alignment::Right => Align::End,
                },
                padding: Insets {
                    left: inset,
                    right: inset,
                    top: vertical,
                    bottom: vertical,
                },
                ..Default::default()
            };
            measured.push(Cell {
                range,
                spans,
                layout,
                text,
                slot: Rect::default(),
                origin: [0.; 2],
            });
        }
        let (measurement, slots) = grid.arrange(
            Constraints::loose(Size {
                width,
                height: f32::INFINITY,
            }),
            &placements,
            &mut |index, _| {
                let cell = &measured[index];
                Measurement {
                    size: cell.layout.padding.outer(cell.text.paragraph.size),
                    baseline: None,
                }
            },
        );
        for (cell, slot) in measured.iter_mut().zip(slots) {
            let (_, labels) = cell.layout.arrange(
                Constraints::tight(slot.size),
                &[FlexItem::default()],
                &mut |_, _| Measurement {
                    size: cell.text.paragraph.size,
                    baseline: None,
                },
            );
            cell.origin = [slot.x + labels[0].x, slot.y + labels[0].y];
            cell.slot = slot;
        }
        // Use the same heights when the ECS driver arranges the mounted grid.
        for (track, row) in grid.rows.iter_mut().zip(measured.chunks(columns)) {
            *track = Track::Fixed(row[0].slot.size.height);
        }
        Self {
            grid,
            cells: measured,
            height: measurement.size.height,
        }
    }

    fn index(&self, byte: usize) -> usize {
        self.cells
            .partition_point(|cell| cell.range.end < byte)
            .min(self.cells.len() - 1)
    }

    pub fn update(
        &self,
        ui: &mut Ui,
        row: Entity,
        block: &Block,
        view: &MarkdownView,
        key: u64,
        marks: Decorations,
    ) {
        let style = view.style;
        let selected_row = view.row_selection.selected(key);
        let mut grid = self.grid.clone();
        let (layout, size, ..) = style.block(&block.kind, view.viewport.width);
        grid.padding = layout.padding;
        let columns = grid.columns.len();
        ui.world
            .set(row, LayoutStyle::CONTAINER, grid.into())
            .unwrap();
        let mounted: Vec<_> = ui.world.children(row).collect();
        for (index, cell) in self.cells.iter().enumerate() {
            let header = index < columns;
            let (container, label) = if let Some(&container) = mounted.get(index) {
                (container, ui.world.children(container).next().unwrap())
            } else {
                let container = Container(row).child(ui, cell.layout);
                ui.world
                    .set(
                        container.0,
                        Attached::<GridPlacement>::VALUE,
                        GridPlacement::cell(index / columns, index % columns),
                    )
                    .unwrap();
                let label = container.label(ui, &block.text[cell.range.clone()]).0;
                if !cell.spans.is_empty() {
                    ui.world
                        .set(label, TextStyle::SPANS, cell.spans.clone())
                        .unwrap();
                }
                (container.0, label)
            };
            ui.world
                .set(container, LayoutStyle::CONTAINER, cell.layout.into())
                .unwrap();
            fill(
                ui,
                container,
                if selected_row == Some(index / columns) {
                    style.colors.selection
                } else if header {
                    style.colors.code_surface
                } else {
                    style.colors.subtle
                },
            );
            ui.world.set_style(label, TextStyle::SIZE, size).unwrap();
            ui.world
                .set_style(
                    label,
                    TextStyle::COLOR,
                    if header {
                        style.colors.code_text
                    } else {
                        style.colors.text
                    },
                )
                .unwrap();
            let mut local = Decorations::default();
            for &(mut rect, color) in &marks.marks {
                if rect.x >= cell.slot.x
                    && rect.x < cell.slot.x + cell.slot.size.width
                    && rect.y >= cell.slot.y
                    && rect.y < cell.slot.y + cell.slot.size.height
                {
                    rect.x -= cell.origin[0];
                    rect.y -= cell.origin[1];
                    local.marks.push((rect, color));
                }
            }
            decorate(ui, label, local);
        }
    }
}

impl Shape {
    pub fn height(&self) -> f32 {
        match self {
            Self::Text(text) => text.paragraph.size.height,
            Self::Table(table) => table.height,
        }
    }

    pub fn caret(&self, focus: Caret) -> Rect {
        match self {
            Self::Text(text) => text.caret(focus),
            Self::Table(table) => {
                let cell = &table.cells[table.index(focus.byte)];
                cell.translate(cell.text.caret(cell.local(focus)))
            }
        }
    }

    pub fn hit(&self, x: f32, y: f32) -> Caret {
        match self {
            Self::Text(text) => text.hit(x, y),
            Self::Table(table) => {
                let columns = table.grid.columns.len();
                let row = table
                    .cells
                    .chunks(columns)
                    .position(|row| y < row[0].slot.y + row[0].slot.size.height)
                    .unwrap_or(table.grid.rows.len() - 1);
                let column = ((x / table.cells[0].slot.size.width) as usize).min(columns - 1);
                table.cells[row * columns + column].hit(x, y)
            }
        }
    }

    pub fn selection(&self, anchor: Caret, focus: Caret) -> Vec<Rect> {
        match self {
            Self::Text(text) => text.selection(anchor, focus),
            Self::Table(table) => {
                let mut rects = Vec::new();
                for cell in &table.cells {
                    let (start, end) = (cell.local(anchor), cell.local(focus));
                    if start.byte != end.byte {
                        rects.extend(
                            cell.text
                                .selection(start, end)
                                .into_iter()
                                .map(|rect| cell.translate(rect)),
                        );
                    }
                }
                rects
            }
        }
    }

    pub fn navigate(&self, anchor: Caret, focus: Caret, movement: Movement, extend: bool) -> Caret {
        let table = match self {
            Self::Text(text) => return text.navigate(anchor, focus, movement, extend),
            Self::Table(table) => table,
        };
        let index = table.index(focus.byte);
        let cell = &table.cells[index];
        let mut result =
            cell.text
                .navigate(cell.local(anchor), cell.local(focus), movement, extend);
        result.byte += cell.range.start;
        // At a paragraph edge Parley can move to the start/end of the
        // same line. Vertical motion should instead continue in this column.
        let vertical = matches!(movement, Movement::Up | Movement::Down);
        if vertical && self.caret(result).y != self.caret(focus).y
            || !vertical && result.byte != focus.byte
        {
            return result;
        }
        let columns = table.grid.columns.len();
        let next = match movement {
            Movement::Left | Movement::WordLeft => index.checked_sub(1),
            Movement::Right | Movement::WordRight => Some(index + 1),
            Movement::Up => index.checked_sub(columns),
            Movement::Down => Some(index + columns),
            _ => None,
        };
        if let Some(target) = next.and_then(|index| table.cells.get(index)) {
            return match movement {
                Movement::Up => {
                    target.hit(self.caret(focus).x, target.slot.y + target.slot.size.height)
                }
                Movement::Down => target.hit(self.caret(focus).x, target.slot.y),
                Movement::Left | Movement::WordLeft => Caret::at(target.range.end),
                _ => Caret::at(target.range.start),
            };
        }
        result
    }
}
