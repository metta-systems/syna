//! Single-world provider scopes. Function arguments identify a family member.
//! Watches flatten derived reads into the existing World dependency graph.
pub use syna_riverpod_macros::provider;
use {
    core::{
        any::{Any, TypeId},
        cell::RefCell,
        hash::{Hash, Hasher},
    },
    std::{collections::HashMap, rc::Rc},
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
            key: Key {
                declaration: TypeId::of::<(D, T)>(),
                hash: hash.finish(),
                arguments: Rc::new(arguments.clone()),
            },
            evaluate: Box::new(move |reference| evaluate(reference, arguments.clone())),
        }
    }
}

struct Entry {
    revision: Signal<u64>,
    value: Option<Box<dyn Any>>,
}

#[derive(Default)]
pub struct ProviderScope {
    identity: Rc<()>,
    entries: HashMap<Key, Entry>,
    generation: u64,
}

struct Reads<'a> {
    scope: &'a mut ProviderScope,
    world: &'a mut World,
    dependencies: Vec<(Signal<u64>, u64)>,
    stack: Vec<Key>,
}

pub struct ProviderRef<'a>(RefCell<Reads<'a>>);

impl ProviderRef<'_> {
    pub fn watch<T: Clone + 'static>(&self, provider: Provider<T>) -> T {
        let mut reads = self.0.borrow_mut();
        let Reads {
            scope,
            world,
            dependencies,
            stack,
        } = &mut *reads;
        let entry = scope
            .entries
            .entry(provider.key.clone())
            .or_insert_with(|| Entry {
                revision: world.signal(0),
                value: None,
            });
        dependencies.push((entry.revision, *world.signal_value(entry.revision).unwrap()));
        if let Some(value) = &entry.value {
            return value.downcast_ref::<T>().unwrap().clone();
        }
        assert!(!stack.contains(&provider.key), "cyclic provider dependency");
        stack.push(provider.key);
        drop(reads);
        let value = (provider.evaluate)(self);
        self.0.borrow_mut().stack.pop();
        value
    }

    pub fn read<T: Clone + 'static>(&self, provider: Provider<T>) -> T {
        let previous = self.0.borrow().dependencies.len();
        let value = self.watch(provider);
        self.0.borrow_mut().dependencies.truncate(previous);
        value
    }
}

/// One computed node per mounted consumer. Release it when the owner leaves.
pub struct Subscription(Signal<bool>);

impl Subscription {
    pub fn changed(&self, world: &World) -> bool {
        world.signal_value(self.0) == Some(&true)
    }

    pub fn dispose(self, world: &mut World) {
        world.remove_signal(self.0)
    }
}

/// Only the latest request for this family member can publish.
pub struct Request<T> {
    scope: Rc<()>,
    provider: Provider<AsyncValue<T>>,
    generation: u64,
}

impl ProviderScope {
    pub fn observe<R>(
        &mut self,
        world: &mut World,
        build: impl FnOnce(&ProviderRef) -> R,
    ) -> (R, Option<Subscription>) {
        let reference = ProviderRef(RefCell::new(Reads {
            scope: self,
            world,
            dependencies: Vec::new(),
            stack: Vec::new(),
        }));
        let result = build(&reference);
        let dependencies = reference.0.into_inner().dependencies;
        let subscription = (!dependencies.is_empty()).then(|| {
            Subscription(world.computed(move |context| {
                let mut changed = false;
                for &(signal, revision) in &dependencies {
                    changed |= context.read(signal)? != revision;
                }
                Ok(changed)
            }))
        });
        (result, subscription)
    }

    pub fn read<T: Clone + 'static>(&mut self, world: &mut World, provider: Provider<T>) -> T {
        self.observe(world, |reference| reference.read(provider)).0
    }

    fn publish(&mut self, world: &mut World, key: Key, value: Option<Box<dyn Any>>) {
        self.generation += 1;
        let entry = self.entries.entry(key).or_insert_with(|| Entry {
            revision: world.signal(0),
            value: None,
        });
        entry.value = value;
        world.set_signal(entry.revision, self.generation).unwrap();
    }

    pub fn override_with<T: 'static>(
        &mut self,
        world: &mut World,
        provider: Provider<T>,
        value: T,
    ) {
        self.publish(world, provider.key, Some(Box::new(value)))
    }

    pub fn invalidate<T>(&mut self, world: &mut World, provider: Provider<T>) {
        self.publish(world, provider.key, None)
    }

    pub fn begin<T: 'static>(
        &mut self,
        world: &mut World,
        provider: Provider<AsyncValue<T>>,
    ) -> Request<T> {
        self.publish(
            world,
            provider.key.clone(),
            Some(Box::new(AsyncValue::<T>::Loading)),
        );
        Request {
            scope: self.identity.clone(),
            provider,
            generation: self.generation,
        }
    }

    pub fn complete<T: 'static>(
        &mut self,
        world: &mut World,
        request: Request<T>,
        result: Result<T, String>,
    ) -> bool {
        if !Rc::ptr_eq(&self.identity, &request.scope) {
            return false;
        }
        let Some(entry) = self.entries.get(&request.provider.key) else {
            return false;
        };
        if world.signal_value(entry.revision) != Some(&request.generation) {
            return false;
        }
        self.override_with(
            world,
            request.provider,
            match result {
                Ok(value) => AsyncValue::Data(value),
                Err(error) => AsyncValue::Error(error),
            },
        );
        true
    }

    pub fn dispose(&mut self, world: &mut World) {
        for (_, entry) in self.entries.drain() {
            world.remove_signal(entry.revision)
        }
    }
}
