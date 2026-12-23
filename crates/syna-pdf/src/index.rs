use {
    super::{Document, Rect, TransformExt},
    core::ops::Range,
    hayro::{
        hayro_interpret::{
            BlendMode, ClipPath, Context, Device, DrawMode, DrawProps, Image, ImageDrawProps,
            InterpreterCache, InterpreterSettings, SoftMask,
            font::{Glyph, GlyphRun},
            hayro_cmap::BfString,
            interpret_page,
        },
        kurbo::{BezPath, Point},
    },
    lopdf::{Object, ObjectId},
    std::collections::BTreeMap,
};

#[derive(Debug)]
pub struct GlyphBox {
    pub bytes: Range<usize>,
    /// Baseline advance in displayed points for rotated hit testing.
    pub advance: [f32; 2],
    pub bounds: [f32; 4],
}

#[derive(Debug)]
pub struct Link {
    pub bounds: [f32; 4],
    pub page: usize,
    pub target: Option<[f32; 2]>,
}

#[derive(Default, Debug)]
pub struct PageIndex {
    pub text: String,
    pub glyphs: Vec<GlyphBox>,
    pub links: Vec<Link>,
}

fn bounds(rect: Rect) -> [f32; 4] {
    [rect.x0, rect.y0, rect.x1, rect.y1].map(|n| n as f32)
}

struct Collector {
    index: PageIndex,
    crop: Rect,
    previous: Option<(Point, Point)>,
    filled: Option<(hayro::kurbo::Affine, u32, usize)>,
}

impl Device<'_> for Collector {
    fn draw_path(&mut self, _: &BezPath, _: DrawProps<'_>, _: &DrawMode) {}

    fn push_clip_path(&mut self, _: &ClipPath) {}

    fn push_transparency_group(
        &mut self,
        _: f32,
        _: Option<SoftMask<'_>>,
        _: BlendMode,
        _: bool,
        _: bool,
    ) {
    }

    fn draw_image(&mut self, _: Image<'_, '_>, _: ImageDrawProps<'_>) {}

    fn pop_clip(&mut self) {}

    fn pop_transparency_group(&mut self) {}

    fn draw_glyph_run(&mut self, run: &GlyphRun<'_, '_>, props: DrawProps<'_>, mode: &DrawMode) {
        // A fill-and-stroke operation visits the same run twice.
        let run_key = run.glyphs().first().map(|glyph| {
            (
                props.transform * glyph.transform(),
                glyph.char_code(),
                run.glyphs().len(),
            )
        });
        if matches!(mode, DrawMode::Stroke(_)) && self.filled.take() == run_key {
            return;
        }
        self.filled = if matches!(mode, DrawMode::Fill(_)) {
            run_key
        } else {
            None
        };
        for glyph in run.glyphs() {
            let transform = props.transform * glyph.transform();
            let width = match &**glyph {
                Glyph::Outline(outline) => outline.advance_width(),
                _ => None,
            }
            .unwrap_or(500.)
            .max(1.);
            let origin = transform * Point::ZERO;
            let end = transform * Point::new(width.into(), 0.);
            // Use an em box so spaces and descenders can also be selected.
            let rect = transform
                .transform_rect_bbox(Rect::new(0., -200., width.into(), 800.))
                .intersect(self.crop);
            if rect.is_zero_area() || !rect.is_finite() {
                continue;
            }
            if let Some((start, previous_end)) = self.previous {
                let baseline = previous_end - start;
                let gap = origin - previous_end;
                let em = (transform * Point::new(0., 1000.) - origin).hypot();
                let length = baseline.hypot();
                if gap.cross(baseline).abs() > 0.5 * em * length || gap.dot(baseline) < -em * length
                {
                    self.index.text.push('\n');
                } else if gap.dot(baseline) > 0.18 * em * length && !self.index.text.ends_with(' ')
                {
                    self.index.text.push(' ');
                }
            }
            self.previous = Some((origin, end));
            let start = self.index.text.len();
            match glyph.as_unicode() {
                Some(BfString::Char(value)) => self.index.text.push(value),
                Some(BfString::String(value)) => self.index.text.push_str(&value),
                None => self.index.text.push('�'),
            }
            self.index.glyphs.push(GlyphBox {
                bytes: start..self.index.text.len(),
                advance: [(end.x - origin.x) as f32, (end.y - origin.y) as f32],
                bounds: bounds(rect),
            });
        }
    }
}

impl Document {
    /// Content stream order. Coordinates use displayed PDF points, including
    /// crop and rotation. No OCR or reconstruction of multi-column layouts.
    pub fn page_index(&self, index: usize) -> Result<PageIndex, String> {
        let page = self.page(index)?;
        let size = self.size(index)?;
        let crop = Rect::new(0., 0., size.width.into(), size.height.into());
        let cache = InterpreterCache::new();
        let transform = page.initial_transform(true).to_kurbo();
        let mut context = Context::new(
            transform,
            crop,
            &cache,
            page.xref(),
            InterpreterSettings {
                render_content: hayro::hayro_interpret::RenderContent::PAGE,
                ..Default::default()
            },
        );
        let mut collector = Collector {
            index: PageIndex::default(),
            crop,
            previous: None,
            filled: None,
        };
        interpret_page(page, &mut context, &mut collector);
        if page.raw().contains_key(b"Annots") {
            let objects = self.objects()?;
            let destinations = self
                .destinations
                .get_or_init(|| Destinations::read(objects));
            let id = destinations.ids[index];
            for entry in objects
                .get_page_annotations(id)
                .map_err(|error| error.to_string())?
            {
                if entry.get(b"Subtype").and_then(Object::as_name).ok() != Some(b"Link") {
                    continue;
                }
                let destination = entry.get_deref(b"Dest", objects).ok().or_else(|| {
                    let action = entry.get_deref(b"A", objects).ok()?.as_dict().ok()?;
                    if action.get(b"S").ok()?.as_name().ok()? != b"GoTo" {
                        return None;
                    }
                    action.get_deref(b"D", objects).ok()
                });
                let Some((page, array)) =
                    destination.and_then(|value| destinations.resolve(value, objects))
                else {
                    continue;
                };
                let Ok(rect) = entry.get_deref(b"Rect", objects).and_then(Object::as_array) else {
                    continue;
                };
                let Ok(values) = rect
                    .iter()
                    .map(Object::as_float)
                    .collect::<Result<Vec<_>, _>>()
                else {
                    continue;
                };
                let [left, top, right, bottom] = values.as_slice() else {
                    continue;
                };
                let rect = transform
                    .transform_rect_bbox(
                        Rect::new(
                            (*left).into(),
                            (*top).into(),
                            (*right).into(),
                            (*bottom).into(),
                        )
                        .abs(),
                    )
                    .intersect(crop);
                if rect.is_zero_area() {
                    continue;
                }
                let target = match array {
                    [_, Object::Name(kind), x, y, ..] if kind == b"XYZ" => {
                        x.as_float().ok().zip(y.as_float().ok()).map(|(x, y)| {
                            let point = self.pdf.pages()[page].initial_transform(true).to_kurbo()
                                * Point::new(x.into(), y.into());
                            [point.x as f32, point.y as f32]
                        })
                    }
                    _ => None,
                };
                collector.index.links.push(Link {
                    page,
                    bounds: bounds(rect),
                    target,
                });
            }
        }
        Ok(collector.index)
    }
}

/// Page references and name trees are document-wide. Resolve them only once.
pub(super) struct Destinations {
    ids: Vec<ObjectId>,
    pages: BTreeMap<ObjectId, usize>,
    names: BTreeMap<Vec<u8>, ObjectId>,
}

impl Destinations {
    fn read(objects: &lopdf::Document) -> Self {
        let ids: Vec<_> = objects.page_iter().collect();
        let pages = ids
            .iter()
            .copied()
            .enumerate()
            .map(|(index, id)| (id, index))
            .collect();
        let mut names = BTreeMap::new();
        if let Ok(catalog) = objects.catalog()
            && let Ok(tree) = catalog
                .get_deref(b"Names", objects)
                .and_then(Object::as_dict)
            && let Ok(dests) = tree.get_deref(b"Dests", objects).and_then(Object::as_dict)
        {
            let mut entries = Default::default();
            if objects.get_named_destinations(dests, &mut entries).is_ok() {
                for (name, destination) in entries {
                    if let Ok(id) = destination.page().and_then(Object::as_reference) {
                        names.insert(name, id);
                    }
                }
            }
        }
        Self { ids, pages, names }
    }

    fn resolve<'a>(
        &self,
        value: &'a Object,
        objects: &'a lopdf::Document,
    ) -> Option<(usize, &'a [Object])> {
        let value = match value {
            Object::String(name, _) => return Some((*self.pages.get(self.names.get(name)?)?, &[])),
            Object::Name(name) => objects
                .catalog()
                .ok()?
                .get_deref(b"Dests", objects)
                .ok()?
                .as_dict()
                .ok()?
                .get_deref(name, objects)
                .ok()?,
            _ => value,
        };
        let array = match value {
            Object::Dictionary(dictionary) => {
                dictionary.get_deref(b"D", objects).ok()?.as_array().ok()?
            }
            _ => value.as_array().ok()?,
        };
        let id = array.first()?.as_reference().ok()?;
        Some((*self.pages.get(&id)?, array))
    }
}
