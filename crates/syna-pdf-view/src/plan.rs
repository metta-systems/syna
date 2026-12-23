use {
    super::Viewport,
    syna_layout_viewport::Heights,
    syna_pdf::{Document, PageSize},
};

const TILE: u32 = 512;
const PREVIEW: f32 = 256.;
const GAP: f64 = 12.;

pub(super) struct Pages {
    pub sizes: Vec<PageSize>,
    heights: Heights,
    width: f64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(super) struct Key {
    pub page: usize,
    pub scale_bits: u32,
    pub origin: [u32; 2],
    pub extent: [u16; 2],
}

impl Key {
    pub fn bytes(self) -> usize {
        usize::from(self.extent[0]) * usize::from(self.extent[1]) * 4
    }
}

pub(super) struct Placement {
    pub key: Key,
    pub position: [f64; 2],
    pub size: [u32; 2],
    pub preview: bool,
    pub visible: bool,
}

impl Pages {
    pub fn read(document: &Document) -> Result<Self, String> {
        let sizes = (0..document.page_count())
            .map(|page| document.size(page))
            .collect::<Result<Vec<_>, _>>()?;
        let width = sizes
            .iter()
            .map(|size| f64::from(size.width))
            .fold(0., f64::max);
        let mut heights = Heights::default();
        heights.rebuild(sizes.iter().map(|size| f64::from(size.height) + GAP));
        Ok(Self {
            sizes,
            heights,
            width,
        })
    }

    pub fn page_at(&self, y: f64) -> usize {
        self.heights
            .index_at(y + GAP / 2.)
            .min(self.sizes.len() - 1)
    }

    pub fn top(&self, page: usize) -> f64 {
        self.heights.prefix(page)
    }

    pub fn dimensions(&self) -> [f64; 2] {
        [self.width, self.top(self.sizes.len()) - GAP]
    }

    pub fn plan(&self, view: Viewport, mut budget: usize) -> Result<Vec<Placement>, String> {
        let mut plan = Vec::new();
        let [width, height] = view.extent;
        if width == 0 || height == 0 {
            return Ok(plan);
        }
        let [left, top] = view.origin;
        let right = left + f64::from(width);
        let bottom = top + f64::from(height);
        let scale = f64::from(view.scale);
        // Allow for page origins rounded to the closest device pixel.
        let start = self.heights.index_at((top - 1.) / scale);
        let end = (self.heights.index_at((bottom + 1.) / scale) + 1).min(self.sizes.len());
        for page in start..end {
            let size = self.sizes[page];
            let x = ((self.width - f64::from(size.width)) * 0.5 * scale).round();
            let y = (self.top(page) * scale).round();
            let [page_width, page_height] = size.pixels(view.scale)?;
            if x >= right
                || y >= bottom
                || x + f64::from(page_width) <= left
                || y + f64::from(page_height) <= top
            {
                continue;
            }
            let preview = self.preview(page, [x - left, y - top], view.scale, true)?;
            if preview.key.bytes() > budget {
                return Err("Bitmap budget cannot hold visible previews".into());
            }
            budget -= preview.key.bytes();
            plan.push(preview);
        }
        let Some(first) = plan.first().map(|preview| preview.key.page) else {
            return Ok(plan);
        };
        let last = plan.last().unwrap().key.page;
        // Previews are independent of zoom. Reserve them before requesting detail.
        let preview_count = plan.len();
        for index in 0..preview_count {
            let preview = &plan[index];
            let page = preview.key.page;
            if view.scale <= f32::from_bits(preview.key.scale_bits) {
                continue;
            }
            let [x, y] = preview.position;
            let [page_width, page_height] = preview.size;
            let columns = tiles(x, width, page_width);
            let rows = tiles(y, height, page_height);
            for row in rows {
                for column in columns.clone() {
                    let origin = [column * TILE, row * TILE];
                    let extent = [
                        (page_width - origin[0]).min(TILE) as u16,
                        (page_height - origin[1]).min(TILE) as u16,
                    ];
                    let key = Key {
                        page,
                        scale_bits: view.scale.to_bits(),
                        origin,
                        extent,
                    };
                    if key.bytes() > budget {
                        return Ok(plan);
                    }
                    budget -= key.bytes();
                    plan.push(Placement {
                        key,
                        position: [x + f64::from(origin[0]), y + f64::from(origin[1])],
                        size: extent.map(u32::from),
                        preview: false,
                        visible: true,
                    });
                }
            }
        }
        // Only one neighboring preview in each direction. Never prefetch detail.
        for page in [
            first.checked_sub(1),
            (last + 1 < self.sizes.len()).then_some(last + 1),
        ]
        .into_iter()
        .flatten()
        {
            let preview = self.preview(page, [0., 0.], view.scale, false)?;
            if preview.key.bytes() <= budget {
                budget -= preview.key.bytes();
                plan.push(preview);
            }
        }
        Ok(plan)
    }

    pub(super) fn preview(
        &self,
        page: usize,
        position: [f64; 2],
        scale: f32,
        visible: bool,
    ) -> Result<Placement, String> {
        let size = self.sizes[page];
        let sample = PREVIEW / size.width.max(size.height);
        let extent = size.pixels(sample)?.map(|value| value as u16);
        Ok(Placement {
            key: Key {
                page,
                scale_bits: sample.to_bits(),
                origin: [0, 0],
                extent,
            },
            position,
            size: size.pixels(scale)?,
            preview: true,
            visible,
        })
    }
}

fn tiles(position: f64, viewport: u32, extent: u32) -> core::ops::Range<u32> {
    let first = (-position).max(0.) as u32 / TILE;
    let end = ((f64::from(viewport) - position).ceil() as u32)
        .min(extent)
        .div_ceil(TILE);
    first..end
}
