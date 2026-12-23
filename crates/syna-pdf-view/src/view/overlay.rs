use {
    super::{PdfView, text::boxes},
    syna_core::{Attached, Background, PaintStyle, Rect},
    syna_layout_absolute::AbsolutePlacement,
    syna_pdf::Mark,
    syna_widgets::Ui,
};

impl PdfView {
    pub(super) fn overlay(&mut self, ui: &mut Ui) {
        let mut areas = Vec::new();
        for page in self.visible() {
            let mut add = |bounds, color| {
                let rect = self.surface(page, bounds);
                if let Some(rect) = rect.intersect(self.bounds) {
                    areas.push((rect, color));
                }
            };
            for mark in self.annotations().iter().filter(|mark| mark.page == page) {
                match mark.kind {
                    Mark::Highlight => add(mark.bounds, 0xffd90059),
                    Mark::Rectangle => {
                        let [left, top, right, bottom] = mark.bounds;
                        for edge in [
                            [left, top, right, top + 2.],
                            [left, bottom - 2., right, bottom],
                            [left, top, left + 2., bottom],
                            [right - 2., top, right, bottom],
                        ] {
                            add(edge, 0xff0000ff);
                        }
                    }
                }
            }
            let Some(index) = self.page_text(page) else {
                continue;
            };
            let first = self.text.hits.partition_point(|hit| hit.anchor.page < page);
            for (offset, hit) in self.text.hits[first..]
                .iter()
                .take_while(|hit| hit.anchor.page == page)
                .enumerate()
            {
                for bounds in boxes(index, hit.anchor.byte..hit.focus.byte) {
                    add(
                        bounds,
                        if Some(offset + first) == self.text.current {
                            0xff850090
                        } else {
                            0xffd90066
                        },
                    );
                }
            }
            if let Some(range) = self
                .selection()
                .and_then(|range| range.on(page, index.text.len()))
                && !range.is_empty()
            {
                for bounds in boxes(index, range) {
                    add(bounds, 0x4285ff66);
                }
            }
        }
        let count = areas.len();
        for (index, (Rect { x, y, size }, color)) in areas.into_iter().enumerate() {
            if index == self.overlays.len() {
                let entity = ui.world.spawn();
                ui.world.attach(self.root(), entity).unwrap();
                self.overlays.push(entity);
            }
            let entity = self.overlays[index];
            let slot = AbsolutePlacement {
                left: Some(x - self.bounds.x),
                top: Some(y - self.bounds.y),
                width: Some(size.width),
                height: Some(size.height),
                ..Default::default()
            };
            ui.world
                .set(entity, Attached::<AbsolutePlacement>::VALUE, slot)
                .unwrap();
            ui.world
                .set(
                    entity,
                    PaintStyle::BACKGROUND,
                    Background {
                        bounds: None,
                        color,
                    },
                )
                .unwrap();
        }
        for entity in self.overlays.drain(count..) {
            ui.world.despawn(entity);
        }
    }
}
