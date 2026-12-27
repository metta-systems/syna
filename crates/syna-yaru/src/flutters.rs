use {
    crate::Icons,
    syna_flutters::{BuildContext, StatelessWidget, Widget, column},
    syna_layout::Insets,
};

pub struct YaruCard<W>(pub W);

impl<W: Clone + Into<Widget> + 'static> StatelessWidget for YaruCard<W> {
    fn build(&self, _: &BuildContext) -> Widget {
        Widget::from(column![self.0.clone()].padding(Insets::all(18.))).background(0xffffffff)
    }
}

use {
    syna_flutters::{EventContext, Expanded, Image, Text, row},
    syna_layout::{Align, Size},
    syna_paint::{Brush, Layer, Rect, Shape},
};

pub fn panel(child: impl Into<Widget>, size: Size, fill: Brush, border: u32) -> Widget {
    let shape = Shape::Rounded {
        rect: Rect::new(
            0.6,
            0.6,
            (size.width as f64 - 0.6).max(1.),
            (size.height as f64 - 0.6).max(1.),
        ),
        radius: 7.,
    };
    child.into().painted([
        Layer::Fill {
            shape: shape.clone(),
            brush: fill,
        },
        Layer::Stroke {
            shape,
            brush: Brush::Solid(border),
            width: 1.,
        },
    ])
}

pub fn navigation_tile(
    icons: &Icons,
    icon: &str,
    label: String,
    active: bool,
    compact: bool,
    action: impl Fn(&mut EventContext) + 'static,
) -> Widget {
    let bitmap = icons.get(icon);
    let caption = label.clone();
    let tile = Widget::from(syna_flutters::LayoutBuilder::new(move |_, bounds| {
        let mut tile = row![Image::bitmap(bitmap.clone()).sized(16., 16.)]
            .align(Align::Center)
            .gap(16.)
            .padding(Insets {
                left: if compact { 12. } else { 16. },
                right: 10.,
                top: 14.,
                bottom: 14.,
            });
        if !compact {
            tile = tile.child(Expanded::new(Text::new(&caption).size(15.)))
        }
        if active {
            panel(tile, bounds.max(), Brush::Solid(0xe9e9e9ff), 0)
        } else {
            Widget::from(tile)
        }
    }));
    tile.on_tap(label, action).fixed(44.)
}

pub fn action(
    label: String,
    primary: bool,
    callback: impl Fn(&mut EventContext) + 'static,
) -> Widget {
    let text = Text::new(&label)
        .size(14.)
        .color(if primary { 0xffffffff } else { 0x393939ff });
    let width = label.chars().count() as f32 * 7.7 + 30.;
    let surface =
        row![Expanded::new(column![]), text, Expanded::new(column![])].align(Align::Center);
    panel(
        surface,
        Size { width, height: 36. },
        Brush::Solid(if primary { 0x147e22ff } else { 0xffffffff }),
        if primary { 0x147e22ff } else { 0xccccccff },
    )
    .on_tap(label, callback)
    .sized(width, 36.)
}
