//! Reuse native layout algorithms and retained component owners without a wrapper entity.
use {
    super::*,
    syna_components::Owner,
    syna_core::{Attached, LayoutAlgorithm},
    syna_widgets::Container,
};

pub(crate) type Placement = std::rc::Rc<dyn Fn(&mut Ui, Entity)>;

/// A child placement always belongs to the parent's algorithm.
pub struct Layout<L: LayoutAlgorithm> {
    algorithm: L,
    children: Vec<Widget>,
}

impl<L: LayoutAlgorithm> Layout<L> {
    pub fn new(algorithm: L) -> Self {
        Self {
            algorithm,
            children: Vec::new(),
        }
    }

    pub fn child(self, child: impl Into<Widget>) -> Self {
        let child = child.into();
        if TypeId::of::<L::Item>() == TypeId::of::<FlexItem>() {
            let mut layout = self;
            layout.children.push(child);
            return layout;
        }
        self.placed(Default::default(), child)
    }

    pub fn placed(mut self, placement: L::Item, child: impl Into<Widget>) -> Self {
        let mut child = child.into();
        child.placement = Some(std::rc::Rc::new(move |ui, owner| {
            ui.world
                .set(owner, Attached::<L::Item>::VALUE, placement.clone())
                .unwrap();
        }));
        self.children.push(child);
        self
    }
}

impl<L: LayoutAlgorithm> From<Layout<L>> for Widget {
    fn from(layout: Layout<L>) -> Self {
        Widget::new::<Layout<L>>(Description::Layout(
            layout.algorithm.into(),
            layout.children,
        ))
    }
}

type Unmount = Box<dyn FnOnce(Box<dyn Any>, &mut Ui)>;
type Factory<T> = Box<dyn FnOnce(&mut Ui, Container) -> T>;

pub(crate) struct Mounted {
    pub instance: Box<dyn Any>,
    pub unmount: Unmount,
}

pub(crate) type Mount = Box<dyn FnOnce(&mut Ui, Container) -> (Entity, Mounted)>;

/// Mount once per retained key and concrete owner type. A new description
/// never overwrites an existing draft. Change the key to replace the instance.
pub struct Component<T: Owner> {
    mount: Factory<T>,
    unmount: fn(T, &mut Ui),
}

impl<T: Owner> Component<T> {
    pub fn new(
        mount: impl FnOnce(&mut Ui, Container) -> T + 'static,
        unmount: fn(T, &mut Ui),
    ) -> Self {
        Self {
            mount: Box::new(mount),
            unmount,
        }
    }

    pub fn key(self, key: impl Into<String>) -> Widget {
        Widget::from(self).key(key)
    }
}

impl<T: Owner> From<Component<T>> for Widget {
    fn from(component: Component<T>) -> Widget {
        Widget::new::<Component<T>>(Description::Component(Box::new(move |ui, parent| {
            let instance = (component.mount)(ui, parent);
            (
                instance.owner(),
                Mounted {
                    instance: Box::new(instance),
                    unmount: Box::new(move |instance, ui| {
                        (component.unmount)(*instance.downcast::<T>().unwrap(), ui)
                    }),
                },
            )
        })))
    }
}
