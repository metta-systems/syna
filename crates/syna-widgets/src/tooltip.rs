//! One non-interactive window overlay. Its label never enters the semantic tree.
use {
    super::*,
    alloc::string::String,
    core_maths::CoreFloat,
    syna_core::Tooltip,
    syna_input::{Input, Key, PointerChange},
};

const DELAY: Duration = Duration::from_millis(500);
const GAP: f32 = 6.;

#[derive(Default)]
pub(super) struct Tooltips {
    cursor: Option<(u64, [f32; 2])>,
    moved: Option<Duration>,
    revision: u64,
    scope: Option<Entity>,
    keyboard: bool,
    pending: Option<(Entity, Duration)>,
    dismissed: Option<Entity>,
    visible: Option<(Entity, Popup)>,
}

#[derive(PartialEq)]
struct Popup {
    owner: Entity,
    text: String,
    anchor: Rect,
    bounds: Rect,
    font: f32,
    revision: u64,
    foreground: u32,
    background: u32,
}

impl Ui {
    pub(super) fn tooltip_event(&mut self, event: &Event) {
        let state = &mut self.tooltips;
        match &event.input {
            Input::Pointer {
                id,
                kind,
                position,
                change: PointerChange::Move,
                ..
            } if kind.can_hover() => {
                state.keyboard = false;
                state.cursor = Some((*id, *position));
                state.moved = Some(event.at);
            }
            Input::Key {
                key: Key::Tab,
                pressed: true,
                ..
            } => {
                state.keyboard = true;
                state.cursor = None;
                state.dismissed = None;
                state.moved = None;
            }
            Input::Pointer {
                id,
                change: PointerChange::Cancel,
                ..
            } if state.cursor.is_some_and(|(pointer, _)| pointer != *id) => {}
            Input::Pointer { .. } | Input::Focus(false) | Input::Key { pressed: true, .. } => {
                state.dismissed = match event.input {
                    Input::Pointer {
                        change: PointerChange::Cancel,
                        ..
                    }
                    | Input::Focus(false) => None,
                    _ => state.pending.map(|(owner, _)| owner).or(state.dismissed),
                };
                state.pending = None;
                state.keyboard = false;
                state.cursor = None;
                state.moved = None;
            }
            _ => (),
        }
    }

    fn tooltip_target(&self) -> Option<Entity> {
        if self.tooltips.keyboard {
            return self.input.focus();
        }
        let (id, point) = self.tooltips.cursor?;
        if self.input.capture(id).is_some() {
            return None;
        }
        // Passive labels and disabled controls can have help without becoming
        // hit targets. Respect the same clips, modal scope and paint order.
        let scope = self.input.scope();
        let tree = self.world.traversal();
        let hit = self
            .world
            .iter::<Tooltip>()
            .map(|(owner, _)| owner)
            .chain(
                self.world
                    .iter::<icon::RenderedIcon>()
                    .filter_map(|(owner, icon)| icon.only.then_some(owner)),
            )
            .chain(self.input.hovered_by(id))
            .filter(|&owner| {
                self.input.contains_point(owner, point)
                    && (Some(owner) == self.input.hovered_by(id)
                        || self.icon_only(owner)
                        || self.world.resolve(owner, Tooltip::TEXT).is_some())
                    && scope.is_none_or(|root| {
                        core::iter::successors(Some(owner), |&node| self.world.parent(node))
                            .any(|node| node == root)
                    })
            })
            .max_by_key(|&owner| {
                self.input
                    .placement(owner)
                    .zip(tree.subtree_range(owner))
                    .map(|(placement, range)| placement.order(range.start))
            })?;
        core::iter::successors(Some(hit), |&node| self.world.parent(node))
            .find(|&node| self.world.resolve(node, Tooltip::TEXT).is_some() || self.icon_only(node))
    }

    pub(super) fn update_tooltip(&mut self, bounds: Rect, now: Duration) -> Option<Duration> {
        let revision = self.world.component_revision::<Tooltip>();
        let scope = self.input.scope();
        // Reuse the hover result on animation frames with stationary geometry.
        if self.tooltips.keyboard
            || self.tooltips.moved.is_some()
            || self.input.commit_visits() != 0
            || self.tooltips.revision != revision
            || self.tooltips.scope != scope
            || self
                .tooltips
                .pending
                .is_some_and(|(owner, _)| !self.world.contains(owner))
        {
            let target = self.tooltip_target();
            let state = &mut self.tooltips;
            state.revision = revision;
            state.scope = scope;
            if state.cursor.is_some() && state.dismissed != target {
                state.dismissed = None;
            }
            let active = target.filter(|owner| Some(*owner) != state.dismissed);
            let start = state.moved.take().unwrap_or(now);
            if state.pending.map(|(owner, _)| owner) != active {
                state.pending = active.map(|owner| (owner, start));
            }
        }
        let state = &self.tooltips;
        let mut wake = None;
        let next = state.pending.and_then(|(owner, since)| {
            let deadline = since.saturating_add(DELAY);
            let text = self
                .world
                .resolve(owner, Tooltip::TEXT)
                .map(|value| value.value)
                .or_else(|| {
                    self.semantics(owner)
                        .filter(|_| self.icon_only(owner))
                        .map(|node| node.name.clone())
                })?;
            if text.trim().is_empty() {
                return None;
            }
            let anchor = self.accessible_bounds(owner)?;
            if anchor.size.width <= 0.
                || anchor.size.height <= 0.
                || bounds.size.width <= 20.
                || bounds.size.height <= 12.
            {
                return None;
            }
            if !self.tooltips.keyboard && now < deadline {
                wake = Some(deadline);
                return None;
            }
            Some(Popup {
                owner,
                text,
                anchor,
                bounds,
                font: 13. * self.world.resolve(owner, Theme::SCALE).unwrap().value,
                revision: self.layout.font_revision(),
                foreground: self.world.resolve(owner, Theme::SURFACE).unwrap().value,
                background: self.world.resolve(owner, Theme::TEXT).unwrap().value,
            })
        });
        if self.tooltips.visible.as_ref().map(|(_, popup)| popup) != next.as_ref() {
            if let Some((root, _)) = self.tooltips.visible.take() {
                self.world.despawn(root);
            }
            if let Some(popup) = next {
                let root = popup.mount(self);
                self.tooltips.visible = Some((root, popup));
            }
        }
        wake
    }
}

impl Popup {
    fn mount(&self, ui: &mut Ui) -> Entity {
        let bounds = self.bounds;
        let max_width = (bounds.size.width - 20.).min(320.);
        let size = ui
            .layout
            .shape_text(&self.text, self.font, max_width)
            .map(|shaped| shaped.paragraph.size)
            .unwrap_or(Size {
                width: self.text.chars().count() as f32 * self.font / 2.,
                height: self.font,
            });
        let width = (CoreFloat::ceil(size.width) + 16.).min(bounds.size.width - 4.);
        let height = (CoreFloat::ceil(size.height) + 10.).min(bounds.size.height);
        let x = self.anchor.x - bounds.x + (self.anchor.size.width - width) / 2.;
        let top = self.anchor.y - bounds.y;
        let below = top + self.anchor.size.height + GAP;
        let y = if below + height <= bounds.size.height {
            below
        } else {
            top - height - GAP
        };
        let rect = Rect {
            x: x.clamp(2., (bounds.size.width - width - 2.).max(2.)),
            y: y.clamp(0., bounds.size.height - height),
            size: Size { width, height },
        };
        let root = ui.world.spawn();
        let panel = ui.world.spawn();
        let label = ui.world.spawn();
        ui.world.attach(root, panel).unwrap();
        ui.world.attach(panel, label).unwrap();
        ui.world.set(panel, LayoutStyle::OVERLAY, rect).unwrap();
        ui.world
            .set(
                panel,
                LayoutStyle::CONTAINER,
                Flex {
                    padding: Insets {
                        left: 8.,
                        right: 8.,
                        top: 5.,
                        bottom: 5.,
                    },
                    ..Default::default()
                }
                .into(),
            )
            .unwrap();
        ui.world
            .set(
                panel,
                PaintStyle::BACKGROUND,
                Background {
                    bounds: None,
                    color: self.background,
                },
            )
            .unwrap();
        ui.world
            .insert(label, Label::new(self.text.clone()))
            .unwrap();
        ui.world.set(label, TextStyle::SIZE, self.font).unwrap();
        ui.world
            .set(label, TextStyle::COLOR, self.foreground)
            .unwrap();
        root
    }
}
