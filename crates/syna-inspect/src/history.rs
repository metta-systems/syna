use {
    alloc::{collections::VecDeque, format, string::String, vec::Vec},
    syna_core::{Constraints, Entity, FrameStats, Layout, LayoutEvent, Rect, passes},
    syna_extract::Extractor,
    syna_scene::{Transaction, VisualId},
    syna_world::TreeEdit,
};

/// Application-supplied correlation. Never retain the key text or document bytes.
#[derive(Clone, Copy, Debug, Default)]
pub struct Subject {
    pub block: Option<u64>,
    pub label: Option<Entity>,
    pub bytes: usize,
}

#[derive(Debug)]
pub struct Record {
    pub epoch: u64,
    pub action: &'static str,
    pub before: Subject,
    pub after: Subject,
    pub causes: Vec<(&'static str, u32)>,
    pub passes: u32,
    pub measured_constraints: Option<Constraints>,
    pub previous_bounds: Option<Rect>,
    pub bounds: Option<Rect>,
    pub visuals: Vec<VisualId>,
    pub removed: bool,
    pub counts: (usize, usize),
    pub dropped: usize,
    pub damage: Option<Damage>,
    pub redraws: usize,
}

#[derive(Debug, Clone, Copy)]
pub struct Damage {
    pub epoch: u64,
    pub redraw: bool,
    pub count: usize,
    pub region: Option<Rect>,
}

impl Damage {
    pub fn new(epoch: u64, redraw: bool, areas: &[Rect]) -> Self {
        let region = areas.iter().copied().reduce(|left, right| {
            let x = left.x.min(right.x);
            let y = left.y.min(right.y);
            Rect {
                x,
                y,
                size: syna_core::Size {
                    width: (left.x + left.size.width).max(right.x + right.size.width) - x,
                    height: (left.y + left.size.height).max(right.y + right.size.height) - y,
                },
            }
        });
        Self {
            epoch,
            redraw,
            count: areas.len(),
            region,
        }
    }
}

pub fn pass_names(mask: u32) -> String {
    if mask == 0 {
        return "metadata".into();
    }
    [
        (passes::TEXT, "text"),
        (passes::MEASURE, "measure"),
        (passes::ARRANGE, "arrange"),
        (passes::PAINT, "paint"),
        (passes::HIT_TEST, "hit"),
        (passes::SEMANTICS, "semantics"),
        (passes::EXTRACT, "extract"),
    ]
    .into_iter()
    .filter_map(|(bit, name)| (mask & bit != 0).then_some(name))
    .collect::<Vec<_>>()
    .join(" ")
}

pub fn identity(entity: Entity) -> String {
    let (index, generation) = entity.identity();
    format!("{index}.{generation}")
}

pub fn rect(rect: Rect) -> String {
    format!(
        "{:.1},{:.1}  {:.1} x {:.1}",
        rect.x, rect.y, rect.size.width, rect.size.height
    )
}

pub(crate) fn constraint_range(bounds: Constraints) -> String {
    let min = bounds.min();
    let max = bounds.max();
    format!(
        "width {:.1}..{:.1}, height {:.1}..{:.1} px",
        min.width, max.width, min.height, max.height
    )
}

impl Record {
    pub fn lines(&self) -> Vec<String> {
        let mut lines = vec![
            format!(
                "Epoch {}   {}   {} -> {} bytes",
                self.epoch, self.action, self.before.bytes, self.after.bytes
            ),
            format!(
                "Block {} -> {}    label {} -> {}",
                self.before.block.map_or("-".into(), |key| key.to_string()),
                self.after.block.map_or("-".into(), |key| key.to_string()),
                self.before.label.map_or("-".into(), identity),
                self.after.label.map_or("-".into(), identity)
            ),
        ];
        if self.removed {
            lines.push("Previous label removed".into());
        }
        for (field, flags) in &self.causes {
            lines.push(format!("  {field}  ->  {}", pass_names(*flags)));
        }
        lines.push(format!("Label passes   {}", pass_names(self.passes)));
        if let Some(bounds) = self.measured_constraints {
            lines.push(format!("Remeasured with {}", constraint_range(bounds)));
        }
        lines.push(format!(
            "Frame   {} measured   {} arranged",
            self.counts.0, self.counts.1
        ));
        if let (Some(old), Some(new)) = (self.previous_bounds, self.bounds)
            && self.before.label == self.after.label
            && old.size.height != new.size.height
        {
            lines.push(format!(
                "Height   {:.1} -> {:.1} px",
                old.size.height, new.size.height
            ));
        }
        if let Some(area) = self.bounds {
            lines.push(format!("Layout   {}", rect(area)));
        }
        for id in &self.visuals {
            lines.push(format!("{id:?}"));
        }
        if let Some(damage) = self.damage {
            lines.push(format!(
                "Damage   {} regions   {}",
                damage.count,
                damage.region.map_or("none".into(), rect)
            ));
        } else {
            lines.push("Awaiting renderer or superseded".into());
        }
        if self.redraws != 0 {
            lines.push(format!("Independent redraws   {}", self.redraws));
        }
        if self.dropped > 0 {
            lines.push(format!("Truncated events   {}", self.dropped));
        }
        lines
    }
}

pub struct History {
    pub diagnostics: crate::Diagnostics,
    frames: VecDeque<Record>,
    capacity: usize,
    pub dropped: usize,
    previous: Subject,
    pub action: &'static str,
}

impl History {
    pub fn new(capacity: usize) -> Self {
        assert!(capacity > 0);
        Self {
            diagnostics: crate::Diagnostics::new(capacity),
            frames: VecDeque::new(),
            capacity,
            dropped: 0,
            previous: Subject::default(),
            action: "mount",
        }
    }

    /// Seed the previous selection when attaching to an already rendered view.
    pub fn attach(&mut self, subject: Subject) {
        self.previous = subject;
        self.action = "update";
    }

    pub fn frames(&self) -> &VecDeque<Record> {
        &self.frames
    }

    /// Record every affected entity and optionally correlate a subject with scene damage.
    pub fn capture_frame(
        &mut self,
        world: &syna_core::World,
        after: Subject,
        layout: &Layout,
        stats: &FrameStats,
        extractor: &Extractor,
        delta: Option<&Transaction>,
    ) {
        self.diagnostics.finish_frame(
            world,
            layout,
            delta.map(|transaction| transaction.epoch),
            self.action,
            Some(extractor),
        );
        self.capture(after, layout, stats, extractor, delta);
    }

    pub fn capture(
        &mut self,
        after: Subject,
        layout: &Layout,
        stats: &FrameStats,
        extractor: &Extractor,
        delta: Option<&Transaction>,
    ) {
        let before = core::mem::replace(&mut self.previous, after);
        let action = core::mem::replace(&mut self.action, "update");
        let Some(delta) = delta else { return };
        let mut record = Record {
            epoch: delta.epoch,
            action,
            before,
            after,
            causes: Vec::new(),
            passes: 0,
            measured_constraints: None,
            previous_bounds: self
                .frames
                .back()
                .filter(|record| record.after.label == before.label)
                .and_then(|record| record.bounds),
            bounds: after
                .label
                .and_then(|entity| layout.geometry(entity))
                .map(|pair| pair.0),
            visuals: Vec::new(),
            removed: false,
            counts: (stats.measured, stats.arranged),
            dropped: 0,
            damage: None,
            redraws: 0,
        };
        if let Some(trace) = layout.trace() {
            record.dropped = trace.dropped;
            for event in &trace.events {
                match event {
                    LayoutEvent::Tree(TreeEdit::Remove { entity, .. })
                        if Some(*entity) == before.label =>
                    {
                        record.removed = true
                    }
                    LayoutEvent::Tree(TreeEdit::Spawn(entity)) if Some(*entity) == after.label => {
                        record.causes.push(("mount", passes::MEASURE))
                    }
                    LayoutEvent::Property(change)
                        if Some(change.entity) == after.label
                            && change.value_changed
                            && change.affects != 0 =>
                    {
                        if record.causes.len() < 32 {
                            record.causes.push((change.property.name, change.affects));
                        } else {
                            record.dropped += 1;
                        }
                    }
                    LayoutEvent::Pass(entity, pass) if Some(*entity) == after.label => {
                        record.passes |= *pass
                    }
                    LayoutEvent::Measured(entity, bounds) if Some(*entity) == after.label => {
                        record.measured_constraints = Some(*bounds)
                    }
                    _ => {}
                }
            }
        }
        if let Some(label) = after.label {
            for (_, id) in extractor.visuals(label) {
                if record.visuals.len() < 16 {
                    record.visuals.push(id);
                } else {
                    record.dropped += 1;
                }
            }
        }
        if self.frames.len() == self.capacity {
            self.frames.pop_front();
            self.dropped += 1;
        }
        self.frames.push_back(record);
    }

    pub fn rendered(&mut self, damage: Damage) {
        if let Some(frame) = self
            .frames
            .iter_mut()
            .rev()
            .find(|frame| frame.epoch == damage.epoch)
        {
            if damage.redraw {
                frame.redraws += 1;
            } else {
                frame.damage = Some(damage);
            }
        } else {
            self.dropped += 1;
        }
    }
}
