use {super::*, std::collections::BTreeMap};

pub(super) struct Model {
    flags: BTreeMap<&'static str, Signal<bool>>,
    labels: BTreeMap<&'static str, Signal<String>>,
    entries: Collection,
}

fn fill(ui: &mut Ui, entity: Entity, color: u32) {
    let paint = Background {
        color,
        bounds: None,
    };
    if ui
        .world
        .resolve(entity, PaintStyle::BACKGROUND)
        .is_none_or(|value| value.value != paint)
    {
        ui.world.set(entity, PaintStyle::BACKGROUND, paint).unwrap();
    }
}

impl Model {
    pub(super) fn mount(ui: &mut Ui) -> (Screen<&'static str>, Self) {
        let parent = ui.container(Stack::default());
        let colors = Colors::resolve(&ui.world, parent.0);
        fill(ui, parent.0, colors.tint);
        let mut registry = Registry::default();
        registry.component::<PdfView>();
        let flags = [
            "panel.open",
            "panel.outline",
            "doc.ready",
            "doc.edit",
            "dialog.open",
        ]
        .into_iter()
        .map(|name| {
            let signal = ui.world.signal(name == "panel.open");
            registry.input(name, Binding::Bool(signal));
            (name, signal)
        })
        .collect();
        let labels = ["doc.position", "doc.status", "doc.mark", "doc.hits"]
            .into_iter()
            .map(|name| {
                let signal = ui.world.signal(String::new());
                registry.input(name, Binding::Text(signal));
                (name, signal)
            })
            .collect();
        let entries = Collection::new(ui, vec![]);
        registry.observe_collection(
            "panel.entries",
            &[
                ("id", Type::Id),
                ("title", Type::Text),
                ("slot", Type::Number),
            ],
            entries,
        );
        registry.typed_command("jump", &[Type::Id], "jump");
        for name in [
            "open",
            "save",
            "discard",
            "cancel",
            "sidebar",
            "previous",
            "next",
            "larger",
            "smaller",
            "fit",
            "width",
            "undo",
            "redo",
            "toggle",
            "nextHit",
            "priorHit",
            "highlight",
            "box",
            "replace",
            "comment",
            "mark",
            "delete",
            "pages",
            "outline",
            "earlier",
            "later",
        ] {
            registry.command(name, name);
        }
        let document =
            syntax::parse("viewer.syna", include_str!("../viewer.syna")).expect("viewer syntax");
        let screen = Arc::new(registry)
            .mount(ui, parent, &document)
            .expect("viewer bindings");
        (
            screen,
            Self {
                flags,
                labels,
                entries,
            },
        )
    }
}

impl Reader {
    pub(super) fn publish(&mut self) {
        let page = self.pdf().page().unwrap_or_default();
        let count = self.pdf().page_count();
        let zoom = self
            .pdf()
            .geometry()
            .map_or(0., |geometry| 100. * geometry.scale());
        let dirty = if self.pdf().modified() { " •" } else { "" };
        let hits = self.pdf().matches().len();
        let marks = self.pdf().annotations().len();
        self.mark = self.mark.min(marks.saturating_sub(1));
        let labels = [
            (
                "doc.position",
                format!(
                    "Page {} / {count}    ·    {zoom:.0}%{dirty}",
                    (page + 1).min(count)
                ),
            ),
            ("doc.status", self.status.clone()),
            (
                "doc.mark",
                format!("Mark {}/{}", (self.mark + 1).min(marks), marks),
            ),
            (
                "doc.hits",
                format!(
                    "{} / {hits}{}",
                    self.hit.map_or(0, |i| i + 1),
                    if self.pdf().searching() { " …" } else { "" }
                ),
            ),
        ];
        let flags = [
            ("panel.open", self.side),
            ("panel.outline", self.outline),
            ("dialog.open", self.pending.is_some()),
            ("doc.ready", count > 0),
            ("doc.edit", self.editing),
        ];
        for (key, value) in labels {
            self.ui
                .world
                .set_signal(self.model.labels[key], value)
                .unwrap();
        }
        for (key, value) in flags {
            self.ui
                .world
                .set_signal(self.model.flags[key], value)
                .unwrap();
        }
        let make_row = |index: usize, title: String| {
            [
                ("id".into(), Expr::Id(index as u64)),
                ("title".into(), Expr::Text(title)),
                ("slot".into(), Expr::Number((index - self.start) as f32)),
            ]
            .into()
        };
        let rows = if !self.side {
            Vec::new()
        } else if self.outline {
            self.pdf()
                .outline()
                .unwrap_or_default()
                .iter()
                .enumerate()
                .skip(self.start)
                .take(BOOKMARKS)
                .map(|(index, entry)| {
                    let title = format!(
                        "{}{}",
                        "  ".repeat(entry.depth.min(4)),
                        entry.title.chars().take(17).collect::<String>()
                    );
                    make_row(index, title)
                })
                .collect()
        } else {
            (self.start..count)
                .take(PREVIEWS)
                .map(|index| {
                    let current = if index == page { "• " } else { "" };
                    make_row(index, format!("{current}{}", index + 1))
                })
                .collect()
        };
        self.model.entries.replace(&mut self.ui, rows).unwrap();
    }

    fn decorate(&mut self) {
        let colors = Colors::resolve(&self.ui.world, self.pdf().root());
        for (path, color) in [
            (&["body", "sidebar"][..], colors.subtle),
            (&["tools"], colors.surface),
            (&["footer"], colors.surface),
        ] {
            if let Some(entity) = self.screen.entity(path) {
                fill(&mut self.ui, entity, color);
            }
        }
        for key in ["find", "note"] {
            if let Ok(handle) = self.screen.export::<TextField>(key) {
                fill(&mut self.ui, handle.entity, colors.panel);
            }
        }
        for (page, row) in self.preview_rows() {
            let image = self
                .screen
                .export_under::<Stack>(row, "image")
                .unwrap()
                .entity;
            let bitmap = self.pdf().thumbnail(page).cloned();
            let current = self.ui.world.resolve(image, PaintStyle::BITMAP);
            match (current, &bitmap) {
                (Some(old), Some(new)) if Arc::ptr_eq(&old.value.pixels, &new.pixels) => continue,
                (None, None) => continue,
                _ => Container(image).image(&mut self.ui, bitmap.as_ref()),
            }
        }
    }

    pub(super) fn preview_rows(&self) -> impl Iterator<Item = (usize, Entity)> + use<> {
        let rows: Vec<_> = self
            .screen
            .entity(&["body", "sidebar", "previews"])
            .into_iter()
            .flat_map(|grid| self.ui.world.children(grid))
            .collect();
        (self.start..).zip(rows)
    }

    pub(super) fn draw(&mut self, host: &mut HostContext) -> Frame {
        self.ui.set_icon_scale(host.viewport.scale);
        self.settle(host);
        if !self.outline && self.last_page != self.pdf().page() {
            self.last_page = self.pdf().page();
            self.start = self.last_page.unwrap_or_default() / PREVIEWS * PREVIEWS;
        }
        let count = self.pdf().page_count();
        let range = if self.side && !self.outline {
            self.start.min(count)..(self.start + PREVIEWS).min(count)
        } else {
            0..0
        };
        if let Err(error) = self.parts().0.request_thumbnails(range) {
            self.status = error;
        }
        self.settle(host);
        // The confirmation bar temporarily unmounts the active text field.
        let field = if self.editing { "note" } else { "find" };
        if self.pending.is_some() && self.suspended_field.is_none() {
            self.suspended_field = Some(self.field(field));
        }
        self.publish();
        let mut frame = syna::animation::Frame::new(host.now, self.replay.is_some());
        if self.pending.is_none()
            && let Some(text) = self.suspended_field.take()
        {
            self.screen.flush(&mut self.ui).unwrap();
            self.set_field(field, &text);
        }
        self.screen.update(&mut self.ui, &mut frame).unwrap();
        self.decorate();
        let handle = self.screen.export::<PdfView>("document").unwrap();
        let bounds = Rect {
            size: host.viewport.size,
            ..Default::default()
        };
        let stats = self
            .ui
            .update_frame_with_layout(bounds, frame, |ui| {
                let changed = self.screen.after_layout(ui)?;
                let slot = ui.layout.geometry(handle.entity).unwrap().0;
                let pdf = self.screen.instance_mut(handle).unwrap();
                let previous = pdf.geometry();
                if let Err(error) = pdf.resize(ui, slot, host.viewport.scale) {
                    self.status = error;
                }
                while pdf.busy()
                    && let Some(receiver) = &self.replay
                {
                    receiver.recv_timeout(Duration::from_secs(15)).unwrap();
                    pdf.poll(ui).unwrap();
                }
                let resized = pdf.geometry() != previous;
                if resized {
                    host.request_redraw();
                }
                Ok(changed || resized)
            })
            .unwrap();
        // Newly mounted fields enter the focus tree during layout.
        if core::mem::take(&mut self.focus_field)
            && let Ok(handle) = self.screen.export::<TextField>(field)
        {
            self.screen.services().focus(&mut self.ui, handle.entity);
            host.request_redraw();
        }
        let area = self
            .ui
            .input()
            .focus()
            .and_then(|owner| self.screen.field_ref(owner))
            .and_then(|field| field.caret(&self.ui));
        host.set_ime_area(area);
        let transaction = self
            .extractor
            .extract(&self.ui.world, &self.ui.layout, &stats)
            .unwrap();
        if self.smoke {
            // Indexing may finish without producing another scene transaction.
            if let Some(update) = &transaction {
                self.submitted = Some(update.epoch);
            }
            if !self.pdf().busy() && self.submitted.is_some() && self.presented >= self.submitted {
                host.close();
            }
        }
        Frame { transaction, stats }
    }
}
