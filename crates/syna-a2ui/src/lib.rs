//! A2UI 1.0 surfaces mounted in host-owned Syna containers.
mod functions;
mod input;
mod lower;
pub mod markup;
mod model;

pub use {
    functions::{Catalog, Dispatch, Type},
    model::BASIC,
};
use {
    lower::{Address, Decoration, Plan, Route},
    model::*,
    serde_json::{Value, json},
    std::{
        collections::{BTreeMap, BTreeSet},
        sync::Arc,
    },
    syna_core::{Attached, Entity, Label, PaintStyle, Signal, TextStyle},
    syna_declarative::{Registry, Screen, syntax::Document},
    syna_input::{Button as PointerButton, PointerChange},
    syna_layout::Rect,
    syna_layout_flex::FlexItem,
    syna_widgets::{Action, Button, Container, Ui},
};

type Result<T> = core::result::Result<T, String>;

/// One bounded slot in a host UI. Allocate a separate slot for each allowed surface.
pub struct Surface {
    parent: Container,
    catalog: Catalog,
    id: Option<String>,
    model: Model,
    plan: Plan,
    document: Option<Document>,
    screen: Screen<()>,
    signals: BTreeMap<Address, Signal<String>>,
    drag: Option<Entity>,
    pointer: Option<[f32; 2]>,
    lists: BTreeMap<Address, syna_widgets::form::ScrollGroup>,
}

fn screen(parent: Container, catalog: &Catalog) -> Screen<()> {
    let mut registry = Registry::default();
    registry.command("activate", ());
    for register in catalog.register.values() {
        register(&mut registry)
    }
    Arc::new(registry).screen(parent)
}

fn refs(address: &Address) -> Vec<&str> {
    address.iter().map(String::as_str).collect()
}

impl Surface {
    pub fn new(parent: Container, catalog: Catalog) -> Self {
        Self {
            parent,
            screen: screen(parent, &catalog),
            catalog,
            id: None,
            model: Model::default(),
            plan: Plan::default(),
            document: None,

            signals: BTreeMap::new(),
            drag: None,
            pointer: None,
            lists: BTreeMap::new(),
        }
    }

    pub fn data(&self) -> &Value {
        &self.model.data
    }

    pub fn screen(&self) -> &Screen<()> {
        &self.screen
    }

    pub fn screen_mut(&mut self) -> &mut Screen<()> {
        &mut self.screen
    }

    /// Run once inside Ui::update_frame_with_layout for each mounted surface.
    pub fn after_layout(
        &mut self,
        ui: &mut Ui,
    ) -> core::result::Result<bool, syna_core::UpdateError> {
        let mut changed = self.screen.after_layout(ui)?;
        for (address, list) in &mut self.lists {
            if let Some(owner) = self.screen.entity(&refs(address)) {
                changed |= list.after_layout(ui, Container(owner));
            }
        }
        Ok(changed)
    }

    /// Convenience scheduler when a single surface owns the frame.
    pub fn update_frame(
        &mut self,
        ui: &mut Ui,
        bounds: Rect,
        mut frame: syna_animation::Frame,
    ) -> core::result::Result<syna_core::FrameStats, syna_declarative::FrameError> {
        use syna_declarative::FrameError;
        self.screen
            .update(ui, &mut frame)
            .map_err(FrameError::Binding)?;
        ui.update_frame_with_layout(bounds, frame, |ui| self.after_layout(ui))
            .map_err(FrameError::Layout)
    }

    pub fn entity(&self, id: &str) -> Option<Entity> {
        self.screen.entity(&refs(self.plan.ids.get(id)?))
    }

    /// Parse one wire message. A rejected update never replaces the live model.
    pub fn receive(&mut self, ui: &mut Ui, message: &str) -> Result<()> {
        if message.len() > MAX_BYTES {
            return Err("message too large".into());
        }
        let message: Value = serde_json::from_str(message).map_err(|error| error.to_string())?;
        let envelope = message.as_object().ok_or("expected envelope")?;
        if message["version"] != "1.0" || envelope.len() != 2 {
            return Err("expected version 1.0 and one operation".into());
        }
        let (operation, body) = envelope.iter().find(|(key, _)| *key != "version").unwrap();
        let id = string(body, "surfaceId")?;
        if id.is_empty() || id.len() > 128 {
            return Err("invalid surface ID".into());
        }
        if operation == "deleteSurface" {
            if self.id.as_deref() == Some(id) {
                self.clear(ui)
            }
            return Ok(());
        }
        let mut next = if operation == "createSurface" {
            if self.id.is_some() {
                return Err("surface already occupied".into());
            }
            if body.get("catalogId").is_some_and(|id| id != BASIC) {
                return Err("unknown catalog".into());
            }
            let data = body.get("dataModel").cloned().unwrap_or_else(|| json!({}));
            if !data.is_object() {
                return Err("expected data model object".into());
            }
            Model {
                data,
                ..Default::default()
            }
        } else {
            if self.id.as_deref() != Some(id) {
                return Err("unknown surface".into());
            }
            self.model.clone()
        };
        match operation.as_str() {
            "createSurface" if body.get("components").is_none() => {}
            "createSurface" | "updateComponents" => {
                next.insert(&body["components"], &self.catalog)?
            }
            "updateDataModel" => {
                let pointer = body
                    .get("path")
                    .map(|_| string(body, "path"))
                    .transpose()?
                    .unwrap_or("/");
                write(
                    &mut next.data,
                    pointer,
                    body.get("value").ok_or("missing value")?.clone(),
                )?;
            }
            _ => return Err("unsupported operation".into()),
        }
        self.publish(ui, next)?;
        self.id = Some(id.into());
        Ok(())
    }

    fn publish(&mut self, ui: &mut Ui, next: Model) -> Result<()> {
        if serde_json::to_vec(&(&next.nodes, &next.data, &next.filters, &next.tabs))
            .map_err(|error| error.to_string())?
            .len()
            > MAX_BYTES
        {
            return Err("surface storage limit".into());
        }
        next.reset_budget();
        let mut plan = Plan::default();
        let document = plan
            .build(&next, "root", &vec![], "")?
            .map(|root| Document {
                file: "surface".into(),
                root,
            });
        let structure_changed = self.document != document;
        let previous_owners: BTreeMap<_, _> = self
            .plan
            .decorations
            .keys()
            .chain(self.lists.keys())
            .filter(|address| {
                self.plan.decorations.get(*address) != plan.decorations.get(*address)
                    || self.plan.lists.get(*address) != plan.lists.get(*address)
            })
            .filter_map(|address| {
                self.screen
                    .entity(&refs(address))
                    .map(|entity| (address.clone(), entity))
            })
            .collect();
        if structure_changed {
            if let Some(document) = &document {
                self.screen
                    .reconcile(ui, document)
                    .map_err(|error| error.to_string())?;
            } else {
                self.reset_screen(ui);
            }
            for address in self
                .lists
                .keys()
                .filter(|address| !plan.lists.contains_key(*address))
            {
                if let Some(&owner) = previous_owners.get(address)
                    && ui.world.contains(owner)
                {
                    ui.world.clear(owner, PaintStyle::CLIP).unwrap();
                    for item in ui.world.children(owner).collect::<Vec<_>>() {
                        ui.world.clear(item, PaintStyle::TRANSLATION).unwrap();
                    }
                }
            }
            self.lists
                .retain(|address, _| plan.lists.contains_key(address));
            for (address, horizontal) in &plan.lists {
                let entity = self.screen.entity(&refs(address)).unwrap();
                self.lists.entry(address.clone()).or_default().attach(
                    ui,
                    Container(entity),
                    *horizontal,
                );
            }
            self.signals.retain(|address, signal| {
                if plan.captions.contains_key(address) {
                    true
                } else {
                    ui.world.remove_signal(*signal);
                    false
                }
            });
        }
        for (address, text) in &plan.captions {
            let signal = *self
                .signals
                .entry(address.clone())
                .or_insert_with(|| ui.world.signal(text.clone()));
            if structure_changed {
                let entity = self.screen.entity(&refs(address)).unwrap();
                ui.world
                    .bind(entity, Label::TEXT, move |context| context.read(signal))
                    .unwrap();
            }
            if self.plan.captions.get(address) != Some(text) {
                ui.world.set_signal(signal, text.clone()).unwrap();
            }
        }
        for (address, (_, text)) in &plan.fields {
            self.screen
                .field(&refs(address))
                .unwrap()
                .set_text(ui, text);
        }
        if structure_changed || self.plan.decorations != plan.decorations {
            for (address, style) in &self.plan.decorations {
                if plan.decorations.get(address) == Some(style) {
                    continue;
                }
                if let Some(&owner) = previous_owners.get(address)
                    && ui.world.contains(owner)
                {
                    match style {
                        Decoration::Size(_) => ui.world.clear(owner, TextStyle::SIZE).unwrap(),
                        Decoration::Card => ui.world.clear(owner, PaintStyle::BACKGROUND).unwrap(),
                        Decoration::Divider(_) => {
                            ui.world.clear(owner, PaintStyle::BACKGROUND).unwrap();
                            ui.world.clear(owner, Attached::<FlexItem>::VALUE).unwrap();
                        }
                        Decoration::Image(_) => Container(owner).image_source(ui, None),
                    }
                }
            }
            for (address, style) in &plan.decorations {
                let entity = self.screen.entity(&refs(address)).unwrap();
                self.decorate(ui, entity, style);
            }
        }
        self.model = next;
        self.document = document;
        self.plan = plan;
        Ok(())
    }

    fn decorate(&self, ui: &mut Ui, entity: Entity, style: &Decoration) {
        let container = Container(entity);
        match style {
            Decoration::Size(size) => ui
                .world
                .set(entity, TextStyle::SIZE, f32::from(*size))
                .unwrap(),
            Decoration::Image(key) => {
                container.image_source(ui, self.catalog.images.get(key).cloned())
            }
            Decoration::Card => container.card(ui),
            Decoration::Divider(vertical) => container.divider(ui, *vertical),
        }
    }

    fn route(&self, ui: &Ui, entity: Entity) -> Option<&Route> {
        self.screen.command(ui, Action::Activate(Button(entity)))?;
        self.plan
            .routes
            .iter()
            .find(|(address, _)| self.screen.entity(&refs(address)) == Some(entity))
            .map(|(_, route)| route)
    }

    pub fn activate(&mut self, ui: &mut Ui, entity: Entity) -> Result<Option<Dispatch>> {
        let Some(route) = self.route(ui, entity) else {
            return Ok(None);
        };
        let mut next = self.model.clone();
        match route {
            Route::Action(id, scope) => {
                return self
                    .catalog
                    .dispatch(&self.model, self.id.as_deref().unwrap(), id, scope)
                    .map(Some);
            }
            Route::Set(pointer, value) => pointer.set(&mut next, value.clone())?,
            Route::Choice(target, mode, option) => {
                let mut selected = lower::strings(target.read(&next).clone())?;
                mode.toggle(&mut selected, option);
                target.set(&mut next, json!(selected))?;
            }
            Route::Tab(key, index) => {
                next.tabs.insert(key.clone(), *index);
            }
            Route::Track(..) => return Ok(None),
        }
        self.publish(ui, next)?;
        Ok(None)
    }

    fn reset_screen(&mut self, ui: &mut Ui) {
        core::mem::replace(&mut self.screen, screen(self.parent, &self.catalog)).unmount(ui);
        for signal in core::mem::take(&mut self.signals).into_values() {
            ui.world.remove_signal(signal)
        }
        self.drag = None;
        self.lists.clear();
        self.pointer = None;
    }

    pub fn clear(&mut self, ui: &mut Ui) {
        self.reset_screen(ui);
        self.document = None;
        self.id = None;
        self.plan = Plan::default();
        self.model = Model::default();
    }
}
