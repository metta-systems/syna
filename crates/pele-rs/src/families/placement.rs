use {
    super::*,
    crate::{drawing::*, metrics::width},
};

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct FrameBox {
    pub left: f64,
    pub top: f64,
    pub width: f64,
    pub height: f64,
}

impl FrameBox {
    pub(super) fn center(self) -> Point {
        [self.left + self.width / 2., self.top + self.height / 2.]
    }

    pub(super) fn bounds(self) -> [f64; 4] {
        [self.left, self.top, self.width, self.height]
    }

    pub(super) fn port(self, side: char) -> Point {
        let [x, y] = self.center();
        match side {
            'L' => [self.left, y],
            'R' => [self.left + self.width, y],
            'T' => [x, self.top],
            _ => [x, self.top + self.height],
        }
    }
}

pub(super) fn text_width(lines: &[String]) -> f64 {
    lines.iter().map(|line| width(line, 14.)).fold(0., f64::max)
}

// Children have been measured before their parent. Distribute a spanning
// child's deficit over its tracks without multiplying nested group widths.
pub(super) fn grid(
    frames: &mut [FrameBox],
    items: &[(usize, usize)],
    columns: usize,
    gap: f64,
    padding: f64,
    heading: f64,
) -> FrameBox {
    let columns = columns.max(1);
    let mut tracks = vec![0_f64; columns];
    let mut heights = vec![0_f64];
    let mut row = 0;
    let mut column = 0;
    let mut slots = Vec::new();
    for &(index, span) in items {
        let span = span.min(columns);
        if column + span > columns {
            row += 1;
            heights.push(0.);
            column = 0;
        }
        let occupied = &mut tracks[column..column + span];
        let deficit =
            (frames[index].width - occupied.iter().sum::<f64>() - gap * (span - 1) as f64).max(0.);
        for track in occupied {
            *track += deficit / span as f64;
        }
        heights[row] = heights[row].max(frames[index].height);
        slots.push((index, row, column, span));
        column += span;
    }
    let offsets = |sizes: &[f64], start: f64| {
        let mut positions = vec![start];
        for size in sizes {
            positions.push(positions.last().unwrap() + size + gap);
        }
        positions
    };
    let horizontal = offsets(&tracks, padding);
    let vertical = offsets(&heights, padding + heading);
    for (index, row, column, span) in slots {
        frames[index] = FrameBox {
            left: horizontal[column],
            top: vertical[row],
            width: horizontal[column + span] - horizontal[column] - gap,
            height: heights[row],
        };
    }
    FrameBox {
        width: horizontal[columns] - gap + padding,
        height: vertical[heights.len()] - gap + padding,
        ..Default::default()
    }
}

pub(super) fn position(
    drawing: &mut Drawing,
    frames: &mut [FrameBox],
    parents: impl Iterator<Item = Option<usize>>,
    size: FrameBox,
) {
    for (index, parent) in parents.enumerate() {
        let origin = parent.map_or(
            FrameBox {
                left: 20.,
                top: 20.,
                ..Default::default()
            },
            |parent| frames[parent],
        );
        frames[index].left += origin.left;
        frames[index].top += origin.top;
    }
    drawing.bounds(size.width + 40., size.height + 40.);
}

pub(super) fn connect(
    drawing: &mut Drawing,
    source: FrameBox,
    target: FrameBox,
    heads: [bool; 2],
    text: &str,
    inks: [Ink; 2],
    offset: Point,
) {
    let [start_x, start_y] = source.center();
    let [end_x, end_y] = target.center();
    let (from, to) = if (end_x - start_x).abs() > (end_y - start_y).abs() {
        if end_x > start_x {
            ('R', 'L')
        } else {
            ('L', 'R')
        }
    } else if end_y > start_y {
        ('B', 'T')
    } else {
        ('T', 'B')
    };
    let start = source.port(from);
    let end = target.port(to);
    if heads[0] {
        arrow(drawing, end, start, inks[0]);
    }
    if heads[1] {
        arrow(drawing, start, end, inks[0]);
    }
    if heads == [false, false] {
        drawing.line("pele-edge", [start, end], inks[0]);
    }
    let lines = wrap(text, 21);
    for (index, line) in lines.iter().enumerate() {
        let center = (start[0] + end[0]) * 0.5 + offset[0];
        let baseline = (start[1] + end[1]) * 0.5
            + offset[1]
            + (index as f64 - lines.len() as f64 / 2.) * 15.
            + 11.;
        let extent = width(line, 12.) + 6.;
        drawing.rect(
            "pele-edge-bg",
            [center - extent / 2., baseline - 12., extent, 15.],
            2.,
            BG,
        );
        drawing.text("pele-edge-label", center, baseline, line, 12., inks[1]);
    }
}
