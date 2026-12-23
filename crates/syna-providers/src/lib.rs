#![doc = include_str!("../README.md")]

//! Single-world provider scopes. Function arguments identify a family member.
//! Watches flatten derived reads into the existing World dependency graph.
pub use syna_providers_macros::provider;
use {
    core::{
        any::{Any, TypeId},
        cell::{Cell, RefCell},
        hash::{Hash, Hasher},
    },
    std::{
        collections::HashMap,
        rc::{Rc, Weak},
    },
    syna_world::{Signal, World},
};

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum AsyncValue<T> {
    Loading,
    Data(T),
    Error(String),
}

trait Arguments: Any {
    fn equal(&self, other: &dyn Arguments) -> bool;
}

impl<T: Eq + 'static> Arguments for T {
    fn equal(&self, other: &dyn Arguments) -> bool {
        (other as &dyn Any).downcast_ref::<T>() == Some(self)
    }
}

#[derive(Clone)]
struct Key {
    declaration: TypeId,
    hash: u64,
    arguments: Rc<dyn Arguments>,
}

impl PartialEq for Key {
    fn eq(&self, other: &Self) -> bool {
        self.declaration == other.declaration && self.arguments.equal(other.arguments.as_ref())
    }
}

impl Eq for Key {}

impl Hash for Key {
    fn hash<H: Hasher>(&self, state: &mut H) {
        self.declaration.hash(state);
        self.hash.hash(state)
    }
}

pub struct Provider<T> {
    persistent: bool,
    key: Key,
    evaluate: Box<dyn Fn(&ProviderRef) -> T>,
}

impl<T: 'static> Provider<T> {
    pub fn new<D: 'static, A: Clone + Hash + Eq + 'static>(
        arguments: A,
        evaluate: fn(&ProviderRef, A) -> T,
    ) -> Self {
        let mut hash = std::hash::DefaultHasher::new();
        arguments.hash(&mut hash);
        Self {
            persistent: false,
            key: Key {
                declaration: TypeId::of::<(D, T)>(),
                hash: hash.finish(),
                arguments: Rc::new(arguments.clone()),
            },
            evaluate: Box::new(move |reference| evaluate(reference, arguments.clone())),
        }
    }
}

impl<T> Provider<T> {
    pub fn keep_alive(mut self) -> Self {
        self.persistent = true;
        self
    }
}

mod observe;
pub use observe::Subscription;

type Cleanup = Box<dyn FnOnce()>;

struct Cached {
    revision: u64,
    scope_bound: bool,
    value: Box<dyn Any>,
    inputs: Vec<Stamp>,
    cleanup: Vec<Cleanup>,
}

impl Drop for Cached {
    fn drop(&mut self) {
        for release in self.cleanup.drain(..).rev() {
            release();
        }
    }
}

#[derive(Default)]
struct Entry {
    revision: u64,
    signal: Option<Signal<u64>>,
    listeners: usize,
    value: Option<Box<dyn Any>>,
    local: bool,
    persistent: bool,
    cached: Option<Cached>,
}

#[derive(Default)]
struct Scope {
    parent: Option<ProviderScope>,
    children: RefCell<Vec<Weak<Scope>>>,
    entries: RefCell<HashMap<Key, Entry>>,
    generation: Rc<Cell<u64>>,
    disposed: Cell<bool>,
    observers: RefCell<HashMap<u64, Rc<observe::Lease>>>,
}

/// Cloning a handle shares the scope. Use child() for a new override boundary.
#[derive(Clone, Default)]
pub struct ProviderScope(Rc<Scope>);

#[derive(Clone)]
struct Stamp {
    key: Key,
    revision: u64,
}

impl ProviderScope {
    pub fn child(&self) -> Self {
        assert!(!self.0.disposed.get(), "disposed provider scope");
        let child = Self(Rc::new(Scope {
            parent: Some(self.clone()),
            generation: self.0.generation.clone(),
            ..Scope::default()
        }));
        let mut children = self.0.children.borrow_mut();
        children.retain(|child| child.strong_count() != 0);
        children.push(Rc::downgrade(&child.0));
        child
    }

    fn ancestors(&self) -> impl Iterator<Item = Self> {
        core::iter::successors(Some(self.clone()), |scope| scope.0.parent.clone())
    }

    fn local(&self, key: &Key) -> bool {
        self.0
            .entries
            .borrow()
            .get(key)
            .is_some_and(|entry| entry.local)
    }

    fn owner(&self, key: &Key) -> Self {
        assert!(!self.0.disposed.get(), "disposed provider scope");
        self.ancestors()
            .find(|scope| scope.0.parent.is_none() || scope.local(key))
            .unwrap()
    }

    fn revision(&self, key: &Key) -> u64 {
        self.owner(key)
            .0
            .entries
            .borrow()
            .get(key)
            .map_or(0, |entry| entry.revision)
    }

    pub fn entry_count(&self) -> usize {
        self.0.entries.borrow().len()
    }

    pub fn read<T: Clone + 'static>(&self, _world: &mut World, provider: Provider<T>) -> T {
        let reference = ProviderRef::new(self);
        reference.read(provider)
    }

    fn publish<T: 'static>(
        &self,
        world: &mut World,
        provider: &Provider<T>,
        value: Option<T>,
        local: bool,
    ) {
        assert!(!self.0.disposed.get(), "disposed provider scope");
        let revision = self.0.generation.get() + 1;
        self.0.generation.set(revision);
        let mut entries = self.0.entries.borrow_mut();
        let entry = entries.entry(provider.key.clone()).or_default();
        entry.local = local;
        entry.persistent = provider.persistent;
        entry.revision = revision;
        entry.value = value.map(|value| Box::new(value) as Box<dyn Any>);
        if let Some(signal) = entry.signal {
            world.set_signal(signal, revision).unwrap();
        }
        let previous = entry.cached.take();
        drop(entries);
        drop(previous);
    }

    /// Install a durable override in this scope only.
    pub fn override_with<T: 'static>(&self, world: &mut World, provider: Provider<T>, value: T) {
        self.publish(world, &provider, Some(value), true);
    }

    /// Write through to the nearest explicit owner, otherwise the root.
    pub fn set<T: 'static>(&self, world: &mut World, provider: Provider<T>, value: T) {
        let owner = self.owner(&provider.key);
        let local = owner.local(&provider.key);
        owner.publish(world, &provider, Some(value), local);
    }

    pub fn remove_override<T: 'static>(&self, world: &mut World, provider: Provider<T>) -> bool {
        if !self
            .0
            .entries
            .borrow()
            .get(&provider.key)
            .is_some_and(|entry| entry.local)
        {
            return false;
        }
        self.publish(world, &provider, None, false);
        true
    }

    /// Reset the owning value to its declaration without removing a local boundary.
    pub fn invalidate<T: 'static>(&self, world: &mut World, provider: Provider<T>) {
        let owner = self.owner(&provider.key);
        let local = owner.local(&provider.key);
        owner.publish(world, &provider, None, local);
    }

    pub fn begin<T: 'static>(
        &self,
        world: &mut World,
        provider: Provider<AsyncValue<T>>,
    ) -> Request<T> {
        let owner = self.owner(&provider.key);
        let local = owner.local(&provider.key);
        owner.publish(world, &provider, Some(AsyncValue::Loading), local);
        Request {
            origin: Rc::downgrade(&self.0),
            owner: Rc::downgrade(&owner.0),
            provider,
            generation: self.0.generation.get(),
        }
    }

    pub fn complete<T: 'static>(
        &self,
        world: &mut World,
        request: Request<T>,
        result: Result<T, String>,
    ) -> bool {
        if !request.current(self) {
            return false;
        }
        self.set(
            world,
            request.provider,
            match result {
                Ok(value) => AsyncValue::Data(value),
                Err(error) => AsyncValue::Error(error),
            },
        );
        true
    }

    /// Disposing an ancestor tears down its descendants before their shared inputs.
    pub fn dispose(&self, world: &mut World) {
        if self.0.disposed.replace(true) {
            return;
        }
        for child in self
            .0
            .children
            .take()
            .into_iter()
            .filter_map(|child| child.upgrade())
        {
            Self(child).dispose(world);
        }
        for lease in self.0.observers.take().into_values() {
            lease.release(world);
        }
        for entry in self.0.entries.take().into_values() {
            if let Some(signal) = entry.signal {
                world.remove_signal(signal);
            }
        }
    }
}

pub struct Request<T> {
    origin: Weak<Scope>,
    owner: Weak<Scope>,
    provider: Provider<AsyncValue<T>>,
    generation: u64,
}

impl<T> Request<T> {
    fn current(&self, scope: &ProviderScope) -> bool {
        !scope.0.disposed.get()
            && self.origin.ptr_eq(&Rc::downgrade(&scope.0))
            && self
                .owner
                .ptr_eq(&Rc::downgrade(&scope.owner(&self.provider.key).0))
            && scope.revision(&self.provider.key) == self.generation
    }

    pub fn is_cancelled(&self) -> bool {
        self.origin
            .upgrade()
            .is_none_or(|scope| !self.current(&ProviderScope(scope)))
    }
}

struct Evaluation {
    scope_bound: bool,
    key: Key,
    cleanup: Vec<Cleanup>,
}

pub struct ProviderRef<'a> {
    scope: &'a ProviderScope,
    stack: RefCell<Vec<Evaluation>>,
    inputs: RefCell<Vec<Stamp>>,
    watches: RefCell<Vec<observe::Watch>>,
    untracked: Cell<bool>,
}

impl<'a> ProviderRef<'a> {
    fn new(scope: &'a ProviderScope) -> Self {
        assert!(!scope.0.disposed.get(), "disposed provider scope");
        Self {
            scope,
            stack: RefCell::default(),
            inputs: RefCell::default(),
            watches: RefCell::default(),
            untracked: Cell::new(false),
        }
    }

    pub fn on_dispose(&self, cleanup: impl FnOnce() + 'static) {
        self.stack
            .borrow_mut()
            .last_mut()
            .expect("on_dispose requires a provider evaluation")
            .cleanup
            .push(Box::new(cleanup));
    }

    fn evaluate<T: Clone + 'static>(&self, provider: &Provider<T>) -> T {
        let key = &provider.key;
        assert!(
            !self.stack.borrow().iter().any(|frame| frame.key == *key),
            "cyclic provider dependency"
        );
        let revision = self.scope.revision(key);
        self.inputs.borrow_mut().push(Stamp {
            key: key.clone(),
            revision,
        });
        let start = self.inputs.borrow().len();
        for scope in self.scope.ancestors() {
            let entries = scope.0.entries.borrow();
            if let Some(entry) = entries.get(key) {
                if let Some(value) = &entry.value {
                    return value.downcast_ref::<T>().unwrap().clone();
                }
                if let Some(cache) = &entry.cached
                    && cache.revision == revision
                    && (!cache.scope_bound || Rc::ptr_eq(&self.scope.0, &scope.0))
                    && cache
                        .inputs
                        .iter()
                        .all(|input| self.scope.revision(&input.key) == input.revision)
                {
                    if cache.scope_bound {
                        self.bind_scope();
                    }
                    self.inputs
                        .borrow_mut()
                        .extend(cache.inputs.iter().cloned());
                    return cache.value.downcast_ref::<T>().unwrap().clone();
                }
                if entry.local {
                    break;
                }
            }
        }
        self.stack.borrow_mut().push(Evaluation {
            scope_bound: false,
            key: key.clone(),
            cleanup: vec![],
        });
        let value = (provider.evaluate)(self);
        let frame = self.stack.borrow_mut().pop().unwrap();
        // Flatten diamonds once per cached provider, rather than duplicating
        // every path to the same source in the caller's dependency list.
        let inputs = {
            let mut list = self.inputs.borrow_mut();
            if list.len() > start + 1 {
                let mut unique = std::collections::HashSet::new();
                let mut index = start;
                while index < list.len() {
                    if unique.insert(list[index].key.clone()) {
                        index += 1;
                    } else {
                        list.swap_remove(index);
                    }
                }
            }
            list[start..].to_vec()
        };
        // Share the result up to the nearest override of any transitive dependency.
        let owner = self
            .scope
            .ancestors()
            .find(|scope| {
                let entries = scope.0.entries.borrow();
                frame.scope_bound
                    || scope.0.parent.is_none()
                    || entries.get(key).is_some_and(|entry| entry.local)
                    || inputs
                        .iter()
                        .any(|input| entries.get(&input.key).is_some_and(|entry| entry.local))
            })
            .unwrap();
        let cache = Cached {
            revision,
            scope_bound: frame.scope_bound,
            value: Box::new(value.clone()),
            inputs,
            cleanup: frame.cleanup,
        };
        // A read-only probe cannot pin new dynamic inputs. Only the next
        // tracked evaluation can replace a live consumer's dependency set.
        if !self.untracked.get() || provider.persistent {
            let previous = {
                let mut entries = owner.0.entries.borrow_mut();
                let entry = entries.entry(key.clone()).or_default();
                entry.persistent = provider.persistent;
                entry.cached.replace(cache)
            };
            drop(previous);
        }
        value
    }

    pub fn watch<T: Clone + 'static>(&self, provider: Provider<T>) -> T {
        let value = self.evaluate(&provider);
        if self.stack.borrow().is_empty() {
            self.watches.borrow_mut().push(observe::Watch {
                inputs: self.inputs.take(),
                check: None,
            });
        }
        value
    }

    // A snapshot read has no graph edge. Sharing its result across scopes
    // could expose a sibling's local value without a revision to check.
    fn bind_scope(&self) {
        for frame in self.stack.borrow_mut().iter_mut() {
            frame.scope_bound = true;
        }
    }

    pub fn read<T: Clone + 'static>(&self, provider: Provider<T>) -> T {
        self.bind_scope();
        let start = self.inputs.borrow().len();
        let previous = self.untracked.replace(true);
        let value = self.evaluate(&provider);
        self.untracked.set(previous);
        self.inputs.borrow_mut().truncate(start);
        value
    }

    pub fn select<T: Clone + 'static, R: Clone + PartialEq + 'static>(
        &self,
        provider: Provider<T>,
        project: impl Fn(&T) -> R + 'static,
    ) -> R {
        let selected = project(&self.evaluate(&provider));
        if self.stack.borrow().is_empty() {
            let baseline = selected.clone();
            self.watches.borrow_mut().push(observe::Watch {
                inputs: self.inputs.take(),
                check: Some(Box::new(move |reference| {
                    project(&reference.evaluate(&provider)) != baseline
                })),
            });
        }
        selected
    }
}
