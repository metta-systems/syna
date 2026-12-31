#[cfg(feature = "reload")]
mod reload;

#[cfg(feature = "reload")]
pub use reload::ReloadReport;
use {
    super::*,
    compile::{Key, Kind, Plan},
    std::sync::Arc,
    syna_a11y::{Subtree, Window},
    syna_components::{self as components, Accessible},
    syna_core::{FrameStats, UpdateError},
    syna_text_field::{MountedField, TextField},
    syntax::{Diagnostic, Expr},
    template::{Model, message},
};

#[derive(Debug)]
pub enum FrameError {
    Binding(Diagnostic),
    Layout(UpdateError),
}

impl ::core::fmt::Display for FrameError {
    fn fmt(&self, formatter: &mut ::core::fmt::Formatter<'_>) -> ::core::fmt::Result {
        match self {
            Self::Binding(error) => write!(formatter, "{error}"),
            Self::Layout(error) => write!(formatter, "layout update failed: {error:?}"),
        }
    }
}

impl ::core::error::Error for FrameError {}

pub struct Screen<C> {
    registry: Arc<Registry<C>>,
    parent: Container,
    root: Option<Mounted>,
    diagnostics: Option<Container>,
    notice: Option<LabelHandle>,
    #[cfg(feature = "reload")]
    rejected_reload: bool,
    program: reactive::Program,
}

enum Control {
    Plain,
    Field(Box<MountedField>, Size),
    Custom(Box<dyn Instance>, Properties),
}

struct Mounted {
    root: Entity,
    version: std::rc::Rc<()>,
    key: Key,
    name: String,
    events: BTreeMap<String, (String, Vec<Expr>)>,
    styling: styles::Styling,
    owns_placement: bool,
    owns_opacity: bool,
    owns_motion: bool,
    control: Control,
    children: Vec<Mounted>,
}

impl Mounted {
    fn sources<C>(
        &self,
        registry: &Registry<C>,
        sources: &mut reactive::Ports,
    ) -> Result<(), String> {
        if let Control::Custom(instance, _) = &self.control
            && let Key::Named(key) = &self.key
        {
            let mut outputs = Outputs::default();
            instance.outputs(&mut outputs);
            outputs.attach(
                self.root,
                key,
                &registry.components[&self.name].descriptor,
                sources,
            )?;
        }
        for child in &self.children {
            child.sources(registry, sources)?;
        }
        Ok(())
    }

    fn compatible(&self, plan: &Plan) -> bool {
        if self.name != plan.name || self.key != plan.key {
            return false;
        }
        match (&self.control, &plan.kind) {
            (Control::Field(field, _), Kind::Field { lines, .. }) => {
                field.editor().lines() == *lines
            }
            _ => true,
        }
    }

    fn dispose(self, ui: &mut Ui) {
        for child in self.children {
            child.dispose(ui);
        }
        match self.control {
            Control::Custom(instance, _) => instance.unmount(ui),
            _ => {
                ui.world.despawn(self.root);
            }
        }
    }

    fn update(&mut self, ui: &mut Ui, frame: &mut Frame) {
        if ui.input().focus() != Some(self.root) {
            let instance: Option<&mut dyn ::core::any::Any> = match &mut self.control {
                Control::Field(field, _) => Some(field.as_mut()),
                Control::Custom(instance, _) => Some(instance.as_mut()),
                Control::Plain => None,
            };
            if let Some(instance) = instance
                && let Some(target) =
                    components::lookup_mut::<dyn components::ImeTarget>(ui, self.root, instance)
            {
                target.cancel_ime(ui);
            }
        }
        match &mut self.control {
            Control::Field(field, size) => {
                let slot = ui
                    .layout
                    .allocated_slot(field.root())
                    .map_or(*size, |rect| rect.size);
                field.update(ui, slot)
            }
            Control::Custom(instance, properties) => instance.update(ui, properties, frame),
            Control::Plain => {}
        }
        for child in &mut self.children {
            child.update(ui, frame);
        }
    }

    fn services<'a>(&'a mut self, services: &mut Services<'a>) {
        match &mut self.control {
            Control::Field(field, _) => services.add(field.as_mut()),
            Control::Custom(instance, _) => services.include(self.root, instance.as_mut()),
            Control::Plain => {}
        }
        for child in &mut self.children {
            child.services(services)
        }
    }

    fn providers(&self, ui: &Ui, previous: Option<&Window>, output: &mut Vec<Subtree>) {
        let instance: Option<&dyn ::core::any::Any> = match &self.control {
            Control::Field(field, _) => Some(field.as_ref()),
            Control::Custom(instance, _) => Some(instance.as_ref()),
            Control::Plain => None,
        };
        if let Some(instance) = instance
            && let Some(provider) = components::lookup::<dyn Accessible>(ui, self.root, instance)
            && let Some(tree) = provider.subtree(ui, previous)
        {
            output.push(tree);
        }
        for child in &self.children {
            child.providers(ui, previous, output);
        }
    }

    fn route(&self, target: Entity, event: &str) -> Option<(&Self, &str, &[Expr])> {
        if self.root == target {
            return self
                .events
                .get(event)
                .map(|(name, args)| (self, name.as_str(), args.as_slice()));
        }
        self.children
            .iter()
            .find_map(|child| child.route(target, event))
    }

    fn named(&self, name: &str) -> bool {
        matches!(&self.key, Key::Named(key) if key == name)
    }
}

impl<C> Registry<C> {
    pub fn mount(
        self: &Arc<Self>,
        ui: &mut Ui,
        parent: Container,
        document: impl Into<BoundDocument>,
    ) -> Result<Screen<C>, Diagnostic> {
        self.mount_with(ui, parent, document, &Model::default())
    }

    pub fn mount_with(
        self: &Arc<Self>,
        ui: &mut Ui,
        parent: Container,
        document: impl Into<BoundDocument>,
        model: &Model,
    ) -> Result<Screen<C>, Diagnostic> {
        let mut screen = self.screen(parent);
        if let Err(error) = screen.reconcile_with(ui, document, model) {
            screen.unmount(ui);
            return Err(error);
        }
        Ok(screen)
    }

    /// Empty production screen. A rejected first load leaves it empty.
    pub fn screen(self: &Arc<Self>, parent: Container) -> Screen<C> {
        Screen {
            registry: self.clone(),
            parent,
            root: None,
            diagnostics: None,
            notice: None,
            #[cfg(feature = "reload")]
            rejected_reload: false,
            program: Default::default(),
        }
    }

    /// Supply a separate diagnostic area so errors cannot reflow a live editor.
    pub fn development(self: &Arc<Self>, parent: Container, diagnostics: Container) -> Screen<C> {
        Screen {
            diagnostics: Some(diagnostics),
            ..self.screen(parent)
        }
    }

    fn apply(
        &self,
        ui: &mut Ui,
        parent: Container,
        plan: Plan,
        mut previous: Option<Mounted>,
        stats: &mut FlushStats,
        #[cfg(feature = "reload")] moves: &mut BTreeMap<Key, Mounted>,
    ) -> Mounted {
        #[cfg(feature = "reload")]
        if previous.is_none()
            && let Some(moved) = moves.remove(&plan.key)
        {
            ui.world.attach(parent.0, moved.root).unwrap();
            previous = Some(moved);
        }

        if previous.as_ref().is_some_and(|old| !old.compatible(&plan)) {
            previous.take().unwrap().dispose(ui);
        }
        if previous
            .as_ref()
            .is_some_and(|mounted| std::rc::Rc::ptr_eq(&mounted.version, &plan.version))
        {
            return previous.unwrap();
        }
        if !matches!(plan.kind, Kind::Layout(_)) {
            stats.applied_controls += 1;
        }
        let mut mounted = previous.unwrap_or_else(|| {
            let mut control = Control::Plain;
            let root = match &plan.kind {
                Kind::Layout(layout) => (layout.mount)(ui, parent, &layout.algorithm),
                Kind::Label(_) => parent.label(ui, "").0,
                Kind::Button { .. } => parent.button(ui, "").0,
                Kind::Field { name, lines, size } => {
                    let field = TextField::mount(ui, parent, message(name), "", *lines, *size)
                        .expect("validated field");
                    let root = field.root();
                    control = Control::Field(Box::new(field), *size);
                    root
                }
                Kind::Custom(properties) => {
                    let Renderer::Custom(factory) = self.components[&plan.name].renderer else {
                        unreachable!()
                    };
                    let instance = factory(ui, parent, properties);
                    let root = instance.root();
                    control = Control::Custom(instance, Properties::new());
                    root
                }
            };
            Mounted {
                root,
                version: plan.version.clone(),
                key: plan.key,
                name: plan.name,
                events: BTreeMap::new(),
                styling: Default::default(),
                owns_placement: false,
                owns_opacity: false,
                owns_motion: false,
                control,
                children: vec![],
            }
        });
        let root = mounted.root;
        plan.styling.apply(ui, root, &mounted.styling);
        mounted.styling = plan.styling;
        mounted.version = plan.version;
        mounted.events = plan.events;
        if mounted.owns_placement && plan.placement.is_none() {
            ui.world.clear(root, Attached::<FlexItem>::VALUE).unwrap();
        }
        mounted.owns_placement = plan.placement.is_some();
        match plan.kind {
            Kind::Layout(layout) => ui
                .world
                .set(root, LayoutStyle::CONTAINER, layout.algorithm)
                .unwrap(),
            Kind::Label(text) => self.caption(ui, LabelHandle(root), &text),
            Kind::Button {
                text,
                enabled,
                icon,
                only,
                selection,
            } => {
                let button = Button(root);
                button.icon(ui, &icon, only);
                let label = button.label(ui).unwrap();
                if let Some((kind, selected)) = selection {
                    match text {
                        Expr::Text(value) => kind.apply(ui, button, &value, selected),
                        _ => kind.apply_message(ui, button, message(&text), selected),
                    }
                } else {
                    button.clear_selection(ui);
                    self.caption(ui, label, &text);
                }
                match enabled {
                    Expr::Bool(value) => ui.world.set(root, ButtonStyle::ENABLED, value).unwrap(),
                    Expr::Reference(name) => {
                        let Input::Bool(signal) = self.inputs[&name] else {
                            unreachable!()
                        };
                        ui.world
                            .bind(root, ButtonStyle::ENABLED, move |context| {
                                context.read(signal)
                            })
                            .unwrap();
                    }
                    _ => unreachable!(),
                }
            }
            Kind::Field { name, size, .. } => {
                let Control::Field(field, viewport) = &mut mounted.control else {
                    unreachable!()
                };
                field.set_name(message(&name));
                *viewport = size;
                field.update(ui, size);
                ui.world
                    .set(
                        root,
                        Attached::<FlexItem>::VALUE,
                        FlexItem {
                            min: size,
                            max: size,
                            ..Default::default()
                        },
                    )
                    .unwrap();
            }
            Kind::Custom(properties) => {
                let Control::Custom(_, values) = &mut mounted.control else {
                    unreachable!()
                };
                *values = properties;
            }
        }
        if let Some(place) = plan.placement {
            place(ui, root)
        }
        let has_opacity = plan.opacity.is_some();
        match plan.opacity {
            Some(Expr::Reference(name)) => {
                let Input::Number(signal) = self.inputs[&name] else {
                    unreachable!()
                };
                ui.world
                    .bind(root, PaintStyle::GROUP_OPACITY, move |context| {
                        context.read(signal)
                    })
                    .unwrap();
            }
            Some(Expr::Number(value)) => ui
                .world
                .set(root, PaintStyle::GROUP_OPACITY, value)
                .unwrap(),
            None if mounted.owns_opacity => {
                ui.world.clear(root, PaintStyle::GROUP_OPACITY).unwrap()
            }
            None => {}
            _ => unreachable!(),
        }
        mounted.owns_opacity = has_opacity;
        if let Some(timing) = plan.animation {
            let mut tracks = ui
                .world
                .get::<Transitions>(root)
                .copied()
                .unwrap_or_default();
            tracks.0.opacity = Some(timing);
            ui.world.insert(root, tracks).unwrap();
        } else if mounted.owns_motion
            && let Some(mut tracks) = ui.world.get::<Transitions>(root).copied()
        {
            tracks.0.opacity = None;
            if tracks.0.offset.is_none() && tracks.0.color.is_none() {
                ui.world.remove::<Transitions>(root);
            } else {
                ui.world.insert(root, tracks).unwrap();
            }
        }
        mounted.owns_motion = plan.animation.is_some();
        let mut old: BTreeMap<_, _> = mounted
            .children
            .drain(..)
            .map(|child| (child.key.clone(), child))
            .collect();
        for child in plan.children.iter().cloned() {
            let previous = old.remove(&child.key);
            mounted.children.push(self.apply(
                ui,
                Container(root),
                child,
                previous,
                stats,
                #[cfg(feature = "reload")]
                moves,
            ));
        }
        for child in old.into_values() {
            child.dispose(ui);
        }
        if !mounted.children.is_empty()
            && !ui
                .world
                .children(root)
                .eq(mounted.children.iter().map(|child| child.root))
        {
            let mut before = None;
            for child in mounted.children.iter().rev() {
                ui.world.reparent(child.root, Some(root), before).unwrap();
                before = Some(child.root);
            }
        }
        mounted
    }

    fn caption(&self, ui: &mut Ui, label: LabelHandle, text: &Expr) {
        ui.world.clear(label.0, Label::LOCALE).unwrap();
        match text {
            Expr::Text(value) => ui.world.set(label.0, Label::TEXT, value.clone()).unwrap(),
            Expr::Translate(..) | Expr::Localized(..) => ui.bind_message(label, message(text)),
            Expr::Reference(name) => {
                let Input::Text(signal) = self.inputs[name] else {
                    unreachable!()
                };
                ui.world
                    .bind(label.0, Label::TEXT, move |context| context.read(signal))
                    .unwrap();
            }
            _ => unreachable!(),
        }
    }
}

impl<C> Screen<C> {
    /// Empty path selects the root. Keys are local to the containing node.
    pub fn entity(&self, path: &[&str]) -> Option<Entity> {
        let mut node = self.root.as_ref()?;
        for key in path {
            node = node.children.iter().find(|child| child.named(key))?;
        }
        Some(node.root)
    }

    /// Borrow the live instance behind a typed export for a component-specific command.
    pub fn instance<T: Component>(&self, handle: Handle<T>) -> Option<&T> {
        fn find(node: &Mounted, entity: Entity) -> Option<&dyn Instance> {
            if node.root == entity
                && let Control::Custom(instance, _) = &node.control
            {
                return Some(instance.as_ref());
            }
            node.children.iter().find_map(|child| find(child, entity))
        }
        let instance = find(self.root.as_ref()?, handle.entity)?;
        (instance as &dyn core::any::Any).downcast_ref()
    }

    pub fn instance_mut<T: Component>(&mut self, handle: Handle<T>) -> Option<&mut T> {
        fn find(node: &mut Mounted, entity: Entity) -> Option<&mut dyn Instance> {
            if node.root == entity
                && let Control::Custom(instance, _) = &mut node.control
            {
                return Some(instance.as_mut());
            }
            node.children
                .iter_mut()
                .find_map(|child| find(child, entity))
        }
        let instance = find(self.root.as_mut()?, handle.entity)?;
        (instance as &mut dyn core::any::Any).downcast_mut()
    }

    /// Resolve a field by generation, independent of its container path.
    pub fn field_ref(&self, owner: Entity) -> Option<&MountedField> {
        fn find(node: &Mounted, owner: Entity) -> Option<&MountedField> {
            if let Control::Field(field, _) = &node.control
                && node.root == owner
            {
                return Some(field);
            }
            node.children.iter().find_map(|child| find(child, owner))
        }
        find(self.root.as_ref()?, owner)
    }

    pub fn field(&mut self, path: &[&str]) -> Option<&mut MountedField> {
        let mut node = self.root.as_mut()?;
        for key in path {
            node = node.children.iter_mut().find(|child| child.named(key))?;
        }
        if let Control::Field(field, _) = &mut node.control {
            Some(field)
        } else {
            None
        }
    }

    /// Run before Ui::update_frame, using the same frame clock.
    pub fn update(&mut self, ui: &mut Ui, frame: &mut Frame) -> Result<(), Diagnostic> {
        self.flush(ui)?;
        self.update_components(ui, frame);
        self.flush(ui)
    }

    pub fn flush_stats(&self) -> FlushStats {
        self.program.stats
    }

    /// Resolve pending bindings without advancing animations or dispatching handlers.
    pub fn flush(&mut self, ui: &mut Ui) -> Result<(), Diagnostic> {
        if self.root.is_none() {
            return Ok(());
        }
        // A structural change can expose new output owners. Resolve their
        // readers before layout, with a bound on self-replacing structures.
        let mut total = FlushStats::default();
        for _ in 0..=self.program.port_count() {
            let again = self.resolve_pending(ui)?;
            total.evaluations += self.program.stats.evaluations;
            total.applied_controls += self.program.stats.applied_controls;
            total.changed += self.program.stats.changed;
            total.mounted_rows = self.program.stats.mounted_rows;
            if !again {
                self.program.stats = total;
                return Ok(());
            }
        }
        Err(self
            .program
            .error("unstable component output dependencies".into()))
    }

    fn resolve_pending(&mut self, ui: &mut Ui) -> Result<bool, Diagnostic> {
        let changed = self.program.refresh(ui)?;
        if !changed {
            return Ok(false);
        }
        let document = self.program.document.as_ref().unwrap();
        let plan = match self.registry.compile(ui, document, &self.program, true) {
            Ok(plan) => plan,
            Err(error) => {
                self.report(ui, &error);
                self.program.values.retain(|name, _| !name.starts_with('#'));
                self.program.retry();
                return Err(error);
            }
        };
        #[cfg(feature = "reload")]
        let dismiss = !self.rejected_reload;
        #[cfg(not(feature = "reload"))]
        let dismiss = true;
        if dismiss {
            self.dismiss(ui);
        }
        self.program.stats.mounted_rows = plan.mounted_rows;
        self.program.plan = Some(plan.clone());
        self.program.changed.clear();
        self.root = Some(self.registry.apply(
            ui,
            self.parent,
            plan,
            self.root.take(),
            &mut self.program.stats,
            #[cfg(feature = "reload")]
            &mut BTreeMap::new(),
        ));
        if self.program.port_count() > 0 {
            let mut ports = reactive::Ports::new();
            self.root
                .as_ref()
                .unwrap()
                .sources(&self.registry, &mut ports)
                .map_err(|message| self.program.error(message))?;
            if self.program.reconnect(ui, ports)? {
                return Ok(true);
            }
        }
        ui.world.commit().map_err(|error| {
            self.program
                .error(format!("reactive binding failed: {error:?}"))
        })?;
        self.program.stats.evaluations += ui.world.binding_stats().evaluations;
        Ok(false)
    }

    pub fn update_components(&mut self, ui: &mut Ui, frame: &mut Frame) {
        if let Some(root) = &mut self.root {
            root.update(ui, frame)
        }
    }

    /// Borrow live services for the duration of a request or layout pass.
    pub fn services(&mut self) -> Services<'_> {
        let mut services = Services::default();
        if let Some(root) = &mut self.root {
            root.services(&mut services)
        }
        services
    }

    /// For explicit scheduling, pass this to Ui::update_frame_with_layout.
    pub fn after_layout(&mut self, ui: &mut Ui) -> Result<bool, UpdateError> {
        self.services().after_layout(ui)
    }

    /// Run one component tick, then publish the final geometry for this frame.
    pub fn update_frame(
        &mut self,
        ui: &mut Ui,
        bounds: Rect,
        mut frame: Frame,
    ) -> Result<FrameStats, FrameError> {
        self.update(ui, &mut frame).map_err(FrameError::Binding)?;
        ui.update_frame_with_layout(bounds, frame, |ui| self.after_layout(ui))
            .map_err(FrameError::Layout)
    }

    pub fn providers(&self, ui: &Ui) -> Vec<Subtree> {
        self.providers_for(ui, None)
    }

    pub fn providers_for(&self, ui: &Ui, previous: Option<&Window>) -> Vec<Subtree> {
        let mut providers = Vec::new();
        if let Some(root) = &self.root {
            root.providers(ui, previous, &mut providers)
        }
        providers
    }

    /// Only a live enabled button can produce a command. The host executes it.
    pub fn command(&self, ui: &Ui, Action::Activate(button): Action) -> Option<&C> {
        if !ui.world.contains(button.0) || !ui.semantics(button.0)?.enabled {
            return None;
        }
        let (command, args) = self.event(ui, button.0, "click")?;
        args.is_empty().then_some(command)
    }

    /// Return the registered command and its resolved, typed arguments.
    pub fn event(&self, ui: &Ui, owner: Entity, event: &str) -> Option<(&C, &[Expr])> {
        if !ui.world.contains(owner) || ui.semantics(owner).is_some_and(|control| !control.enabled)
        {
            return None;
        }
        let (_, name, args) = self.root.as_ref()?.route(owner, event)?;
        Some((self.registry.commands.get(name)?, args))
    }

    /// Deliver an inline handler. False leaves the event available for named commands.
    pub fn dispatch_callback(&mut self, ui: &mut Ui, owner: Entity, event: &str) -> bool {
        if self.program.native.callbacks.is_empty()
            || !ui.world.contains(owner)
            || ui.semantics(owner).is_some_and(|control| !control.enabled)
        {
            return false;
        }
        let Some((target, name, _)) = self.root.as_ref().and_then(|root| root.route(owner, event))
        else {
            return false;
        };
        let Some(callback) = self.program.native.callbacks.get_mut(name) else {
            return false;
        };
        let key = match &target.key {
            Key::Named(key) => Some(key.as_str()),
            Key::Slot(_) => None,
        };
        callback(NativeEvent { ui, owner, key });
        true
    }

    pub fn reconcile(
        &mut self,
        ui: &mut Ui,
        document: impl Into<BoundDocument>,
    ) -> Result<(), Diagnostic> {
        self.reconcile_with(ui, document, &Model::default())
    }

    pub fn reconcile_with(
        &mut self,
        ui: &mut Ui,
        document: impl Into<BoundDocument>,
        model: &Model,
    ) -> Result<(), Diagnostic> {
        let description = document.into();
        let document = &description.document;
        if !ui.world.contains(self.parent.0)
            || self
                .root
                .as_ref()
                .is_some_and(|root| !ui.world.contains(root.root))
        {
            return Err(Diagnostic::new(
                &document.file,
                document.root.span.clone(),
                "screen or parent has been removed",
            ));
        }
        let mut program = reactive::Program::prepare(&self.registry, ui, description, model)
            .inspect_err(|error| self.report(ui, error))?;
        let staged = !program.native.readers.is_empty();
        let prepared = if staged {
            program.stage(&self.registry, ui, reactive::Ports::new())
        } else {
            self.registry
                .compile(ui, program.document.as_ref().unwrap(), &program, false)
        };
        let plan = match prepared {
            Ok(plan) => plan,
            Err(error) => {
                program.dispose(ui);
                self.report(ui, &error);
                return Err(error);
            }
        };
        self.dismiss(ui);
        self.program.dispose(ui);
        program.stats.mounted_rows = plan.mounted_rows;
        self.root = Some(self.registry.apply(
            ui,
            self.parent,
            plan,
            self.root.take(),
            &mut program.stats,
            #[cfg(feature = "reload")]
            &mut BTreeMap::new(),
        ));
        let mut sources = reactive::Ports::new();
        self.root
            .as_ref()
            .unwrap()
            .sources(&self.registry, &mut sources)
            .map_err(|message| program.error(message))?;
        if staged {
            program.reconnect(ui, sources)?;
        } else {
            program.connect(&self.registry, ui, sources);
        }
        self.program = program;
        self.flush(ui)
    }

    #[cfg(feature = "runtime")]
    pub fn load(
        &mut self,
        ui: &mut Ui,
        file: &str,
        source: &str,
        model: &Model,
    ) -> Result<(), Diagnostic> {
        match syntax::parse(file, source) {
            Ok(document) => self.reconcile_with(ui, &document, model),
            Err(error) => {
                self.report(ui, &error);
                Err(error)
            }
        }
    }

    pub fn diagnostic_entity(&self) -> Option<Entity> {
        self.notice.map(|label| label.0)
    }

    #[cfg(feature = "reload")]
    pub fn report_reload(&mut self, ui: &mut Ui, error: &Diagnostic) {
        self.report(ui, error);
        self.rejected_reload = true;
    }

    fn dismiss(&mut self, ui: &mut Ui) {
        #[cfg(feature = "reload")]
        {
            self.rejected_reload = false;
        }
        if let Some(label) = self.notice.take() {
            ui.world.despawn(label.0);
        }
    }

    /// Show an application validation error in the development diagnostics area.
    pub fn report(&mut self, ui: &mut Ui, error: &Diagnostic) {
        let Some(area) = self.diagnostics else { return };
        let parent = if self.root.is_some() {
            area
        } else {
            self.parent
        };
        if !ui.world.contains(parent.0) {
            return;
        }
        let text = format!("{error}\n{}", error.repair.suggestion);
        if let Some(label) = self.notice
            && ui.world.contains(label.0)
        {
            ui.world.set(label.0, Label::TEXT, text).unwrap();
        } else {
            self.notice = Some(parent.label(ui, text));
        }
    }

    pub fn unmount(mut self, ui: &mut Ui) {
        self.program.dispose(ui);
        self.dismiss(ui);
        if let Some(root) = self.root {
            root.dispose(ui)
        }
    }
}

impl<C> Screen<C> {
    pub fn export<T: ComponentContract + 'static>(
        &self,
        key: &str,
    ) -> Result<Handle<T>, LookupError> {
        self.typed_export(key, T::describe().name)
    }

    #[doc(hidden)]
    pub fn typed_export<T: 'static>(
        &self,
        key: &str,
        name: &str,
    ) -> Result<Handle<T>, LookupError> {
        self.lookup(self.root.as_ref(), key, name)
    }

    /// Disambiguate repeated local keys by searching a specific mounted subtree.
    pub fn export_under<T: ComponentContract + 'static>(
        &self,
        parent: Entity,
        key: &str,
    ) -> Result<Handle<T>, LookupError> {
        fn find(node: &Mounted, parent: Entity) -> Option<&Mounted> {
            if node.root == parent {
                return Some(node);
            }
            node.children.iter().find_map(|child| find(child, parent))
        }
        self.lookup(
            self.root.as_ref().and_then(|root| find(root, parent)),
            key,
            T::describe().name,
        )
    }

    fn lookup<T: 'static>(
        &self,
        root: Option<&Mounted>,
        key: &str,
        name: &str,
    ) -> Result<Handle<T>, LookupError> {
        fn search(
            node: &Mounted,
            key: &str,
            name: &str,
            found: &mut Option<Entity>,
        ) -> Result<(), LookupError> {
            if node.name == name && node.named(key) && found.replace(node.root).is_some() {
                return Err(LookupError::Ambiguous);
            }
            for child in &node.children {
                search(child, key, name, found)?
            }
            Ok(())
        }
        let registration = self
            .registry
            .components
            .get(name)
            .ok_or(LookupError::Missing)?;
        if registration.ty != core::any::TypeId::of::<T>() {
            return Err(LookupError::WrongType);
        }
        let mut found = None;
        search(root.ok_or(LookupError::Missing)?, key, name, &mut found)?;
        Ok(Handle {
            entity: found.ok_or(LookupError::Missing)?,
            marker: core::marker::PhantomData,
        })
    }
}
