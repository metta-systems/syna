//! Host-independent PDF operations. Page indices start at zero. Positions
//! use displayed page points from the top left after cropping and rotation.
//! Use trusted inputs. Output limits do not bound PDF interpreter work.
#![forbid(unsafe_code)]

use {
    hayro::{
        PixmapSettings, RenderCache,
        hayro_interpret::util::TransformExt,
        hayro_syntax::{
            Pdf,
            page::{Page, Rotation},
        },
        kurbo::Rect,
        vello_cpu::color::palette::css::WHITE,
    },
    lopdf::{Object, Stream, decode_text_string, dictionary, text_string},
    std::sync::OnceLock,
};

const CONTENT_LIMIT: usize = 32 * 1024 * 1024;

pub struct Document {
    pdf: Pdf,
    objects: OnceLock<Result<lopdf::Document, String>>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PageSize {
    pub width: f32,
    pub height: f32,
}

pub struct Raster {
    pub width: u16,
    pub height: u16,
    pub rgba: Vec<u8>,
}

impl Document {
    pub fn open(bytes: Vec<u8>) -> Result<Self, String> {
        let pdf = Pdf::new(bytes).map_err(|error| format!("Cannot open PDF: {error:?}"))?;
        if pdf.pages().is_empty() {
            return Err("PDF has no pages".into());
        }
        Ok(Self {
            pdf,
            objects: OnceLock::new(),
        })
    }

    pub fn page_count(&self) -> usize {
        self.pdf.pages().len()
    }

    fn page(&self, index: usize) -> Result<&Page<'_>, String> {
        self.pdf
            .pages()
            .get(index)
            .ok_or_else(|| format!("Unknown page index {index}"))
    }

    pub fn size(&self, index: usize) -> Result<PageSize, String> {
        let (width, height) = self.page(index)?.render_dimensions();
        if ![width, height]
            .iter()
            .all(|value| value.is_finite() && *value > 0.)
        {
            return Err("Invalid page dimensions".into());
        }
        Ok(PageSize { width, height })
    }

    /// Reject requests outside the caller's RGBA budget before rasterizing.
    pub fn render(&self, index: usize, scale: f32, max_bytes: usize) -> Result<Raster, String> {
        let size = self.size(index)?;
        let width = size.width * scale;
        let height = size.height * scale;
        if ![width, height]
            .iter()
            .all(|value| (1.0..=u16::MAX as f32).contains(value))
            || width as usize * height as usize > max_bytes / 4
        {
            return Err("Page raster exceeds budget or has invalid dimensions".into());
        }
        let pixels = hayro::render(
            self.page(index)?,
            &RenderCache::new(),
            &Default::default(),
            &Default::default(),
            &PixmapSettings {
                x_scale: scale,
                y_scale: scale,
                bg_color: WHITE,
            },
        );
        Ok(Raster {
            width: pixels.width(),
            height: pixels.height(),
            rgba: pixels.data_as_u8_slice().to_vec(),
        })
    }

    fn objects(&self) -> Result<&lopdf::Document, String> {
        self.objects
            .get_or_init(|| {
                let objects = lopdf::Document::load_mem(self.pdf.data().as_ref())
                    .map_err(|error| error.to_string())?;
                if objects.get_pages().len() != self.page_count() {
                    return Err("Inconsistent page tree".into());
                }
                Ok(objects)
            })
            .as_ref()
            .map_err(Clone::clone)
    }

    /// Best-effort plain text in content stream order, without OCR.
    pub fn text(&self, index: usize) -> Result<String, String> {
        self.page(index)?;
        self.objects()?
            .extract_text_with_limit(&[index as u32 + 1], CONTENT_LIMIT)
            .map_err(|error| error.to_string())
    }

    /// Annotation comments in page order, skipping entries without text.
    pub fn comments(&self, index: usize) -> Result<Vec<String>, String> {
        self.page(index)?;
        let objects = self.objects()?;
        let id = objects.page_iter().nth(index).ok_or("Missing page")?;
        objects
            .get_page_annotations(id)
            .map_err(|error| error.to_string())?
            .into_iter()
            .filter(|entry| entry.has(b"Contents"))
            .map(|entry| {
                entry
                    .get_deref(b"Contents", objects)
                    .and_then(decode_text_string)
                    .map_err(|error| error.to_string())
            })
            .collect()
    }

    /// Replace a unique, complete, plain text run and verify the extracted result.
    /// Keeps the existing font and origin. Does not reflow, resize or redact.
    pub fn replace_run(
        &self,
        index: usize,
        original: &str,
        replacement: &str,
    ) -> Result<Vec<u8>, String> {
        let before = self.text(index)?;
        if original.is_empty()
            || original == replacement
            || before.matches(original).count() != 1
            || replacement.chars().any(char::is_control)
        {
            return Err("Expected one unique text run and a different single-line value".into());
        }
        let output = self.edit_page(index, |objects, id| {
            let content = objects
                .get_page_content_with_limit(id, CONTENT_LIMIT)
                .map_err(|error| error.to_string())?;
            let operations =
                lopdf::content::Content::decode(&content).map_err(|error| error.to_string())?;
            if operations
                .operations
                .iter()
                .any(|op| matches!(op.operator.as_str(), "TJ" | "BI"))
            {
                return Err(
                    "Cannot rewrite pages with positioned text arrays or inline images".into(),
                );
            }
            // A stream may be shared by multiple pages. Detach it before rewriting.
            let detached = objects.add_object(Stream::new(dictionary! {}, content));
            objects
                .get_dictionary_mut(id)
                .map_err(|error| error.to_string())?
                .set("Contents", detached);
            objects
                .replace_text(index as u32 + 1, original, replacement, None)
                .map_err(|error| error.to_string())
        })?;
        let edited = Self::open(output)?;
        if edited.text(index)? != before.replacen(original, replacement, 1) {
            return Err("Replacement cannot be represented as a single run in this font".into());
        }
        Ok(edited.pdf.data().as_ref().to_vec())
    }

    fn edit_page(
        &self,
        index: usize,
        edit: impl FnOnce(&mut lopdf::Document, lopdf::ObjectId) -> Result<(), String>,
    ) -> Result<Vec<u8>, String> {
        let mut objects = self.objects()?.clone();
        if objects.is_encrypted() || objects.was_encrypted() {
            return Err("Cannot edit an encrypted PDF".into());
        }
        let id = objects.page_iter().nth(index).ok_or("Missing page")?;
        edit(&mut objects, id)?;
        let mut output = Vec::new();
        objects
            .save_to(&mut output)
            .map_err(|error| error.to_string())?;
        Ok(output)
    }

    /// Export a copy with a clockwise quarter turn. Rewriting can invalidate signatures.
    pub fn rotate_clockwise(&self, index: usize) -> Result<Vec<u8>, String> {
        let degrees = match self.page(index)?.rotation() {
            Rotation::None => 90,
            Rotation::Horizontal => 180,
            Rotation::Flipped => 270,
            Rotation::FlippedHorizontal => 0,
        };
        self.edit_page(index, |objects, id| {
            objects
                .get_dictionary_mut(id)
                .map_err(|error| error.to_string())?
                .set("Rotate", degrees);
            Ok(())
        })
    }

    /// Export a copy with a printable square annotation and Unicode comment.
    /// The rectangle is [left, top, right, bottom] in displayed page points.
    pub fn annotate(
        &self,
        index: usize,
        bounds: [f32; 4],
        comment: &str,
    ) -> Result<Vec<u8>, String> {
        let [left, top, right, bottom] = bounds;
        let size = self.size(index)?;
        if !(left >= 0.
            && top >= 0.
            && right <= size.width
            && bottom <= size.height
            && right - left >= 4.
            && bottom - top >= 4.)
        {
            return Err("Invalid annotation rectangle".into());
        }
        let inverse = self
            .page(index)?
            .initial_transform(true)
            .to_kurbo()
            .inverse();
        let rect = inverse.transform_rect_bbox(Rect::new(
            left.into(),
            top.into(),
            right.into(),
            bottom.into(),
        ));
        self.edit_page(index, |objects, id| {
            let page = objects
                .get_dictionary(id)
                .map_err(|error| error.to_string())?;
            let mut annotations = if page.has(b"Annots") {
                page.get_deref(b"Annots", objects)
                    .and_then(Object::as_array)
                    .map_err(|error| error.to_string())?
                    .clone()
            } else {
                Vec::new()
            };
            // Include the normal appearance so readers need no fallback drawing.
            let drawing = format!(
                "1 0 0 RG 2 w 1 1 {} {} re S",
                rect.width() - 2.,
                rect.height() - 2.
            );
            let appearance = objects.add_object(Stream::new(
                dictionary! {
                    "Type" => "XObject", "Subtype" => "Form",
                    "BBox" => vec![0.into(),0.into(),rect.width().into(),rect.height().into()],
                    "Resources" => dictionary!{},
                },
                drawing.into_bytes(),
            ));
            let annotation = objects.add_object(dictionary! {
                "Type" => "Annot", "Subtype" => "Square", "F" => 4,
                "Rect" => vec![rect.x0.into(),rect.y0.into(),rect.x1.into(),rect.y1.into()],
                "Contents" => text_string(comment), "AP" => dictionary!{"N" => appearance},
                "C" => vec![1.into(),0.into(),0.into()], "BS" => dictionary!{"W" => 2},
            });
            annotations.push(annotation.into());
            objects
                .get_dictionary_mut(id)
                .map_err(|error| error.to_string())?
                .set("Annots", annotations);
            Ok(())
        })
    }
}
