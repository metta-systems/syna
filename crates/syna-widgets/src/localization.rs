use {
    crate::{Button, Container, Content, LabelHandle, Ui},
    alloc::{string::String, sync::Arc},
    syna_core::{Component, Entity, Label, Local, Property, PropertyRegistry},
    syna_l10n::{Catalog, Message},
};

/// Inherited per-subtree catalog. An absent catalog uses the inline English pattern.
#[derive(Clone, Default)]
pub struct Localization {
    catalog: Local<Option<Arc<Catalog>>>,
}

impl Component for Localization {
    fn register_properties(registry: &mut PropertyRegistry<Self>) {
        registry.register(Self::CATALOG);
    }
}

impl Localization {
    pub const CATALOG: &'static Property<Self, Option<Arc<Catalog>>> = &Property {
        name: "catalog",
        read: |scope| &scope.catalog,
        write: |scope| &mut scope.catalog,
        default: Some(|| None),
        inherit: true,
        validate: |_| true,
        equal: |left, right| match (left, right) {
            (Some(left), Some(right)) => Arc::ptr_eq(left, right),
            (None, None) => true,
            _ => false,
        },
        // Only changed results of dependent bindings invalidate layout.
        affects: 0,
    };
}

impl Ui {
    pub fn translate(
        &self,
        entity: Entity,
        message: &Message<impl AsRef<str>>,
    ) -> Result<String, String> {
        let catalog = self
            .world
            .resolve(entity, Localization::CATALOG)
            .and_then(|resolved| resolved.value);
        match catalog {
            Some(catalog) => catalog.format(message),
            None => message.english(),
        }
    }

    pub fn bind_message(
        &mut self,
        label: LabelHandle,
        message: Message<impl AsRef<str> + 'static>,
    ) {
        self.bind_caption(label, message, core::convert::identity);
    }

    pub(crate) fn bind_caption(
        &mut self,
        label: LabelHandle,
        message: Message<impl AsRef<str> + 'static>,
        display: impl Fn(String) -> String + 'static,
    ) {
        self.world
            .bind(label.0, Label::LOCALE, move |context| {
                Ok(context
                    .property(label.0, Localization::CATALOG)?
                    .map(|catalog| {
                        syna_core::ParagraphLocale::new(&catalog.locale(), catalog.is_rtl())
                    })
                    .unwrap_or_default())
            })
            .expect("live label");
        self.world
            .bind(label.0, Label::TEXT, move |context| {
                let catalog = context.property(label.0, Localization::CATALOG)?;
                match catalog {
                    Some(catalog) => catalog.format(&message),
                    None => message.english(),
                }
                .map(&display)
                .map_err(|error| context.fail(error))
            })
            .expect("live label");
    }
}

impl Button {
    pub fn label(self, ui: &Ui) -> Option<LabelHandle> {
        Some(LabelHandle(ui.world.get::<Content>(self.0)?.label))
    }
}

impl Container {
    pub fn localized_label(self, ui: &mut Ui, message: Message) -> LabelHandle {
        let label = self.label(ui, "");
        ui.bind_message(label, message);
        label
    }

    pub fn localized_button(self, ui: &mut Ui, message: Message) -> Button {
        let button = self.button(ui, "");
        ui.bind_message(button.label(ui).unwrap(), message);
        button
    }
}

#[test]
fn scoped_catalog_updates_only_dependent_controls() {
    use {syna_core::Rect, syna_l10n::tr};
    let mut ui = Ui::default();
    let left = ui.column();
    let right = ui.column();
    let first = left.localized_button(&mut ui, tr!("Save"));
    let choice = left.button(&mut ui, "");
    crate::form::Selection::CheckBox.apply_message(&mut ui, choice, tr!("Save"), true);
    let second = right.localized_label(&mut ui, tr!("Save"));
    let update = |ui: &mut Ui| {
        ui.update(Rect::default(), core::time::Duration::ZERO)
            .unwrap()
    };
    update(&mut ui);
    let spanish = Arc::new(
        Catalog::from_table(
            "es",
            syna_l10n::Table {
                keys: &[("Save", None, "save")],
                entries: &[("save", "save = Guardar")],
            },
        )
        .unwrap(),
    );
    ui.world
        .set(left.0, Localization::CATALOG, Some(spanish))
        .unwrap();
    update(&mut ui);
    assert_eq!(ui.semantics(first.0).unwrap().name, "Guardar");
    assert_eq!(ui.semantics(second.0).unwrap().name, "Save");
    // The translated caption and its shaping locale are separate dependencies.
    assert_eq!(ui.binding_evaluations(), 4);
    assert_eq!(ui.semantics(choice.0).unwrap().name, "Guardar");
    let caption = choice.label(&ui).unwrap();
    assert_eq!(
        ui.world.resolve(caption.0, Label::TEXT).unwrap().value,
        "☑ Guardar"
    );
    update(&mut ui);
    assert_eq!(ui.binding_evaluations(), 0);
}
