use {
    super::*,
    syna::widgets::form::Selection,
    syna_declarative::{
        controls::*,
        syntax::{self, Expr, Node},
    },
};

pub const LEFT: &[&str] = &["body", "left"];
pub const SOURCE: &[&str] = &["body", "left", "editor", "source"];
pub const CANVAS: &[&str] = &["body", "right", "canvas"];
pub const PAGE: usize = 4;

fn child<'a>(parent: &'a mut Node, key: &str) -> &'a mut Node {
    parent
        .children
        .iter_mut()
        .find(|node| {
            node.properties
                .iter()
                .any(|property| property.name == "key" && property.value == Expr::Text(key.into()))
        })
        .unwrap()
}

fn replace(node: &mut Node, name: &str, value: Expr) {
    node.properties
        .iter_mut()
        .find(|property| property.name == name)
        .unwrap()
        .value = value;
}

fn caption(node: &mut Node, value: impl Into<String>) {
    replace(node, "text", Expr::Text(value.into()));
}

fn action(key: &str, text: &str, command: &str) -> Node {
    button(key, Expr::Text(text.into()), true, command)
}

pub fn shell(ui: &mut Ui) -> Screen<&'static str> {
    let mut registry = Registry::default();
    for command in [
        "menu", "open", "save", "saveAs", "toggle", "previous", "next", "select", "check",
        "cancel", "discard", "less", "more", "blink",
    ] {
        registry.command(command, command);
    }
    let parent = ui.container(Stack::default());
    Arc::new(registry).mount(ui, parent, &layout()).unwrap()
}

fn layout() -> syntax::Document {
    syntax::parse("editor.syna", include_str!("editor.syna")).unwrap()
}

impl Editor {
    pub fn row_path(&self, index: usize) -> String {
        format!("sample{}-{}", self.generation, index)
    }

    pub fn rebuild(&mut self, size: Size) {
        let mut document = layout();
        let root = &mut document.root;
        let toolbar = child(root, "toolbar");
        caption(
            child(toolbar, "format"),
            format!("New   ·   {}  ▾", self.format.name()),
        );
        replace(
            child(toolbar, "blink"),
            "selected",
            Expr::Bool(self.ui.blink_caret),
        );
        let title = self.title();
        caption(
            child(toolbar, "file"),
            title.chars().take(32).collect::<String>(),
        );
        let samples = &self.preview.samples;
        let left = child(child(root, "body"), "left");
        caption(
            child(left, "heading"),
            format!("Source    /    {}", self.format.name()),
        );
        let source = child(child(left, "editor"), "source");
        replace(
            source,
            "width",
            Expr::Number((size.width * 0.5 - 52.).max(100.)),
        );
        let rows_height = if self.panel {
            samples.len().min(PAGE) as f32 * 42.
        } else {
            0.
        };
        replace(
            source,
            "height",
            Expr::Number((size.height - 216. - rows_height).max(100.)),
        );
        let data = child(left, "data");
        caption(
            child(data, "toggle"),
            if self.panel {
                "▾  Test data"
            } else {
                "▸  Test data"
            },
        );
        self.first = self
            .first
            .min(samples.len().saturating_sub(1) / PAGE * PAGE);
        if self.panel {
            let end = (self.first + PAGE).min(samples.len());
            caption(
                child(data, "page"),
                if samples.is_empty() {
                    "No text or lists".into()
                } else {
                    format!("{}–{} of {}", self.first + 1, end, samples.len())
                },
            );
            if samples.len() > PAGE {
                data.children.push(button(
                    "previous",
                    Expr::Text("‹".into()),
                    self.first > 0,
                    "previous",
                ));
                data.children.push(button(
                    "next",
                    Expr::Text("›".into()),
                    end < samples.len(),
                    "next",
                ));
            }
            let rows = child(left, "samples");
            for (index, sample) in samples.iter().enumerate().skip(self.first).take(PAGE) {
                let mut row = group(&self.row_path(index), true, 8.);
                set(&mut row, "align", Expr::Text("center".into()));
                let mut title = label("name", Expr::Text(sample.name.clone()));
                set(&mut title, "flex.weight", Expr::Number(1.));
                set(&mut title, "tooltip", Expr::Text(sample.path.clone()));
                row.children.push(title);
                if !sample.list {
                    let mut checkbox = selection_button(
                        "check",
                        "Lorem ipsum".into(),
                        Selection::CheckBox,
                        sample.enabled,
                        "check",
                    );
                    set(
                        &mut checkbox,
                        "tooltip",
                        Expr::Text(format!("Replace {} with sample text", sample.name)),
                    );
                    row.children.push(checkbox);
                }
                let unit = if sample.list { "items" } else { "bytes" };
                let mut count = field("count", &format!("{} {unit}", sample.name), false);
                set(&mut count, "width", Expr::Number(60.));
                let step = |key: &str, symbol: &str, verb: &str| {
                    let mut button = action(key, symbol, key);
                    set(
                        &mut button,
                        "tooltip",
                        Expr::Text(format!("{verb} {} {unit}", sample.name)),
                    );
                    button
                };
                row.children.push(step("less", "−", "Decrease"));
                row.children.push(count);
                row.children.push(step("more", "+", "Increase"));
                row.children.push(label("unit", Expr::Text(unit.into())));
                rows.children.push(row);
            }
        }
        caption(
            child(child(root, "footer"), "status"),
            self.status
                .chars()
                .take((size.width / 9.) as usize)
                .collect::<String>(),
        );
        if self.pending.is_some() {
            let toolbar = child(root, "toolbar");
            toolbar.children = vec![
                label(
                    "question",
                    Expr::Text("Save changes before continuing?".into()),
                ),
                action("save", "Save", "save"),
                action("discard", "Discard", "discard"),
                action("cancel", "Cancel", "cancel"),
            ];
        } else if self.menu {
            let mut menu = group("menu", false, 2.);
            set(&mut menu, "align", Expr::Text("stretch".into()));
            for edge in ["top", "left", "right", "bottom"] {
                set(&mut menu, edge, Expr::Number(5.));
            }
            for format in Format::ALL {
                menu.children
                    .push(action(format.name(), format.name(), "select"));
            }
            root.children.push(menu);
        }
        let scope = if self.pending.is_some() {
            Some("toolbar")
        } else if self.menu {
            Some("menu")
        } else {
            None
        };
        let active = self.ui.input().scope();
        if active.is_some() && active != scope.and_then(|key| self.screen.entity(&[key])) {
            self.ui.change_focus(|input, world| input.pop_scope(world));
        }
        self.screen.reconcile(&mut self.ui, &document).unwrap();
        if let Some(key) = scope
            && self.ui.input().scope().is_none()
        {
            let owner = self.screen.entity(&[key]).unwrap();
            self.ui
                .change_focus(|input, world| input.push_scope(world, owner));
        }
        let colors = Colors::resolve(&self.ui.world, self.screen.entity(&[]).unwrap());
        for (path, color) in [
            (&[][..], colors.tint),
            (LEFT, colors.surface),
            (&["body", "left", "editor"][..], colors.panel),
            (&["body", "right"][..], colors.tint),
            (CANVAS, colors.panel),
            (&["menu"][..], colors.panel),
        ] {
            if let Some(owner) = self.screen.entity(path) {
                self.ui
                    .world
                    .set(
                        owner,
                        PaintStyle::BACKGROUND,
                        Background {
                            bounds: None,
                            color,
                        },
                    )
                    .unwrap();
            }
        }
        for path in [&["body", "left", "heading"], &["body", "right", "heading"]] {
            let owner = self.screen.entity(path).unwrap();
            self.ui.world.set(owner, TextStyle::SIZE, 18.).unwrap();
        }
        if let Some(owner) = self.screen.entity(&["menu"]) {
            self.ui
                .world
                .set(
                    owner,
                    LayoutStyle::OVERLAY,
                    Rect {
                        x: 14.,
                        y: 49.,
                        size: Size {
                            width: 178.,
                            height: 212.,
                        },
                    },
                )
                .unwrap();
        }
        for (index, sample) in samples.iter().enumerate().skip(self.first).take(PAGE) {
            let row = self.row_path(index);
            if let Some(field) = self
                .screen
                .field(&["body", "left", "samples", &row, "count"])
                && !field.focused(&self.ui)
            {
                field.set_text(&mut self.ui, &sample.count.to_string());
            }
        }
        self.size = size;
        self.refresh = false;
    }
}
