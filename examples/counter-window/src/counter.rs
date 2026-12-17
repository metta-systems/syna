use std::{sync::Arc, time::Duration};
use syna_core::{Entity, Label, Layout, Signal, TextStyle, World};
use syna_scene::{Glyph, Ids, Op, Paint, Rect, Scene, Size, Transaction, Visual, VisualId};
use syna_text::Text;

fn rect(x: f32, y: f32, width: f32, height: f32) -> Rect {
    Rect {
        x,
        y,
        size: Size { width, height },
    }
}
fn solid(bounds: Rect, color: u32, order: u32) -> Visual {
    Visual {
        bounds,
        clip: bounds,
        color,
        order,
        parent: None,
        translation: [0., 0.],
        paint: Paint::Solid,
    }
}

pub struct Counter {
    world: World,
    layout: Layout,
    label: Entity,
    signal: Signal<u64>,
    heading: Entity,
    hint: Entity,
    fonts: [Arc<[u8]>; 2],
    ids: Vec<VisualId>,
    allocator: Ids,
    pub scene: Scene,
}
impl Default for Counter {
    fn default() -> Self {
        let mut world = World::new();
        let label = world.spawn();
        let signal = world.signal(0);
        world
            .bind(label, Label::TEXT, move |context| {
                Ok(format!("Count: {}", context.read(signal)?))
            })
            .unwrap();
        world.set(label, TextStyle::COLOR, 0xf4f7ffff).unwrap();
        let heading = world.spawn();
        let hint = world.spawn();
        for (entity, content, size) in [
            (heading, "SYNA  /  COUNTER", 15.),
            (hint, "Click or press Space to add 1", 13.),
        ] {
            world.insert(entity, Label::new(content)).unwrap();
            world.set(entity, TextStyle::SIZE, size).unwrap();
        }
        let fonts: [Arc<[u8]>; 2] = [
            epaint_default_fonts::HACK_REGULAR.into(),
            dejavu::sans::regular().into(),
        ];
        let mut layout = Layout::default();
        layout.set_text(Text::new(fonts.clone(), 2 * 1024 * 1024).unwrap(), 1.);
        Self {
            world,
            layout,
            label,
            signal,
            heading,
            hint,
            fonts,
            ids: Vec::new(),
            allocator: Ids::default(),
            scene: Scene::default(),
        }
    }
}
impl Counter {
    pub fn mixed_heading(&mut self) {
        self.world
            .set(self.heading, Label::TEXT, "Count שלום مرحبا".into())
            .unwrap();
    }
    /// Extract only changed visuals. Resizes and explicit expose events also
    /// request a frame when all retained values compare equal.
    pub fn update(
        &mut self,
        count: u64,
        width: u32,
        height: u32,
        expose: bool,
    ) -> Option<Transaction> {
        let (width, height) = (width as f32, height as f32);
        let frame = rect(0., 0., width, height);
        self.world.set_signal(self.signal, count).unwrap();
        self.world
            .set(
                self.label,
                TextStyle::SIZE,
                if count == 0 { 18. } else { 16. },
            )
            .unwrap();
        let panel_width = (width - 32.).clamp(1., 288.);
        let content_width = (panel_width - 44.).max(1.);
        let stats = self
            .layout
            .update(
                &mut self.world,
                rect(0., 0., content_width, height),
                Duration::ZERO,
            )
            .unwrap();
        if !expose
            && stats.changed.is_empty()
            && self
                .scene
                .visual(self.ids[0])
                .is_some_and(|background| background.bounds == frame)
        {
            return None;
        }
        let left = ((width - panel_width) / 2.).floor();
        let top = (height / 2. - 88.).max(0.).floor();
        let mut visuals = vec![
            solid(frame, 0x10161eff, 0),
            solid(rect(left, top, panel_width, 176.), 0x202c3bff, 1),
        ];
        if panel_width >= 270. {
            visuals.push(solid(rect(left + 190., top + 16., 52., 52.), 0x46dfbdff, 2));
            let mut accent = solid(rect(left + 212., top + 38., 60., 60.), 0x4994ff80, 3);
            accent.clip = rect(left + 212., top + 38., 48., 60.);
            visuals.push(accent);
        }
        for (entity, y, color) in [
            (self.heading, 18., 0x70e2ccff),
            (
                self.label,
                71.,
                self.layout.label(self.label).unwrap().color,
            ),
            (self.hint, 132., 0xb9c9deff),
        ] {
            let output = self.layout.label(entity).unwrap();
            let paragraph = output.paragraph.as_ref().unwrap();
            let mut bounds = output.bounds;
            if let Some(ink) = paragraph.ink {
                bounds.x = ink.x.min(0.).floor();
                bounds.y = ink.y.min(0.).floor();
                bounds.size.width =
                    paragraph.size.width.max(ink.x + ink.size.width).ceil() - bounds.x;
                bounds.size.height =
                    paragraph.size.height.max(ink.y + ink.size.height).ceil() - bounds.y;
            }
            for run in paragraph.lines.iter().flat_map(|line| &line.runs) {
                let glyphs = run
                    .glyphs
                    .iter()
                    .map(|glyph| Glyph {
                        id: glyph.id,
                        x: glyph.x - bounds.x,
                        y: glyph.y - bounds.y,
                    })
                    .collect();
                visuals.push(Visual {
                    paint: Paint::Glyphs {
                        font: run.font as u64 + 1,
                        size: run.size,
                        glyphs,
                    },
                    translation: [left + 22., top + y],
                    clip: output.clip.clipped_to(rect(
                        0.,
                        0.,
                        content_width,
                        if entity == self.hint { 44. } else { 52. },
                    )),
                    ..solid(bounds, color, visuals.len() as u32)
                });
            }
        }
        let base = self.scene.epoch;
        let mut ops = Vec::new();
        if base == 0 {
            for (index, font) in self.fonts.iter().enumerate() {
                ops.push(Op::Load(index as u64 + 1, font.clone()));
            }
        }
        if self.ids.len() > visuals.len() {
            ops.extend(self.ids.drain(visuals.len()..).map(Op::Destroy));
        }
        self.ids
            .resize_with(visuals.len(), || self.allocator.allocate());
        for (id, visual) in self.ids.iter().copied().zip(visuals) {
            match self.scene.visual(id) {
                Some(old) if *old == visual => continue,
                Some(_) => ops.push(Op::Set(id, visual)),
                None => ops.push(Op::Create(id, visual)),
            }
        }
        if ops.is_empty() && !expose {
            return None;
        }
        let journal = Transaction {
            base: Some(base),
            epoch: base + 1,
            ops,
        };
        self.scene.apply(&journal).unwrap();
        Some(journal)
    }
}

#[test]
fn paint_reuses_runs_and_font_revision_replaces_them() {
    let mut counter = Counter::default();
    counter.update(0, 640, 360, false).unwrap();
    let label = counter.label;
    let original = counter
        .layout
        .label(label)
        .unwrap()
        .paragraph
        .clone()
        .unwrap();
    let stats = counter.layout.text_stats().unwrap();
    counter
        .world
        .set(label, TextStyle::COLOR, 0xff0000ff)
        .unwrap();
    counter.update(0, 640, 360, false).unwrap();
    assert!(Arc::ptr_eq(
        &original,
        counter
            .layout
            .label(label)
            .unwrap()
            .paragraph
            .as_ref()
            .unwrap()
    ));
    assert_eq!(counter.layout.text_stats().unwrap().layouts, stats.layouts);
    assert!(counter.update(0, 640, 360, false).is_none());
    assert_eq!(counter.layout.text_stats().unwrap().hits, stats.hits);

    let stack = [counter.fonts[1].clone()];
    counter
        .layout
        .set_text(Text::new(stack.clone(), 32768).unwrap(), 1.);
    let bounds = rect(0., 0., 244., 360.);
    counter
        .layout
        .update(&mut counter.world, bounds, Duration::ZERO)
        .unwrap();
    let updated = counter
        .layout
        .label(label)
        .unwrap()
        .paragraph
        .as_ref()
        .unwrap();
    assert_ne!(&original, updated);
    assert_eq!(
        updated,
        &Text::new(stack, 0)
            .unwrap()
            .paragraph("Count: 0", 18., 1., 244.)
    );
}

#[test]
fn mixed_runs_preserve_logical_accessibility_text() {
    let mut counter = Counter::default();
    counter.mixed_heading();
    counter.update(0, 188, 360, false).unwrap();
    let heading = counter.layout.label(counter.heading).unwrap();
    assert_eq!(heading.accessible_name, "Count שלום مرحبا");
    let paragraph = heading.paragraph.as_ref().unwrap();
    assert_eq!(paragraph.missing, 0);
    assert!(paragraph.lines.len() > 1);
    assert!(
        counter
            .scene
            .items()
            .iter()
            .any(|item| matches!(item.visual.paint, Paint::Glyphs { font: 2, .. }))
    );
}
