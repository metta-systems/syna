use {
    super::*,
    syna::{
        host::{Application, Event, Frame, HostContext, Key, NamedKey, Scroll},
        input::{Button as PointerButton, PointerChange},
    },
};

impl syna::messaging::Handler<(), HostContext<'_>> for Reader {
    fn handle(&mut self, (): (), _: &mut HostContext<'_>) {}
}

impl Application for Reader {
    type Message = ();

    #[cfg(feature = "reload")]
    fn development(&self) -> Option<syna::host::Development<Self>> {
        #[cfg(feature = "runtime")]
        return Some(reload::development(self));
        #[cfg(not(feature = "runtime"))]
        {
            let mut dev =
                syna::host::Development::new(self.root.0, |reader: &mut Reader| &mut reader.ui);
            resources::register(&mut dev, self);
            Some(dev)
        }
    }

    fn resources(&mut self) -> (&mut Ui, &mut Extractor) {
        (&mut self.ui, &mut self.extractor)
    }

    fn ui(&self) -> &Ui {
        &self.ui
    }

    fn presentation(&self) -> Option<&Presentation> {
        Some(&self.presentation)
    }

    #[cfg(feature = "inspect")]
    fn inspection(&self) -> (&'static str, syna::inspect::Subject) {
        (
            self.last_action,
            Self::inspection_subject(&self.view, &self.ui.world),
        )
    }

    fn semantics(&self, window: &mut syna::a11y::Window) {
        let (title, providers) = self.providers(window);
        self.ui.accessibility(window, &title, providers);
    }

    fn event(&mut self, event: Event, host: &mut HostContext<'_>) {
        match event {
            Event::Viewport(viewport) => self.resize(viewport.size),
            Event::Focus(false) => self.stop_drag(),
            Event::Focus(true) => {}
            Event::Key {
                key,
                text,
                modifiers,
                pressed: true,
                repeat,
            } => match &key {
                Key::Named(NamedKey::F8) if !repeat => self.toggle_split(),
                Key::Named(NamedKey::F3) if !repeat => self.switch_colors(),
                Key::Named(NamedKey::F4) if !repeat => self.switch_type(),
                Key::Named(NamedKey::F5) if !repeat => {
                    self.switch_language();
                }
                _ => self.key(&key, text.as_deref(), modifiers, repeat),
            },
            Event::Preedit(text, range) if self.text_input_focused() => self.preedit(text, range),
            Event::Commit(text) if self.text_input_focused() => {
                let find = self.find_focused();
                self.commit_ime(&text);
                if let Some(trace) = &mut self.trace {
                    let target = if find { "find" } else { "document" };
                    let selection = if find {
                        self.view.field().unwrap().editor().selection()
                    } else {
                        self.view.selection()
                    };
                    trace.push(format!("{target} commit({text:?}) => {selection:?}"));
                }
            }
            Event::CancelIme if self.view.composing() || self.find_focused() => {
                self.preedit(String::new(), None)
            }
            Event::Pointer {
                position, change, ..
            } => match change {
                PointerChange::Down(PointerButton::Primary) => {
                    if !self.divider.press(position[0]) {
                        self.dragging = self.click(position);
                    }
                }
                PointerChange::Move if self.move_split(position[0]) => {}
                PointerChange::Up(PointerButton::Primary) if self.move_split(position[0]) => {
                    self.stop_drag()
                }
                PointerChange::Move if self.dragging => self.drag(position, true),
                PointerChange::Up(PointerButton::Primary) if self.dragging => {
                    self.dragging = false;
                    self.activate();
                }
                PointerChange::Cancel => self.stop_drag(),
                _ => return,
            },
            Event::Scroll(delta) => self.scroll(match delta {
                Scroll::Lines([_, lines]) => -44. * lines,
                Scroll::Pixels([_, pixels]) => -pixels,
            }),
            Event::Access(request) => self.dispatch_access(request),
            Event::Presented(epoch) if self.smoke => {
                if self.start_epoch == 0 {
                    self.start_epoch = epoch;
                    println!("Presented before input at {:?}", host.now);
                    self.switch_colors();
                    self.switch_type();
                    self.toggle();
                    self.preedit("日本".into(), Some((3, 3)));
                    self.commit_ime("日本");
                    assert!(self.view.source().to_string().starts_with("日本"));
                }
                // A late compositor configure can restore the initial window size.
                if self.size.width != 520. {
                    self.start_epoch = epoch;
                    host.request_size(Size {
                        width: 520.,
                        height: 600.,
                    });
                } else if epoch > self.start_epoch {
                    println!("Presented after resize and IME");
                    self.smoke = false;
                    host.close();
                }
            }
            _ => return,
        }
        host.request_redraw();
    }

    fn frame(&mut self, host: &mut HostContext<'_>) -> Frame {
        let (transaction, stats) = self.frame_at(host.now, self.reduced);
        if transaction.is_some() {
            self.watch_controls();
        }
        let focused = self.text_input_focused();
        if focused && !self.ime && self.find_focused() {
            host.request_redraw();
        }
        self.ime = focused;
        host.set_ime_area(focused.then(|| self.input_caret().unwrap_or_default()));
        if let Some(destination) = self.external.take() {
            host.set_title(format!("Syna  /  {destination}"));
        } else if self.title_state != Some((self.language, self.view.editing())) {
            self.title_state = Some((self.language, self.view.editing()));
            host.set_title(self.window_title());
        }
        Frame { transaction, stats }
    }
}
