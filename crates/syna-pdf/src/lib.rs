//! Host-independent PDF operations. Page indices start at zero. Positions
//! use displayed page points from the top left after cropping and rotation.
//! Use trusted inputs. Output limits do not bound PDF interpreter work.
#![forbid(unsafe_code)]

use {
    hayro::{
        RenderCache,
        hayro_interpret::util::TransformExt,
        hayro_syntax::{
            Pdf,
            page::{Page, Rotation},
        },
        kurbo::{Affine, Rect},
        vello_cpu::{
            PixmapMut, RasterizerSettings, RenderContext, Resources, TargetInit,
            color::palette::css::WHITE,
        },
    },
    lopdf::{Object, Stream, decode_text_string, dictionary, text_string},
    std::sync::OnceLock,
};

const CONTENT_LIMIT: usize = 32 * 1024 * 1024;

pub struct Document {
    pdf: Pdf,
    destinations: OnceLock<index::Destinations>,
    objects: OnceLock<Result<lopdf::Document, String>>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PageSize {
    pub width: f32,
    pub height: f32,
}

impl PageSize {
    /// Round down as in Hayro, keeping a single pixel for thin page previews.
    pub fn pixels(self, scale: f32) -> Result<[u32; 2], String> {
        let dimensions = [self.width * scale, self.height * scale];
        if !dimensions
            .iter()
            .all(|value| *value > 0. && *value < u32::MAX as f32)
        {
            return Err("Invalid raster dimensions".into());
        }
        Ok(dimensions.map(|value| (value as u32).max(1)))
    }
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
            destinations: OnceLock::new(),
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
        let [width, height] = self.size(index)?.pixels(scale)?;
        let extent = [
            u16::try_from(width).map_err(|_| "page too wide")?,
            u16::try_from(height).map_err(|_| "page too tall")?,
        ];
        self.render_region(index, scale, [0, 0], extent, max_bytes)
    }

    /// Rasterize a rectangle directly in scaled page pixels. The origin is
    /// relative to the top left of the displayed (cropped and rotated) page.
    pub fn render_region(
        &self,
        index: usize,
        scale: f32,
        origin: [u32; 2],
        extent: [u16; 2],
        max_bytes: usize,
    ) -> Result<Raster, String> {
        let dimensions = self.size(index)?.pixels(scale)?;
        for axis in 0..2 {
            if extent[axis] == 0
                || origin[axis]
                    .checked_add(u32::from(extent[axis]))
                    .is_none_or(|end| end > dimensions[axis])
            {
                return Err("Region outside page".into());
            }
        }
        let [width, height] = extent;
        let bytes = (usize::from(width) * usize::from(height))
            .checked_mul(4)
            .filter(|&bytes| bytes <= max_bytes)
            .ok_or("Raster exceeds budget")?;
        let page = self.page(index)?;
        let transform = Affine::translate((-f64::from(origin[0]), -f64::from(origin[1])))
            * Affine::scale(f64::from(scale))
            * page.initial_transform(true).to_kurbo();
        let mut context = RenderContext::new(width, height);
        hayro::render_into(
            page,
            &RenderCache::new(),
            &Default::default(),
            &Default::default(),
            &mut context,
            transform,
        );
        context.flush();
        let mut rgba = vec![0; bytes];
        context.render_with(
            PixmapMut::new(width, height, &mut rgba).unwrap(),
            &mut Resources::default(),
            RasterizerSettings {
                target_init: TargetInit::Clear(WHITE),
                ..Default::default()
            },
        );
        Ok(Raster {
            width,
            height,
            rgba,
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
        self.rewrite(|objects| {
            let id = objects.page_iter().nth(index).ok_or("Missing page")?;
            edit(objects, id)
        })
    }

    fn rewrite(
        &self,
        edit: impl FnOnce(&mut lopdf::Document) -> Result<(), String>,
    ) -> Result<Vec<u8>, String> {
        let mut objects = self.objects()?.clone();
        if objects.is_encrypted() || objects.was_encrypted() {
            return Err("Cannot edit an encrypted PDF".into());
        }
        edit(&mut objects)?;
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
        self.export(&[Annotation {
            page: index,
            bounds,
            comment: comment.into(),
            kind: Mark::Rectangle,
        }])
    }

    /// Save a separate copy. All new marks share a single serialization.
    pub fn export(&self, annotations: &[Annotation]) -> Result<Vec<u8>, String> {
        if annotations.is_empty() {
            return Ok(self.pdf.data().as_ref().to_vec());
        }
        self.rewrite(|objects| {
            let ids: Vec<_> = objects.page_iter().collect();
            let mut updates = std::collections::BTreeMap::new();
            for annotation in annotations {
                let index = annotation.page;
                let id = *ids.get(index).ok_or("Missing page")?;
                annotation.validate(self.size(index)?)?;
                let [left, top, right, bottom] = annotation.bounds;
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
                let reference = annotation.write(objects, rect);
                updates
                    .entry(id)
                    .or_insert_with(Vec::new)
                    .push(Object::Reference(reference));
            }
            for (id, mut additions) in updates {
                let page = objects
                    .get_dictionary(id)
                    .map_err(|error| error.to_string())?;
                if page.has(b"Annots") {
                    let mut existing = page
                        .get_deref(b"Annots", objects)
                        .and_then(Object::as_array)
                        .map_err(|error| error.to_string())?
                        .clone();
                    existing.append(&mut additions);
                    additions = existing;
                }
                objects
                    .get_dictionary_mut(id)
                    .map_err(|error| error.to_string())?
                    .set("Annots", additions);
            }
            Ok(())
        })
    }
}

mod index;
pub use index::{GlyphBox, Link, PageIndex};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mark {
    Rectangle,
    Highlight,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Annotation {
    pub page: usize,
    /// Left, top, right, bottom in displayed page points.
    pub bounds: [f32; 4],
    pub kind: Mark,
    pub comment: String,
}

impl Annotation {
    // Include a normal appearance so readers need no fallback drawing.
    fn write(&self, objects: &mut lopdf::Document, rect: Rect) -> lopdf::ObjectId {
        let (mut properties, drawing) = match self.kind {
            Mark::Rectangle => (
                dictionary! {
                    "Subtype" => "Square", "C" => vec![1.into(), 0.into(), 0.into()],
                    "BS" => dictionary! { "W" => 2 },
                },
                format!(
                    "1 0 0 RG 2 w 1 1 {} {} re S",
                    rect.width() - 2.,
                    rect.height() - 2.
                ),
            ),
            Mark::Highlight => {
                let quad = [
                    rect.x0, rect.y1, rect.x1, rect.y1, rect.x0, rect.y0, rect.x1, rect.y0,
                ];
                (
                    dictionary! {
                        "Subtype" => "Highlight", "C" => vec![1.into(), 0.85.into(), 0.into()],
                        "QuadPoints" => quad.map(Object::from).to_vec(),
                    },
                    format!(
                        "/Tint gs 1 0.85 0 rg 0 0 {} {} re f",
                        rect.width(),
                        rect.height()
                    ),
                )
            }
        };
        let appearance = objects.add_object(Stream::new(
            dictionary! {
                "Type" => "XObject", "Subtype" => "Form",
                "BBox" => vec![0.into(), 0.into(), rect.width().into(), rect.height().into()],
                "Resources" => dictionary! { "ExtGState" => dictionary! { "Tint" => dictionary! { "ca" => 0.35 } } },
            },
            drawing.into_bytes(),
        ));
        properties.set("Type", "Annot");
        properties.set("F", 4);
        properties.set(
            "Rect",
            vec![
                rect.x0.into(),
                rect.y0.into(),
                rect.x1.into(),
                rect.y1.into(),
            ],
        );
        properties.set("Contents", text_string(&self.comment));
        properties.set("AP", dictionary! { "N" => appearance });
        objects.add_object(properties)
    }

    pub fn validate(&self, size: PageSize) -> Result<(), String> {
        let [left, top, right, bottom] = self.bounds;
        let minimum = if self.kind == Mark::Rectangle {
            4.
        } else {
            f32::EPSILON
        };
        if left >= 0.
            && top >= 0.
            && right <= size.width
            && bottom <= size.height
            && right - left >= minimum
            && bottom - top >= minimum
        {
            Ok(())
        } else {
            Err("Invalid annotation rectangle".into())
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Bookmark {
    pub title: String,
    /// Zero-based page and nesting depth.
    pub page: usize,
    pub depth: usize,
}

impl Document {
    pub fn outline(&self) -> Result<Vec<Bookmark>, String> {
        let objects = self.objects()?;
        if !objects
            .catalog()
            .map_err(|error| error.to_string())?
            .has(b"Outlines")
        {
            return Ok(Vec::new());
        }
        let toc = match objects.get_toc() {
            Ok(toc) => toc,
            Err(lopdf::Error::NoOutline) => return Ok(Vec::new()),
            Err(error) => return Err(error.to_string()),
        };
        Ok(toc
            .toc
            .into_iter()
            .filter(|entry| (1..=self.page_count()).contains(&entry.page))
            .map(|entry| Bookmark {
                title: entry.title,
                page: entry.page - 1,
                depth: entry.level.saturating_sub(1),
            })
            .collect())
    }
}
