use {
    crate::{Colors, LabelHandle, Theme, Ui},
    core::time::Duration,
    syna_core::{Decorations, Entity, Label, Layout, Rect, TextStyle},
    syna_edit::{Caret, Editor, Lines, Shaped},
};

/// Reusable presentation for a draft. Rebuild on editing or reflow, independent
/// of the transient label entity that hosts it.
pub struct EditorView {
    pub shape: Shaped,
    pub caret: Rect,
    pub decorations: Decorations,
}

impl EditorView {
    pub fn new(layout: &mut Layout, editor: &Editor, size: f32, width: f32) -> Option<Self> {
        let single = editor.lines() == Lines::Single;
        let shape = layout.shape_text(
            editor.display(),
            size,
            if single { f32::INFINITY } else { width },
        )?;
        let mut decorations = Decorations::default();
        let selection = editor.display_selection();
        let focus = selection.map_or_else(|| editor.selection().1, |(_, focus)| focus);
        let mut caret = shape.caret(focus);
        caret.size.width = 2.;
        let limit = (width - caret.size.width).max(0.);
        if single {
            decorations.scroll = (caret.x - limit).max(0.);
        } else {
            caret.x = caret.x.min(limit);
        }
        if let Some((anchor, focus)) = selection
            && anchor.byte != focus.byte
        {
            for rect in shape.selection(anchor, focus) {
                decorations.marks.push((rect, 0x4372aaff));
            }
        }
        if let Some(range) = editor.composition() {
            for mut rect in shape.selection(Caret::at(range.start), Caret::at(range.end)) {
                rect.y += rect.size.height - 2.;
                rect.size.height = 2.;
                decorations.marks.push((rect, 0xffbb75ff));
            }
        }
        // Keep the caret last so presentation can color it independently of IME marks.
        if selection.is_some() {
            decorations.marks.push((caret, Colors::LIGHT.text));
        }
        caret.x -= decorations.scroll;
        Some(Self {
            shape,
            caret,
            decorations,
        })
    }

    pub fn present(&self, ui: &mut Ui, label: LabelHandle, editor: &Editor) {
        let world = &mut ui.world;
        world
            .set(label.0, Label::TEXT, editor.display().into())
            .unwrap();
        world
            .set(
                label.0,
                TextStyle::SINGLE_LINE,
                editor.lines() == Lines::Single,
            )
            .unwrap();
        let mut decorations = self.decorations.clone();
        if let Some((rect, color)) = decorations.marks.last_mut()
            && editor.display_selection().is_some()
        {
            *color = world.resolve(label.0, Theme::TEXT).unwrap().value;
            if let Some(owner) = ui.input.focus()
                && world.parent(label.0) == Some(owner)
            {
                ui.caret = if editor.composition().is_none()
                    && editor.selection().0 == editor.selection().1
                {
                    Some(ActiveCaret {
                        owner,
                        label: label.0,
                        rect: *rect,
                        scroll: decorations.scroll,
                        start: None,
                        paint: Some(*color),
                    })
                } else {
                    None
                };
            }
        } else if ui
            .caret
            .as_ref()
            .is_some_and(|caret| caret.label == label.0)
        {
            ui.caret = None;
        }
        world
            .set(label.0, TextStyle::DECORATIONS, decorations)
            .unwrap();
    }
}

pub(super) struct ActiveCaret {
    owner: Entity,
    label: Entity,
    rect: Rect,
    scroll: f32,
    start: Option<Duration>,
    paint: Option<u32>,
}

impl Ui {
    pub(super) fn update_caret(&mut self, now: Duration) -> Option<Duration> {
        let caret = self.caret.as_mut()?;
        if self.input.focus() != Some(caret.owner) || !self.world.contains(caret.label) {
            self.caret = None;
            return None;
        }
        let mut deadline = None;
        let visible = if self.blink_caret && !self.reduced_motion {
            let start = *caret.start.get_or_insert(now);
            let elapsed = now.saturating_sub(start).as_millis();
            let phase = elapsed / 500;
            deadline =
                Some(start.saturating_add(Duration::from_millis(((phase + 1) * 500) as u64)));
            phase.is_multiple_of(2)
        } else {
            caret.start = None;
            true
        };
        let paint = visible.then(|| self.world.resolve(caret.label, Theme::TEXT).unwrap().value);
        if paint != caret.paint {
            let decorations = Decorations {
                scroll: caret.scroll,
                marks: paint.map(|color| (caret.rect, color)).into_iter().collect(),
            };
            self.world
                .set(caret.label, TextStyle::DECORATIONS, decorations)
                .unwrap();
            caret.paint = paint;
        }
        deadline
    }
}
