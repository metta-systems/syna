use {
    super::{PdfAction, PdfView, TextRange},
    core::time::Duration,
    syna_commands::Command,
    syna_edit::Clipboard,
    syna_host::{Event, HostContext, Key, NamedKey, Scroll},
    syna_input::{Button, PointerChange},
    syna_widgets::Ui,
};

#[derive(Default)]
pub(super) struct Gesture {
    space: bool,
    selecting: bool,
    pub(super) pending: Option<[f32; 2]>,
    last: Option<(Duration, [f32; 2])>,
    link: Option<(usize, usize)>,
}

impl PdfView {
    /// Host entry point with a replayable clock and the window's clipboard.
    pub fn handle(
        &mut self,
        ui: &mut Ui,
        event: &Event,
        host: &mut HostContext<'_>,
    ) -> Result<bool, String> {
        let handled = self.route(ui, event, Some(host.now), Some(host.clipboard))?;
        if handled {
            host.request_redraw();
        }
        Ok(handled)
    }

    pub fn command(
        &mut self,
        ui: &mut Ui,
        command: Command,
        clipboard: &mut dyn Clipboard,
    ) -> Result<bool, String> {
        match command {
            Command::Copy => Ok(self
                .selected_text()
                .is_some_and(|text| clipboard.write(&text))),
            Command::Undo => self.undo(ui),
            Command::Redo => self.redo(ui),
            _ => Ok(false),
        }
    }

    fn link_at(&self, [x, y]: [f32; 2]) -> Option<(usize, usize)> {
        self.visible().find_map(|page| {
            self.page_text(page)?
                .links
                .iter()
                .position(|link| {
                    let rect = self.surface(page, link.bounds);
                    (rect.x..rect.x + rect.size.width).contains(&x)
                        && (rect.y..rect.y + rect.size.height).contains(&y)
                })
                .map(|index| (page, index))
        })
    }

    pub fn follow_link(&mut self, ui: &mut Ui, page: usize, index: usize) -> Result<bool, String> {
        let Some(link) = self.page_text(page).and_then(|text| text.links.get(index)) else {
            return Ok(false);
        };
        let (page, target) = (link.page, link.target);
        self.action(ui, PdfAction::GoTo(page))?;
        if let Some(point) = target {
            self.reveal(ui, page, point)?;
        }
        Ok(true)
    }

    pub(super) fn extend(&mut self, ui: &mut Ui, mut position: [f32; 2]) -> Result<(), String> {
        let Some(mut selection) = self.selection() else {
            return Ok(());
        };
        position[1] = position[1].clamp(self.bounds.y, self.bounds.y + self.bounds.size.height);
        let Some(focus) = self.caret(position) else {
            // The pointer can be released before a newly exposed page is indexed.
            self.gesture.pending = Some(position);
            return Ok(());
        };
        self.gesture.pending = None;
        if selection.focus != focus {
            self.gesture.link = None;
            selection.focus = focus;
            self.gesture.last = None;
            self.select(ui, Some(selection))?;
        }
        Ok(())
    }

    /// Untimed input without clipboard access. Use handle for double-click and copy.
    /// Pass surface coordinates. The caller routes scroll and keyboard focus,
    /// and continues delivering captured pointer moves outside the rectangle.
    pub fn input(&mut self, ui: &mut Ui, event: &Event) -> Result<bool, String> {
        self.route(ui, event, None, None)
    }

    fn route(
        &mut self,
        ui: &mut Ui,
        event: &Event,
        now: Option<Duration>,
        clipboard: Option<&mut dyn Clipboard>,
    ) -> Result<bool, String> {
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
            Event::Access(ref request) => return self.accessible_request(ui, request),
            Event::Key {
                key: Key::Named(NamedKey::Space),
                pressed,
                ..
            } => {
                self.gesture.space = pressed;
                return Ok(true);
            }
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
                PointerChange::Down(Button::Primary)
                    if !self.gesture.space && local(position).is_some() =>
                {
                    self.gesture.link = self.link_at(position);
                    let double =
                        now.zip(self.gesture.last)
                            .is_some_and(|(time, (last, previous))| {
                                time.checked_sub(last)
                                    .is_some_and(|delta| delta <= Duration::from_millis(450))
                                    && (previous[0] - position[0]).hypot(previous[1] - position[1])
                                        <= 4.
                            });
                    self.gesture.last = if double {
                        None
                    } else {
                        now.map(|time| (time, position))
                    };
                    self.gesture.selecting = !double;
                    let range = self.caret(position).map(|point| {
                        if double {
                            self.word(point)
                        } else {
                            TextRange {
                                anchor: point,
                                focus: point,
                            }
                        }
                    });
                    self.select(ui, range)?;
                    return Ok(true);
                }
                PointerChange::Move if self.gesture.selecting => {
                    let bottom = self.bounds.y + self.bounds.size.height;
                    let dy = position[1] - position[1].clamp(self.bounds.y, bottom);
                    if dy != 0. {
                        self.action(ui, PdfAction::Pan([0., f64::from(dy)]))?;
                    }
                    self.extend(ui, position)?;
                    return Ok(true);
                }
                PointerChange::Up(Button::Primary)
                    if self.gesture.selecting || self.gesture.link.is_some() =>
                {
                    self.gesture.selecting = false;
                    if let Some((page, index)) = self.gesture.link.take()
                        && self.link_at(position) == Some((page, index))
                    {
                        return self.follow_link(ui, page, index);
                    }
                    self.extend(ui, position)?;
                    return Ok(true);
                }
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
                PointerChange::Cancel => {
                    let selecting = self.gesture.selecting;
                    self.gesture = Default::default();
                    return Ok(self.drag.take().is_some() || selecting);
                }
                _ => return Ok(false),
            },
            Event::Focus(false) => {
                self.gesture = Default::default();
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
                    match value.to_ascii_lowercase().as_str() {
                        "c" => {
                            return match clipboard {
                                Some(clipboard) => self.command(ui, Command::Copy, clipboard),
                                None => Ok(false),
                            };
                        }
                        "z" if modifiers.shift => return self.redo(ui),
                        "z" => return self.undo(ui),
                        "y" => return self.redo(ui),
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
