//! Logical axes and measured runs shared by native layout algorithms.
use syna_layout::{Constraints, Measurement, Rect, Size};

#[derive(Default, Clone, Copy, Debug, PartialEq, Eq)]
pub enum Axis {
    Row,
    #[default]
    Column,
}

#[derive(Default, Clone, Copy, Debug, PartialEq, Eq)]
pub enum Justify {
    #[default]
    Start,
    Center,
    End,
}

impl Axis {
    pub fn main(self, size: Size) -> f32 {
        match self {
            Self::Row => size.width,
            Self::Column => size.height,
        }
    }

    pub fn cross(self, size: Size) -> f32 {
        match self {
            Self::Column => size.width,
            Self::Row => size.height,
        }
    }

    pub fn size(self, main: f32, cross: f32) -> Size {
        match self {
            Self::Row => Size {
                width: main,
                height: cross,
            },
            Self::Column => Size {
                width: cross,
                height: main,
            },
        }
    }
}

impl Justify {
    pub fn offset(self, spare: f32) -> f32 {
        match self {
            Self::Start => 0.,
            Self::Center => spare / 2.,
            Self::End => spare,
        }
    }
}

/// Measure each child once under loose bounds, allowing it to wrap its own content.
pub fn measure_children(
    constraints: Constraints,
    count: usize,
    measure: &mut dyn FnMut(usize, Constraints) -> Measurement,
) -> Vec<Rect> {
    let bounds = constraints.loosen();
    (0..count)
        .map(|index| Rect {
            size: bounds.constrain(measure(index, bounds).size),
            ..Default::default()
        })
        .collect()
}

#[derive(Default)]
pub struct Run {
    pub length: f32,
    pub breadth: f32,
    pub count: usize,
}

impl Run {
    pub fn push(&mut self, axis: Axis, gap: f32, size: Size) {
        if self.count > 0 {
            self.length += gap;
        }
        self.length += axis.main(size);
        self.breadth = self.breadth.max(axis.cross(size));
        self.count += 1;
    }

    /// The ECS layout driver mirrors logical x coordinates for RTL.
    pub fn place(&self, slots: &mut [Rect], axis: Axis, gap: f32, origin: Size, align: Justify) {
        let mut cursor = axis.main(origin);
        for slot in slots {
            let offset = align.offset((self.breadth - axis.cross(slot.size)).max(0.));
            let point = axis.size(cursor, axis.cross(origin) + offset);
            slot.x = point.width;
            slot.y = point.height;
            cursor += axis.main(slot.size) + gap;
        }
    }
}
