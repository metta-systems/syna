#![doc = include_str!("../../../doc/component-authoring.md")]
mod services;

use {
    syna_a11y::{self as a11y, Request, Subtree},
    syna_commands::Command,
    syna_components::Registration,
    syna_core::{Attached, Background, Entity, PaintStyle, TextStyle},
    syna_edit::{Clipboard, Edit, Editor, Lines, Operation, Outcome},
    syna_input::Interactive,
    syna_l10n::Message,
    syna_layout::{Rect, Size},
    syna_layout_absolute::{Absolute, AbsolutePlacement},
    syna_theme::Theme,
    syna_widgets::{Container, EditorView, LabelHandle, Ui, accessibility::EditorSemantics},
};

/// A draft and the geometry used to edit and paint it. Independent of row lifetime.
pub struct TextField {
    font_revision: u64,
    editor: Editor,
    view: EditorView,
    font: f32,
    width: f32,
}

impl TextField {
    /// Returns None if the host has not installed a text engine.
    pub fn new(ui: &mut Ui, text: &str, lines: Lines, font: f32, width: f32) -> Option<Self> {
        let editor = Editor::new(text, lines);
        let width = width.max(1.);
        let view = EditorView::new(&mut ui.layout, &editor, font, width)?;
        Some(Self {
            font_revision: ui.layout.font_revision(),
            editor,
            view,
            font,
            width,
        })
    }

    pub fn editor(&self) -> &Editor {
        &self.editor
    }

    pub fn view(&self) -> &EditorView {
        &self.view
    }

    pub fn reflow(&mut self, ui: &mut Ui, font: f32, width: f32) {
        self.width = width.max(1.);
        self.font_revision = ui.layout.font_revision();
        self.font = font;
        self.view = EditorView::new(&mut ui.layout, &self.editor, font, self.width)
            .expect("field requires the UI's text engine");
    }

    pub fn command(
        &mut self,
        ui: &mut Ui,
        operation: Operation,
        clipboard: &mut dyn Clipboard,
    ) -> Outcome {
        let outcome = self
            .editor
            .apply(operation, Some(&self.view.shape), clipboard);
        if outcome == Outcome::Changed {
            self.reflow(ui, self.font, self.width);
        }
        outcome
    }

    pub fn preedit(&mut self, ui: &mut Ui, text: &str, cursor: Option<(usize, usize)>) {
        self.editor.preedit(text, cursor);
        self.reflow(ui, self.font, self.width);
    }

    pub fn commit_ime(&mut self, ui: &mut Ui, text: &str) {
        self.editor.commit_ime(text);
        self.reflow(ui, self.font, self.width);
    }

    pub fn point(&self, x: f32, y: f32, extend: bool) -> Operation {
        Command::Custom(Edit::Point {
            x: x + self.view.decorations.scroll,
            y,
            extend,
        })
    }

    /// Reattach the current draft to a visible label after row recycling.
    pub fn present(&self, ui: &mut Ui, label: LabelHandle) {
        self.view.present(ui, label, &self.editor);
    }

    /// Mount under a caller-selected parent. The caller places the root and supplies
    /// its content size to MountedField::update before each UI commit.
    pub fn mount(
        ui: &mut Ui,
        parent: Container,
        name: impl Into<Message<String>>,
        text: &str,
        lines: Lines,
        size: Size,
    ) -> Option<MountedField> {
        let field = Self::new(ui, text, lines, 16., size.width)?;
        let root = parent.child(ui, Absolute::default());
        let label = root.label(ui, "");
        ui.world.insert(root.0, Interactive::default()).unwrap();
        ui.world
            .bind(label.0, TextStyle::COLOR, move |ctx| {
                ctx.property(root.0, Theme::TEXT)
            })
            .unwrap();
        ui.world
            .bind(root.0, PaintStyle::BACKGROUND, move |ctx| {
                Ok(Background {
                    bounds: None,
                    color: ctx.property(root.0, Theme::PANEL)?,
                })
            })
            .unwrap();
        let mut mounted = MountedField {
            root,
            label,
            field,
            name: name.into(),
            size,
            scroll: 0.,
            scroll_changed: false,
            reveal: true,
            focused: false,
        };
        Registration::new(ui, &mounted)
            .accessible()
            .focusable()
            .editable()
            .ime_target()
            .after_layout()
            .command_target::<Edit>();
        mounted.update(ui, size);
        Some(mounted)
    }
}

/// A standalone field with a focus target, a clipped viewport and portable semantics.
pub struct MountedField {
    root: Container,
    label: LabelHandle,
    field: TextField,
    name: Message<String>,
    size: Size,
    scroll: f32,
    scroll_changed: bool,
    reveal: bool,
    focused: bool,
}

impl MountedField {
    /// Synchronize a model change without disturbing an unchanged selection or IME draft.
    pub fn set_text(&mut self, ui: &mut Ui, text: &str) {
        if self.editor().text() != text {
            self.field.editor = Editor::new(text, self.editor().lines());
            self.field.reflow(ui, self.field.font, self.field.width);
            self.reveal = true;
        }
    }

    /// Update the accessible name without replacing the draft.
    pub fn set_name(&mut self, name: impl Into<Message<String>>) {
        self.name = name.into();
    }

    pub fn root(&self) -> Entity {
        self.root.0
    }

    pub fn editor(&self) -> &Editor {
        self.field.editor()
    }

    pub fn scroll_offset(&self) -> [f32; 2] {
        [self.field.view.decorations.scroll, self.scroll]
    }

    pub fn focused(&self, ui: &Ui) -> bool {
        ui.input().focus() == Some(self.root()) && ui.world.contains(self.root())
    }

    pub fn focus(&self, ui: &mut Ui) -> bool {
        ui.change_focus(|input, world| input.focus_entity(world, self.root()))
    }

    fn max_scroll(&self) -> f32 {
        if self.editor().lines() == Lines::Single {
            return 0.;
        }
        (self.field.view.shape.paragraph.size.height - self.size.height).max(0.)
    }

    pub fn scroll(&mut self, delta: f32) {
        if delta.is_finite() {
            self.scroll = (self.scroll + delta).clamp(0., self.max_scroll());
            self.reveal = false;
            self.scroll_changed = true;
        }
    }

    pub fn caret(&self, ui: &Ui) -> Option<Rect> {
        if !self.focused(ui) {
            return None;
        }
        let mut caret = self.field.view.caret;
        caret.y -= self.scroll;
        let placement = ui.input().placement(self.root())?;
        placement.project(caret).intersect(placement.clip)
    }

    pub fn update(&mut self, ui: &mut Ui, size: Size) {
        let font = 16. * ui.world.resolve(self.root(), Theme::SCALE).unwrap().value;
        let focused = self.focused(ui);
        if self.focused && !focused && self.editor().composition().is_some() {
            self.field.preedit(ui, "", None);
        }
        if self.field.font_revision != ui.layout.font_revision()
            || self.field.font != font
            || self.size.width != size.width
        {
            self.field.reflow(ui, font, size.width);
            self.reveal = true;
        }
        if self.reveal || self.size != size || self.focused != focused {
            self.size = size;
            let caret = self.field.view.caret;
            self.scroll = self
                .scroll
                .min(caret.y)
                .max(caret.y + caret.size.height - size.height)
                .clamp(0., self.max_scroll());
            self.reveal = false;
        } else if !self.scroll_changed {
            return;
        }
        self.scroll_changed = false;
        self.focused = focused;
        let label = self.label.0;
        // Absolute layout clips the child to its parent slot, including at nonzero origins.
        ui.world
            .set(
                label,
                Attached::<AbsolutePlacement>::VALUE,
                AbsolutePlacement {
                    left: Some(0.),
                    top: Some(-self.scroll),
                    width: Some(size.width),
                    height: Some(self.field.view.shape.paragraph.size.height.max(size.height)),
                    ..Default::default()
                },
            )
            .unwrap();
        ui.world.set(label, TextStyle::SIZE, font).unwrap();
        self.field.present(ui, self.label);
        if !focused {
            let mut marks = self.field.view.decorations.clone();
            marks.marks.clear();
            ui.world.set(label, TextStyle::DECORATIONS, marks).unwrap();
        }
    }

    pub fn command(
        &mut self,
        ui: &mut Ui,
        op: Operation,
        clipboard: &mut dyn Clipboard,
    ) -> Outcome {
        if !self.focused(ui) {
            return Outcome::Unchanged;
        }
        let result = self.field.command(ui, op, clipboard);
        self.reveal |= result == Outcome::Changed;
        result
    }

    pub fn preedit(&mut self, ui: &mut Ui, text: &str, cursor: Option<(usize, usize)>) {
        if self.focused(ui) {
            self.field.preedit(ui, text, cursor);
            self.reveal = true;
        }
    }

    pub fn commit_ime(&mut self, ui: &mut Ui, text: &str) {
        if self.focused(ui) {
            self.field.commit_ime(ui, text);
            self.reveal = true;
        }
    }

    pub fn point(
        &mut self,
        ui: &mut Ui,
        point: [f32; 2],
        extend: bool,
        clipboard: &mut dyn Clipboard,
    ) -> bool {
        if !extend && !ui.input().contains_point(self.root(), point) {
            return false;
        }
        let Some([x, y]) = ui
            .input()
            .placement(self.root())
            .and_then(|placement| placement.local(point))
        else {
            return false;
        };
        if !self.focus(ui) {
            return false;
        }
        self.command(ui, self.field.point(x, y + self.scroll, extend), clipboard);
        true
    }

    fn semantics<'a>(&'a self, ui: &Ui, name: &'a str) -> Option<EditorSemantics<'a>> {
        Some(EditorSemantics {
            editor: self.editor(),
            view: self.field.view(),
            placement: ui.input().placement(self.root())?,
            local: Rect {
                size: self.size,
                ..Default::default()
            },
            scroll_y: self.scroll,
            name,
        })
    }

    pub fn accessibility(&self, ui: &Ui) -> Option<Subtree> {
        let name = ui
            .translate(self.root(), &self.name)
            .or_else(|_| self.name.english())
            .ok()?;
        let mut tree = self
            .semantics(ui, &name)?
            .subtree(self.root(), self.focused(ui));
        if self.max_scroll() > 0. {
            let (_, node) = tree.nodes.iter_mut().find(|(id, _)| *id == tree.root)?;
            node.scroll = Some((self.scroll.into(), self.max_scroll().into()));
            node.actions
                .extend([a11y::Action::ScrollUp, a11y::Action::ScrollDown]);
        }
        Some(tree)
    }

    pub fn accessible_request(
        &mut self,
        ui: &mut Ui,
        request: Request,
        clipboard: &mut dyn Clipboard,
    ) -> bool {
        use a11y::Action;
        if request.owner != self.root()
            || request.target != a11y::ROOT
            || !ui.world.contains(self.root())
        {
            return false;
        }
        match request.action {
            Action::Focus => return self.focus(ui),
            Action::ScrollUp => self.scroll(-self.size.height),
            Action::ScrollDown => self.scroll(self.size.height),
            _ => {
                let Some(edit) = self.semantics(ui, "").and_then(|field| field.edit(request))
                else {
                    return false;
                };
                if !self.focus(ui) {
                    return false;
                }
                self.command(ui, Command::Custom(edit), clipboard);
            }
        }
        true
    }

    pub fn unmount(self, ui: &mut Ui) {
        ui.world.despawn(self.root());
    }
}

impl syna_contracts::ComponentContract for TextField {
    fn describe() -> syna_contracts::Descriptor {
        syna_contracts::Descriptor::new("text-field")
            .keyed()
            .property("name", syna_contracts::Kind::Message, true)
            .optional("multiline", false)
            .optional("width", 240f32)
            .range("width", 1.0..=100000.)
            .property("height", syna_contracts::Kind::Number, false)
            .range("height", 1.0..=100000.)
    }
}
