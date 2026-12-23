use super::*;

impl Reader {
    pub(super) fn field(&self, key: &str) -> String {
        self.screen
            .export::<TextField>(key)
            .ok()
            .and_then(|handle| self.screen.field_ref(handle.entity))
            .map(|field| field.editor().text().to_owned())
            .unwrap_or_default()
    }

    pub(super) fn set_field(&mut self, key: &str, text: &str) {
        if let Some(field) = self.screen.field(&["tools", "secondary", "editor", key]) {
            field.set_text(&mut self.ui, text);
        }
    }

    fn navigate(&mut self, action: PdfAction) -> Result<(), String> {
        let (view, ui) = self.parts();
        view.action(ui, action)?;
        Ok(())
    }

    fn search(&mut self) -> Result<(), String> {
        let query = self.field("find");
        if query != self.query {
            let (view, ui) = self.parts();
            view.search(ui, &query)?;
            self.query = query;
            self.hit = None;
        }
        Ok(())
    }

    fn page_side(&mut self, forward: bool) {
        let (step, count) = if self.outline {
            (BOOKMARKS, self.pdf().outline().unwrap_or_default().len())
        } else {
            (PREVIEWS, self.pdf().page_count())
        };
        if !forward {
            self.start = self.start.saturating_sub(step);
        } else if self.start + step < count {
            self.start += step;
        }
    }

    fn command(
        &mut self,
        name: &str,
        id: Option<usize>,
        host: &mut HostContext,
    ) -> Result<(), String> {
        if self.pending.is_some() && !matches!(name, "save" | "discard" | "cancel") {
            return Ok(());
        }
        match name {
            "open" => self.ask(Pending::Open, host)?,
            "save" => self.save_dialog(host),
            "discard" => self.resume(host),
            "cancel" => self.pending = None,
            "sidebar" => self.side = !self.side,
            "outline" | "pages" => {
                self.outline = name == "outline";
                self.start = if self.outline {
                    0
                } else {
                    self.pdf().page().unwrap_or_default() / PREVIEWS * PREVIEWS
                };
                self.status = if self.outline
                    && self
                        .pdf()
                        .outline()
                        .is_some_and(|outline| outline.is_empty())
                {
                    "No bookmarks in this PDF.".into()
                } else {
                    String::new()
                };
            }
            "earlier" | "later" => self.page_side(name == "later"),
            "jump" => {
                if let Some(page) = id.and_then(|index| {
                    if self.outline {
                        self.pdf().outline()?.get(index).map(|entry| entry.page)
                    } else {
                        Some(index)
                    }
                }) {
                    self.navigate(PdfAction::GoTo(page))?;
                }
            }
            "previous" => self.navigate(PdfAction::Previous)?,
            "next" => self.navigate(PdfAction::Next)?,
            "width" => self.navigate(PdfAction::FitWidth)?,
            "fit" => self.navigate(PdfAction::FitPage)?,
            "larger" | "smaller" => {
                if let Some(view) = self.pdf().geometry() {
                    self.navigate(PdfAction::ZoomBy {
                        position: view.center(),
                        factor: if name == "larger" { 1.25 } else { 0.8 },
                    })?;
                }
            }
            "toggle" | "find" => {
                self.editing = name == "toggle" && !self.editing;
                self.focus_field = true;
                if self.editing {
                    self.query.clear();
                    self.hit = None;
                    let (view, ui) = self.parts();
                    view.search(ui, "")?;
                    self.status = "Select text and enter a comment or replacement.".into();
                } else {
                    self.status = "Type to search. Press Enter for the next match.".into();
                }
            }
            "priorHit" | "nextHit" => {
                let count = self.pdf().matches().len();
                if count > 0 {
                    let index = if name == "nextHit" {
                        self.hit.map_or(0, |i| (i + 1) % count)
                    } else {
                        (self.hit.unwrap_or(0) + count - 1) % count
                    };
                    let (view, ui) = self.parts();
                    view.show_match(ui, index)?;
                    self.hit = Some(index);
                }
            }
            "undo" | "redo" => {
                let (view, ui) = self.parts();
                if name == "undo" {
                    view.undo(ui)?;
                } else {
                    view.redo(ui)?;
                }
            }
            "highlight" | "box" | "comment" | "delete" | "replace" | "mark" => {
                let value = self.field("note");
                let index = self.mark;
                let (view, ui) = self.parts();
                match name {
                    "highlight" => view.highlight(ui, &value)?,
                    "box" => view.box_selection(ui, &value)?,
                    "comment" => view.comment(ui, index, value)?,
                    "delete" => view.delete_annotation(ui, index)?,
                    "replace" => {
                        if value.is_empty() {
                            return Err("Enter replacement text.".into());
                        }
                        view.replace_selection(ui, &value)?;
                        self.hit = None;
                        self.status = "Checking replacement…".into();
                        return Ok(());
                    }
                    _ => {}
                }
                let count = self.pdf().annotations().len();
                self.mark = match name {
                    "mark" if count > 0 => (index + 1) % count,
                    "highlight" | "box" => count.saturating_sub(1),
                    _ => index.min(count.saturating_sub(1)),
                };
                if name == "mark"
                    && let Some(annotation) = self.pdf().annotations().get(self.mark)
                {
                    let page = annotation.page;
                    let comment = annotation.comment.clone();
                    self.set_field("note", &comment);
                    self.navigate(PdfAction::GoTo(page))?;
                }
                self.status = format!("{count} annotation(s) in this draft.");
            }
            _ => {}
        }
        Ok(())
    }

    pub(super) fn route(&mut self, event: Event, host: &mut HostContext) -> Result<(), String> {
        if let Event::Presented(epoch) = event {
            if self.smoke {
                self.presented = Some(epoch);
                host.request_redraw();
            }
            return Ok(());
        }
        if matches!(event, Event::CloseRequested) {
            host.cancel_close();
            host.request_redraw();
            return self.ask(Pending::Close, host);
        }
        if let Event::FileChosen(dialog, result) = event {
            host.request_redraw();
            return self.chosen(dialog, result, host);
        }
        if self.io || self.pdf().exporting() {
            return Ok(());
        }
        let confirm = self.pending.is_some();
        let field = self
            .ui
            .input()
            .focus()
            .and_then(|owner| self.screen.field_ref(owner))
            .is_some();
        if let Event::Key {
            ref key,
            pressed: true,
            modifiers,
            ..
        } = event
        {
            let command = match key {
                HostKey::Named(NamedKey::Escape) if confirm => Some("cancel"),
                HostKey::Named(NamedKey::Enter) if field && !self.editing => Some("nextHit"),
                HostKey::Character(letter) if modifiers.control || modifiers.meta => {
                    match letter.to_ascii_lowercase().as_str() {
                        "o" => Some("open"),
                        "s" => Some("save"),
                        "f" => Some("find"),
                        _ => None,
                    }
                }
                _ => None,
            };
            if let Some(command) = command {
                host.request_redraw();
                return self.command(command, None, host);
            }
        }
        let root = self.pdf().root();
        let inside = |entity, [x, y]: [f32; 2]| {
            self.ui.layout.geometry(entity).is_some_and(|(rect, _)| {
                x >= rect.x
                    && x < rect.x + rect.size.width
                    && y >= rect.y
                    && y < rect.y + rect.size.height
            })
        };
        let document = match &event {
            Event::Pointer {
                position, change, ..
            } => {
                self.pointer = *position;
                if !confirm
                    && self.side
                    && !self.outline
                    && matches!(change, PointerChange::Down(PointerButton::Primary))
                {
                    let target = self.preview_rows().find(|&(_, row)| {
                        self.screen
                            .export_under::<syna::fit::FittedBox>(row, "preview")
                            .is_ok_and(|handle| inside(handle.entity, *position))
                    });
                    if let Some((page, _)) = target {
                        host.request_redraw();
                        return self.navigate(PdfAction::GoTo(page));
                    }
                }
                let route = self.captured || inside(root, *position);
                self.captured = match change {
                    PointerChange::Down(_) => route && !confirm,
                    PointerChange::Up(_) | PointerChange::Cancel => false,
                    _ => self.captured,
                };
                route
            }
            Event::Scroll(delta)
                if self
                    .screen
                    .entity(&["body", "sidebar"])
                    .is_some_and(|entity| inside(entity, self.pointer)) =>
            {
                if !confirm {
                    self.page_side(match delta {
                        Scroll::Lines([_, y]) | Scroll::Pixels([_, y]) => *y < 0.,
                    });
                    host.request_redraw();
                }
                return Ok(());
            }
            Event::Scroll(_) | Event::Magnify { .. } => true,
            Event::Access(request) => request.owner == root,
            Event::Focus(false) => {
                self.captured = false;
                true
            }
            Event::Key { .. } => !field,
            _ => false,
        };
        if document && !confirm {
            let (view, ui) = self.parts();
            let handled = view.handle(ui, &event, host)?;
            if handled && !matches!(event, Event::Pointer { .. }) {
                return Ok(());
            }
        }
        if let Some(action) = self.screen.dispatch(&mut self.ui, event, host) {
            let Action::Activate(button) = action;
            if let Some((&name, args)) = self.screen.event(&self.ui, button.0, "click") {
                let id = args.first().and_then(|arg| {
                    if let Expr::Id(id) = arg {
                        Some(*id as usize)
                    } else {
                        None
                    }
                });
                return self.command(name, id, host);
            }
        }
        if !confirm && !self.editing {
            self.search()?;
        }
        Ok(())
    }
}
