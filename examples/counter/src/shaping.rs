//! Shared desktop and Metta comparison of retained text, before rasterization.
use {
    alloc::sync::Arc,
    syna_core::Rect,
    syna_text::{Paragraph, Text},
};

/// Fold the exact metrics into a short, deterministic guest log record.
struct Signature(u64);

impl Signature {
    fn add(&mut self, value: u32) {
        self.0 = (self.0 ^ u64::from(value)).wrapping_mul(0x100000001b3);
    }

    fn ink(&mut self, bounds: Option<Rect>) {
        self.add(u32::from(bounds.is_some()));
        if let Some(rect) = bounds {
            for metric in [rect.x, rect.y, rect.size.width, rect.size.height] {
                self.add(metric.to_bits());
            }
        }
    }

    fn record(&mut self, paragraph: &Paragraph) {
        self.add(paragraph.missing as u32);
        self.add(paragraph.size.width.to_bits());
        self.add(paragraph.size.height.to_bits());
        self.ink(paragraph.ink);
        self.add(paragraph.lines.len() as u32);
        for line in &paragraph.lines {
            self.add(line.range.start as u32);
            self.add(line.range.end as u32);
            for metric in [line.baseline, line.height, line.advance] {
                self.add(metric.to_bits());
            }
            self.add(line.runs.len() as u32);
            for run in &line.runs {
                self.add(run.font as u32);
                self.add(u32::from(run.rtl));
                self.add(run.size.to_bits());
                self.ink(run.ink);
                self.add(run.glyphs.len() as u32);
                for glyph in &run.glyphs {
                    self.add(glyph.id);
                    for metric in [glyph.x, glyph.y, glyph.advance] {
                        self.add(metric.to_bits());
                    }
                }
            }
        }
    }
}

pub fn replay(sans: &[u8], tamil: &[u8]) -> u64 {
    let mut text = Text::new([sans.into(), tamil.into()], 128 * 1024).unwrap();
    let mut signature = Signature(0xcbf29ce484222325);
    let sample = "Count שלום مرحبا தமிழ்";
    let wide = text.paragraph(sample, 20., 1., 400.);
    assert_eq!(wide.missing, 0);
    assert_eq!(wide.lines.len(), 1);
    let line = &wide.lines[0];
    assert_eq!(line.range, 0..sample.len());
    assert!(line.runs.iter().any(|run| run.font == 0 && run.rtl));
    assert!(
        line.runs
            .iter()
            .any(|run| run.font == 1 && run.ink.is_some())
    );
    signature.record(&wide);

    let narrow = text.paragraph(sample, 20., 1., 100.);
    assert!(narrow.lines.len() > 1);
    assert_eq!(narrow.missing, 0);
    assert!(Arc::ptr_eq(&narrow, &text.paragraph(sample, 20., 1., 100.)));
    assert_eq!(text.stats().shapes, 1);
    assert_eq!(text.stats().layouts, 2);
    signature.record(&narrow);

    let composed = text.paragraph("é", 20., 1., 200.);
    let decomposed = text.paragraph("e\u{301}", 20., 1., 200.);
    assert_eq!(composed.size, decomposed.size);
    signature.record(&composed);
    signature.record(&decomposed);
    let missing = text.paragraph("\u{10ffff}", 20., 1., 200.);
    assert_eq!(missing.missing, 1);
    assert!(missing.ink.is_some());
    signature.record(&missing);

    let heading = super::widgets::replay_with_text(Some(text)).expect("shaped counter heading");
    assert_eq!(heading.missing, 0);
    assert!(heading.ink.is_some());
    assert_eq!(heading.lines[0].range, 0.."Cuenta".len());
    signature.record(&heading);
    signature.0
}

#[test]
fn desktop_replay_is_stable_across_fresh_font_stacks() {
    let sans = include_bytes!("../../common/fonts/DejaVuSans.ttf");
    let tamil = include_bytes!("../../common/fonts/NotoSansTamil.ttf");
    assert_eq!(replay(sans, tamil), replay(sans, tamil));
}
