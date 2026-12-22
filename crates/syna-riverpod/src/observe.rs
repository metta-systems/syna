//! Each consumer owns one World computation. Edges cover every override
//! boundary between the consumer and the nearest owner of a watched key.
use super::*;

type Check = Box<dyn Fn(&ProviderRef) -> bool>;

pub(super) struct Watch {
    pub inputs: Vec<Stamp>,
    pub check: Option<Check>,
}

struct Links {
    signal: Signal<bool>,
    sources: Vec<(Weak<Scope>, Key)>,
}

pub(super) struct Lease(RefCell<Option<Links>>);

impl Lease {
    pub(super) fn release(&self, world: &mut World) {
        let Some(links) = self.0.take() else { return };
        world.remove_signal(links.signal);
        for (scope, key) in links.sources {
            let Some(scope) = scope.upgrade() else {
                continue;
            };
            let mut entries = scope.entries.borrow_mut();
            let entry = entries.get_mut(&key).unwrap();
            entry.listeners -= 1;
            if entry.listeners == 0 {
                world.remove_signal(entry.signal.take().unwrap());
                if !entry.local && !entry.persistent {
                    let removed = entries.remove(&key);
                    drop(entries);
                    drop(removed);
                }
            }
        }
    }
}

#[must_use = "dispose subscriptions on unmount or dispose their scope"]
pub struct Subscription {
    pending: bool,
    id: u64,
    scope: ProviderScope,
    lease: Rc<Lease>,
    watches: Vec<Watch>,
}

impl Subscription {
    fn attach(&self, world: &mut World) {
        let mut sources = vec![];
        let mut signals = vec![];
        let mut seen = std::collections::HashSet::new();
        for input in self.watches.iter().flat_map(|watch| &watch.inputs) {
            if !seen.insert(&input.key) {
                continue;
            }
            for scope in self.scope.ancestors() {
                let mut entries = scope.0.entries.borrow_mut();
                let entry = entries.entry(input.key.clone()).or_default();
                let revision = entry.revision;
                let signal = *entry.signal.get_or_insert_with(|| world.signal(revision));
                signals.push((signal, revision));
                entry.listeners += 1;
                sources.push((Rc::downgrade(&scope.0), input.key.clone()));
                if entry.local {
                    break;
                }
            }
        }
        let signal = world.computed(move |context| {
            let mut dirty = false;
            for &(source, revision) in &signals {
                dirty |= context.read(source)? != revision;
            }
            Ok(dirty)
        });
        self.lease.release(world);
        self.lease.0.replace(Some(Links { signal, sources }));
    }

    fn dirty(&self, world: &World) -> bool {
        self.lease
            .0
            .borrow()
            .as_ref()
            .is_some_and(|links| world.signal_value(links.signal) == Some(&true))
    }

    pub fn changed(&self, world: &World) -> bool {
        (self.pending && self.lease.0.borrow().is_some())
            || self.dirty(world)
                && self.watches.iter().any(|watch| {
                    if !watch.stale(&self.scope) {
                        return false;
                    }
                    let reference = ProviderRef::new(&self.scope);
                    reference.untracked.set(true);
                    watch.check.as_ref().is_none_or(|check| check(&reference))
                })
    }

    /// Re-arm a projection when its dependencies change but its output is equal.
    pub fn refresh(&mut self, world: &mut World) -> bool {
        if self.pending {
            return self.lease.0.borrow().is_some();
        }
        if !self.dirty(world) {
            return false;
        }
        if self
            .watches
            .iter()
            .any(|watch| watch.check.is_none() && watch.stale(&self.scope))
        {
            return true;
        }
        // A projection may have switched branches. Acquire any new resources
        // before releasing old edges, even when the visible value is equal.
        for watch in &mut self.watches {
            if let Some(check) = &watch.check
                && watch.stale(&self.scope)
            {
                let reference = ProviderRef::new(&self.scope);
                self.pending |= check(&reference);
                watch.inputs = reference.inputs.take();
            }
        }
        self.attach(world);
        self.pending
    }

    pub fn dispose(self, world: &mut World) {
        self.scope.0.observers.borrow_mut().remove(&self.id);
        self.lease.release(world);
    }
}

impl Watch {
    fn stale(&self, scope: &ProviderScope) -> bool {
        self.inputs
            .iter()
            .any(|input| scope.revision(&input.key) != input.revision)
    }
}

impl ProviderScope {
    pub fn observe<R>(
        &self,
        world: &mut World,
        build: impl FnOnce(&ProviderRef) -> R,
    ) -> (R, Option<Subscription>) {
        let reference = ProviderRef::new(self);
        let result = build(&reference);
        let watches = reference.watches.take();
        let subscription = (!watches.is_empty()).then(|| {
            let lease = Rc::new(Lease(RefCell::new(None)));
            let id = self.0.generation.get() + 1;
            self.0.generation.set(id);
            self.0.observers.borrow_mut().insert(id, lease.clone());
            let subscription = Subscription {
                pending: false,
                id,
                scope: self.clone(),
                lease,
                watches,
            };
            subscription.attach(world);
            subscription
        });
        (result, subscription)
    }
}
