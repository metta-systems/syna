//! Text measurement and drawing share one immutable paragraph in layout units.
//! Font IDs are zero-based indices into the host-supplied stack.
#![no_std]
extern crate alloc;

use {
    alloc::{borrow::ToOwned, collections::VecDeque, sync::Arc, vec::Vec},
    core::ops::Range,
    icu_properties::{
        CodePointSetData,
        props::{Emoji, EmojiPresentation},
    },
    parley::{
        FontContext, FontFamilyName, Layout, LayoutContext, OverflowWrap, PositionedLayoutItem,
        StyleProperty, fontique::Blob,
    },
    syna_layout::{Rect, Size},
    unicode_segmentation::UnicodeSegmentation,
};

mod editing;

pub use editing::*;
use ttf_parser::{Face, GlyphId};

#[derive(Debug, Clone, PartialEq)]
pub struct Glyph {
    pub id: u32,
    pub x: f32,
    pub y: f32,
    pub advance: f32,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Run {
    /// Union of glyph outlines and bitmap strikes in paragraph coordinates, before clipping.
    pub ink: Option<Rect>,
    pub font: usize,
    pub size: f32,
    pub rtl: bool,
    pub glyphs: Vec<Glyph>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Line {
    /// UTF-8 bytes in logical order.
    pub range: Range<usize>,
    pub baseline: f32,
    pub height: f32,
    pub advance: f32,
    /// Visual order within this line.
    pub runs: Vec<Run>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Paragraph {
    pub size: Size,
    pub ink: Option<Rect>,
    pub lines: Vec<Line>,
    pub missing: usize,
}

#[derive(Default, Debug, Clone, Copy)]
pub struct Stats {
    pub shapes: usize,
    pub layouts: usize,
    pub hits: usize,
    pub evictions: usize,
    /// Estimated cache cost, excluding the font database and caller-owned results.
    pub bytes: usize,
}

/// Byte ranges within a paragraph. Other decoration is applied after shaping.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StyledRange {
    pub range: Range<usize>,
    pub style: FaceStyle,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FaceStyle {
    Strong,
    Emphasis,
    Monospace,
}

/// Explicit language and paragraph direction for translated UI. Ordinary
/// document text defaults to first-strong direction, independent of the UI.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ParagraphLocale {
    language: Option<parley::style::Language>,
    direction: parley::BaseDirection,
}

impl ParagraphLocale {
    pub fn new(language: &str, rtl: bool) -> Self {
        Self {
            language: language.parse().ok(),
            direction: if rtl {
                parley::BaseDirection::Rtl
            } else {
                parley::BaseDirection::Ltr
            },
        }
    }
}

struct Cached {
    locale: ParagraphLocale,
    styles: Vec<StyledRange>,
    text: Arc<str>,
    size: f32,
    scale: f32,
    width: f32,
    layout: Arc<Layout<()>>,
    paragraph: Arc<Paragraph>,
    bytes: usize,
}

pub struct Text {
    fonts: FontContext,
    context: LayoutContext<()>,
    families: Vec<FontFamilyName<'static>>,
    emoji_families: Vec<FontFamilyName<'static>>,
    code_families: Vec<FontFamilyName<'static>>,
    sources: Vec<Blob<u8>>,
    bytes: Vec<Arc<[u8]>>,
    cache: VecDeque<Cached>,
    budget: usize,
    stats: Stats,
}

impl Text {
    /// Register single-face fonts in fallback order. Replacing the engine
    /// starts a new font revision with empty shaping and line caches.
    pub fn new(
        stack: impl IntoIterator<Item = Arc<[u8]>>,
        budget: usize,
    ) -> Result<Self, &'static str> {
        let mut fonts = FontContext {
            collection: parley::fontique::Collection::new(parley::fontique::CollectionOptions {
                system_fonts: false,
                ..Default::default()
            }),
            source_cache: Default::default(),
        };
        let mut families = Vec::new();
        let mut sources = Vec::new();
        let mut emoji_families = Vec::new();
        let stack: Vec<_> = stack.into_iter().collect();
        for bytes in &stack {
            if ttf_parser::fonts_in_collection(bytes).is_some() {
                return Err("font collections are unsupported");
            }
            let face = Face::parse(bytes, 0).map_err(|_| "invalid font")?;
            let color = face.tables().cbdt.is_some()
                || face.tables().sbix.is_some()
                || face.tables().colr.is_some();
            let blob = Blob::new(Arc::new(bytes.clone()));
            let registered = fonts.collection.register_fonts(blob.clone(), None);
            let family = registered.first().ok_or("font registration failed")?.0;
            if face.is_monospaced() {
                fonts.collection.append_generic_families(
                    parley::GenericFamily::Monospace,
                    core::iter::once(family),
                );
            }
            let name = fonts.collection.family_name(family).ok_or("unnamed font")?;
            let family = FontFamilyName::Named(name.to_owned().into());
            if color {
                emoji_families.push(family.clone());
            }
            if !families.contains(&family) {
                families.push(family);
            }
            sources.push(blob);
        }
        if sources.is_empty() {
            return Err("empty font stack");
        }
        if !emoji_families.is_empty() {
            for family in &families {
                if !emoji_families.contains(family) {
                    emoji_families.push(family.clone());
                }
            }
        }
        // An empty generic family can cause an entire shaped line to disappear.
        // Keep the explicit stack available for both code and mixed-script spans.
        let mut code_families =
            alloc::vec![FontFamilyName::Generic(parley::GenericFamily::Monospace)];
        code_families.extend_from_slice(&families);
        Ok(Self {
            code_families,
            emoji_families,
            fonts,
            context: LayoutContext::new(),
            families,
            sources,
            bytes: stack,
            cache: VecDeque::new(),
            budget,
            stats: Stats::default(),
        })
    }

    pub fn font(&self, index: usize) -> Option<&Arc<[u8]>> {
        self.bytes.get(index)
    }

    pub fn stats(&self) -> Stats {
        self.stats
    }

    /// Width is in output pixels. Scale converts the requested em size to pixels.
    pub fn paragraph(&mut self, text: &str, size: f32, scale: f32, width: f32) -> Arc<Paragraph> {
        self.shaped(text, size, scale, width).paragraph
    }

    /// Keep a stable cursor map alongside the exact glyphs sent to the renderer.
    pub fn shaped(&mut self, text: &str, size: f32, scale: f32, width: f32) -> Shaped {
        self.styled(text, size, scale, width, &[])
    }

    pub fn styled(
        &mut self,
        text: &str,
        size: f32,
        scale: f32,
        width: f32,
        styles: &[StyledRange],
    ) -> Shaped {
        self.styled_in(text, size, scale, width, styles, ParagraphLocale::default())
    }

    pub fn styled_in(
        &mut self,
        text: &str,
        size: f32,
        scale: f32,
        width: f32,
        styles: &[StyledRange],
        locale: ParagraphLocale,
    ) -> Shaped {
        assert!(width >= 0. && size > 0. && scale > 0. && (size * scale).is_finite());
        let index = self.cache.iter().position(|entry| {
            entry.size == size
                && entry.scale == scale
                && entry.text.as_ref() == text
                && entry.styles == styles
                && entry.locale == locale
        });
        let mut layout = if let Some(index) = index {
            let entry = self.cache.remove(index).unwrap();
            if entry.width == width {
                self.stats.hits += 1;
                let result = Shaped {
                    paragraph: entry.paragraph.clone(),
                    layout: entry.layout.clone(),
                };
                self.cache.push_front(entry);
                return result;
            }
            self.stats.bytes -= entry.bytes;
            Arc::unwrap_or_clone(entry.layout)
        } else {
            self.stats.shapes += 1;
            let mut builder = self
                .context
                .ranged_builder(&mut self.fonts, text, scale, false);
            builder.set_base_direction(locale.direction);
            builder.push_default(StyleProperty::Locale(locale.language));
            builder.push_default(self.families.as_slice());
            builder.push_default(StyleProperty::FontSize(size));
            builder.push_default(OverflowWrap::Anywhere);
            for span in styles {
                if text.get(span.range.clone()).is_none_or(str::is_empty) {
                    continue;
                }
                let property = match span.style {
                    FaceStyle::Strong => StyleProperty::FontWeight(parley::FontWeight::BOLD),
                    FaceStyle::Emphasis => StyleProperty::FontStyle(parley::FontStyle::Italic),
                    FaceStyle::Monospace => {
                        StyleProperty::FontFamily(self.code_families.as_slice().into())
                    }
                };
                builder.push(property, span.range.clone());
            }
            // DejaVu and similar text faces also cover some default emoji.
            // Override family order only for whole emoji-presenting clusters.
            if !self.emoji_families.is_empty() && !text.is_ascii() {
                let default_emoji = CodePointSetData::new::<EmojiPresentation>();
                let emoji = CodePointSetData::new::<Emoji>();
                for (start, cluster) in text.grapheme_indices(true) {
                    let base = cluster.chars().next().unwrap();
                    if !cluster.contains('\u{fe0e}')
                        && (default_emoji.contains(base)
                            || (emoji.contains(base)
                                && cluster.contains(['\u{fe0f}', '\u{20e3}', '\u{200d}'])))
                    {
                        builder.push(self.emoji_families.as_slice(), start..start + cluster.len());
                    }
                }
            }
            builder.build(text)
        };
        self.stats.layouts += 1;
        layout.break_all_lines(Some(width));
        let paragraph = Arc::new(self.extract(&layout));
        // Parley hides allocation capacities. Charge a per-byte allowance for
        // internal clusters/styles in addition to retained output buffers.
        let bytes = size_of::<Cached>()
            + core::mem::size_of_val(styles)
            + size_of::<Paragraph>()
            + text.len() * 129
            + paragraph.lines.capacity() * size_of::<Line>()
            + paragraph
                .lines
                .iter()
                .map(|line| {
                    line.runs.capacity() * size_of::<Run>()
                        + line
                            .runs
                            .iter()
                            .map(|run| run.glyphs.capacity() * size_of::<Glyph>())
                            .sum::<usize>()
                })
                .sum::<usize>();
        let layout = Arc::new(layout);
        if bytes <= self.budget {
            while self.stats.bytes + bytes > self.budget {
                self.stats.bytes -= self.cache.pop_back().unwrap().bytes;
                self.stats.evictions += 1;
            }
            self.stats.bytes += bytes;
            self.cache.push_front(Cached {
                locale,
                styles: styles.to_vec(),
                text: text.into(),
                size,
                scale,
                width,
                layout: layout.clone(),
                paragraph: paragraph.clone(),
                bytes,
            });
        }
        Shaped { layout, paragraph }
    }

    fn extract(&self, layout: &Layout<()>) -> Paragraph {
        let mut paragraph = Paragraph {
            size: Size {
                width: layout.full_width(),
                height: layout.height(),
            },
            ink: None,
            lines: Vec::new(),
            missing: 0,
        };
        // Wrapped lines often share a face and glyphs. Bounds are in font units,
        // so the same entry also works across different point sizes.
        let mut current_face = None;
        let mut bounds_cache = [None; 128];
        for line in layout.lines() {
            let metrics = line.metrics();
            let mut result = Line {
                range: line.text_range(),
                height: metrics.line_height,
                advance: metrics.advance,
                baseline: metrics.baseline,
                runs: Vec::new(),
            };
            for item in line.items() {
                let PositionedLayoutItem::GlyphRun(positioned) = item else {
                    continue;
                };
                let run = positioned.run();
                let font = self
                    .sources
                    .iter()
                    .position(|source| source.id() == run.font().data.id())
                    .expect("registered font");
                if current_face
                    .as_ref()
                    .is_none_or(|(index, _)| *index != font)
                {
                    current_face = Some((font, Face::parse(self.sources[font].data(), 0).unwrap()));
                }
                let (_, face) = current_face.as_ref().unwrap();
                let size = run.font_size();
                let factor = size / f32::from(face.units_per_em());
                let mut glyphs = Vec::new();
                let mut ink: Option<Rect> = None;
                for glyph in positioned.positioned_glyphs() {
                    let mut id = GlyphId(glyph.id as u16);
                    if id.0 == 0 {
                        paragraph.missing += 1;
                        id = face.glyph_index('□').unwrap_or(id);
                    }
                    let index = usize::from(id.0) % bounds_cache.len();
                    let slot = &mut bounds_cache[index];
                    let bounds = match *slot {
                        Some((cached_font, cached_id, bounds))
                            if (cached_font, cached_id) == (font, id) =>
                        {
                            bounds
                        }
                        _ => {
                            let bounds = face.glyph_bounding_box(id);
                            *slot = Some((font, id, bounds));
                            bounds
                        }
                    };
                    if let Some(bitmap) = face.glyph_raster_image(id, size.ceil() as u16)
                        && bitmap.pixels_per_em > 0
                    {
                        // Raster bearings are measured from the bottom left, in strike pixels.
                        let ratio = size / f32::from(bitmap.pixels_per_em);
                        let left = glyph.x + f32::from(bitmap.x) * ratio;
                        let bottom = glyph.y - f32::from(bitmap.y) * ratio;
                        include_ink(
                            &mut ink,
                            left,
                            bottom - f32::from(bitmap.height) * ratio,
                            left + f32::from(bitmap.width) * ratio,
                            bottom,
                        );
                    } else if let Some(bounds) = bounds {
                        include_ink(
                            &mut ink,
                            glyph.x + f32::from(bounds.x_min) * factor,
                            glyph.y - f32::from(bounds.y_max) * factor,
                            glyph.x + f32::from(bounds.x_max) * factor,
                            glyph.y - f32::from(bounds.y_min) * factor,
                        );
                    }
                    glyphs.push(Glyph {
                        id: id.0.into(),
                        x: glyph.x,
                        y: glyph.y,
                        advance: glyph.advance,
                    });
                }
                if let Some(bounds) = ink {
                    include_ink(
                        &mut paragraph.ink,
                        bounds.x,
                        bounds.y,
                        bounds.x + bounds.size.width,
                        bounds.y + bounds.size.height,
                    );
                }
                result.runs.push(Run {
                    ink,
                    font,
                    size,
                    rtl: run.is_rtl(),
                    glyphs,
                });
            }
            paragraph.lines.push(result);
        }
        paragraph
    }
}

fn include_ink(
    ink: &mut Option<Rect>,
    mut left: f32,
    mut top: f32,
    mut right: f32,
    mut bottom: f32,
) {
    if let Some(previous) = ink {
        left = left.min(previous.x);
        top = top.min(previous.y);
        right = right.max(previous.x + previous.size.width);
        bottom = bottom.max(previous.y + previous.size.height);
    }
    *ink = Some(Rect {
        x: left,
        y: top,
        size: Size {
            width: right - left,
            height: bottom - top,
        },
    });
}

#[cfg(test)]
mod tests {
    use {super::*, alloc::string::ToString};

    fn engine(budget: usize) -> Text {
        Text::new(
            [
                epaint_default_fonts::HACK_REGULAR.into(),
                dejavu::sans::regular().into(),
            ],
            budget,
        )
        .unwrap()
    }

    #[test]
    fn fallback_bidi_combining_and_missing() {
        let mut text = engine(32768);
        let composed = text.paragraph("é", 20., 1., 200.);
        let decomposed = text.paragraph("e\u{301}", 20., 1., 200.);
        assert_eq!(composed.size, decomposed.size);
        let sample = "Count שלום مرحبا";
        let result = text.paragraph(sample, 20., 1., 400.);
        assert_eq!(result.missing, 0);
        let line = &result.lines[0];
        assert_eq!(line.range, 0..sample.len());
        assert!(line.runs.iter().any(|run| run.font == 1 && run.rtl));
        assert!(line.runs.iter().any(|run| run.font == 0 && !run.rtl));
        let missing = text.paragraph("\u{10ffff}", 20., 1., 200.);
        assert_eq!(missing.missing, 1);
        assert!(missing.ink.is_some());
        let empty = text.paragraph("", 20., 1., 200.);
        assert_eq!(empty.size.width, 0.);
        assert!(empty.ink.is_none());
    }

    #[test]
    fn wrapped_fallback_ink_matches_individual_glyph_outlines() {
        let mut engine = engine(0);
        let paragraph = engine.paragraph(&"W אבג Áj ".repeat(20), 20., 1., 90.);
        let ink = paragraph.ink.unwrap();
        let mut left = f32::INFINITY;
        let mut right = f32::NEG_INFINITY;
        let mut top = f32::INFINITY;
        let mut bottom = f32::NEG_INFINITY;
        for run in paragraph.lines.iter().flat_map(|line| &line.runs) {
            let mut has_outline = false;
            let face = Face::parse(engine.font(run.font).unwrap(), 0).unwrap();
            let scale = run.size / f32::from(face.units_per_em());
            for glyph in &run.glyphs {
                if let Some(bounds) = face.glyph_bounding_box(GlyphId(glyph.id as u16)) {
                    has_outline = true;
                    let run_ink = run.ink.unwrap();
                    assert!(run_ink.x <= glyph.x + scale * f32::from(bounds.x_min));
                    assert!(run_ink.y <= glyph.y - scale * f32::from(bounds.y_max));
                    assert!(
                        run_ink.x + run_ink.size.width + 0.001
                            >= glyph.x + scale * f32::from(bounds.x_max)
                    );
                    assert!(
                        run_ink.y + run_ink.size.height + 0.001
                            >= glyph.y - scale * f32::from(bounds.y_min)
                    );
                    assert!(run_ink.size.height < ink.size.height);
                    left = left.min(glyph.x + scale * f32::from(bounds.x_min));
                    right = right.max(glyph.x + scale * f32::from(bounds.x_max));
                    top = top.min(glyph.y - scale * f32::from(bounds.y_max));
                    bottom = bottom.max(glyph.y - scale * f32::from(bounds.y_min));
                }
            }
            assert_eq!(run.ink.is_some(), has_outline);
        }
        assert_eq!((ink.x, ink.y), (left, top));
        assert!((ink.size.width - (right - left)).abs() < 0.001);
        assert!((ink.size.height - (bottom - top)).abs() < 0.001);
    }

    #[test]
    fn locale_and_base_direction_are_part_of_the_shaping_cache_key() {
        let mut engine = engine(1024 * 1024);
        for (language, rtl) in [("en", false), ("es", false), ("he", true), ("he", false)] {
            let shaped = engine.styled_in(
                "report.txt",
                16.,
                1.,
                200.,
                &[],
                ParagraphLocale::new(language, rtl),
            );
            assert_eq!(shaped.layout.is_rtl(), rtl);
        }
        assert_eq!(engine.stats().shapes, 4);
        assert!(
            engine
                .styled_in(
                    "report.txt",
                    16.,
                    1.,
                    200.,
                    &[],
                    ParagraphLocale::new("he", true)
                )
                .layout
                .is_rtl()
        );
        assert_eq!(engine.stats().hits, 1);
        assert!(!engine.shaped("report.txt", 16., 1., 200.).layout.is_rtl());
    }

    #[test]
    fn cursor_map_survives_reflow_and_eviction() {
        let mut text = engine(32768);
        let sample = "word שלום word";
        let initial = text.shaped(sample, 16., 1., 300.);
        let end = initial.caret(Caret::at(sample.len()));
        let narrow = text.shaped(sample, 16., 1., 45.);
        assert!(narrow.caret(Caret::at(sample.len())).y > end.y);
        assert!(
            narrow
                .selection(Caret::at(0), Caret::at(sample.len()))
                .len()
                >= 3
        );
        for index in 0..100 {
            text.paragraph(&index.to_string(), 16., 1., 30.);
        }
        assert!(text.stats().evictions > 0);
        assert_eq!(initial.caret(Caret::at(sample.len())), end);
        assert_eq!(initial.hit(0., 2.).byte, 0);
    }

    #[test]
    fn reflow_reuses_shaping_and_matches_fresh_layout() {
        let mut text = engine(65536);
        let full = text.paragraph("abcd", 20., 1., 300.);
        let exact = text.paragraph("abcd", 20., 1., full.size.width);
        assert_eq!(exact.lines.len(), 1);
        let narrow = text.paragraph("abcd", 20., 1., full.size.width - 1.);
        assert_eq!(narrow.lines.len(), 2);
        assert_eq!(text.stats().shapes, 1);
        assert_eq!(
            narrow,
            engine(0).paragraph("abcd", 20., 1., full.size.width - 1.)
        );
        let scaled = text.paragraph("abcd", 20., 2., 300.);
        assert_eq!(scaled, engine(0).paragraph("abcd", 20., 2., 300.));
        assert_eq!(text.stats().shapes, 2);
        assert!(Arc::ptr_eq(&scaled, &text.paragraph("abcd", 20., 2., 300.)));
        assert_eq!(text.stats().hits, 1);
        for index in 0..100 {
            text.paragraph(&index.to_string(), 20., 1., 200.);
        }
        assert!(text.stats().evictions > 0);
        assert!(text.stats().bytes <= 65536);
    }
}
