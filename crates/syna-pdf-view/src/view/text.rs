use {
    super::{PdfAction, PdfView},
    crate::worker::Job,
    core::ops::Range,
    std::{
        collections::{BTreeMap, BTreeSet},
        sync::Arc,
    },
    syna_core::{Rect, Size},
    syna_pdf::PageIndex,
    syna_widgets::Ui,
    unicode_segmentation::UnicodeSegmentation,
};

/// UTF-8 byte boundary in a page's extracted text.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct TextPoint {
    pub page: usize,
    pub byte: usize,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TextRange {
    pub anchor: TextPoint,
    pub focus: TextPoint,
}

impl TextRange {
    pub(super) fn ordered(self) -> (TextPoint, TextPoint) {
        (self.anchor.min(self.focus), self.anchor.max(self.focus))
    }

    pub(super) fn on(self, page: usize, len: usize) -> Option<Range<usize>> {
        let (start, end) = self.ordered();
        if !(start.page..=end.page).contains(&page) {
            return None;
        }
        Some(
            (if page == start.page { start.byte } else { 0 })..(if page == end.page {
                end.byte
            } else {
                len
            }),
        )
    }
}

#[derive(Default)]
pub(super) struct Text {
    pub pages: BTreeMap<usize, Arc<PageIndex>>,
    pub selection: Option<TextRange>,
    pub query: Arc<str>,
    pub next: usize,
    pub hits: Vec<TextRange>,
    pub current: Option<usize>,
    pub reveal: bool,
    pub failed: BTreeSet<usize>,
}

impl PdfView {
    pub(super) fn visible(&self) -> impl Iterator<Item = usize> + '_ {
        self.renderer
            .plan
            .iter()
            .filter(|layer| layer.visible && layer.preview)
            .map(|layer| layer.key.page)
    }

    /// Retain positioned text only while visible or needed for a selection.
    pub(super) fn index_next(&mut self) -> Result<(), String> {
        let visible: Vec<_> = self.visible().collect();
        let selection = self
            .text
            .selection
            .map(|range| {
                let (start, end) = range.ordered();
                start.page..end.page + 1
            })
            .unwrap_or_default();
        self.text
            .pages
            .retain(|page, _| visible.contains(page) || selection.contains(page));
        if self.renderer.busy() {
            return Ok(());
        }
        let missing = visible
            .into_iter()
            .chain(selection)
            .find(|page| !self.text.pages.contains_key(page) && !self.text.failed.contains(page));
        let job = if let Some(page) = missing {
            Job::Index(page)
        } else if self.request_outline && self.page_count() > 0 {
            Job::Outline
        } else if self.searching() {
            let page = self.text.next;
            Job::Search {
                page,
                query: self.text.query.clone(),
                index: self.text.pages.get(&page).cloned(),
            }
        } else {
            return Ok(());
        };
        self.renderer.extra = Some(job);
        self.renderer.schedule()
    }

    pub fn page_text(&self, page: usize) -> Option<&PageIndex> {
        self.text.pages.get(&page).map(Arc::as_ref)
    }

    /// Literal, case-sensitive search in page order. Empty text cancels.
    pub fn search(&mut self, ui: &mut Ui, query: &str) -> Result<(), String> {
        self.text.query = query.into();
        self.text.next = 0;
        self.text.current = None;
        self.text.hits.clear();
        self.text.reveal = false;
        self.index_next()?;
        self.overlay(ui);
        Ok(())
    }

    pub fn searching(&self) -> bool {
        !self.text.query.is_empty() && self.text.next < self.page_count()
    }

    pub fn matches(&self) -> &[TextRange] {
        &self.text.hits
    }

    pub fn show_match(&mut self, ui: &mut Ui, index: usize) -> Result<(), String> {
        let hit = *self.text.hits.get(index).ok_or("Unknown search result")?;
        if !self.action(ui, PdfAction::GoTo(hit.anchor.page))? {
            return Err("PDF view is collapsed".into());
        }
        self.text.current = Some(index);
        self.text.reveal = true;
        self.reveal_match(ui)
    }

    pub(super) fn reveal_match(&mut self, ui: &mut Ui) -> Result<(), String> {
        if self.text.reveal
            && let Some(hit) = self.text.current.map(|index| self.text.hits[index])
            && let Some(index) = self.page_text(hit.anchor.page)
        {
            let position = index
                .glyphs
                .iter()
                .find(|glyph| glyph.bytes.end > hit.anchor.byte)
                .map(|glyph| glyph.bounds);
            self.text.reveal = false;
            if let Some([left, top, ..]) = position {
                self.reveal(ui, hit.anchor.page, [left, top])?;
            }
        }
        self.overlay(ui);
        Ok(())
    }

    pub(super) fn reveal(
        &mut self,
        ui: &mut Ui,
        page: usize,
        point: [f32; 2],
    ) -> Result<(), String> {
        let rect = self.surface(page, [point[0], point[1], point[0], point[1]]);
        let center = self.geometry().unwrap().center();
        self.action(
            ui,
            PdfAction::Pan([
                f64::from(rect.x - self.bounds.x) - center[0],
                f64::from(rect.y - self.bounds.y) - center[1],
            ]),
        )?;
        Ok(())
    }

    pub(super) fn surface(&self, page: usize, [left, top, right, bottom]: [f32; 4]) -> Rect {
        let geometry = self.geometry().unwrap();
        let pages = self.renderer.pages.as_ref().unwrap();
        let origin = geometry.screen_at([
            (pages.dimensions()[0] - f64::from(pages.sizes[page].width)) / 2. + f64::from(left),
            pages.top(page) + f64::from(top),
        ]);
        Rect {
            x: self.bounds.x + origin[0] as f32,
            y: self.bounds.y + origin[1] as f32,
            size: Size {
                width: (right - left) * geometry.scale() as f32,
                height: (bottom - top) * geometry.scale() as f32,
            },
        }
    }

    pub fn selection(&self) -> Option<TextRange> {
        self.text.selection
    }

    pub fn select(&mut self, ui: &mut Ui, selection: Option<TextRange>) -> Result<(), String> {
        if let Some(range) = selection {
            for point in [range.anchor, range.focus] {
                if !self
                    .page_text(point.page)
                    .is_some_and(|index| index.text.is_char_boundary(point.byte))
                {
                    return Err("Selection requires indexed UTF-8 boundaries".into());
                }
            }
        }
        self.gesture.pending = None;
        self.text.selection = selection;
        self.index_next()?;
        self.overlay(ui);
        Ok(())
    }

    pub fn selected_text(&self) -> Option<String> {
        let range = self.selection()?;
        let (start, end) = range.ordered();
        if start == end {
            return None;
        }
        let mut output = String::new();
        for page in start.page..=end.page {
            let text = &self.page_text(page)?.text;
            if page != start.page {
                output.push('\n');
            }
            output.push_str(text.get(range.on(page, text.len())?)?);
        }
        Some(output)
    }

    pub(super) fn caret(&self, point: [f32; 2]) -> Option<TextPoint> {
        let geometry = self.geometry()?;
        let y = geometry.content_at([0., f64::from(point[1] - self.bounds.y)])[1];
        let page = self.renderer.pages.as_ref()?.page_at(y);
        let text = self.page_text(page)?;
        let mut nearest = None;
        let mut distance = f32::INFINITY;
        for glyph in &text.glyphs {
            let rect = self.surface(page, glyph.bounds);
            let dx = point[0] - rect.x - rect.size.width / 2.;
            let dy = point[1] - rect.y - rect.size.height / 2.;
            let score = dx * dx + dy * dy;
            if score < distance {
                distance = score;
                nearest = Some(TextPoint {
                    page,
                    byte: if dx * glyph.advance[0] + dy * glyph.advance[1] > 0. {
                        glyph.bytes.end
                    } else {
                        glyph.bytes.start
                    },
                });
            }
        }
        nearest
    }

    pub(super) fn word(&self, point: TextPoint) -> TextRange {
        let text = &self.text.pages[&point.page].text;
        let (start, word) = text
            .unicode_word_indices()
            .find(|(start, word)| (*start..=*start + word.len()).contains(&point.byte))
            .unwrap_or((point.byte, ""));
        TextRange {
            anchor: TextPoint {
                byte: start,
                ..point
            },
            focus: TextPoint {
                byte: start + word.len(),
                ..point
            },
        }
    }
}

/// Merge consecutive glyphs along the baseline, without filling line gaps.
pub(super) fn boxes(index: &PageIndex, range: Range<usize>) -> Vec<[f32; 4]> {
    let mut result: Vec<[f32; 4]> = Vec::new();
    let first = index
        .glyphs
        .partition_point(|glyph| glyph.bytes.end <= range.start);
    for glyph in index.glyphs[first..]
        .iter()
        .take_while(|glyph| glyph.bytes.start < range.end)
    {
        let [left, top, right, bottom] = glyph.bounds;
        if let Some(last) = result.last_mut()
            && (last[1] - top).abs() < 0.5
            && (last[3] - bottom).abs() < 0.5
            && left <= last[2] + (bottom - top) * 0.5
            && right >= last[0]
        {
            last[0] = left.min(last[0]);
            last[2] = right.max(last[2]);
        } else {
            result.push(glyph.bounds);
        }
    }
    result
}
