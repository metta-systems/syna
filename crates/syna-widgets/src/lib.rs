//! Retained controls. The host owns extraction and presentation.
#![no_std]
extern crate alloc;

use alloc::{string::String, vec::Vec};

pub mod accessibility;
mod editor;
pub mod form;
mod icon;
pub mod list;
mod localization;
pub mod table;

pub use {editor::EditorView, localization::Localization};

mod flow;
mod motion;
mod tooltip;
pub use flow::Flow;

use {
    core::time::Duration,
    motion::ButtonMotion,
    syna_animation::Frame,
    syna_core::{
        Background, Component, Entity, FrameStats, Label, Layout, Local, PaintStyle, Property,
        PropertyRegistry, Rect, Signal, Size, Source, TextStyle, UpdateError, World, passes,
    },
    syna_input::{Dispatcher, Event, Interactive},
    syna_style::{ButtonFeedback, Declarations, OpacityTiming, State, Style},
    syna_theme::{Colors, Theme},
};
pub use {
    syna_core::{Attached, LayoutAlgorithm, LayoutStyle},
    syna_layout_flex::{Align, Axis, Flex, FlexItem, Insets, Justify},
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Container(pub Entity);

pub use Container as Column;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct LabelHandle(pub Entity);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Button(pub Entity);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Role {
    Group,
    Label,
    Button,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Action {
    Activate(Button),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Semantics {
    pub role: Role,
    pub name: String,
    pub enabled: bool,
    pub focused: bool,
    pub pressed: bool,
    pub hovered: bool,
    pub action: Option<Action>,
}

impl Component for Semantics {}

impl Semantics {
    fn new(role: Role) -> Self {
        Self {
            role,
            name: String::new(),
            enabled: true,
            focused: false,
            pressed: false,
            hovered: false,
            action: None,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Palette {
    pub normal: u32,
    pub hovered: u32,
    pub pressed: u32,
    pub disabled: u32,
    pub focus: u32,
}

impl Default for Palette {
    fn default() -> Self {
        Self::from(Colors::LIGHT)
    }
}

impl From<Colors> for Palette {
    fn from(colors: Colors) -> Self {
        Self {
            normal: colors.control,
            hovered: colors.hover,
            pressed: colors.pressed,
            disabled: colors.disabled,
            focus: colors.focus,
        }
    }
}

#[derive(Default, Clone, Debug)]
pub struct ButtonStyle {
    enabled: Local<bool>,
    palette: Local<Palette>,
}

impl Component for ButtonStyle {
    fn register_properties(registry: &mut PropertyRegistry<Self>) {
        registry.register(Self::ENABLED);
        registry.register(Self::PALETTE);
    }
}

impl ButtonStyle {
    pub const ENABLED: &'static Property<Self, bool> = &ENABLED;
    pub const PALETTE: &'static Property<Self, Palette> = &PALETTE;
}

static ENABLED: Property<ButtonStyle, bool> = Property {
    name: "enabled",
    read: |style| &style.enabled,
    write: |style| &mut style.enabled,
    inherit: false,
    default: Some(|| true),
    validate: |_| true,
    equal: PartialEq::eq,
    affects: passes::HIT_TEST | passes::SEMANTICS | passes::PAINT,
};
static PALETTE: Property<ButtonStyle, Palette> = Property {
    name: "palette",
    read: |style| &style.palette,
    write: |style| &mut style.palette,
    inherit: true,
    default: Some(Palette::default),
    validate: |_| true,
    equal: PartialEq::eq,
    affects: passes::PAINT,
};

#[derive(Clone, Copy, Debug)]
struct Content {
    face: Entity,
    label: Entity,
}

impl Component for Content {}

#[derive(Debug)]
struct ButtonPart(Entity);

impl Component for ButtonPart {}

fn button_color(style: &Declarations, tokens: &Colors, enabled: bool) -> u32 {
    style.color.map_or(
        if enabled {
            tokens.on_control
        } else {
            tokens.on_disabled
        },
        |color| color.resolve(tokens),
    )
}

#[derive(Default)]
pub struct Ui {
    icons: icon::Icons,
    tooltips: tooltip::Tooltips,
    caret: Option<editor::ActiveCaret>,
    /// Blink the focused text insertion caret every 500 ms unless motion is reduced.
    pub blink_caret: bool,
    flows: alloc::collections::BTreeMap<Entity, Flow>,
    pub assets: syna_assets::Assets,
    pub world: World,
    pub layout: Layout,
    input: Dispatcher,
    allocations: hashbrown::HashMap<Entity, Signal<Option<Size>>>,
    dirty: Vec<Entity>,
    widget_visits: usize,
    binding_evaluations: usize,
    /// Host input. Components read the effective value through accessibility_preferences().
    pub system_accessibility: syna_a11y::AccessibilityPreferences,
    screen_reader_override: Option<syna_a11y::ScreenReader>,
    pub reduced_motion: bool,
}

fn merge_pass(stats: &mut FrameStats, next: FrameStats) {
    for (total, visits) in stats.passes.iter_mut().zip(next.passes) {
        *total += visits
    }
    stats.measured += next.measured;
    stats.cache_hits += next.cache_hits;
    stats.arranged += next.arranged;
    stats.arrangement_batches += next.arrangement_batches;
    stats.tree_changed |= next.tree_changed;
    let geometry_added = !next.geometry_changed.is_empty() && !stats.geometry_changed.is_empty();
    stats.geometry_changed.extend(next.geometry_changed);
    if geometry_added {
        stats.geometry_changed.sort_unstable();
        stats.geometry_changed.dedup();
    }
    stats.metadata.extend(next.metadata);
    stats.removed.extend(next.removed);
    stats.changed.extend(next.changed);
}

impl Ui {
    pub fn column(&mut self) -> Column {
        self.container(Flex::default())
    }

    pub fn row(&mut self) -> Container {
        self.container(Flex {
            axis: Axis::Row,
            ..Default::default()
        })
    }

    pub fn container(&mut self, algorithm: impl LayoutAlgorithm) -> Container {
        let entity = self.world.spawn();
        self.world
            .set(entity, LayoutStyle::CONTAINER, algorithm.into())
            .unwrap();
        self.world
            .insert(entity, Semantics::new(Role::Group))
            .unwrap();
        Column(entity)
    }

    pub fn semantics(&self, entity: Entity) -> Option<&Semantics> {
        self.world.get(entity)
    }

    pub fn input(&self) -> &Dispatcher {
        &self.input
    }

    /// Update focus through the dispatcher and restyle both old and new targets.
    pub fn change_focus<T>(&mut self, change: impl FnOnce(&mut Dispatcher, &World) -> T) -> T {
        self.dirty.extend(self.input.interaction_targets());
        let result = change(&mut self.input, &self.world);
        self.dirty.extend(self.input.interaction_targets());
        result
    }

    /// Evaluations in the binding commit preceding the last layout.
    pub fn binding_evaluations(&self) -> usize {
        self.binding_evaluations
    }

    /// Buttons styled and label reveals sampled during the last update.
    pub fn widget_visits(&self) -> usize {
        self.widget_visits
    }

    /// Dispatch against the last committed geometry. Update after applying the action.
    pub fn dispatch(&mut self, event: &Event) -> Option<Action> {
        self.dirty.extend(self.input.interaction_targets());
        let outcome = self.input.dispatch(&mut self.world, event, |_, _, _| {});
        self.dirty.extend(self.input.interaction_targets());
        self.tooltip_event(event);
        let target = outcome.activated?;
        self.semantics(target)?.action
    }

    /// Observe the slot assigned by the parent, before clipping. Reads return
    /// None until the first allocation. Repeated calls share a signal, which
    /// Ui retires on the update after its owner is despawned.
    ///
    /// Bind descendants of a stable slot. Feedback into the slot's own
    /// measurement cannot converge within the single follow-up pass.
    pub fn observe_size(&mut self, owner: Entity) -> Signal<Option<Size>> {
        assert!(self.world.contains(owner), "cannot observe a stale owner");
        *self.allocations.entry(owner).or_insert_with(|| {
            self.world
                .signal(self.layout.allocated_slot(owner).map(|slot| slot.size))
        })
    }

    fn publish_sizes(&mut self) -> Result<bool, UpdateError> {
        let mut changed = false;
        self.allocations.retain(|&owner, signal| {
            if !self.world.contains(owner) {
                self.world.remove_signal(*signal);
                return false;
            }
            true
        });
        for (&owner, &signal) in &self.allocations {
            let size = self.layout.allocated_slot(owner).map(|slot| slot.size);
            if self.world.signal_value(signal) != Some(&size) {
                self.world
                    .set_signal(signal, size)
                    .map_err(UpdateError::Binding)?;
                changed = true;
            }
        }
        if !changed {
            return Ok(false);
        }
        self.world.commit().map_err(UpdateError::Binding)?;
        Ok(!self.world.pending_property_changes().is_empty())
    }

    pub fn update(&mut self, bounds: Rect, now: Duration) -> Result<FrameStats, UpdateError> {
        self.update_frame(bounds, Frame::new(now, self.reduced_motion))
    }

    /// Supply the same frame used to sample application-owned layout properties
    /// so their deadlines participate in the host's next wakeup.
    pub fn update_frame(&mut self, bounds: Rect, frame: Frame) -> Result<FrameStats, UpdateError> {
        self.update_frame_with_layout(bounds, frame, |_| Ok(false))
    }

    /// Deliver slots after arrangement and before sampling motion and publishing
    /// hit targets. One bounded follow-up consumes all viewport changes together.
    pub fn update_frame_with_layout(
        &mut self,
        bounds: Rect,
        mut frame: Frame,
        after_layout: impl FnOnce(&mut Ui) -> Result<bool, UpdateError>,
    ) -> Result<FrameStats, UpdateError> {
        let now = frame.now;
        // Include binding outputs before layout consumes property changes.
        self.world.commit().map_err(UpdateError::Binding)?;
        self.binding_evaluations = self.world.binding_stats().evaluations;
        for change in self.world.pending_property_changes() {
            // Equal-valued palette overrides still switch between the component
            // palette and inherited tokens. Clearing a part restores styling.
            if Style::affects(change.property) {
                if change.value_changed && self.world.get::<Content>(change.entity).is_some() {
                    self.dirty.push(change.entity);
                }
                continue;
            }
            if change.property == ButtonStyle::PALETTE.id() {
                self.dirty.push(change.entity);
                continue;
            }
            if (change.property == PaintStyle::BACKGROUND.id()
                || change.property == PaintStyle::GROUP_OPACITY.id()
                || change.property == PaintStyle::OFFSET.id()
                || change.property == TextStyle::COLOR.id()
                || change.property == TextStyle::SIZE.id())
                && matches!(
                    change.previous,
                    Some(Source::Local(owner) | Source::Reset { entity: owner, .. })
                        if owner == change.entity
                )
                && !matches!(
                    change.current,
                    Some(Source::Local(owner) | Source::Reset { entity: owner, .. })
                        if owner == change.entity
                )
            {
                if let Some(part) = self.world.get::<ButtonPart>(change.entity) {
                    self.dirty.push(part.0);
                } else if self.world.get::<Content>(change.entity).is_some() {
                    self.dirty.push(change.entity);
                }
            }
            if !change.value_changed {
                continue;
            }
            if change.property == ButtonStyle::ENABLED.id()
                || (self.world.get::<Content>(change.entity).is_some()
                    && [
                        Theme::TEXT.id(),
                        Theme::SURFACE.id(),
                        Theme::CONTROL.id(),
                        Theme::HOVER.id(),
                        Theme::PRESSED.id(),
                        Theme::DISABLED.id(),
                        Theme::ON_CONTROL.id(),
                        Theme::ON_DISABLED.id(),
                        Theme::FOCUS.id(),
                        Theme::SCALE.id(),
                    ]
                    .contains(&change.property))
            {
                self.dirty.push(change.entity);
            } else if (change.property == Label::TEXT.id()
                || change.property == TextStyle::SIZE.id())
                && let Some(part) = self.world.get::<ButtonPart>(change.entity)
            {
                self.dirty.push(part.0);
            } else if change.property == Label::TEXT.id() {
                self.dirty.push(change.entity);
            }
        }
        self.dirty.sort_unstable();
        self.dirty.dedup();
        // Restore cleared paint anchors before publishing hit geometry.
        for index in 0..self.dirty.len() {
            let entity = self.dirty[index];
            let Some(content) = self.world.get::<Content>(entity).copied() else {
                continue;
            };
            for part in [entity, content.face] {
                if self.world.resolve(part, PaintStyle::BACKGROUND).is_none() {
                    self.world
                        .set_style(
                            part,
                            PaintStyle::BACKGROUND,
                            Background {
                                bounds: None,
                                color: 0,
                            },
                        )
                        .unwrap();
                }
            }
            let scale = self.world.resolve(entity, Theme::SCALE).unwrap().value;
            let enabled = self
                .world
                .resolve(entity, ButtonStyle::ENABLED)
                .unwrap()
                .value;
            let style = self.button_style(entity, enabled);
            if self.world.get::<icon::ButtonIcon>(entity).is_some() {
                let color = button_color(&style, &Colors::resolve(&self.world, entity), enabled);
                self.prepare_icon(entity, content, color);
            }
            if scale != 1. || style.font_size.is_some() {
                let base = self
                    .world
                    .resolve(content.face, TextStyle::SIZE)
                    .unwrap()
                    .value;
                self.world
                    .set_style(
                        content.label,
                        TextStyle::SIZE,
                        (style.font_size.unwrap_or(base) * scale)
                            .clamp(f32::MIN_POSITIVE, f32::MAX),
                    )
                    .unwrap();
            } else if self
                .world
                .resolve(content.label, TextStyle::SIZE)
                .is_some_and(|size| size.source == Source::Styled(content.label))
            {
                self.world.clear(content.label, TextStyle::SIZE).unwrap();
            }
        }
        let mut stats = self.layout.update(&mut self.world, bounds, now)?;
        let bindings_changed = !self.allocations.is_empty() && self.publish_sizes()?;
        if after_layout(self)? || bindings_changed {
            let next = self.layout.update(&mut self.world, bounds, now)?;
            stats.component_passes = 1;
            merge_pass(&mut stats, next);
        }
        self.paint_flows(&mut frame);
        self.widget_visits = 0;
        let mut controls = core::mem::take(&mut self.dirty);

        controls.retain(|&entity| {
            if self.world.get::<Content>(entity).is_some() {
                return true;
            }
            if self.sample_label(entity, &mut frame) {
                self.dirty.push(entity);
            }
            false
        });
        for &entity in &controls {
            let enabled = self
                .world
                .resolve(entity, ButtonStyle::ENABLED)
                .unwrap()
                .value;
            if self
                .world
                .get::<Interactive>(entity)
                .is_none_or(|input| input.enabled != enabled)
            {
                self.world
                    .insert(
                        entity,
                        Interactive {
                            enabled,
                            focusable: true,
                        },
                    )
                    .unwrap();
            }
            let held = enabled && self.input.held(entity);
            let style = self.button_style(entity, enabled);
            let feedback = self.feedback(entity);
            let distance = style
                .translate_y
                .unwrap_or(if held { feedback.travel } else { 0. });
            let timing = style.animate_offset.unwrap_or(if held {
                feedback.press
            } else {
                feedback.release
            });
            ButtonMotion::translate(&mut self.world, entity, distance, timing, &mut frame);
        }
        // Publish sampled offsets before hit testing, including the final
        // sample. This leaves the revision reusable on the next idle frame.
        if self.layout.geometry_revision(&self.world).is_none() {
            let motion = self.layout.update(&mut self.world, bounds, now)?;
            for (total, visits) in stats.passes.iter_mut().zip(motion.passes) {
                *total += visits;
            }
            stats.changed.extend(motion.changed);
        }
        // Resolve hover and capture against the new geometry before painting.
        let dirty_count = controls.len();
        let previous_hover = self.input.hovered();
        controls.extend(self.input.interaction_targets());
        self.input.commit(&self.world, &self.layout);
        if self.input.commit_visits() != 0 || previous_hover != self.input.hovered() {
            controls.extend(self.input.interaction_targets());
            controls.sort_unstable();
            controls.dedup();
        } else {
            controls.truncate(dirty_count);
        }
        for entity in controls {
            let Some(content) = self.world.get::<Content>(entity).copied() else {
                continue;
            };
            let enabled = self
                .world
                .get::<Interactive>(entity)
                .is_some_and(|input| input.enabled);
            self.style(entity, content, enabled, &mut frame);
            Style::commit_states(&mut self.world, entity);
            self.widget_visits += 1;
            if self
                .world
                .get::<ButtonMotion>(entity)
                .is_some_and(ButtonMotion::active)
            {
                self.dirty.push(entity);
            }
        }
        let caret_deadline = self.update_caret(now);
        let tooltip_deadline = self.update_tooltip(bounds, now);
        self.layout.set_animation_deadline(frame.deadline());
        // Commit presentation changes and any tooltip overlay before extraction.
        let paint = self.layout.update(&mut self.world, bounds, now)?;
        stats.next_deadline = paint
            .next_deadline
            .into_iter()
            .chain(tooltip_deadline)
            .chain(caret_deadline)
            .min();
        merge_pass(&mut stats, paint);
        // A follow-up may mount another observer or change a nested allocation.
        // Defer its notification instead of recursively entering layout.
        if stats.component_passes != 0
            && self.allocations.iter().any(|(&owner, &signal)| {
                self.world.signal_value(signal)
                    != Some(&self.layout.allocated_slot(owner).map(|slot| slot.size))
            })
        {
            stats.next_deadline = Some(now);
        }
        if stats.tree_changed {
            stats.changed.retain(|&entity| self.world.contains(entity));
        }
        stats.changed.sort_unstable();
        stats.changed.dedup();
        for &entity in &stats.changed {
            if self
                .semantics(entity)
                .is_some_and(|node| node.role == Role::Label)
                && let Some(label) = self.layout.label(entity)
            {
                let mut node = Semantics::new(Role::Label);
                node.name = label.accessible_name.clone();
                self.world.insert(entity, node).unwrap();
            }
        }
        Ok(stats)
    }

    fn feedback(&self, entity: Entity) -> ButtonFeedback {
        self.world
            .resolve(entity, Style::FEEDBACK)
            .map(|resolved| resolved.value)
            .unwrap_or_default()
    }

    fn button_style(&self, entity: Entity, enabled: bool) -> Declarations {
        Style::resolve(
            &self.world,
            entity,
            "button",
            State {
                disabled: !enabled,
                hovered: enabled && self.input.is_hovered(entity),
                active: enabled && self.input.pressed(entity),
                focused: enabled && self.input.focus() == Some(entity),
            },
        )
    }

    fn style(&mut self, entity: Entity, content: Content, enabled: bool, frame: &mut Frame) {
        let mut node = Semantics::new(Role::Button);
        node.name = self
            .world
            .resolve(content.label, Label::TEXT)
            .unwrap()
            .value;
        // Only remove the decoration installed by this control. The original
        // label may itself start with an identical glyph.
        if let Some(state) = self.world.get::<form::SelectionState>(entity) {
            let marker = state.kind.marker(state.selected);
            if node.name.starts_with(marker) {
                node.name.drain(..marker.len());
            }
        }
        node.enabled = enabled;
        node.focused = enabled && self.input.focus() == Some(entity);
        node.hovered = enabled && self.input.is_hovered(entity);
        node.pressed = enabled && self.input.pressed(entity);
        node.action = enabled.then_some(Action::Activate(Button(entity)));
        let tokens = Colors::resolve(&self.world, entity);
        let palette = self.world.resolve(entity, ButtonStyle::PALETTE).unwrap();
        let colors = if palette.source == Source::Default {
            Palette::from(tokens)
        } else {
            palette.value
        };
        let fill = if !enabled {
            colors.disabled
        } else if node.pressed {
            colors.pressed
        } else if node.hovered {
            colors.hovered
        } else {
            colors.normal
        };
        let enabling = self
            .semantics(entity)
            .is_some_and(|previous| previous.enabled != enabled);
        let style = self.button_style(entity, enabled);
        let feedback = self.feedback(entity);
        let timing = style.animate_background.unwrap_or(if enabling {
            feedback.enable
        } else if node.pressed {
            feedback.press
        } else {
            feedback.release
        });
        let fill = if palette.source == Source::Default {
            style
                .background
                .map_or(fill, |color| color.resolve(&tokens))
        } else {
            fill
        };
        let fill = ButtonMotion::color(&mut self.world, entity, fill, timing, frame);
        if style.opacity.is_some() || style.animate_opacity.is_some() {
            self.world
                .set_style(
                    entity,
                    PaintStyle::GROUP_OPACITY,
                    style.opacity.unwrap_or(1.),
                )
                .unwrap();
        } else if self
            .world
            .resolve(entity, PaintStyle::GROUP_OPACITY)
            .is_some_and(|resolved| resolved.source == Source::Styled(entity))
        {
            self.world.clear(entity, PaintStyle::GROUP_OPACITY).unwrap();
        }
        let timing = style
            .animate_opacity
            .filter(|timing| !timing.duration.is_zero())
            .map(OpacityTiming);
        if self.world.get::<OpacityTiming>(entity).copied() != timing {
            if let Some(timing) = timing {
                self.world.insert(entity, timing).unwrap();
            } else {
                self.world.remove::<OpacityTiming>(entity);
            }
        }
        let border = if node.focused { colors.focus } else { fill };
        for (part, color) in [(entity, border), (content.face, fill)] {
            self.world
                .set_style(
                    part,
                    PaintStyle::BACKGROUND,
                    Background {
                        bounds: None,
                        color,
                    },
                )
                .unwrap();
        }
        self.world
            .set_style(
                content.label,
                TextStyle::COLOR,
                button_color(&style, &tokens, enabled),
            )
            .unwrap();
        if self.semantics(entity) != Some(&node) {
            self.world.insert(entity, node).unwrap();
        }
    }
}

impl Container {
    pub fn child(self, ui: &mut Ui, algorithm: impl LayoutAlgorithm) -> Container {
        let child = ui.container(algorithm);
        ui.world.attach(self.0, child.0).unwrap();
        child
    }

    pub fn row(self, ui: &mut Ui, gap: f32) -> Container {
        self.child(
            ui,
            Flex {
                axis: Axis::Row,
                gap,
                ..Default::default()
            },
        )
    }

    pub fn label(self, ui: &mut Ui, text: impl Into<String>) -> LabelHandle {
        let entity = ui.world.spawn();
        ui.world.attach(self.0, entity).unwrap();
        ui.world.insert(entity, Label::new(text)).unwrap();
        ui.world
            .insert(entity, Semantics::new(Role::Label))
            .unwrap();
        LabelHandle(entity)
    }

    pub fn button(self, ui: &mut Ui, text: impl Into<String>) -> Button {
        let entity = ui.world.spawn();
        let face = ui.world.spawn();
        let label = ui.world.spawn();
        ui.world.attach(self.0, entity).unwrap();
        ui.world.attach(entity, face).unwrap();
        ui.world.attach(face, label).unwrap();
        ui.world.insert(label, Label::new(text)).unwrap();
        ui.world.insert(entity, Content { face, label }).unwrap();
        ui.world.insert(label, ButtonPart(entity)).unwrap();
        ui.world.insert(face, ButtonPart(entity)).unwrap();
        ui.dirty.push(entity);
        // Establish both clip anchors before the first input publication.
        // Styling supplies their colors after resolving hover and focus.
        for part in [entity, face] {
            ui.world
                .set_style(
                    part,
                    PaintStyle::BACKGROUND,
                    Background {
                        bounds: None,
                        color: 0,
                    },
                )
                .unwrap();
        }
        ui.world
            .set(
                entity,
                LayoutStyle::CONTAINER,
                Flex {
                    padding: Insets::all(2.),
                    ..Default::default()
                }
                .into(),
            )
            .unwrap();
        ui.world
            .set(
                face,
                Attached::<FlexItem>::VALUE,
                FlexItem {
                    grow: 1.,
                    ..Default::default()
                },
            )
            .unwrap();
        ui.world
            .set(
                face,
                LayoutStyle::CONTAINER,
                icon::button_layout(false, false).into(),
            )
            .unwrap();
        Button(entity)
    }

    /// Compatibility path for equal-height rows in an explicit viewport.
    pub fn arrange(self, ui: &mut Ui, bounds: Rect, row_height: f32) {
        ui.layout.fixed_rows(self.0, bounds.size, row_height, 0.);
        ui.world
            .set(self.0, PaintStyle::TRANSLATION, [bounds.x, bounds.y])
            .unwrap();
    }
}

impl syna_contracts::ComponentContract for Button {
    fn describe() -> syna_contracts::Descriptor {
        syna_contracts::Descriptor::new("button")
            .property("text", syna_contracts::Kind::Message, true)
            .optional("enabled", true)
            .optional("icon", String::new())
            .optional("icon_only", false)
            .optional("selection", String::new())
            .optional("selected", false)
            .event::<()>("click")
    }
}

impl syna_contracts::ComponentContract for LabelHandle {
    fn describe() -> syna_contracts::Descriptor {
        syna_contracts::Descriptor::new("label").property(
            "text",
            syna_contracts::Kind::Message,
            true,
        )
    }
}
