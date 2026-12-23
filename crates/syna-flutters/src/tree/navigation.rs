use {
    super::*,
    syna_animation::{Frame, Timing, Transition},
    syna_layout_stack::Stack,
};

type Builder = Box<dyn Fn() -> Widget>;

pub(crate) enum Navigation {
    Push(Builder),
    Pop,
}

impl EventContext<'_> {
    pub fn push(&mut self, build: impl Fn() -> Widget + 'static) {
        *self.navigation = Some(Navigation::Push(Box::new(build)))
    }

    pub fn pop(&mut self) {
        *self.navigation = Some(Navigation::Pop)
    }
}

struct Page {
    parent: Container,
    roots: Vec<Element>,
    build: Option<Builder>,
    focus: Option<Entity>,
}

struct Motion {
    progress: Transition<f32>,
    departing: Option<Page>,
}

#[derive(Default)]
pub(super) struct Navigator {
    host: Option<Container>,
    history: Vec<Page>,
    build: Option<Builder>,
    motion: Option<Motion>,
}

impl Tree {
    /// The stack covers its host. Inactive pages retain their owners and watches.
    pub fn navigator(ui: &mut Ui, host: Container) -> Self {
        ui.world
            .set(host.0, LayoutStyle::CONTAINER, Stack::default().into())
            .unwrap();
        let mut tree = Self::new(host.child(ui, Stack::default()));
        tree.navigator.host = Some(host);
        ui.change_focus(|input, world| input.push_scope(world, tree.parent.0));
        tree
    }

    pub fn depth(&self) -> usize {
        self.navigator.history.len() + 1
    }

    pub fn transitioning(&self) -> bool {
        self.navigator.motion.is_some()
    }

    fn swap_page(&mut self, page: Page, focus: Option<Entity>) -> Page {
        Page {
            parent: core::mem::replace(&mut self.parent, page.parent),
            roots: core::mem::replace(&mut self.roots, page.roots),
            build: core::mem::replace(&mut self.navigator.build, page.build),
            focus,
        }
    }

    fn release(&mut self, ui: &mut Ui, page: Page) {
        for element in page.roots {
            element.dispose(ui, &mut self.store)
        }
        ui.world.despawn(page.parent.0);
    }

    fn finish(&mut self, ui: &mut Ui) {
        let Some(motion) = self.navigator.motion.take() else {
            return;
        };
        if let Some(page) = motion.departing {
            self.release(ui, page)
        } else {
            ui.world
                .set(self.parent.0, PaintStyle::TRANSLATION, [0., 0.])
                .unwrap();
            let covered = self.navigator.history.last().unwrap().parent;
            ui.world
                .set(covered.0, PaintStyle::CLIP, syna_layout::Rect::default())
                .unwrap();
        }
    }

    pub(super) fn navigate(&mut self, ui: &mut Ui, frame: &mut Frame) -> bool {
        let mut changed = false;
        if let Some(action) = self.store.navigation.take() {
            let host = self
                .navigator
                .host
                .expect("use Tree::navigator for page navigation");
            self.finish(ui);
            let departing = match action {
                Navigation::Push(build) => {
                    let page = Page {
                        parent: host.child(ui, Stack::default()),
                        roots: vec![],
                        build: Some(build),
                        focus: None,
                    };
                    let previous = self.swap_page(page, ui.input().focus());
                    self.navigator.history.push(previous);
                    ui.change_focus(|input, world| input.push_scope(world, self.parent.0));
                    None
                }
                Navigation::Pop => {
                    let Some(page) = self.navigator.history.pop() else {
                        return false;
                    };
                    ui.change_focus(|input, world| input.pop_scope(world));
                    ui.world.clear(page.parent.0, PaintStyle::CLIP).unwrap();
                    self.store.return_focus = page.focus;
                    Some(self.swap_page(page, None))
                }
            };
            let mut progress = Transition::settled(0.);
            progress.retarget(frame.now, 1., Timing::millis(180));
            self.navigator.motion = Some(Motion {
                progress,
                departing,
            });
            changed = true;
        }
        if let Some(motion) = &mut self.navigator.motion {
            let progress = frame.sample(&mut motion.progress);
            let (page, offset) = motion
                .departing
                .as_ref()
                .map_or((self.parent, 1. - progress), |page| (page.parent, progress));
            ui.world
                .set(
                    page.0,
                    PaintStyle::TRANSLATION,
                    [offset * self.store.size.width, 0.],
                )
                .unwrap();
            if !motion.progress.is_active() {
                self.finish(ui)
            }
        }
        changed
    }

    pub(super) fn clear_pages(&mut self, ui: &mut Ui) {
        self.finish(ui);
        while let Some(page) = self.navigator.history.pop() {
            ui.change_focus(|input, world| input.pop_scope(world));
            self.release(ui, page);
        }
        // Native component unmount hooks need their ECS owners to still be live.
        for root in self.roots.drain(..) {
            root.dispose(ui, &mut self.store)
        }
        if self.navigator.host.is_some() {
            ui.change_focus(|input, world| input.pop_scope(world));
            ui.world.despawn(self.parent.0);
        }
    }

    pub(super) fn describe(&self, build: impl FnOnce() -> Widget) -> Widget {
        self.navigator
            .build
            .as_ref()
            .map_or_else(build, |route| route())
    }
}
