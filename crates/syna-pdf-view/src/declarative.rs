use {
    crate::PdfView,
    std::sync::{Arc, OnceLock},
    syna_a11y::{Request, Subtree, Window},
    syna_components::{AccessResult, Accessible, Owner, Registration},
    syna_core::Entity,
    syna_declarative::{Component, ComponentContract, Descriptor, Instance, Properties, Value},
    syna_widgets::{Container, Ui},
};

pub(crate) type Wake = Arc<OnceLock<Box<dyn Fn() + Send + Sync>>>;

impl PdfView {
    /// Connect a declaratively mounted reader to its window before opening bytes.
    pub fn connect(&self, wake: impl Fn() + Send + Sync + 'static) -> Result<(), String> {
        self.wake
            .as_ref()
            .ok_or("Wake already configured at mount")?
            .set(Box::new(wake))
            .map_err(|_| "Wake already connected".into())
    }
}

impl ComponentContract for PdfView {
    fn describe() -> Descriptor {
        Descriptor::new("pdf-view").optional("cache_mib", 64f32)
    }
}

impl Component for PdfView {
    fn mount(ui: &mut Ui, parent: Container, properties: &Properties) -> Self {
        let Value::Number(budget) = properties["cache_mib"] else {
            unreachable!()
        };
        let wake: Wake = Arc::default();
        let receiver = wake.clone();
        let mut view = Self::mount(
            ui,
            parent,
            (budget.clamp(1., 2048.) as usize) << 20,
            move || {
                if let Some(callback) = receiver.get() {
                    callback();
                }
            },
        )
        .expect("start PDF worker");
        view.wake = Some(wake);
        Registration::new(ui, &view).accessible();
        view
    }
}

impl Instance for PdfView {
    fn root(&self) -> Entity {
        self.root()
    }

    fn update(&mut self, _: &mut Ui, _: &Properties, _: &mut syna_animation::Frame) {}
}

impl Owner for PdfView {
    fn owner(&self) -> Entity {
        self.root()
    }
}

impl Accessible for PdfView {
    fn subtree(&self, _: &Ui, _: Option<&Window>) -> Option<Subtree> {
        Some(self.accessibility())
    }

    fn request(
        &mut self,
        ui: &mut Ui,
        request: Request,
        _: &mut dyn syna_edit::Clipboard,
    ) -> AccessResult {
        if self.accessible_request(ui, &request).unwrap_or(false) {
            AccessResult::Handled
        } else {
            AccessResult::Unhandled
        }
    }
}
