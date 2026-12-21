//! Ubuntu controls used by Flutter-style screens.
use {
    syna::{Colors, Insets, World},
    syna_flutters::{BuildContext, StatelessWidget, Widget, column},
};

mod resources;

pub use resources::*;

pub const LIGHT: Colors = Colors {
    surface: 0xf7f7f7ff,
    panel: 0xffffffff,
    text: 0x262626ff,
    control: 0xb83c0aff,
    hover: 0xca450eff,
    pressed: 0x963208ff,
    focus: 0xe95420ff,
    accent: 0xe95420ff,
    ..Colors::LIGHT
};

pub fn light(world: &mut World) {
    LIGHT.apply(world).unwrap();
}

pub struct YaruCard<W>(pub W);

impl<W: Clone + Into<Widget> + 'static> StatelessWidget for YaruCard<W> {
    fn build(&self, _: &BuildContext) -> Widget {
        Widget::from(column![self.0.clone()].padding(Insets::all(18.))).background(0xffffffff)
    }
}

use {
    syna::{
        Align, Size,
        paint::{Brush, Layer, Rect, Shape},
    },
    syna_flutters::{EventContext, Expanded, Image, Text, row},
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
    let mut tile = row![Image::bitmap(icons.get(icon)).sized(20., 20.)]
        .align(Align::Center)
        .gap(16.)
        .padding(Insets::all(12.));
    if !compact {
        tile = tile.child(Expanded::new(Text::new(&label).size(15.)))
    }
    Widget::from(tile)
        .background(if active { 0xe7e7e7ff } else { 0x00000000 })
        .on_tap(label, action)
        .fixed(44.)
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
