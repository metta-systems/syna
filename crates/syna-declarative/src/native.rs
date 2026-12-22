//! Per-instance Rust bindings for generated descriptions.
use {
    super::{reactive::Reader, *},
    std::rc::Rc,
    syna::world::{BindingError, ReadContext},
    syntax::{Document, Expr},
};

/// The live target of an inline event handler. Repeated controls have their
/// resolved row key, even after the collection has been reordered.
pub struct NativeEvent<'a> {
    pub ui: &'a mut Ui,
    pub owner: Entity,
    pub key: Option<&'a str>,
}

type Callback = Box<dyn FnMut(NativeEvent<'_>)>;

#[derive(Default)]
pub(super) struct Bindings {
    pub readers: BTreeMap<String, (Expr, Reader)>,
    pub callbacks: BTreeMap<String, Callback>,
}

/// A generated document with Rust captures. Move it into a screen exactly once.
pub struct BoundDocument {
    pub(super) document: Document,
    pub(super) bindings: Bindings,
}

impl From<&Document> for BoundDocument {
    fn from(document: &Document) -> Self {
        Self::new(document.clone())
    }
}

impl BoundDocument {
    #[doc(hidden)]
    pub fn new(document: Document) -> Self {
        Self {
            document,
            bindings: Bindings::default(),
        }
    }

    #[doc(hidden)]
    pub fn computed<T: Scalar + Default>(
        mut self,
        name: &str,
        evaluate: impl Fn(&mut ReadContext) -> Result<T, BindingError> + 'static,
    ) -> Self {
        self.bindings.readers.insert(
            name.into(),
            (
                T::default().expression(),
                Rc::new(move |context| evaluate(context).map(Scalar::expression)),
            ),
        );
        self
    }

    #[doc(hidden)]
    pub fn callback(mut self, name: &str, handler: impl FnMut(NativeEvent<'_>) + 'static) -> Self {
        self.bindings
            .callbacks
            .insert(name.into(), Box::new(handler));
        self
    }
}
