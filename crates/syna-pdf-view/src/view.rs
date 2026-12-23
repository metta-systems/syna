mod accessibility;
mod edits;
mod input;
mod overlay;
mod text;
pub use text::{TextPoint, TextRange};

use {
    super::{PdfViewport, Viewport, plan::Pages},
    crate::worker::Reply,
    std::sync::Arc,
    syna_core::{Attached, Entity, PaintStyle, Rect},
    syna_input::{Button, Interactive},
    syna_layout_absolute::{Absolute, AbsolutePlacement},
    syna_layout_viewport::PanZoom,
    syna_widgets::{Container, Ui},
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Zoom {
    FitWidth,
    FitPage,
    Manual,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum PdfAction {
    FitWidth,
    FitPage,
    /// Relative factor at a view-local logical position.
    ZoomBy {
        factor: f64,
        position: [f64; 2],
    },
    /// Logical distances, positive right and down.
    Pan([f64; 2]),
    GoTo(usize),
    Previous,
    Next,
}

#[derive(Clone, Copy)]
struct Position {
    geometry: PanZoom,
    page: usize,
    zoom: Zoom,
}

fn fit_page(pages: &Pages, page: usize, extent: [f64; 2]) -> f64 {
    let size = pages.sizes[page];
    (extent[0] / f64::from(size.width)).min(extent[1] / f64::from(size.height))
}

impl Position {
    fn resize(previous: Option<Self>, pages: &Pages, extent: [f64; 2]) -> Result<Self, String> {
        let content = pages.dimensions();
        let width_scale = extent[0] / content[0];
        let Some(mut position) = previous else {
            return Ok(Self {
                geometry: PanZoom::new(content, extent, width_scale)
                    .ok_or("invalid document geometry")?,
                page: 0,
                zoom: Zoom::FitWidth,
            });
        };
        let scale = match position.zoom {
            Zoom::FitWidth => width_scale,
            Zoom::FitPage => fit_page(pages, position.page, extent),
            Zoom::Manual => position.geometry.scale(),
        };
        position.geometry = position
            .geometry
            .resized(extent, scale)
            .ok_or("invalid resize")?;
        Ok(position)
    }

    fn apply(&mut self, pages: &Pages, extent: [f64; 2], action: PdfAction) -> Result<(), String> {
        let center = self.geometry.center();
        match action {
            PdfAction::Pan(delta) => {
                self.geometry.pan(delta);
                self.page = pages.page_at(self.geometry.content_at(center)[1]);
            }
            PdfAction::ZoomBy { position, factor } => {
                if !factor.is_finite() || factor <= 0. {
                    return Err("invalid zoom factor".into());
                }
                let scale = self.geometry.scale() * factor;
                self.geometry = self
                    .geometry
                    .zoom_at(scale, position)
                    .ok_or("invalid zoom")?;
                self.zoom = Zoom::Manual;
                self.page = pages.page_at(self.geometry.content_at(center)[1]);
            }
            PdfAction::FitWidth => {
                self.zoom = Zoom::FitWidth;
                self.geometry = self
                    .geometry
                    .zoom_at(extent[0] / pages.dimensions()[0], center)
                    .ok_or("invalid width")?;
            }
            navigation => {
                match navigation {
                    PdfAction::Previous => self.page = self.page.saturating_sub(1),
                    PdfAction::Next => self.page = (self.page + 1).min(pages.sizes.len() - 1),
                    PdfAction::GoTo(page) if page < pages.sizes.len() => self.page = page,
                    PdfAction::FitPage => self.zoom = Zoom::FitPage,
                    _ => return Err("page out of range".into()),
                }
                if self.zoom == Zoom::FitPage {
                    self.geometry = self
                        .geometry
                        .zoom_at(fit_page(pages, self.page, extent), center)
                        .ok_or("invalid page size")?;
                }
                // Align tall pages at the top and center short ones.
                let offset = (f64::from(pages.sizes[self.page].height) / 2.)
                    .min(center[1] / self.geometry.scale());
                self.geometry.place(
                    [pages.dimensions()[0] / 2., pages.top(self.page) + offset],
                    center,
                );
            }
        }
        Ok(())
    }
}

/// A retained, continuously scrolling PDF surface. Route focused keys and
/// hit-tested host events through input. Poll on the owning UI after each wake.
pub struct PdfView {
    root: Container,
    layers: Vec<Entity>,
    overlays: Vec<Entity>,
    text: text::Text,
    history: edits::History,
    outline: Option<Vec<syna_pdf::Bookmark>>,
    request_outline: bool,
    #[cfg(feature = "declarative")]
    pub(crate) wake: Option<super::declarative::Wake>,
    gesture: input::Gesture,
    renderer: PdfViewport,
    bounds: Rect,
    density: f64,
    position: Option<Position>,
    drag: Option<(Button, [f32; 2])>,
}

impl PdfView {
    pub fn mount(
        ui: &mut Ui,
        parent: Container,
        budget: usize,
        wake: impl Fn() + Send + Sync + 'static,
    ) -> Result<Self, String> {
        let renderer = PdfViewport::new(budget, wake)?;
        let root = parent.child(ui, Absolute::default());
        ui.world.insert(root.0, Interactive::default()).unwrap();
        Ok(Self {
            root,
            renderer,
            layers: Vec::new(),
            overlays: Vec::new(),
            text: Default::default(),
            history: Default::default(),
            outline: None,
            request_outline: false,
            #[cfg(feature = "declarative")]
            wake: None,
            gesture: Default::default(),
            bounds: Rect::default(),
            density: 1.,
            position: None,
            drag: None,
        })
    }

    pub fn root(&self) -> Entity {
        self.root.0
    }

    pub fn unmount(self, ui: &mut Ui) {
        ui.world.despawn(self.root());
    }

    pub fn open(&mut self, ui: &mut Ui, bytes: Vec<u8>) -> Result<(), String> {
        self.position = None;
        self.text = Default::default();
        self.history = Default::default();
        self.outline = None;
        self.request_outline = false;
        self.gesture = Default::default();
        self.drag = None;
        self.renderer.open(bytes)?;
        self.renderer.update(Viewport {
            origin: [0.; 2],
            extent: [0; 2],
            scale: 1.,
        })?;
        self.sync(ui);
        self.index_next()
    }

    pub fn page_count(&self) -> usize {
        self.renderer.sizes().len()
    }

    pub fn page(&self) -> Option<usize> {
        self.position.map(|position| position.page)
    }

    pub fn zoom(&self) -> Option<Zoom> {
        self.position.map(|position| position.zoom)
    }

    pub fn geometry(&self) -> Option<PanZoom> {
        self.position.map(|position| position.geometry)
    }

    pub fn busy(&self) -> bool {
        self.renderer.busy()
    }

    pub fn poll(&mut self, ui: &mut Ui) -> Result<bool, String> {
        let changed = self.renderer.poll()?;
        if let Some(reply) = self.renderer.completed.take() {
            match reply {
                Reply::Outline(result) => {
                    self.request_outline = false;
                    self.index_next()?;
                    self.outline = Some(result?);
                    return Ok(true);
                }
                Reply::Found(page, query, result) => {
                    let current = Arc::ptr_eq(&self.text.query, &query) && page == self.text.next;
                    if current {
                        self.text.next += 1;
                        match result {
                            Ok(hits) => self.text.hits.extend(hits),
                            Err(error) => {
                                self.index_next()?;
                                return Err(error);
                            }
                        }
                        if self.visible().any(|visible| visible == page) {
                            self.overlay(ui);
                        }
                    }
                    self.index_next()?;
                    return Ok(current);
                }
                Reply::Indexed(page, result) => {
                    match result {
                        Ok(index) => {
                            self.text.pages.insert(page, Arc::new(index));
                        }
                        Err(error) => {
                            self.text.failed.insert(page);
                            self.index_next()?;
                            return Err(error);
                        }
                    }
                    self.index_next()?;
                    if self.visible().any(|visible| visible == page) {
                        if let Some(position) = self.gesture.pending.take() {
                            self.extend(ui, position)?;
                        }
                        self.reveal_match(ui)?;
                        return Ok(true);
                    }
                    return Ok(false);
                }
                Reply::Exported(result) => {
                    self.history.exporting = false;
                    self.history.output = Some(result);
                }
                Reply::Rewritten(result) => {
                    if let Err(error) = self.history.finish(result) {
                        self.index_next()?;
                        return Err(error);
                    }
                    let query = core::mem::take(&mut self.text.query);
                    self.text = Default::default();
                    self.text.query = query;
                    self.gesture = Default::default();
                    self.renderer.cache.clear();
                    self.renderer.update(self.renderer.view)?;
                    self.sync(ui);
                }
                _ => unreachable!(),
            }
            self.index_next()?;
            return Ok(true);
        }
        if changed {
            if self.position.is_none() {
                self.resize(ui, self.bounds, self.density)?;
            } else {
                self.sync(ui);
            }
        }
        self.index_next()?;
        Ok(changed)
    }

    /// The allocated rectangle in logical surface coordinates and pixels per
    /// logical unit. A collapsed view suspends rendering without losing position.
    pub fn resize(&mut self, ui: &mut Ui, bounds: Rect, density: f64) -> Result<(), String> {
        let extent = [bounds.size.width, bounds.size.height].map(f64::from);
        if !bounds.x.is_finite()
            || !bounds.y.is_finite()
            || !density.is_finite()
            || density <= 0.
            || !extent
                .iter()
                .all(|length| *length >= 0. && *length * density <= f64::from(u32::MAX))
        {
            return Err("invalid PDF surface".into());
        }
        if self.position.is_some() && self.bounds == bounds && density == self.density {
            return Ok(());
        }
        if extent.contains(&0.) {
            self.renderer.update(Viewport {
                origin: [0.; 2],
                extent: [0; 2],
                scale: 1.,
            })?;
            self.drag = None;
        } else if let Some(pages) = &self.renderer.pages {
            let position = if bounds.size == self.bounds.size
                && let Some(previous) = self.position
            {
                previous
            } else {
                Position::resize(self.position, pages, extent)?
            };
            self.request(position, extent, density)?;
        }
        self.gesture.pending = None;
        self.bounds = bounds;
        self.density = density;
        ui.world.set(self.root(), PaintStyle::CLIP, bounds).unwrap();
        self.sync(ui);
        self.index_next()
    }

    fn request(
        &mut self,
        position: Position,
        extent: [f64; 2],
        density: f64,
    ) -> Result<(), String> {
        let geometry = position.geometry;
        let scale = (geometry.scale() * density) as f32;
        // The worker uses f32 scale. Keep long-document offsets in the
        // same coordinate system and snap tile boundaries to device pixels.
        self.renderer.update(Viewport {
            scale,
            origin: geometry
                .content_at([0.; 2])
                .map(|offset| (offset * f64::from(scale)).round()),
            extent: extent.map(|length| (length * density).round() as u32),
        })?;
        self.position = Some(position);
        Ok(())
    }

    pub fn action(&mut self, ui: &mut Ui, action: PdfAction) -> Result<bool, String> {
        let Some(mut position) = self.position else {
            return Ok(false);
        };
        let extent = [self.bounds.size.width, self.bounds.size.height].map(f64::from);
        if extent.contains(&0.) {
            return Ok(false);
        }
        self.gesture.pending = None;
        self.text.reveal = false;
        position.apply(self.renderer.pages.as_ref().unwrap(), extent, action)?;
        self.request(position, extent, self.density)?;
        self.sync(ui);
        self.index_next()?;
        Ok(true)
    }

    fn sync(&mut self, ui: &mut Ui) {
        let mut count = 0;
        self.renderer.visit(|layer| {
            if count == self.layers.len() {
                // Appended tiles must paint below all interaction overlays.
                for entity in self.overlays.drain(..) {
                    ui.world.despawn(entity);
                }
                let entity = ui.world.spawn();
                ui.world.attach(self.root.0, entity).unwrap();
                self.layers.push(entity);
            }
            let entity = self.layers[count];
            count += 1;
            let [left, top] = layer
                .position
                .map(|value| Some((value / self.density) as f32));
            let [width, height] = layer
                .size
                .map(|value| Some((f64::from(value) / self.density) as f32));
            let placement = AbsolutePlacement {
                left,
                top,
                width,
                height,
                ..Default::default()
            };
            let slot = Attached::<AbsolutePlacement>::VALUE;
            if ui
                .world
                .resolve(entity, slot)
                .is_none_or(|current| current.value != placement)
            {
                ui.world.set(entity, slot, placement).unwrap();
            }
            // Publishing one more tile must not dirty all previous bitmaps.
            if ui
                .world
                .resolve(entity, PaintStyle::BITMAP)
                .is_none_or(|current| !Arc::ptr_eq(&current.value.pixels, &layer.bitmap.pixels))
            {
                ui.world
                    .set(entity, PaintStyle::BITMAP, layer.bitmap.clone())
                    .unwrap();
            }
        });
        for entity in self.layers.drain(count..) {
            ui.world.despawn(entity);
        }
        self.overlay(ui);
    }
}

impl PdfView {
    pub fn request_outline(&mut self) -> Result<(), String> {
        if self.outline.is_none() {
            self.request_outline = true;
            self.index_next()?;
        }
        Ok(())
    }

    pub fn outline(&self) -> Option<&[syna_pdf::Bookmark]> {
        self.outline.as_deref()
    }

    /// Request just the sidebar's visible range. Main viewport layers have priority.
    pub fn request_thumbnails(&mut self, range: core::ops::Range<usize>) -> Result<(), String> {
        if range.start > range.end || range.end > self.page_count() {
            return Err("Invalid thumbnail range".into());
        }
        if self.renderer.thumbnails != range {
            self.renderer.thumbnails = range;
            self.renderer.update(self.renderer.view)?;
        }
        Ok(())
    }

    pub fn thumbnail(&self, page: usize) -> Option<&syna_core::Bitmap> {
        if !self.renderer.thumbnails.contains(&page) {
            return None;
        }
        let key = self
            .renderer
            .pages
            .as_ref()?
            .preview(page, [0.; 2], 1., false)
            .ok()?
            .key;
        self.renderer.cache.peek(&key)
    }
}
