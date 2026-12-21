//! Optional interfaces on retained owners. ECS stores typed projections, never
//! pointers into movable application state. Routers borrow instances per use.
#![no_std]
extern crate alloc;

use {
    alloc::{collections::BTreeMap, string::String, vec::Vec},
    core::any::Any,
    syna_a11y::{Request, Subtree, Window},
    syna_animation::Frame,
    syna_commands::{Command, Responder, Status},
    syna_core::{Component, Entity, FrameStats, Rect, UpdateError, World},
    syna_edit::{Caret, Clipboard, Edit, Outcome},
    syna_widgets::Ui,
};

/// The stable ECS root of this instance, independent of any internal labels or rows.
pub trait Owner: Any {
    fn owner(&self) -> Entity;
}

/// Supply virtual semantics and route requests for this owner only.
pub trait Accessible {
    fn subtree(&self, ui: &Ui, previous: Option<&Window>) -> Option<Subtree>;

    fn request(
        &mut self,
        _ui: &mut Ui,
        _request: Request,
        _clipboard: &mut dyn Clipboard,
    ) -> AccessResult {
        AccessResult::Unhandled
    }
}

#[derive(Debug, PartialEq, Eq)]
pub enum AccessResult {
    Unhandled,
    Handled,
    Open(String),
}

pub trait Focusable {
    fn focus(&self, ui: &mut Ui) -> bool;
}

pub trait Editable {
    fn selection(&self) -> (Caret, Caret);

    fn point(
        &mut self,
        ui: &mut Ui,
        position: [f32; 2],
        extend: bool,
        clipboard: &mut dyn Clipboard,
    ) -> bool;
}

/// Hosts capture the owner at composition start and keep that target through commit.
pub trait ImeTarget {
    fn accepts_ime(&self) -> bool;
    fn preedit(&mut self, ui: &mut Ui, text: &str, cursor: Option<(usize, usize)>);
    fn commit_ime(&mut self, ui: &mut Ui, text: &str);

    /// Idempotent. Called while this owner is unfocused.
    fn cancel_ime(&mut self, ui: &mut Ui);

    fn caret(&self, ui: &Ui) -> Option<Rect>;
}

pub trait CommandTarget<C = Edit> {
    fn status(&self, ui: &Ui, command: &Command<C>) -> Status;

    fn execute(
        &mut self,
        ui: &mut Ui,
        command: Command<C>,
        clipboard: &mut dyn Clipboard,
    ) -> Outcome;
}

pub trait AfterLayout {
    /// Return true only if the new allocation requires another layout pass.
    fn after_layout(&mut self, ui: &mut Ui, slot: Rect) -> Result<bool, UpdateError>;
}

/// Every capability has its own sparse component type. The conversions check
/// both the concrete type and the generation of the borrowed owner.
pub struct Capability<S: ?Sized + 'static> {
    read: for<'a> fn(Entity, &'a dyn Any) -> Option<&'a S>,
    write: for<'a> fn(Entity, &'a mut dyn Any) -> Option<&'a mut S>,
}

impl<S: ?Sized + 'static> Component for Capability<S> {}

pub fn lookup<'a, S: ?Sized + 'static>(
    ui: &Ui,
    owner: Entity,
    instance: &'a dyn Any,
) -> Option<&'a S> {
    (ui.world.get::<Capability<S>>(owner)?.read)(owner, instance)
}

pub fn lookup_mut<'a, S: ?Sized + 'static>(
    ui: &Ui,
    owner: Entity,
    instance: &'a mut dyn Any,
) -> Option<&'a mut S> {
    (ui.world.get::<Capability<S>>(owner)?.write)(owner, instance)
}

/// Implement this conversion for a new interface to extend registration
/// without changing any existing component.
pub trait Expose<S: ?Sized + 'static>: Owner {
    fn read(&self) -> &S;
    fn write(&mut self) -> &mut S;
}

/// Register only the interfaces this owner supplies. Unmounting the ECS
/// subtree removes the registrations along with its other components.
pub struct Registration<'a, T: Owner> {
    ui: &'a mut Ui,
    instance: &'a T,
}

impl<'a, T: Owner> Registration<'a, T> {
    pub fn new(ui: &'a mut Ui, instance: &'a T) -> Self {
        Self { ui, instance }
    }

    pub fn provide<S: ?Sized + 'static>(&mut self) -> &mut Self
    where
        T: Expose<S>,
    {
        let capability = Capability::<S> {
            read: |owner, value| {
                let instance = value.downcast_ref::<T>()?;
                (instance.owner() == owner).then(|| instance.read())
            },
            write: |owner, value| {
                let instance = value.downcast_mut::<T>()?;
                (instance.owner() == owner).then(|| instance.write())
            },
        };
        assert!(
            self.ui
                .world
                .insert(self.instance.owner(), capability)
                .is_ok(),
            "register services on a live owner"
        );
        self
    }

    pub fn command_target<C: 'static>(&mut self) -> &mut Self
    where
        T: CommandTarget<C>,
    {
        self.provide::<dyn CommandTarget<C>>()
    }
}

macro_rules! interface {
    ($method:ident, $service:ident) => {
        impl<T: Owner + $service> Expose<dyn $service> for T {
            fn read(&self) -> &(dyn $service + 'static) {
                self
            }

            fn write(&mut self) -> &mut (dyn $service + 'static) {
                self
            }
        }

        impl<T: Owner + $service> Registration<'_, T> {
            pub fn $method(&mut self) -> &mut Self {
                self.provide::<dyn $service>()
            }
        }
    };
}

interface!(accessible, Accessible);
interface!(focusable, Focusable);
interface!(editable, Editable);
interface!(ime_target, ImeTarget);
interface!(after_layout, AfterLayout);

impl<C: 'static, T: Owner + CommandTarget<C>> Expose<dyn CommandTarget<C>> for T {
    fn read(&self) -> &(dyn CommandTarget<C> + 'static) {
        self
    }

    fn write(&mut self) -> &mut (dyn CommandTarget<C> + 'static) {
        self
    }
}

/// A temporary set of instance borrows. Rebuild after structural changes.
/// Pass only owners from the UI that will receive the request.
#[derive(Default)]
pub struct Services<'a> {
    instances: BTreeMap<Entity, &'a mut dyn Any>,
}

impl<'a> Services<'a> {
    pub fn add<T: Owner>(&mut self, instance: &'a mut T) {
        self.include(instance.owner(), instance);
    }

    /// For hosts which already store type-erased mounted instances.
    pub fn include(&mut self, owner: Entity, instance: &'a mut dyn Any) {
        self.instances.insert(owner, instance);
    }

    pub fn get<S: ?Sized + 'static>(&self, ui: &Ui, owner: Entity) -> Option<&S> {
        lookup(ui, owner, *self.instances.get(&owner)?)
    }

    pub fn get_mut<S: ?Sized + 'static>(&mut self, ui: &Ui, owner: Entity) -> Option<&mut S> {
        lookup_mut(ui, owner, *self.instances.get_mut(&owner)?)
    }

    pub fn providers(&self, ui: &Ui, previous: Option<&Window>) -> Vec<Subtree> {
        self.instances
            .keys()
            .filter_map(|&owner| self.get::<dyn Accessible>(ui, owner)?.subtree(ui, previous))
            .collect()
    }

    pub fn accessible_request(
        &mut self,
        ui: &mut Ui,
        request: Request,
        clipboard: &mut dyn Clipboard,
    ) -> AccessResult {
        let Some(target) = self.get_mut::<dyn Accessible>(ui, request.owner) else {
            return AccessResult::Unhandled;
        };
        let result = target.request(ui, request, clipboard);
        self.cancel_unfocused(ui);
        result
    }

    pub fn focus(&mut self, ui: &mut Ui, owner: Entity) -> bool {
        let focused = self
            .get::<dyn Focusable>(ui, owner)
            .is_some_and(|target| target.focus(ui));
        if focused {
            self.cancel_unfocused(ui);
        }
        focused
    }

    pub fn cancel_unfocused(&mut self, ui: &mut Ui) {
        for (&owner, instance) in &mut self.instances {
            if ui.input().focus() != Some(owner)
                && let Some(target) = lookup_mut::<dyn ImeTarget>(ui, owner, *instance)
            {
                target.cancel_ime(ui)
            }
        }
    }

    fn ime(&mut self, ui: &Ui, owner: Entity) -> Option<&mut (dyn ImeTarget + 'static)> {
        if ui.input().focus() != Some(owner) {
            return None;
        }
        self.get_mut::<dyn ImeTarget>(ui, owner)
            .filter(|target| target.accepts_ime())
    }

    /// Pass the owner captured when the platform composition began.
    pub fn preedit(
        &mut self,
        ui: &mut Ui,
        owner: Entity,
        text: &str,
        cursor: Option<(usize, usize)>,
    ) -> bool {
        let Some(target) = self.ime(ui, owner) else {
            return false;
        };
        target.preedit(ui, text, cursor);
        true
    }

    pub fn commit_ime(&mut self, ui: &mut Ui, owner: Entity, text: &str) -> bool {
        let Some(target) = self.ime(ui, owner) else {
            return false;
        };
        target.commit_ime(ui, text);
        true
    }

    /// Resolve from the target up its logical parent chain. Disabled actions
    /// stop here, while unhandled actions may fall through to application policy.
    pub fn dispatch<C: 'static>(
        &mut self,
        ui: &mut Ui,
        target: Entity,
        command: Command<C>,
        clipboard: &mut dyn Clipboard,
    ) -> (Status, Outcome) {
        let mut route = Route {
            ui,
            services: self,
            clipboard,
            outcome: Outcome::Unchanged,
        };
        let status = syna_commands::dispatch(&mut route, target, command);
        (status, route.outcome)
    }

    pub fn after_layout(&mut self, ui: &mut Ui) -> Result<bool, UpdateError> {
        let mut changed = false;
        for (&owner, instance) in &mut self.instances {
            if let Some(handler) = lookup_mut::<dyn AfterLayout>(ui, owner, *instance)
                && let Some(slot) = ui.layout.allocated_slot(owner)
            {
                changed |= handler.after_layout(ui, slot)?;
            }
        }
        Ok(changed)
    }

    pub fn update_frame(
        &mut self,
        ui: &mut Ui,
        bounds: Rect,
        frame: Frame,
    ) -> Result<FrameStats, UpdateError> {
        self.cancel_unfocused(ui);
        ui.update_frame_with_layout(bounds, frame, |ui| self.after_layout(ui))
    }
}

struct Route<'a, 'state> {
    ui: &'a mut Ui,
    services: &'a mut Services<'state>,
    clipboard: &'a mut dyn Clipboard,
    outcome: Outcome,
}

impl<C: 'static> Responder<C> for Route<'_, '_> {
    fn world(&self) -> &World {
        &self.ui.world
    }

    fn status(&self, owner: Entity, command: &Command<C>) -> Status {
        self.services
            .get::<dyn CommandTarget<C>>(self.ui, owner)
            .map_or(Status::Unhandled, |target| target.status(self.ui, command))
    }

    fn execute(&mut self, owner: Entity, command: Command<C>) {
        if let Some(target) = self
            .services
            .get_mut::<dyn CommandTarget<C>>(self.ui, owner)
        {
            self.outcome = target.execute(self.ui, command, self.clipboard);
        }
    }
}
