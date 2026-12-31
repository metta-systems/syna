use super::*;

#[cfg(feature = "providers")]
mod consumers;
pub(crate) mod navigation;
pub mod responsive;
pub mod scroll;

use {
    std::collections::{HashMap, HashSet},
    syna_components::Services,
    syna_core::{Attached, Background, Label, LayoutStyle, PaintStyle, TextStyle},
    syna_edit::Lines,
    syna_layout::Size,
    syna_text_field::MountedField,
    syna_widgets::Container,
};

pub(super) struct Element {
    kind: TypeId,
    key: Option<String>,
    owner: Option<Entity>,
    background: Option<u32>,
    font_size: Option<f32>,
    hint: Option<Entity>,
    state: Option<Box<dyn Any>>,
    children: Vec<Element>,
    #[cfg(feature = "providers")]
    subscription: Option<providers::Subscription>,
    #[cfg(feature = "providers")]
    consumer: Option<Widget>,
}

impl Element {
    fn entity(&self) -> Entity {
        self.owner.unwrap_or_else(|| self.children[0].entity())
    }

    fn find(&self, key: &str) -> Option<Entity> {
        if self.key.as_deref() == Some(key) {
            Some(self.entity())
        } else {
            self.children.iter().find_map(|child| child.find(key))
        }
    }

    pub(super) fn path<'a>(
        &'a mut self,
        target: Entity,
        states: &mut Vec<&'a mut dyn Any>,
    ) -> bool {
        if self.owner == Some(target) {
            return true;
        }

        let depth = states.len();
        if let Some(state) = self.state.as_deref_mut() {
            states.push(state)
        }

        for child in &mut self.children {
            if child.path(target, states) {
                return true;
            }
        }
        states.truncate(depth);
        false
    }

    #[cfg(feature = "providers")]
    fn changed(&self, world: &World) -> bool {
        self.subscription
            .as_ref()
            .is_some_and(|watch| watch.changed(world))
            || self.children.iter().any(|child| child.changed(world))
    }

    fn dispose(self, ui: &mut Ui, store: &mut Store) {
        for child in self.children {
            child.dispose(ui, store)
        }
        #[cfg(feature = "providers")]
        if let Some(watch) = self.subscription {
            watch.dispose(&mut ui.world)
        }

        #[cfg(feature = "providers")]
        if let Some(scope) = self
            .state
            .as_deref()
            .and_then(|state| state.downcast_ref::<providers::ProviderScope>())
        {
            scope.dispose(&mut ui.world);
        }

        if let Some(entity) = self.owner {
            store.builders.remove(&entity);
            store.taps.remove(&entity);
            store.scrolls.remove(&entity);
            if store.drag.as_ref().is_some_and(|drag| drag.owner == entity) {
                store.drag = None;
            }
            store.positions.remove(&entity);
            store.targets.remove(&entity);
            if let Some(mounted) = store.components.remove(&entity) {
                (mounted.unmount)(mounted.instance, ui);
            } else if let Some((field, _)) = store.fields.remove(&entity) {
                field.unmount(ui)
            } else {
                ui.world.despawn(entity);
            }
        }
    }
}

#[derive(Default, Debug, Clone, Copy)]
pub struct Stats {
    pub descriptions: usize,
    pub subscriptions: usize,
    pub entities: usize,
}

#[derive(Default)]
pub(super) struct Store {
    pub(super) components: HashMap<Entity, native::Mounted>,
    pub taps: HashMap<Entity, Tap>,
    pub fields: HashMap<Entity, (MountedField, Change)>,
    pub focus: Option<String>,
    #[cfg(feature = "providers")]
    pub providers: providers::ProviderScope,
    stats: Stats,
    size: Size,
    pub pointer: Option<[f32; 2]>,
    pub navigation: Option<navigation::Navigation>,
    return_focus: Option<Entity>,
    pub(super) drag: Option<scroll::Drag>,
    scrolls: HashMap<Entity, scroll::ScrollState>,
    reflow: bool,
    positions: HashMap<Entity, (usize, usize)>,
    targets: HashSet<Entity>,
    builders: HashMap<Entity, responsive::Responsive>,
}

pub struct Tree {
    navigator: navigation::Navigator,
    pub(super) parent: Container,
    pub(super) store: Store,
    pub(super) roots: Vec<Element>,
}

impl Tree {
    pub fn new(parent: Container) -> Self {
        Self {
            parent,
            navigator: Default::default(),
            store: Store::default(),
            roots: Vec::new(),
        }
    }

    pub fn stats(&self) -> Stats {
        self.store.stats
    }

    pub fn entity(&self, key: &str) -> Option<Entity> {
        self.roots.iter().find_map(|root| root.find(key))
    }

    pub fn root_state<W: StatefulWidget>(&self) -> Option<&W::State> {
        Some(
            &self
                .roots
                .first()?
                .state
                .as_ref()?
                .downcast_ref::<Stored<W>>()?
                .0,
        )
    }

    pub fn root_state_mut<W: StatefulWidget>(&mut self) -> Option<&mut W::State> {
        Some(
            &mut self
                .roots
                .first_mut()?
                .state
                .as_mut()?
                .downcast_mut::<Stored<W>>()?
                .0,
        )
    }

    pub fn component<T: syna_components::Owner>(&self, key: &str) -> Option<&T> {
        self.store
            .components
            .get(&self.entity(key)?)?
            .instance
            .downcast_ref()
    }

    pub fn component_mut<T: syna_components::Owner>(&mut self, key: &str) -> Option<&mut T> {
        let owner = self.entity(key)?;
        self.store
            .components
            .get_mut(&owner)?
            .instance
            .downcast_mut()
    }

    pub fn field(&self, key: &str) -> Option<&MountedField> {
        Some(&self.store.fields.get(&self.entity(key)?)?.0)
    }

    pub fn services(&mut self) -> Services<'_> {
        Store::collect_services(&mut self.store.fields, &mut self.store.components)
    }

    pub(crate) fn active(&self, ui: &Ui, owner: Entity) -> bool {
        core::iter::successors(Some(owner), |current| ui.world.parent(*current))
            .any(|entity| entity == self.parent.0)
    }

    pub fn semantics(&self, ui: &Ui, window: &mut syna_a11y::Window, title: &str) {
        let fields = self
            .store
            .fields
            .iter()
            .filter(|(owner, _)| self.active(ui, **owner))
            .filter_map(|(_, (field, _))| field.accessibility(ui));

        let targets = self
            .store
            .targets
            .iter()
            .filter(|owner| self.active(ui, **owner))
            .filter_map(|&owner| {
                Some(ui.accessible_button(owner, &ui.semantics(owner)?.name, None))
            });

        let components = self
            .store
            .components
            .iter()
            .filter_map(|(&owner, mounted)| {
                if !self.active(ui, owner) {
                    return None;
                }
                syna_components::lookup::<dyn syna_components::Accessible>(
                    ui,
                    owner,
                    mounted.instance.as_ref(),
                )?
                .subtree(ui, Some(window))
            });

        let providers = fields
            .chain(targets)
            .chain(components)
            .chain(self.carousel_subtrees(ui))
            .collect::<Vec<_>>();
        ui.accessibility_from_with_positions(window, title, [self.parent.0], providers, |owner| {
            self.store.positions.get(&owner).copied()
        });
    }

    #[cfg(feature = "providers")]
    pub fn providers(&mut self) -> &mut providers::ProviderScope {
        &mut self.store.providers
    }

    /// Check after committing World signals.
    #[cfg(feature = "providers")]
    pub fn changed(&self, world: &World) -> bool {
        self.roots.iter().any(|root| root.changed(world))
    }

    pub fn rebuild(&mut self, ui: &mut Ui, widget: impl Into<Widget>) {
        let focused = ui.input().focus();
        self.store.reflow = false;
        self.store.stats = Stats::default();
        self.store
            .reconcile(ui, self.parent, &mut self.roots, vec![widget.into()]);

        if let Some(previous) = focused
            && !ui.world.contains(previous)
            && self.store.focus.is_none()
        {
            self.store.return_focus = Some(previous);
        }
        self.refresh_entity_count(ui);
    }

    fn refresh_entity_count(&mut self, ui: &Ui) {
        self.store.stats.entities = ui
            .world
            .traversal()
            .subtree_range(self.roots[0].entity())
            .unwrap()
            .len();
    }

    /// Commit provider changes before building, then publish geometry before restoring focus.
    pub fn frame(
        &mut self,
        ui: &mut Ui,
        extractor: &mut syna_extract::Extractor,
        host: &mut syna_host::HostContext,
        rebuild: bool,
        build: impl FnOnce() -> Widget,
    ) -> syna_host::Frame {
        #[cfg(feature = "providers")]
        ui.world.commit().unwrap();

        let mut frame = syna_animation::Frame::new(host.now, ui.reduced_motion);
        let resized = self.store.size != host.viewport.size;
        self.store.size = host.viewport.size;
        let scrolling = self.animate_scroll(&mut frame);
        if self.navigate(ui, &mut frame)
            || scrolling
            || resized
            || rebuild
            || self.store.reflow
            || self.roots.is_empty()
        {
            self.rebuild(ui, self.describe(build))
        } else {
            #[cfg(feature = "providers")]
            self.refresh_consumers(ui);
        }

        let bounds = syna_layout::Rect {
            size: host.viewport.size,
            ..Default::default()
        };

        self.services().cancel_unfocused(ui);
        let stats = ui
            .update_frame_with_layout(bounds, frame, |ui| {
                let changed = self.after_layout(ui)?;
                for &owner in &self.store.targets {
                    let Some(slot) = ui.layout.allocated_slot(owner) else {
                        continue;
                    };
                    let thickness = if ui.input().focus() == Some(owner) {
                        2.
                    } else if ui.input().is_hovered(owner) {
                        1.
                    } else {
                        0.
                    };
                    if thickness == 0. || slot.size.width < 5. || slot.size.height < 5. {
                        if ui.world.resolve(owner, PaintStyle::LAYERS).is_some() {
                            ui.world.clear(owner, PaintStyle::LAYERS).unwrap();
                        }
                        continue;
                    }
                    let color = ui
                        .world
                        .resolve(owner, syna_theme::Theme::FOCUS)
                        .unwrap()
                        .value;
                    let rect = syna_paint::Rect::new(
                        1.,
                        1.,
                        slot.size.width as f64 - 1.,
                        slot.size.height as f64 - 1.,
                    );
                    let border = syna_paint::Layer::Stroke {
                        shape: syna_paint::Shape::Rounded { rect, radius: 5. },
                        brush: syna_paint::Brush::Solid(color),
                        width: thickness,
                    };
                    ui.world
                        .set(owner, PaintStyle::LAYERS, [border].into())
                        .unwrap();
                }
                Ok(changed)
            })
            .unwrap();

        let reflow = self.refine_viewports(ui);
        if self.restore_focus(ui) || reflow {
            host.request_redraw()
        }
        let caret = ui.input().focus().and_then(|owner| {
            self.services()
                .get::<dyn syna_components::ImeTarget>(ui, owner)?
                .caret(ui)
        });
        host.set_ime_area(caret);
        let transaction = extractor.extract(&ui.world, &ui.layout, &stats).unwrap();
        syna_host::Frame { transaction, stats }
    }

    pub fn restore_focus(&mut self, ui: &mut Ui) -> bool {
        let target = self
            .store
            .focus
            .take()
            .and_then(|key| self.entity(&key))
            .or(self.store.return_focus.take());
        let Some(entity) = target else { return false };
        let focused = ui.change_focus(|input, world| input.focus_entity(world, entity));
        if !focused && self.transitioning() {
            self.store.return_focus = Some(entity)
        } else if !focused {
            ui.change_focus(|input, world| input.traverse_focus(world, false));
            return true;
        }
        focused
    }

    pub fn unmount(mut self, ui: &mut Ui) {
        self.clear_pages(ui);
        #[cfg(feature = "providers")]
        self.store.providers.dispose(&mut ui.world);
    }
}

impl Store {
    fn collect_services<'a>(
        fields: &'a mut HashMap<Entity, (MountedField, Change)>,
        components: &'a mut HashMap<Entity, native::Mounted>,
    ) -> Services<'a> {
        let mut services = Services::default();
        for (&owner, mounted) in components {
            services.include(owner, mounted.instance.as_mut());
        }
        for (field, _) in fields.values_mut() {
            services.add(field)
        }
        services
    }

    fn reconcile(
        &mut self,
        ui: &mut Ui,
        parent: Container,
        children: &mut Vec<Element>,
        widgets: Vec<Widget>,
    ) {
        let mut keys = HashSet::new();
        for widget in &widgets {
            if let Some(key) = &widget.key {
                assert!(keys.insert(key), "duplicate sibling key {key}")
            }
        }

        let mut previous: Vec<_> = children.drain(..).map(Some).collect();
        let indices: HashMap<_, _> = previous
            .iter()
            .enumerate()
            .filter_map(|(index, child)| Some((child.as_ref()?.key.clone()?, index)))
            .collect();

        for (index, widget) in widgets.into_iter().enumerate() {
            let slot = widget
                .key
                .as_ref()
                .map_or(Some(index), |key| indices.get(key).copied());
            let retained = slot
                .and_then(|index| previous.get_mut(index))
                .and_then(|slot| {
                    let element = slot.as_ref()?;
                    if element.key == widget.key && element.kind == widget.kind {
                        slot.take()
                    } else {
                        None
                    }
                });
            let mut element = retained.unwrap_or_else(|| Element {
                kind: widget.kind,
                key: widget.key.clone(),
                owner: None,
                background: None,
                font_size: None,
                hint: None,
                state: None,
                children: Vec::new(),
                #[cfg(feature = "providers")]
                subscription: None,
                #[cfg(feature = "providers")]
                consumer: None,
            });
            self.update(ui, parent, &mut element, widget);
            children.push(element);
        }

        for element in previous.into_iter().flatten() {
            element.dispose(ui, self)
        }

        if children.len() > 1 {
            let mut before = None;
            for child in children.iter().rev() {
                ui.world
                    .reparent(child.entity(), Some(parent.0), before)
                    .unwrap();
                before = Some(child.entity());
            }
        }
    }

    fn update(&mut self, ui: &mut Ui, parent: Container, element: &mut Element, widget: Widget) {
        self.stats.descriptions += 1;
        let context = BuildContext {
            viewport: self.size,
            catalog: ui
                .world
                .resolve(parent.0, syna_widgets::Localization::CATALOG)
                .and_then(|resolved| resolved.value),
        };
        let mut item = widget.item.unwrap_or_default();
        if let Some(owner) = element.owner {
            self.taps.remove(&owner);
        }

        #[cfg(feature = "providers")]
        if let Description::Consume(build) = &widget.description {
            element.consumer = Some(Widget {
                kind: widget.kind,
                key: widget.key.clone(),
                description: Description::Consume(build.clone()),
                placement: widget.placement.clone(),
                flow: widget.flow.clone(),
                activation: widget.activation.clone(),
                item: widget.item,
                background: widget.background,
            });
        }

        let child = match widget.description {
            Description::Build(build) => Some(build(&context, &mut element.state)),
            #[cfg(feature = "providers")]
            Description::Consume(build) => {
                let (child, watch) = self
                    .providers
                    .observe(&mut ui.world, |reference| build(&context, reference));
                self.stats.subscriptions += usize::from(watch.is_some());
                if let Some(previous) = element.subscription.take() {
                    previous.dispose(&mut ui.world);
                }
                element.subscription = watch;
                Some(child)
            }
            #[cfg(feature = "providers")]
            Description::Scope(scope) => {
                element.state.get_or_insert_with(|| {
                    let nested = self.providers.child();
                    for initialize in scope.initialize {
                        initialize(&nested, &mut ui.world);
                    }
                    Box::new(nested)
                });
                Some(*scope.child)
            }
            Description::Component(mount) => {
                if element.owner.is_none() {
                    let (owner, mounted) = mount(ui, parent);
                    assert_eq!(ui.world.parent(owner), Some(parent.0));
                    assert!(self.components.insert(owner, mounted).is_none());
                    element.owner = Some(owner);
                }
                None
            }
            Description::Responsive(builder) => {
                let owner = *element
                    .owner
                    .get_or_insert_with(|| parent.child(ui, syna_layout_stack::Stack::default()).0);
                self.builders.insert(
                    owner,
                    responsive::Responsive::new(ui, owner, context, builder),
                );
                None
            }
            Description::Layout(layout, children) => {
                let entity = *element
                    .owner
                    .get_or_insert_with(|| parent.child(ui, syna_layout_stack::Stack::default()).0);
                ui.world
                    .set(entity, LayoutStyle::CONTAINER, layout)
                    .unwrap();
                self.reconcile(ui, Container(entity), &mut element.children, children);
                None
            }
            Description::Scroll(view) => {
                self.scroll_view(ui, parent, element, view);
                None
            }
            Description::Image(source) => {
                let entity = *element.owner.get_or_insert_with(|| {
                    let child = ui.world.spawn();
                    ui.world.attach(parent.0, child).unwrap();
                    child
                });
                ui.world.set(entity, PaintStyle::IMAGE, source).unwrap();
                None
            }
            Description::Surface(child, action, layers) => {
                let entity = *element
                    .owner
                    .get_or_insert_with(|| parent.child(ui, syna_layout_stack::Stack::default()).0);
                if let Some(layers) = layers {
                    ui.world.set(entity, PaintStyle::LAYERS, layers).unwrap();
                }
                if let Some((name, tap)) = action {
                    self.taps.insert(entity, tap);
                    self.targets.insert(entity);
                    if ui.world.get::<syna_input::Interactive>(entity).is_none() {
                        ui.world
                            .insert(entity, syna_input::Interactive::default())
                            .unwrap();
                    }
                    ui.world
                        .insert(
                            entity,
                            syna_widgets::Semantics {
                                role: syna_widgets::Role::Button,
                                name,
                                enabled: true,
                                focused: false,
                                pressed: false,
                                hovered: false,
                                action: Some(syna_widgets::Action::Activate(syna_widgets::Button(
                                    entity,
                                ))),
                            },
                        )
                        .unwrap();
                }
                self.reconcile(ui, Container(entity), &mut element.children, vec![*child]);
                None
            }
            Description::Label(text) => {
                let entity = *element.owner.get_or_insert_with(|| parent.label(ui, "").0);
                ui.world.set(entity, Label::TEXT, text).unwrap();
                None
            }
            Description::Text(text, size, color) => {
                let entity = *element.owner.get_or_insert_with(|| parent.label(ui, "").0);
                ui.world.set(entity, Label::TEXT, text).unwrap();
                ui.world.set(entity, TextStyle::COLOR, color).unwrap();
                if element.font_size != Some(size) {
                    ui.world
                        .bind(entity, TextStyle::SIZE, move |context| {
                            Ok(size * context.property(entity, syna_theme::Theme::SCALE)?)
                        })
                        .unwrap();
                    element.font_size = Some(size);
                }
                None
            }
            Description::Button(label, tap) => {
                let entity = *element.owner.get_or_insert_with(|| parent.button(ui, "").0);
                let caption = syna_widgets::Button(entity).label(ui).unwrap().0;
                ui.world.set(caption, Label::TEXT, label).unwrap();
                self.taps.insert(entity, tap);
                None
            }
            Description::Field(name, initial, change) => {
                let placeholder = context.translate(&name);
                item.min.height = item.min.height.max(38.).min(item.max.height);
                if let Some(entity) = element.owner {
                    let entry = self.fields.get_mut(&entity).unwrap();
                    entry.0.set_name(name);
                    entry.1 = change;
                } else {
                    let field = syna_text_field::TextField::mount(
                        ui,
                        parent,
                        name,
                        &initial,
                        Lines::Single,
                        Size {
                            width: 240.,
                            height: 38.,
                        },
                    )
                    .expect("install text resources before mounting a field");
                    element.owner = Some(field.root());
                    self.fields.insert(field.root(), (field, change));
                }
                let root = element.entity();
                let hint = *element.hint.get_or_insert_with(|| {
                    let label = Container(root).label(ui, "").0;
                    ui.world
                        .set(
                            label,
                            Attached::<syna_layout_absolute::AbsolutePlacement>::VALUE,
                            syna_layout_absolute::AbsolutePlacement {
                                left: Some(5.),
                                top: Some(9.),
                                right: Some(4.),
                                height: Some(22.),
                                ..Default::default()
                            },
                        )
                        .unwrap();
                    ui.world.set(label, TextStyle::COLOR, 0x787878ff).unwrap();
                    ui.world.set(label, TextStyle::SIZE, 14.).unwrap();
                    label
                });
                let show = self.fields[&root].0.editor().display().is_empty();
                ui.world
                    .set(
                        hint,
                        Label::TEXT,
                        if show { placeholder } else { String::new() },
                    )
                    .unwrap();
                None
            }
        };

        if let Some(mut child) = child {
            child.placement = widget.placement.or(child.placement);
            child.flow = widget.flow.or(child.flow);
            child.activation = widget.activation.or(child.activation);
            child.item = widget.item.or(child.item);
            child.background = widget.background.or(child.background);
            #[cfg(feature = "providers")]
            let previous = self.enter_scope(element);
            self.reconcile(ui, parent, &mut element.children, vec![child]);
            #[cfg(feature = "providers")]
            if let Some(previous) = previous {
                self.providers = previous;
            }
            return;
        }

        let entity = element.entity();
        ui.world
            .set(entity, Attached::<FlexItem>::VALUE, item)
            .unwrap();
        if let Some(place) = widget.placement {
            place(ui, entity);
        }
        if let Some(action) = widget.activation {
            self.taps.insert(entity, action);
        }

        if let Some(flow) = widget.flow {
            ui.set_flow(entity, flow);
        } else {
            ui.clear_flow(entity);
        }
        if widget.background == element.background {
            return;
        }
        element.background = widget.background;
        if let Some(color) = widget.background {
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
        } else {
            ui.world.clear(entity, PaintStyle::BACKGROUND).unwrap();
        }
    }
}
