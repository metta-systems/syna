use super::*;
use compile::{Key, Kind, Plan};
use syna::{a11y::Subtree, animation::Timing, l10n::Message};
use syna_text_field::{MountedField, TextField};
use syntax::{Diagnostic, Document, Expr};

pub struct Screen<'a, C> {
    registry: &'a Registry<C>,
    parent: Container,
    root: Option<Mounted>,
}
enum Control {
    Plain,
    Field(Box<MountedField>, Size),
    Custom(Box<dyn Instance>, Properties),
}
struct Mounted {
    root: Entity,
    key: Key,
    name: String,
    click: Option<String>,
    owns_opacity: bool,
    owns_motion: bool,
    control: Control,
    children: Vec<Mounted>,
}
impl Mounted {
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
        match &mut self.control {
            Control::Field(field, size) => field.update(ui, *size),
            Control::Custom(instance, properties) => instance.update(ui, properties, frame),
            Control::Plain => {}
        }
        for child in &mut self.children {
            child.update(ui, frame);
        }
    }
    fn providers(&self, ui: &Ui, output: &mut Vec<Subtree>) {
        if let Control::Field(field, _) = &self.control
            && let Some(provider) = field.accessibility(ui)
        {
            output.push(provider);
        }
        for child in &self.children {
            child.providers(ui, output);
        }
    }
    fn route(&self, target: Entity) -> Option<&str> {
        if self.root == target {
            return self.click.as_deref();
        }
        self.children.iter().find_map(|child| child.route(target))
    }
    fn named(&self, name: &str) -> bool {
        matches!(&self.key,Key::Named(key) if key==name)
    }
}
impl<C> Registry<C> {
    pub fn mount(
        &self,
        ui: &mut Ui,
        parent: Container,
        document: &Document,
    ) -> Result<Screen<'_, C>, Diagnostic> {
        if !ui.world.contains(parent.0) {
            return Err(Diagnostic {
                file: document.file.clone(),
                span: document.root.span.clone(),
                message: "parent has been removed".into(),
            });
        }
        let plan = self.compile(ui, document)?;
        let root = self.apply(ui, parent, plan, None);
        Ok(Screen {
            registry: self,
            parent,
            root: Some(root),
        })
    }
    fn apply(
        &self,
        ui: &mut Ui,
        parent: Container,
        plan: Plan,
        mut previous: Option<Mounted>,
    ) -> Mounted {
        if previous.as_ref().is_some_and(|old| !old.compatible(&plan)) {
            previous.take().unwrap().dispose(ui);
        }
        let mut mounted = previous.unwrap_or_else(|| {
            let mut control = Control::Plain;
            let root = match &plan.kind {
                Kind::Flex(layout) => parent.child(ui, *layout).0,
                Kind::Grid(layout) => parent.child(ui, layout.clone()).0,
                Kind::Label(_) => parent.label(ui, "").0,
                Kind::Button(..) => parent.button(ui, "").0,
                Kind::Field { name, lines, size } => {
                    let field = TextField::mount(ui, parent, message(name), "", *lines, *size)
                        .expect("validated field");
                    let root = field.root();
                    control = Control::Field(Box::new(field), *size);
                    root
                }
                Kind::Custom(properties) => {
                    let instance = (self.components[&plan.name].mount)(ui, parent, properties);
                    let root = instance.root();
                    control = Control::Custom(instance, Properties::new());
                    root
                }
            };
            Mounted {
                root,
                key: plan.key,
                name: plan.name,
                click: None,
                owns_opacity: false,
                owns_motion: false,
                control,
                children: vec![],
            }
        });
        let root = mounted.root;
        mounted.click = plan.click;
        match plan.kind {
            Kind::Flex(layout) => ui
                .world
                .set(root, LayoutStyle::CONTAINER, layout.into())
                .unwrap(),
            Kind::Grid(layout) => ui
                .world
                .set(root, LayoutStyle::CONTAINER, layout.into())
                .unwrap(),
            Kind::Label(text) => self.caption(ui, LabelHandle(root), &text),
            Kind::Button(text, enabled) => {
                self.caption(ui, Button(root).label(ui).unwrap(), &text);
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
        if let Some(cell) = plan.placement {
            ui.world
                .set(root, Attached::<GridPlacement>::VALUE, cell)
                .unwrap();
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
        if let Some(duration) = plan.animation {
            let mut tracks = ui
                .world
                .get::<Transitions>(root)
                .copied()
                .unwrap_or_default();
            tracks.0.opacity = Some(Timing::millis(duration));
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
        for child in plan.children {
            let previous = old.remove(&child.key);
            mounted
                .children
                .push(self.apply(ui, Container(root), child, previous));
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
            Expr::Translate(..) => ui.bind_message(label, message(text)),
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
fn message(expression: &Expr) -> Message<String> {
    match expression {
        Expr::Translate(source, tag) => Message::plain(source.clone(), tag.clone()),
        Expr::Text(text) => Message::plain(text.clone(), None),
        _ => unreachable!(),
    }
}
impl<C> Screen<'_, C> {
    /// Empty path selects the root. Keys are local to the containing node.
    pub fn entity(&self, path: &[&str]) -> Option<Entity> {
        let mut node = self.root.as_ref()?;
        for key in path {
            node = node.children.iter().find(|child| child.named(key))?;
        }
        Some(node.root)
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
    pub fn update(&mut self, ui: &mut Ui, frame: &mut Frame) {
        self.root.as_mut().unwrap().update(ui, frame);
    }
    pub fn providers(&self, ui: &Ui) -> Vec<Subtree> {
        let mut providers = Vec::new();
        self.root.as_ref().unwrap().providers(ui, &mut providers);
        providers
    }
    /// Only a live enabled button can produce a command. The host executes it.
    pub fn command(&self, ui: &Ui, Action::Activate(button): Action) -> Option<&C> {
        if !ui.world.contains(button.0) || !ui.semantics(button.0)?.enabled {
            return None;
        }
        self.registry
            .commands
            .get(self.root.as_ref()?.route(button.0)?)
    }
    pub fn reconcile(&mut self, ui: &mut Ui, document: &Document) -> Result<(), Diagnostic> {
        if !self.entity(&[]).is_some_and(|root| ui.world.contains(root)) {
            return Err(Diagnostic {
                file: document.file.clone(),
                span: document.root.span.clone(),
                message: "screen has been removed".into(),
            });
        }
        let plan = self.registry.compile(ui, document)?;
        self.root = Some(self.registry.apply(ui, self.parent, plan, self.root.take()));
        Ok(())
    }
    pub fn unmount(self, ui: &mut Ui) {
        self.root.unwrap().dispose(ui);
    }
}
