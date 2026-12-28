//! Selection and range controls composed with ordinary Syna buttons.
use {
    crate::{Attached, Button, Container, FlexItem, Theme, Ui},
    alloc::{string::String, vec::Vec},
    core_maths::CoreFloat,
    syna_core::{Background, Bitmap, ImageSource, PaintStyle, Size},
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Selection {
    CheckBox,
    Radio,
    Tab,
    Chip,
}

impl Selection {
    pub fn caption(self, label: &str, selected: bool) -> String {
        let marker = match (self, selected) {
            (Self::CheckBox, true) => "☑ ",
            (Self::CheckBox, false) => "☐ ",
            (Self::Radio, true) => "● ",
            (Self::Radio, false) => "○ ",
            (_, true) => "✓ ",
            (_, false) => "",
        };
        alloc::format!("{marker}{label}")
    }

    pub fn button(self, ui: &mut Ui, parent: Container, label: &str, selected: bool) -> Button {
        parent.button(ui, self.caption(label, selected))
    }

    pub fn toggle(self, selected: &mut Vec<String>, option: &str) {
        if self == Self::Radio {
            selected.clear();
        }
        if selected.iter().any(|entry| entry == option) {
            selected.retain(|entry| entry != option);
        } else {
            selected.push(option.into());
        }
    }
}

/// A bounded range shared by pointer dragging and stepped keyboard controls.
#[derive(Clone, Copy, Debug)]
pub struct Slider {
    min: f64,
    max: f64,
    steps: Option<u32>,
}

impl Slider {
    pub fn new(min: f64, max: f64, steps: Option<u32>) -> Option<Self> {
        (min < max && (max - min).is_finite() && steps != Some(0)).then_some(Self {
            min,
            max,
            steps,
        })
    }

    pub fn fraction(self, value: f64) -> f64 {
        ((value - self.min) / (self.max - self.min)).clamp(0., 1.)
    }

    pub fn at(self, fraction: f64) -> f64 {
        let fraction = fraction.clamp(0., 1.);
        let snapped = self.steps.map_or(fraction, |steps| {
            CoreFloat::round(fraction * f64::from(steps)) / f64::from(steps)
        });
        self.min + (self.max - self.min) * snapped
    }

    pub fn step(self, value: f64, forward: bool) -> f64 {
        let delta = 1. / f64::from(self.steps.unwrap_or(100));
        self.at(self.fraction(value) + if forward { delta } else { -delta })
    }

    pub fn track(self, value: f64) -> String {
        let index = CoreFloat::round(self.fraction(value) * 16.) as usize;
        alloc::format!("{}●{}", "━".repeat(index), "─".repeat(16 - index))
    }
}

/// Shared fallback for hosts without an icon theme.
pub fn icon_text(name: &str) -> String {
    match name {
        "add" => "＋",
        "check" => "✓",
        "close" => "×",
        "star" => "★",
        "favorite" => "♥",
        "arrowBack" => "←",
        "arrowForward" => "→",
        "mail" => "✉",
        "search" => "⌕",
        other => other,
    }
    .into()
}

impl Container {
    pub fn card(self, ui: &mut Ui) {
        ui.world
            .bind(self.0, PaintStyle::BACKGROUND, move |context| {
                Ok(Background {
                    bounds: None,
                    color: context.property(self.0, Theme::TINT)?,
                })
            })
            .unwrap();
    }

    pub fn divider(self, ui: &mut Ui, vertical: bool) {
        ui.world
            .bind(self.0, PaintStyle::BACKGROUND, move |context| {
                Ok(Background {
                    bounds: None,
                    color: context.property(self.0, Theme::ACCENT)?,
                })
            })
            .unwrap();
        let size = if vertical {
            Size {
                width: 1.,
                height: 24.,
            }
        } else {
            Size {
                width: 24.,
                height: 1.,
            }
        };
        ui.world
            .set(
                self.0,
                Attached::<FlexItem>::VALUE,
                FlexItem {
                    min: size,
                    ..Default::default()
                },
            )
            .unwrap();
    }

    pub fn image(self, ui: &mut Ui, image: Option<&Bitmap>) {
        self.image_source(ui, image.cloned().map(Into::into));
    }

    pub fn image_source(self, ui: &mut Ui, source: Option<ImageSource>) {
        if let Some(source) = source {
            let size = source.size();
            ui.world.set(self.0, PaintStyle::IMAGE, source).unwrap();
            ui.world
                .set(
                    self.0,
                    Attached::<FlexItem>::VALUE,
                    FlexItem {
                        min: size,
                        ..Default::default()
                    },
                )
                .unwrap();
        } else {
            ui.world.clear(self.0, PaintStyle::IMAGE).unwrap();
            ui.world.clear(self.0, Attached::<FlexItem>::VALUE).unwrap();
        }
    }
}

/// Clip a group of retained controls. Use the virtual list for large collections.
#[derive(Default)]
pub struct ScrollGroup {
    offset: f32,
    horizontal: bool,
    slot: Option<syna_core::Rect>,
}

impl ScrollGroup {
    pub fn attach(&mut self, ui: &mut Ui, container: Container, horizontal: bool) {
        if self.horizontal != horizontal {
            self.offset = 0.;
        }
        self.horizontal = horizontal;
        self.slot = None;
        self.apply(ui, container);
    }

    pub fn after_layout(&mut self, ui: &mut Ui, container: Container) -> bool {
        let Some(slot) = ui.layout.allocated_slot(container.0) else {
            return false;
        };
        if self.slot == Some(slot) {
            return false;
        }
        self.slot = Some(slot);
        ui.world.set(container.0, PaintStyle::CLIP, slot).unwrap();
        self.scroll(ui, container, [0., 0.]);
        true
    }

    fn apply(&self, ui: &mut Ui, container: Container) {
        let translation = if self.horizontal {
            [-self.offset, 0.]
        } else {
            [0., -self.offset]
        };
        for entity in ui.world.children(container.0).collect::<Vec<_>>() {
            ui.world
                .set(entity, PaintStyle::TRANSLATION, translation)
                .unwrap();
        }
    }

    pub fn scroll(&mut self, ui: &mut Ui, container: Container, delta: [f32; 2]) -> bool {
        let Some(slot) = ui.layout.allocated_slot(container.0) else {
            return false;
        };
        let end = |rect: syna_core::Rect| {
            if self.horizontal {
                rect.x + rect.size.width
            } else {
                rect.y + rect.size.height
            }
        };
        let overflow = ui
            .world
            .children(container.0)
            .filter_map(|entity| ui.layout.allocated_slot(entity))
            .map(|child| end(child) - end(slot))
            .fold(0., f32::max);
        let distance = if self.horizontal && delta[0] != 0. {
            delta[0]
        } else {
            delta[1]
        };
        let next = (self.offset - distance).clamp(0., overflow);
        if !next.is_finite() || self.offset == next {
            return false;
        }
        self.offset = next;
        self.apply(ui, container);
        true
    }
}
