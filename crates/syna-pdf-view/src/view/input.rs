use {
    super::{PdfAction, PdfView},
    syna_host::{Event, Key, NamedKey, Scroll},
    syna_input::{Button, PointerChange},
    syna_widgets::Ui,
};

impl PdfView {
    /// Pass surface coordinates. The caller routes scroll and keyboard focus,
    /// and continues delivering captured pointer moves outside the rectangle.
    pub fn input(&mut self, ui: &mut Ui, event: &Event) -> Result<bool, String> {
        let Some(geometry) = self.geometry() else {
            return Ok(false);
        };
        let local = |[x, y]: [f32; 2]| {
            let point = [x - self.bounds.x, y - self.bounds.y];
            ((0.0..self.bounds.size.width).contains(&point[0])
                && (0.0..self.bounds.size.height).contains(&point[1]))
            .then(|| point.map(f64::from))
        };
        let action = match *event {
            Event::Scroll(scroll) => {
                let delta = match scroll {
                    Scroll::Lines(lines) => lines.map(|value| -40. * f64::from(value)),
                    Scroll::Pixels(pixels) => pixels.map(|value| -f64::from(value)),
                };
                PdfAction::Pan(delta)
            }
            Event::Magnify { position, factor } => {
                let Some(position) = local(position) else {
                    return Ok(false);
                };
                PdfAction::ZoomBy { position, factor }
            }
            Event::Pointer {
                position, change, ..
            } => match change {
                PointerChange::Down(button @ (Button::Primary | Button::Middle))
                    if local(position).is_some() =>
                {
                    self.drag = Some((button, position));
                    return Ok(true);
                }
                PointerChange::Move => {
                    let Some((_, previous)) = &mut self.drag else {
                        return Ok(false);
                    };
                    let delta =
                        core::array::from_fn(|axis| f64::from(previous[axis] - position[axis]));
                    *previous = position;
                    PdfAction::Pan(delta)
                }
                PointerChange::Up(button)
                    if self.drag.is_some_and(|(active, _)| active == button) =>
                {
                    self.drag = None;
                    return Ok(true);
                }
                PointerChange::Cancel => return Ok(self.drag.take().is_some()),
                _ => return Ok(false),
            },
            Event::Focus(false) => {
                self.drag = None;
                return Ok(false);
            }
            Event::Key {
                ref key,
                modifiers,
                pressed: true,
                ..
            } if !modifiers.alt => match key {
                Key::Character(value) if modifiers.control || modifiers.meta => {
                    let position = geometry.center();
                    match value.as_str() {
                        "+" | "=" => PdfAction::ZoomBy {
                            factor: 1.25,
                            position,
                        },
                        "-" => PdfAction::ZoomBy {
                            factor: 0.8,
                            position,
                        },
                        "0" => PdfAction::FitWidth,
                        _ => return Ok(false),
                    }
                }
                Key::Named(named) => match named {
                    NamedKey::PageDown => PdfAction::Next,
                    NamedKey::PageUp => PdfAction::Previous,
                    NamedKey::Home => PdfAction::GoTo(0),
                    NamedKey::End => PdfAction::GoTo(self.page_count() - 1),
                    NamedKey::ArrowDown => PdfAction::Pan([0., 40.]),
                    NamedKey::ArrowUp => PdfAction::Pan([0., -40.]),
                    NamedKey::ArrowLeft => PdfAction::Pan([-40., 0.]),
                    NamedKey::ArrowRight => PdfAction::Pan([40., 0.]),
                    _ => return Ok(false),
                },
                _ => return Ok(false),
            },
            _ => return Ok(false),
        };
        self.action(ui, action)
    }
}
