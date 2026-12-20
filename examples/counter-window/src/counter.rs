use alloc::sync::Arc;
use core::time::Duration;
use syna::core::{Background, PaintStyle, Rect, Size};
use syna::core::{Entity, Label, Layout, Signal, TextStyle, World};
use syna::extract::Extractor;
use syna::input::{Dispatcher, Interactive};
use syna::scene::Transaction;
use syna::text::Text;

fn rect(x: f32, y: f32, width: f32, height: f32) -> Rect {
    Rect {
        x,
        y,
        size: Size { width, height },
    }
}
pub struct Counter {
    world: World,
    layout: Layout,
    label: Entity,
    signal: Signal<u64>,
    heading: Entity,
    #[cfg(test)]
    hint: Entity,
    dispatcher: Dispatcher,

    panel: Entity,
    accents: [Entity; 2],
    viewports: [Entity; 3],
    pub extractor: Extractor,
}
impl Default for Counter {
    fn default() -> Self {
        let mut world = World::new();
        let backdrop = world.spawn();
        world
            .set(
                backdrop,
                PaintStyle::BACKGROUND,
                Background {
                    bounds: None,
                    color: 0x10161eff,
                },
            )
            .unwrap();
        let panel = world.spawn();
        let accents = [world.spawn(), world.spawn()];
        let viewports = core::array::from_fn(|_| world.spawn());
        world.insert(viewports[1], Interactive::default()).unwrap();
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
        for (parent, child) in viewports.into_iter().zip([heading, label, hint]) {
            world.attach(parent, child).unwrap();
        }
        world.set(heading, TextStyle::COLOR, 0x70e2ccff).unwrap();
        world.set(hint, TextStyle::COLOR, 0xb9c9deff).unwrap();
        let fonts: [Arc<[u8]>; 2] = [
            epaint_default_fonts::HACK_REGULAR.into(),
            dejavu::sans::regular().into(),
        ];
        let mut layout = Layout::default();
        layout.set_text(Text::new(fonts, 2 * 1024 * 1024).unwrap(), 1.);
        Self {
            world,
            layout,
            label,
            signal,
            heading,
            #[cfg(test)]
            hint,
            dispatcher: Dispatcher::default(),

            panel,
            accents,
            viewports,
            extractor: Extractor::default(),
        }
    }
}
impl Counter {
    #[cfg(test)]
    pub fn interactive() -> Self {
        let mut counter = Self::default();
        counter
            .world
            .set(
                counter.hint,
                Label::TEXT,
                "Click count or Tab then Space".into(),
            )
            .unwrap();
        counter
    }
    #[cfg(test)]
    pub fn input(&mut self, event: &syna::input::Event) -> (bool, bool) {
        let before = self.dispatcher.focus();
        let outcome = self
            .dispatcher
            .dispatch(&mut self.world, event, |_, _, _| {});
        let focused = self.dispatcher.focus();
        if before != focused {
            self.world
                .set(
                    self.label,
                    TextStyle::COLOR,
                    if focused.is_some() {
                        0x70e2ccff
                    } else {
                        0xf4f7ffff
                    },
                )
                .unwrap();
        }
        (
            outcome.activated == Some(self.viewports[1]),
            before != focused,
        )
    }

    pub fn mixed_heading(&mut self) {
        self.world
            .set(self.heading, Label::TEXT, "Count שלום مرحبا".into())
            .unwrap();
    }
    /// Emit only scene changes. The host can separately request a redraw.
    pub fn update(&mut self, count: u64, width: u32, height: u32) -> Option<Transaction> {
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
        let left = ((width - panel_width) / 2.).floor();
        let top = (height / 2. - 88.).max(0.).floor();
        let fill = |bounds, color| Background {
            bounds: Some(bounds),
            color,
        };
        self.world
            .set(
                self.panel,
                PaintStyle::BACKGROUND,
                fill(rect(left, top, panel_width, 176.), 0x202c3bff),
            )
            .unwrap();
        let [green, blue] = self.accents;
        if panel_width >= 270. {
            self.world
                .set(
                    green,
                    PaintStyle::BACKGROUND,
                    fill(rect(left + 190., top + 16., 52., 52.), 0x46dfbdff),
                )
                .unwrap();
            self.world
                .set(
                    blue,
                    PaintStyle::BACKGROUND,
                    fill(rect(left + 212., top + 38., 60., 60.), 0x4994ff80),
                )
                .unwrap();
            self.world
                .set(
                    blue,
                    PaintStyle::CLIP,
                    rect(left + 212., top + 38., 48., 60.),
                )
                .unwrap();
        } else {
            for entity in self.accents {
                self.world.clear(entity, PaintStyle::BACKGROUND).unwrap();
            }
        }
        for (viewport, (y, height)) in
            self.viewports
                .into_iter()
                .zip([(18., 52.), (71., 52.), (132., 44.)])
        {
            self.layout.viewport(
                viewport,
                Size {
                    width: content_width,
                    height,
                },
                0.,
            );
            self.world
                .set(viewport, PaintStyle::TRANSLATION, [left + 22., top + y])
                .unwrap();
        }
        let stats = self
            .layout
            .update(&mut self.world, frame, Duration::ZERO)
            .unwrap();
        let transaction = self
            .extractor
            .extract(&self.world, &self.layout, &stats)
            .unwrap();
        self.dispatcher.commit(&self.world, &self.layout);
        transaction
    }
}
#[test]
fn paint_reuses_runs_and_font_revision_replaces_them() {
    let mut counter = Counter::default();
    counter.update(0, 640, 360).unwrap();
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
    counter.update(0, 640, 360).unwrap();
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
    assert!(counter.update(0, 640, 360).is_none());
    assert_eq!(counter.layout.text_stats().unwrap().hits, stats.hits);

    let stack = [counter.layout.font(1).unwrap().clone()];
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
    counter.update(0, 188, 360).unwrap();
    let heading = counter.layout.label(counter.heading).unwrap();
    assert_eq!(heading.accessible_name, "Count שלום مرحبا");
    let paragraph = heading.paragraph.as_ref().unwrap();
    assert_eq!(paragraph.missing, 0);
    assert!(paragraph.lines.len() > 1);
    assert!(
        counter
            .extractor
            .scene()
            .items()
            .iter()
            .any(|item| matches!(
                item.visual.paint,
                syna::scene::Paint::Glyphs { font: 2, .. }
            ))
    );
}

#[test]
fn wrapped_runs_match_paragraph_box_pixels_at_fractional_scale() {
    use syna::{
        extract::VisualRole,
        render::cpu_frame_scaled,
        scene::{Op, Paint, Scene},
    };
    let mut counter = Counter::default();
    counter
        .world
        .set(
            counter.heading,
            Label::TEXT,
            "Áj Count שלום مرحبا".repeat(4),
        )
        .unwrap();
    counter.update(0, 188, 360).unwrap();
    let scene = counter.extractor.scene();
    let paragraph = counter
        .layout
        .label(counter.heading)
        .unwrap()
        .paragraph
        .as_ref()
        .unwrap();
    assert!(paragraph.lines.len() > 2);
    let mut reference = scene.snapshot();
    let runs = paragraph.lines.iter().flat_map(|line| &line.runs);
    let origin = counter.layout.geometry(counter.heading).unwrap().0;
    let mut counts = std::collections::BTreeMap::new();
    let ink = paragraph.ink.unwrap();
    let left = ink.x.min(0.).floor();
    let top = ink.y.min(0.).floor();
    let area = rect(
        origin.x + left,
        origin.y + top,
        paragraph.size.width.max(ink.x + ink.size.width).ceil() - left,
        paragraph.size.height.max(ink.y + ink.size.height).ceil() - top,
    );
    for run in runs {
        let occurrence = counts.entry(run.font).or_insert(0);
        let id = counter
            .extractor
            .id(
                counter.heading,
                VisualRole::Text {
                    font: run.font,
                    occurrence: *occurrence,
                },
            )
            .unwrap();
        *occurrence += 1;
        let visual = reference
            .ops
            .iter_mut()
            .find_map(|op| match op {
                Op::Create(key, visual) if *key == id => Some(visual),
                _ => None,
            })
            .unwrap();
        if run.ink.is_some() {
            assert!(visual.bounds.size.height < paragraph.size.height);
        }
        // Render original paragraph coordinates without the per-run crop.
        visual.bounds = area;
        let Paint::Glyphs { glyphs, .. } = &mut visual.paint else {
            unreachable!()
        };
        for (glyph, original) in Arc::make_mut(glyphs).iter_mut().zip(&run.glyphs) {
            glyph.x = original.x - left;
            glyph.y = original.y - top;
        }
    }
    let mut wide = Scene::default();
    wide.apply(&reference).unwrap();
    for scale in [1., 1.5, 2.] {
        let draw =
            |scene| cpu_frame_scaled(scene, (188. * scale) as u16, (360. * scale) as u16, scale);
        let actual = draw(scene);
        let expected = draw(&wide);
        let max = actual
            .data_as_u8_slice()
            .iter()
            .zip(expected.data_as_u8_slice())
            .map(|(left, right)| left.abs_diff(*right))
            .max()
            .unwrap();
        // Vello CPU can round antialiased edge coverage differently after
        // rebasing a glyph run. Limit this to one channel value.
        assert!(max <= 1, "scale {scale} maximum channel delta {max}");
    }
}

#[test]
fn removing_accents_and_switching_fonts_preserves_the_count() {
    use syna::extract::VisualRole;
    use syna::scene::Op;
    let mut counter = Counter::default();
    let first = counter.update(0, 640, 360).unwrap();
    assert_eq!(
        first
            .ops
            .iter()
            .filter(|op| matches!(op, Op::Load(..)))
            .count(),
        1
    );
    let role = VisualRole::Text {
        font: 0,
        occurrence: 0,
    };
    let count = counter.extractor.id(counter.label, role).unwrap();
    let increment = counter.update(1, 640, 360).unwrap();
    assert!(matches!(increment.ops.as_slice(),[Op::Set(id, _)] if *id==count));
    assert!(counter.update(1, 640, 360).is_none());
    let narrow = counter.update(1, 188, 360).unwrap();
    assert_eq!(
        narrow
            .ops
            .iter()
            .filter(|op| matches!(op, Op::Destroy(_)))
            .count(),
        2
    );
    assert_eq!(counter.extractor.id(counter.label, role), Some(count));
    counter.mixed_heading();
    let mixed = counter.update(1, 188, 360).unwrap();
    assert!(mixed.ops.iter().any(|op| matches!(op, Op::Load(2, _))));
    // Compare the incremental result with a fresh scene after fallback and reflow.
    let mut fresh = Counter::default();
    fresh.mixed_heading();
    fresh.update(1, 188, 360).unwrap();
    let pixels = |app: &Counter| syna::render::cpu_frame(app.extractor.scene(), 188, 360);
    assert_eq!(pixels(&counter).data(), pixels(&fresh).data());
    counter
        .world
        .set(counter.heading, Label::TEXT, "Heading".into())
        .unwrap();
    let restored = counter.update(1, 188, 360).unwrap();
    assert!(restored.ops.iter().any(|op| matches!(op, Op::Release(2))));
    assert_eq!(counter.extractor.id(counter.label, role), Some(count));
}

#[test]
fn physical_cursor_hits_the_same_local_point_at_both_scales() {
    use winit::{
        dpi::PhysicalPosition,
        event::{DeviceId, WindowEvent},
    };
    let mut counter = Counter::interactive();
    counter.update(0, 640, 360).unwrap();
    let mut host = crate::input::HostInput::default();
    for scale in [1., 2.] {
        let cursor = WindowEvent::CursorMoved {
            device_id: DeviceId::dummy(),
            position: PhysicalPosition::new(208. * scale, 173. * scale),
        };
        let event = host.translate(&cursor, scale, Duration::ZERO).unwrap();
        let mut local = None;
        let result = counter
            .dispatcher
            .dispatch(&mut counter.world, &event, |_, delivery, _| {
                if delivery.phase == syna::input::Phase::Target {
                    local = delivery.local;
                }
            });
        assert_eq!(result.target, Some(counter.viewports[1]));
        assert_eq!(local, Some([10., 10.]));
    }
}
