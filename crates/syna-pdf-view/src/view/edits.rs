use {
    super::{PdfView, text::boxes},
    crate::worker::{Job, Replacement},
    syna_pdf::{Annotation, Mark},
    syna_widgets::Ui,
};

#[derive(Default, Clone, PartialEq)]
struct Draft {
    marks: Vec<Annotation>,
    replacements: Vec<Replacement>,
}

#[derive(Clone, Copy)]
enum Change {
    Edit,
    Undo,
    Redo,
}

#[derive(Default)]
pub(super) struct History {
    draft: Draft,
    saved: Draft,
    undo: Vec<Draft>,
    redo: Vec<Draft>,
    pending: Option<(Draft, Change)>,
    pub exporting: bool,
    pub output: Option<Result<Vec<u8>, String>>,
}

impl History {
    fn commit(&mut self, next: Draft, change: Change) {
        let old = core::mem::replace(&mut self.draft, next);
        match change {
            Change::Undo => {
                self.undo.pop();
                self.redo.push(old);
            }
            Change::Redo => {
                self.redo.pop();
                self.undo.push(old);
            }
            Change::Edit => {
                self.undo.push(old);
                self.redo.clear();
            }
        }
    }

    pub fn finish(&mut self, result: Result<(), String>) -> Result<(), String> {
        let (draft, change) = self.pending.take().ok_or("Unexpected PDF rewrite")?;
        result?;
        self.commit(draft, change);
        Ok(())
    }
}

impl PdfView {
    /// Acknowledge only after the exported copy was written successfully.
    pub fn mark_saved(&mut self) {
        self.history.saved = self.history.draft.clone();
    }

    pub fn modified(&self) -> bool {
        self.history.draft != self.history.saved
    }

    pub fn exporting(&self) -> bool {
        self.history.exporting
    }

    pub fn annotations(&self) -> &[Annotation] {
        &self.history.draft.marks
    }

    pub fn editing(&self) -> bool {
        self.history.pending.is_some()
    }

    fn change(&mut self, ui: &mut Ui, next: Draft, change: Change) -> Result<(), String> {
        if self.editing() || self.history.exporting {
            return Err("PDF edit or export in progress".into());
        }
        if next == self.history.draft {
            return Ok(());
        }
        if next.replacements != self.history.draft.replacements {
            self.renderer.extra = Some(Job::Rewrite(next.replacements.clone()));
            self.renderer.schedule()?;
            self.history.pending = Some((next, change));
        } else {
            self.history.commit(next, change);
            self.overlay(ui);
        }
        Ok(())
    }

    pub fn annotate(&mut self, ui: &mut Ui, annotation: Annotation) -> Result<(), String> {
        annotation.validate(
            *self
                .renderer
                .sizes()
                .get(annotation.page)
                .ok_or("Missing page")?,
        )?;
        let mut next = self.history.draft.clone();
        next.marks.push(annotation);
        self.change(ui, next, Change::Edit)
    }

    pub fn highlight(&mut self, ui: &mut Ui, comment: &str) -> Result<(), String> {
        let range = self.selection().ok_or("Select text first")?;
        let (start, end) = range.ordered();
        if start == end {
            return Err("Select text first".into());
        }
        let mut next = self.history.draft.clone();
        for page in start.page..=end.page {
            let index = self.page_text(page).ok_or("Selection is still indexing")?;
            for bounds in boxes(index, range.on(page, index.text.len()).unwrap()) {
                next.marks.push(Annotation {
                    kind: Mark::Highlight,
                    page,
                    bounds,
                    comment: comment.into(),
                });
            }
        }
        self.change(ui, next, Change::Edit)
    }

    pub fn comment(&mut self, ui: &mut Ui, index: usize, comment: String) -> Result<(), String> {
        let mut next = self.history.draft.clone();
        next.marks
            .get_mut(index)
            .ok_or("Unknown annotation")?
            .comment = comment;
        self.change(ui, next, Change::Edit)
    }

    pub fn delete_annotation(&mut self, ui: &mut Ui, index: usize) -> Result<(), String> {
        let mut next = self.history.draft.clone();
        if index >= next.marks.len() {
            return Err("Unknown annotation".into());
        }
        next.marks.remove(index);
        self.change(ui, next, Change::Edit)
    }

    /// Asynchronously replace a complete unique run. Poll reports verification
    /// failures without committing the edit or changing the displayed revision.
    pub fn replace_selection(&mut self, ui: &mut Ui, replacement: &str) -> Result<(), String> {
        let range = self.selection().ok_or("Select a text run first")?;
        if range.anchor.page != range.focus.page {
            return Err("Select a single page run".into());
        }
        let original = self.selected_text().ok_or("Select a text run first")?;
        let mut next = self.history.draft.clone();
        next.replacements.push(Replacement {
            page: range.anchor.page,
            original,
            replacement: replacement.into(),
        });
        self.change(ui, next, Change::Edit)
    }

    pub fn undo(&mut self, ui: &mut Ui) -> Result<bool, String> {
        let Some(next) = self.history.undo.last().cloned() else {
            return Ok(false);
        };
        self.change(ui, next, Change::Undo)?;
        Ok(true)
    }

    pub fn redo(&mut self, ui: &mut Ui) -> Result<bool, String> {
        let Some(next) = self.history.redo.last().cloned() else {
            return Ok(false);
        };
        self.change(ui, next, Change::Redo)?;
        Ok(true)
    }

    pub fn export(&mut self) -> Result<(), String> {
        if self.page_count() == 0
            || self.editing()
            || self.history.exporting
            || self.history.output.is_some()
        {
            return Err("PDF is not ready for export".into());
        }
        self.renderer.extra = Some(Job::Export(self.annotations().to_vec()));
        self.renderer.schedule()?;
        self.history.exporting = true;
        Ok(())
    }

    pub fn take_export(&mut self) -> Option<Result<Vec<u8>, String>> {
        self.history.output.take()
    }
}

impl PdfView {
    /// Add one enclosing rectangle per selected page in a single undo step.
    pub fn box_selection(&mut self, ui: &mut Ui, comment: &str) -> Result<(), String> {
        let range = self.selection().ok_or("Select text first")?;
        let (start, end) = range.ordered();
        if start == end {
            return Err("Select text first".into());
        }
        let mut next = self.history.draft.clone();
        for page in start.page..=end.page {
            let index = self.page_text(page).ok_or("Selection is still indexing")?;
            if let Some(bounds) = boxes(index, range.on(page, index.text.len()).unwrap())
                .into_iter()
                .reduce(|first, second| {
                    [
                        first[0].min(second[0]),
                        first[1].min(second[1]),
                        first[2].max(second[2]),
                        first[3].max(second[3]),
                    ]
                })
            {
                let mark = Annotation {
                    page,
                    bounds,
                    kind: Mark::Rectangle,
                    comment: comment.into(),
                };
                mark.validate(self.renderer.sizes()[page])?;
                next.marks.push(mark);
            }
        }
        self.change(ui, next, Change::Edit)
    }
}
