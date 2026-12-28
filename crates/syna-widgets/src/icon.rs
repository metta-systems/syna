use {
    super::*,
    alloc::{boxed::Box, string::String},
    core_maths::CoreFloat,
    syna_core::Bitmap,
};

const SIDE: f32 = 18.;

type Resolver = dyn FnMut(&str, u16, u32) -> Option<Bitmap>;

#[derive(Default)]
pub(super) struct Icons {
    resolve: Option<Box<Resolver>>,
    pixels: Option<u16>,
}

#[derive(Debug)]
pub(super) struct ButtonIcon {
    name: String,
    pub(super) only: bool,
}

impl Component for ButtonIcon {}

#[derive(Clone, Copy, Debug)]
pub(super) struct RenderedIcon {
    image: Entity,
    pub(super) only: bool,
}

impl Component for RenderedIcon {}

impl Ui {
    pub(super) fn icon_only(&self, owner: Entity) -> bool {
        self.world
            .get::<RenderedIcon>(owner)
            .is_some_and(|icon| icon.only)
    }

    /// Resolve symbolic names at the requested physical size and foreground RGBA.
    /// Return None to display the button's caption instead.
    pub fn set_icon_resolver(
        &mut self,
        resolve: impl FnMut(&str, u16, u32) -> Option<Bitmap> + 'static,
    ) {
        self.icons.resolve = Some(Box::new(resolve));
        self.dirty
            .extend(self.world.iter::<ButtonIcon>().map(|(owner, _)| owner));
    }

    /// Update on viewport changes. Logical button geometry stays fixed.
    pub fn set_icon_scale(&mut self, scale: f64) {
        let pixels = CoreFloat::round(scale * f64::from(SIDE)).clamp(1., 1024.) as u16;
        if self.icons.pixels != Some(pixels) {
            self.icons.pixels = Some(pixels);
            self.dirty
                .extend(self.world.iter::<ButtonIcon>().map(|(owner, _)| owner));
        }
    }

    pub(super) fn prepare_icon(&mut self, owner: Entity, content: Content, color: u32) {
        let pixels = self.icons.pixels.unwrap_or(SIDE as u16);
        let requested = self.world.get::<ButtonIcon>(owner);
        let previous = self.world.get::<RenderedIcon>(owner).copied();
        let bitmap =
            requested.and_then(|icon| self.icons.resolve.as_mut()?(&icon.name, pixels, color));
        let only = bitmap.is_some() && requested.is_some_and(|icon| icon.only);
        let hidden = previous.is_some_and(|icon| icon.only);
        let present = bitmap.is_some();
        if let Some(bitmap) = bitmap {
            let image = match previous {
                Some(icon) => icon.image,
                None => self.mount_icon(content),
            };
            self.world.set(image, PaintStyle::BITMAP, bitmap).unwrap();
            if previous.is_none() || only != hidden {
                self.world
                    .insert(owner, RenderedIcon { image, only })
                    .unwrap();
            }
        } else if let Some(icon) = previous {
            self.world.despawn(icon.image);
            self.world.remove::<RenderedIcon>(owner);
        }
        // Keep the bound label alive for semantics without reserving flex space.
        if hidden != only {
            if only {
                self.world
                    .set(content.label, LayoutStyle::OVERLAY, Rect::default())
                    .unwrap();
                self.world
                    .set(content.label, PaintStyle::OPACITY, 0.)
                    .unwrap();
            } else {
                self.world
                    .clear(content.label, LayoutStyle::OVERLAY)
                    .unwrap();
                self.world
                    .clear(content.label, PaintStyle::OPACITY)
                    .unwrap();
            }
        }
        if present != previous.is_some() || hidden != only {
            self.world
                .set(
                    content.face,
                    LayoutStyle::CONTAINER,
                    button_layout(present, only).into(),
                )
                .unwrap();
        }
    }

    fn mount_icon(&mut self, content: Content) -> Entity {
        let image = self.world.spawn();
        self.world
            .reparent(image, Some(content.face), Some(content.label))
            .unwrap();
        let size = Size {
            width: SIDE,
            height: SIDE,
        };
        self.world
            .set(
                image,
                Attached::<FlexItem>::VALUE,
                FlexItem {
                    min: size,
                    max: size,
                    ..Default::default()
                },
            )
            .unwrap();
        image
    }
}

pub(super) fn button_layout(icon: bool, only: bool) -> Flex {
    let horizontal = if only { 7. } else { 10. };
    Flex {
        axis: if icon { Axis::Row } else { Axis::Column },
        padding: Insets {
            left: horizontal,
            right: horizontal,
            top: 6.,
            bottom: 6.,
        },
        gap: if icon && !only { 6. } else { 0. },
        justify: Justify::Center,
        align: Align::Center,
    }
}

impl Button {
    /// An empty name removes the icon. The caption always supplies the accessible name.
    pub fn icon(self, ui: &mut Ui, name: &str, only: bool) {
        let previous = ui.world.get::<ButtonIcon>(self.0);
        if previous.map_or(name.is_empty(), |icon| {
            icon.name == name && icon.only == only
        }) {
            return;
        }
        if name.is_empty() {
            ui.world.remove::<ButtonIcon>(self.0);
            let content = *ui.world.get::<Content>(self.0).unwrap();
            ui.prepare_icon(self.0, content, 0);
        } else {
            ui.world
                .insert(
                    self.0,
                    ButtonIcon {
                        name: name.into(),
                        only,
                    },
                )
                .unwrap();
        }
        ui.dirty.push(self.0);
    }
}
