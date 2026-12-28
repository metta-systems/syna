use {
    super::{Arc, Layout, Paragraph, Rect, Size},
    alloc::vec::Vec,
    parley::{Affinity, Cursor, Selection},
};

/// A UTF-8 byte position. At a wrap the same offset can end one line or start another.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Caret {
    pub byte: usize,
    pub upstream: bool,
}

impl Caret {
    pub fn at(byte: usize) -> Self {
        Self {
            byte,
            upstream: false,
        }
    }
}

impl From<Cursor> for Caret {
    fn from(cursor: Cursor) -> Self {
        Self {
            byte: cursor.index(),
            upstream: cursor.affinity() == Affinity::Upstream,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Movement {
    Left,
    Right,
    Up,
    Down,
    WordLeft,
    WordRight,
    LineStart,
    LineEnd,
}

#[derive(Clone)]
pub struct Shaped {
    pub paragraph: Arc<Paragraph>,
    pub(super) layout: Arc<Layout<()>>,
}

impl Shaped {
    /// Min-content and max-content advances using the shaped line-break opportunities.
    pub fn content_widths(&self) -> (f32, f32) {
        let widths = self.layout.calculate_content_widths();
        (widths.min, widths.max)
    }
}

fn rectangle(bounds: parley::BoundingBox) -> Rect {
    Rect {
        x: bounds.x0 as f32,
        y: bounds.y0 as f32,
        size: Size {
            width: (bounds.x1 - bounds.x0) as f32,
            height: (bounds.y1 - bounds.y0) as f32,
        },
    }
}

impl Shaped {
    fn cursor(&self, caret: Caret) -> Cursor {
        Cursor::from_byte_index(
            &self.layout,
            caret.byte,
            if caret.upstream {
                Affinity::Upstream
            } else {
                Affinity::Downstream
            },
        )
    }

    pub fn hit(&self, x: f32, y: f32) -> Caret {
        Cursor::from_point(&self.layout, x, y).into()
    }

    pub fn caret(&self, caret: Caret) -> Rect {
        rectangle(self.cursor(caret).geometry(&self.layout, 1.5))
    }

    pub fn selection(&self, anchor: Caret, focus: Caret) -> Vec<Rect> {
        Selection::new(self.cursor(anchor), self.cursor(focus))
            .geometry(&self.layout)
            .into_iter()
            .map(|(bounds, _)| rectangle(bounds))
            .collect()
    }

    pub fn navigate(&self, anchor: Caret, focus: Caret, movement: Movement, extend: bool) -> Caret {
        let selection = Selection::new(self.cursor(anchor), self.cursor(focus));
        let layout = &self.layout;
        match movement {
            Movement::Left => selection.previous_visual(layout, extend),
            Movement::Right => selection.next_visual(layout, extend),
            Movement::Up => selection.previous_line(layout, extend),
            Movement::Down => selection.next_line(layout, extend),
            Movement::WordLeft => selection.previous_visual_word(layout, extend),
            Movement::WordRight => selection.next_visual_word(layout, extend),
            Movement::LineStart => selection.line_start(layout, extend),
            Movement::LineEnd => selection.line_end(layout, extend),
        }
        .focus()
        .into()
    }
}
