use std::{sync::Arc, time::Duration};
use syna_core::{Entity, Label, Layout, Signal, TextStyle, World};
use syna_render::{counter_font, glyph_run};
use syna_scene::{Ids, Op, Paint, Rect, Scene, Size, Transaction, Visual, VisualId};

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
    font: Arc<[u8]>,
    ids: [VisualId; 7],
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
        let mut ids = Ids::default();
        Self {
            world,
            layout: Layout::default(),
            label,
            signal,
            font: counter_font(),
            ids: std::array::from_fn(|_| ids.allocate()),
            scene: Scene::default(),
        }
    }
}
impl Counter {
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
        let stats = self
            .layout
            .update(&mut self.world, frame, Duration::ZERO)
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
        let output = self.layout.label(self.label).unwrap();
        let left = (width / 2. - 144.).max(16.).floor();
        let top = (height / 2. - 88.).max(12.).floor();
        let text = |bounds: Rect, color, order, content: &str, size| Visual {
            paint: glyph_run(1, &self.font, content, size),
            ..solid(bounds, color, order)
        };
        let mut label = text(
            output.bounds,
            output.color,
            5,
            &output.accessible_name,
            output.bounds.size.height,
        );
        label.clip = output.clip;
        label.translation = [left + 22., top + 71.];
        let mut accent = solid(rect(left + 212., top + 38., 60., 60.), 0x4994ff80, 3);
        accent.clip = rect(left + 212., top + 38., 48., 60.);
        let visuals = [
            solid(frame, 0x10161eff, 0),
            solid(rect(left, top, 288., 176.), 0x202c3bff, 1),
            solid(rect(left + 190., top + 16., 52., 52.), 0x46dfbdff, 2),
            accent,
            text(
                rect(left + 22., top + 18., 155., 22.),
                0x70e2ccff,
                4,
                "SYNA  /  COUNTER",
                16.,
            ),
            label,
            text(
                rect(left + 22., top + 132., 260., 22.),
                0xb9c9deff,
                6,
                "Click or press Space to add 1",
                16.,
            ),
        ];
        let base = self.scene.epoch;
        let mut ops = Vec::new();
        if base == 0 {
            ops.push(Op::Load(1, self.font.clone()))
        }
        for (id, visual) in self.ids.into_iter().zip(visuals) {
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
