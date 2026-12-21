use {
    crate::{LabelHandle, Ui},
    syna_core::{Decorations, Label, Layout, Rect, TextStyle},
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
        let limit = (width - caret.size.width).max(0.);
        if single {
            decorations.scroll = (caret.x - limit).max(0.);
        } else {
            caret.x = caret.x.min(limit);
        }
        if let Some((anchor, focus)) = selection {
            if anchor.byte != focus.byte {
                for rect in shape.selection(anchor, focus) {
                    decorations.marks.push((rect, 0x4372aaff));
                }
            }
            decorations.marks.push((caret, 0x87f4d5ff));
        }
        if let Some(range) = editor.composition() {
            for mut rect in shape.selection(Caret::at(range.start), Caret::at(range.end)) {
                rect.y += rect.size.height - 2.;
                rect.size.height = 2.;
                decorations.marks.push((rect, 0xffbb75ff));
            }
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
        world
            .set(label.0, TextStyle::DECORATIONS, self.decorations.clone())
            .unwrap();
    }
}
