//! Single-threaded dependency tracking. Handles belong to their issuing graph.
#![no_std]
extern crate alloc;

use {
    alloc::{boxed::Box, collections::BTreeSet, string::String, vec::Vec},
    core::{any::Any, hash::Hash, marker::PhantomData},
    hashbrown::{HashMap, HashSet},
};

#[derive(Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Clone, Copy)]
pub enum Node<K> {
    Signal(u64),
    External(K),
}

#[derive(Debug)]
pub struct Signal<T>(u64, PhantomData<fn() -> T>);

impl<T> Copy for Signal<T> {}

impl<T> Clone for Signal<T> {
    fn clone(&self) -> Self {
        *self
    }
}

impl<T> Signal<T> {
    pub fn node<K>(self) -> Node<K> {
        Node::Signal(self.0)
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Error<K> {
    Missing(Vec<Node<K>>),
    Cycle(Vec<Node<K>>),
    Invalid(Vec<Node<K>>),
    Failed(Vec<Node<K>>, String),
}

#[derive(Default, Debug, Clone, Copy, PartialEq, Eq)]
pub struct Stats {
    pub nodes: usize,
    pub edges: usize,
    pub evaluations: usize,
    pub downstream_visits: usize,
}

#[derive(Debug)]
pub struct Links<K> {
    pub inputs: BTreeSet<Node<K>>,
    pub subscribers: BTreeSet<Node<K>>,
    pub revision: u64,
}

type Value = Box<dyn Any>;
type Evaluate<K, H> = dyn Fn(&mut Context<K, H>) -> Result<Value, Error<K>>;
type Equal = dyn Fn(&dyn Any, &dyn Any) -> bool;

struct Entry<K, H> {
    links: Links<K>,
    value: Option<Value>,
    evaluate: Option<Box<Evaluate<K, H>>>,
    equal: Option<Box<Equal>>,
}

impl<K, H> Default for Entry<K, H> {
    fn default() -> Self {
        Self {
            links: Links {
                inputs: BTreeSet::new(),
                subscribers: BTreeSet::new(),
                revision: 0,
            },
            value: None,
            evaluate: None,
            equal: None,
        }
    }
}

pub struct Graph<K = (), H = ()> {
    entries: HashMap<Node<K>, Entry<K, H>>,
    dirty: BTreeSet<Node<K>>,
    sources: BTreeSet<Node<K>>,
    next: u64,
    failure: Option<Error<K>>,
    stats: Stats,
}

impl<K, H> Default for Graph<K, H> {
    fn default() -> Self {
        Self {
            entries: HashMap::new(),
            dirty: BTreeSet::new(),
            sources: BTreeSet::new(),
            next: 0,
            failure: None,
            stats: Stats::default(),
        }
    }
}

impl<K: Copy + Ord + Hash, H> Graph<K, H> {
    fn handle<T>(&mut self) -> Signal<T> {
        self.next = self.next.checked_add(1).expect("signal IDs exhausted");
        Signal(self.next, PhantomData)
    }

    pub fn signal<T: 'static>(&mut self, value: T) -> Signal<T> {
        let signal = self.handle();
        self.entries.insert(
            signal.node(),
            Entry {
                value: Some(Box::new(value)),
                ..Entry::default()
            },
        );
        signal
    }

    pub fn set<T: PartialEq + 'static>(
        &mut self,
        signal: Signal<T>,
        value: T,
    ) -> Result<(), Error<K>> {
        let key = signal.node();
        let entry = self
            .entries
            .get_mut(&key)
            .ok_or_else(|| Error::Missing(alloc::vec![key]))?;
        if entry.evaluate.is_some() {
            return Err(Error::Invalid(alloc::vec![key]));
        }
        let current = entry
            .value
            .as_mut()
            .and_then(|value| value.downcast_mut::<T>())
            .ok_or_else(|| Error::Invalid(alloc::vec![key]))?;
        if *current != value {
            *current = value;
            self.invalidate(key);
        }
        Ok(())
    }

    pub fn computed<T: PartialEq + 'static>(
        &mut self,
        evaluate: impl Fn(&mut Context<K, H>) -> Result<T, Error<K>> + 'static,
    ) -> Signal<T> {
        let signal = self.handle();
        self.install(signal.node(), evaluate, PartialEq::eq);
        signal
    }

    pub fn bind<T: 'static>(
        &mut self,
        key: K,
        evaluate: impl Fn(&mut Context<K, H>) -> Result<T, Error<K>> + 'static,
        equal: fn(&T, &T) -> bool,
    ) {
        self.install(Node::External(key), evaluate, equal);
    }

    fn install<T: 'static>(
        &mut self,
        key: Node<K>,
        evaluate: impl Fn(&mut Context<K, H>) -> Result<T, Error<K>> + 'static,
        equal: fn(&T, &T) -> bool,
    ) {
        let entry = self.entries.entry(key).or_default();
        entry.evaluate = Some(Box::new(move |context| Ok(Box::new(evaluate(context)?))));
        entry.equal = Some(Box::new(move |left, right| {
            left.downcast_ref()
                .zip(right.downcast_ref())
                .is_some_and(|(left, right)| equal(left, right))
        }));
        self.dirty.insert(key);
        self.failure = None;
    }

    pub fn value<T: 'static>(&self, key: Node<K>) -> Option<&T> {
        self.entries.get(&key)?.value.as_ref()?.downcast_ref()
    }

    pub fn links(&self, key: Node<K>) -> Option<&Links<K>> {
        self.entries.get(&key).map(|entry| &entry.links)
    }

    #[cfg(feature = "inspect")]
    pub fn nodes(&self) -> impl Iterator<Item = (Node<K>, &Links<K>, bool)> {
        self.entries.iter().map(|(&key, entry)| {
            (
                key,
                &entry.links,
                self.dirty.contains(&key) || self.sources.contains(&key),
            )
        })
    }

    pub fn stats(&self) -> Stats {
        Stats {
            nodes: self.entries.len(),
            ..self.stats
        }
    }

    /// External literal changes wake readers even after a previously missing read.
    pub fn invalidate(&mut self, key: Node<K>) {
        self.failure = None;
        if let Some(entry) = self.entries.get_mut(&key) {
            entry.links.revision += 1;
            self.sources.insert(key);
        }
    }

    fn unlink(&mut self, input: Node<K>, reader: Node<K>) {
        let entry = self.entries.get_mut(&input).unwrap();
        entry.links.subscribers.remove(&reader);
        self.stats.edges -= 1;
        if entry.links.subscribers.is_empty()
            && entry.evaluate.is_none()
            && matches!(input, Node::External(_))
        {
            self.entries.remove(&input);
        }
    }

    pub fn remove(&mut self, key: Node<K>) {
        let Some(entry) = self.entries.remove(&key) else {
            return;
        };
        self.failure = None;
        self.sources.remove(&key);
        self.dirty.remove(&key);
        for input in entry.links.inputs {
            self.unlink(input, key);
        }
        for reader in entry.links.subscribers {
            self.entries
                .get_mut(&reader)
                .unwrap()
                .links
                .inputs
                .remove(&key);
            self.stats.edges -= 1;
            self.dirty.insert(reader);
        }
    }

    /// Return changed external targets in dependency order. A failed attempt
    /// leaves the dirty set intact and caches the error until the next edit.
    pub fn commit(&mut self, host: &H) -> Result<Vec<K>, Error<K>> {
        self.stats.evaluations = 0;
        self.stats.downstream_visits = 0;
        if let Some(error) = &self.failure {
            return Err(error.clone());
        }
        for key in core::mem::take(&mut self.sources) {
            if let Some(entry) = self.entries.get(&key) {
                self.stats.downstream_visits += entry.links.subscribers.len();
                self.dirty.extend(&entry.links.subscribers);
            }
        }
        if self.dirty.is_empty() {
            return Ok(Vec::new());
        }
        let mut pending: Vec<_> = self.dirty.iter().copied().collect();
        let mut stale: HashSet<_> = pending.iter().copied().collect();
        let mut cursor = 0;
        while cursor < pending.len() {
            let key = pending[cursor];
            cursor += 1;
            for &reader in &self.entries[&key].links.subscribers {
                self.stats.downstream_visits += 1;
                if stale.insert(reader) {
                    pending.push(reader)
                }
            }
        }
        let mut batch = Batch {
            graph: self,
            host,
            stale,
            stack: Vec::new(),
            read_error: None,
            staged: HashMap::new(),
            order: Vec::new(),
        };
        for key in pending {
            if let Err(error) = batch.resolve(key) {
                self.failure = Some(error.clone());
                return Err(error);
            }
        }
        let Batch {
            mut staged, order, ..
        } = batch;
        self.stats.evaluations = order.len();
        self.dirty.clear();
        let mut outputs = Vec::new();
        for key in order {
            let Staged { inputs, value } = staged.remove(&key).unwrap();
            let entry = self.entries.get_mut(&key).unwrap();
            if let Some(value) = value {
                entry.value = Some(value);
                entry.links.revision += 1;
                if let Node::External(target) = key {
                    outputs.push(target)
                }
            }
            let previous = core::mem::take(&mut entry.links.inputs);
            for &input in previous.difference(&inputs) {
                self.unlink(input, key)
            }
            for &input in inputs.difference(&previous) {
                self.entries
                    .entry(input)
                    .or_default()
                    .links
                    .subscribers
                    .insert(key);
                self.stats.edges += 1;
            }
            self.entries.get_mut(&key).unwrap().links.inputs = inputs;
        }
        Ok(outputs)
    }
}

struct Staged<K> {
    inputs: BTreeSet<Node<K>>,
    value: Option<Value>,
}

struct Batch<'graph, K, H> {
    graph: &'graph Graph<K, H>,
    host: &'graph H,
    stale: HashSet<Node<K>>,
    stack: Vec<Node<K>>,
    read_error: Option<Error<K>>,
    staged: HashMap<Node<K>, Staged<K>>,
    order: Vec<Node<K>>,
}

impl<K: Copy + Ord + Hash, H> Batch<'_, K, H> {
    fn resolve(&mut self, key: Node<K>) -> Result<(), Error<K>> {
        if !self.stale.contains(&key) {
            return Ok(());
        }
        if self.stack.contains(&key) {
            let mut path = self.stack.clone();
            path.push(key);
            return Err(Error::Cycle(path));
        }
        self.stack.push(key);
        let entry = &self.graph.entries[&key];
        let mut changed = self.graph.dirty.contains(&key);
        if !changed {
            for &input in &entry.links.inputs {
                // An old conditional edge may disappear. Only an actual read
                // of an active computation establishes a cycle.
                if self.stack.contains(&input) {
                    changed = true;
                    break;
                }
                self.resolve(input)?;
                if self
                    .staged
                    .get(&input)
                    .is_some_and(|result| result.value.is_some())
                {
                    changed = true;
                    break;
                }
            }
        }
        if changed {
            let mut context = Context {
                batch: self,
                inputs: BTreeSet::new(),
            };
            let value = entry.evaluate.as_ref().unwrap()(&mut context)?;
            let inputs = context.inputs;
            if let Some(error) = self.read_error.take() {
                return Err(error);
            }
            let equal = entry
                .value
                .as_ref()
                .is_some_and(|old| entry.equal.as_ref().unwrap()(old.as_ref(), value.as_ref()));
            self.staged.insert(
                key,
                Staged {
                    inputs,
                    value: (!equal).then_some(value),
                },
            );
            self.order.push(key);
        }
        self.stack.pop();
        self.stale.remove(&key);
        Ok(())
    }
}

/// Read-only access to the host and the current batch's consistent values.
pub struct Context<'read, 'graph, K = (), H = ()> {
    batch: &'read mut Batch<'graph, K, H>,
    inputs: BTreeSet<Node<K>>,
}

impl<K: Copy + Ord + Hash, H> Context<'_, '_, K, H> {
    pub fn host(&self) -> &H {
        self.batch.host
    }

    pub fn fail(&self, message: impl Into<String>) -> Error<K> {
        Error::Failed(self.batch.stack.clone(), message.into())
    }

    pub fn missing(&mut self, key: Node<K>) -> Error<K> {
        let mut path = self.batch.stack.clone();
        path.push(key);
        let error = Error::Missing(path);
        self.batch.read_error = Some(error.clone());
        error
    }

    pub fn invalid(&self) -> Error<K> {
        Error::Invalid(self.batch.stack.clone())
    }

    pub fn read<T: Clone + 'static>(&mut self, signal: Signal<T>) -> Result<T, Error<K>> {
        self.lookup(signal.node())?
            .ok_or_else(|| self.missing(signal.node()))
    }

    /// Track a host field. None means the host supplies its literal value.
    pub fn external<T: Clone + 'static>(&mut self, key: K) -> Result<Option<T>, Error<K>> {
        self.lookup(Node::External(key))
    }

    fn lookup<T: Clone + 'static>(&mut self, key: Node<K>) -> Result<Option<T>, Error<K>> {
        self.inputs.insert(key);
        // A closure can catch a Result. Never commit a partial evaluation
        // or a cyclic edge even if the caller supplied a fallback.
        if let Err(error) = self.batch.resolve(key) {
            self.batch.read_error = Some(error.clone());
            return Err(error);
        }
        let staged = self
            .batch
            .staged
            .get(&key)
            .and_then(|result| result.value.as_ref());
        Ok(staged
            .and_then(|value| value.downcast_ref())
            .or_else(|| self.batch.graph.value(key))
            .cloned())
    }
}
