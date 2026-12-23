//! Asynchronous page previews and visible detail for a continuous PDF viewport.
//! Only the worker touches the PDF. The owning UI polls completions after a wake.
#![forbid(unsafe_code)]

#[cfg(feature = "declarative")]
mod declarative;
mod plan;
mod view;
mod worker;
pub use view::{PdfAction, PdfView, TextPoint, TextRange, Zoom};

use {
    plan::{Key, Pages, Placement},
    std::collections::VecDeque,
    syna_assets::BitmapCache,
    syna_core::Bitmap,
    syna_pdf::PageSize,
    worker::{Job, Reply, Worker},
};

/// Physical pixels in a document with centered pages and 12-point vertical gaps.
/// Scale is pixels per PDF point. Negative offsets allow centering a small page.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Viewport {
    pub origin: [f64; 2],
    pub extent: [u32; 2],
    pub scale: f32,
}

/// Draw in iteration order and clip to the viewport. Clone the bitmap to retain it.
pub struct Layer<'a> {
    pub page: usize,
    pub preview: bool,
    pub position: [f64; 2],
    pub size: [u32; 2],
    pub bitmap: &'a Bitmap,
}

pub struct PdfViewport {
    worker: Worker,
    pages: Option<Pages>,
    cache: BitmapCache<Key>,
    view: Viewport,
    plan: Vec<Placement>,
    thumbnails: core::ops::Range<usize>,
    pending: VecDeque<Key>,
    replacement: Option<Vec<u8>>,
    busy: bool,
    extra: Option<Job>,
    completed: Option<Reply>,
}

impl PdfViewport {
    /// The wake hook runs on the worker. Schedule a call to poll on the UI thread.
    pub fn new(budget: usize, wake: impl Fn() + Send + Sync + 'static) -> Result<Self, String> {
        Ok(Self {
            worker: Worker::new(wake)?,
            pages: None,
            cache: BitmapCache::new(budget),
            view: Viewport {
                origin: [0.; 2],
                extent: [0; 2],
                scale: 1.,
            },
            plan: Vec::new(),
            thumbnails: 0..0,
            pending: VecDeque::new(),
            replacement: None,
            busy: false,
            extra: None,
            completed: None,
        })
    }

    /// Retire the entire previous document, including queued and in-flight work.
    pub fn open(&mut self, bytes: Vec<u8>) -> Result<(), String> {
        self.pages = None;
        self.extra = None;
        self.completed = None;
        self.cache.clear();
        self.plan.clear();
        self.thumbnails = 0..0;
        self.pending.clear();
        self.replacement = Some(bytes);
        self.schedule()
    }

    pub fn sizes(&self) -> &[PageSize] {
        self.pages.as_ref().map_or(&[], |pages| &pages.sizes)
    }

    /// Unscaled document dimensions in points.
    pub fn dimensions(&self) -> Option<[f64; 2]> {
        self.pages.as_ref().map(Pages::dimensions)
    }

    pub fn page_top(&self, page: usize) -> Option<f64> {
        let pages = self.pages.as_ref()?;
        pages.sizes.get(page).map(|_| pages.top(page))
    }

    /// Change the desired working set without queuing intermediate scroll events.
    /// A zero extent cancels outstanding raster requests.
    pub fn update(&mut self, view: Viewport) -> Result<(), String> {
        if !view.scale.is_finite()
            || view.scale <= 0.
            || !view.origin.iter().all(|value| value.is_finite())
        {
            return Err("Invalid PDF viewport".into());
        }
        let mut plan = match &self.pages {
            Some(pages) => pages.plan(view, self.cache.budget())?,
            None => Vec::new(),
        };
        if let Some(pages) = &self.pages
            && !self.thumbnails.is_empty()
        {
            let mut remaining =
                self.cache.budget() - plan.iter().map(|layer| layer.key.bytes()).sum::<usize>();
            for page in self.thumbnails.clone() {
                let preview = pages.preview(page, [0.; 2], 1., false)?;
                if plan.iter().any(|layer| layer.key == preview.key) {
                    continue;
                }
                if preview.key.bytes() > remaining {
                    break;
                }
                remaining -= preview.key.bytes();
                plan.push(preview);
            }
        }
        self.view = view;
        self.pending.clear();
        for placement in &plan {
            // Touch all reusable layers before inserting any missing ones. The
            // plan fits the budget, so eviction can only remove old layers.
            if self.cache.get(&placement.key).is_none() {
                self.pending.push_back(placement.key);
            }
        }
        self.plan = plan;
        self.schedule()
    }

    /// Consume at most one result. Returns true when the document or visible
    /// pixels changed. A pending replacement supersedes even a failed load.
    pub fn poll(&mut self) -> Result<bool, String> {
        let Some(reply) = self.worker.take() else {
            return Ok(false);
        };
        self.busy = false;
        if self.replacement.is_some() {
            self.schedule()?;
            return Ok(false);
        }
        match reply {
            reply @ (Reply::Outline(..)
            | Reply::Found(..)
            | Reply::Indexed(..)
            | Reply::Rewritten(..)
            | Reply::Exported(..)) => {
                self.completed = Some(reply);
                self.schedule()?;
                Ok(false)
            }
            Reply::Opened(result) => {
                self.pages = Some(result?);
                self.update(self.view)?;
                Ok(true)
            }
            Reply::Painted(key, result) => {
                let mut changed = Ok(false);
                if let Some(placement) = self.plan.iter().find(|placement| placement.key == key) {
                    self.pending.retain(|pending| *pending != key);
                    changed = result.and_then(|bitmap| {
                        self.cache.insert(key, bitmap)?;
                        Ok(placement.visible || self.thumbnails.contains(&key.page))
                    });
                }
                self.schedule()?;
                changed
            }
        }
    }

    fn schedule(&mut self) -> Result<(), String> {
        if self.busy {
            return Ok(());
        }
        let Some(job) = self
            .replacement
            .take()
            .map(Job::Open)
            .or_else(|| self.pending.pop_front().map(Job::Paint))
            .or_else(|| self.extra.take())
        else {
            return Ok(());
        };
        self.worker.submit(job)?;
        self.busy = true;
        Ok(())
    }

    pub fn busy(&self) -> bool {
        self.busy
    }

    pub fn cached_bytes(&self) -> usize {
        self.cache.used_bytes()
    }

    pub fn visit(&self, mut draw: impl FnMut(Layer<'_>)) {
        for placement in &self.plan {
            if placement.visible
                && let Some(bitmap) = self.cache.peek(&placement.key)
            {
                draw(Layer {
                    page: placement.key.page,
                    preview: placement.preview,
                    position: placement.position,
                    size: placement.size,
                    bitmap,
                });
            }
        }
    }
}
