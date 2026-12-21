//! Development-only file snapshots and typed patch notifications.
mod session;

pub use session::{Batch, Session};
use {
    core::time::Duration,
    notify::{RecursiveMode, Watcher},
    std::{
        collections::{BTreeSet, VecDeque},
        path::PathBuf,
        sync::{Arc, Mutex, mpsc},
        thread,
    },
    syna_messaging::{Messenger, SendError},
    syna_world::{Component, Entity, Local, Property, PropertyRegistry, World},
};

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Outcome {
    Applied,
    Rejected,
    Protected,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct HotPatched {
    pub revision: u64,
    pub files: Vec<PathBuf>,
    pub outcome: Outcome,
    pub details: String,
}

/// Retain a bounded history for late inspector connections and ECS readers.
#[derive(Clone, Default)]
pub struct Patches {
    latest: Local<HotPatched>,
    events: VecDeque<HotPatched>,
}

impl Component for Patches {
    fn register_properties(registry: &mut PropertyRegistry<Self>) {
        registry.register(Self::LATEST);
    }
}

impl Patches {
    /// Reactive event for the owning window. The inspector can also read older events.
    pub const LATEST: &'static Property<Self, HotPatched> = &Property {
        name: "hot_patched",
        read: |patches| &patches.latest,
        write: |patches| &mut patches.latest,
        inherit: false,
        default: None,
        equal: PartialEq::eq,
        validate: |_| true,
        affects: 0,
    };

    pub fn events(&self) -> impl DoubleEndedIterator<Item = &HotPatched> {
        self.events.iter()
    }

    pub fn publish(world: &mut World, owner: Entity, event: HotPatched) {
        let mut history = world.get::<Self>(owner).cloned().unwrap_or_default();
        if history.events.len() == 32 {
            history.events.pop_front();
        }
        history.events.push_back(event.clone());
        history.latest = Local::Value(event);
        assert!(world.insert(owner, history).is_ok());
    }
}

#[derive(Clone, Debug)]
pub struct Snapshot {
    pub changed: Vec<PathBuf>,
    pub revision: u64,
    pub files: Vec<(PathBuf, Result<Vec<u8>, String>)>,
}

impl Snapshot {
    pub fn read(revision: u64, paths: &[PathBuf]) -> Self {
        Self {
            revision,
            changed: paths.to_vec(),
            files: paths
                .iter()
                .map(|path| {
                    (
                        path.clone(),
                        std::fs::read(path).map_err(|error| error.to_string()),
                    )
                })
                .collect(),
        }
    }
}

/// Only a wakeup occupies the window queue. Newer saves replace pending bytes.
#[derive(Debug)]
pub struct Changed<T = Snapshot>(Arc<Mutex<Option<T>>>);

impl<T> Changed<T> {
    pub fn take(self) -> Option<T> {
        self.0.lock().unwrap().take()
    }
}

pub struct Watch {
    polling: Option<mpsc::SyncSender<()>>,
    watcher: Option<notify::RecommendedWatcher>,
    worker: Option<thread::JoinHandle<()>>,
}

impl Drop for Watch {
    fn drop(&mut self) {
        self.polling.take();
        self.watcher.take();
        if let Some(worker) = self.worker.take() {
            let _ = worker.join();
        }
    }
}

impl Watch {
    pub fn start<M: From<Changed<T>> + Send + 'static, T: Send + 'static>(
        paths: Vec<PathBuf>,
        address: Messenger<M>,
        mut prepare: impl FnMut(Snapshot) -> T + Send + 'static,
    ) -> Result<Self, String> {
        let paths = paths
            .into_iter()
            .map(|path| {
                let path = std::path::absolute(path).map_err(|error| error.to_string())?;
                // Watch the containing directory so atomic replacement keeps working.
                Ok::<_, String>(
                    match (
                        path.parent().and_then(|dir| dir.canonicalize().ok()),
                        path.file_name(),
                    ) {
                        (Some(dir), Some(file)) => dir.join(file),
                        _ => path,
                    },
                )
            })
            .collect::<Result<Vec<_>, _>>()?;
        let (sender, receiver) = mpsc::sync_channel(1);
        let watched = paths.clone();
        let wake = sender.clone();
        let native = notify::recommended_watcher(move |event: notify::Result<notify::Event>| {
            if event.is_ok_and(|event| {
                matches!(event.kind, notify::EventKind::Access(_))
                    || !event.paths.iter().any(|path| watched.contains(path))
            }) {
                return;
            }
            let _ = wake.try_send(());
        })
        .and_then(|mut watcher| {
            for directory in paths
                .iter()
                .filter_map(|path| path.parent())
                .collect::<BTreeSet<_>>()
            {
                watcher.watch(directory, RecursiveMode::NonRecursive)?;
            }
            Ok(watcher)
        });
        let (watcher, polling) = match native {
            Ok(watcher) => (Some(watcher), None),
            Err(error) => {
                eprintln!("Native watch unavailable ({error}), polling watched paths every 250 ms");
                (None, Some(sender))
            }
        };
        let poll = polling.is_some();
        let worker = thread::Builder::new()
            .name("syna-reload".into())
            .spawn(move || {
                let pending = Arc::new(Mutex::new(None));
                let mut last = None;
                let mut revision = 0;
                loop {
                    revision += 1;
                    let mut snapshot = Snapshot::read(revision, &paths);
                    if last.as_ref() != Some(&snapshot.files) {
                        if let Some(previous) = &last {
                            snapshot.changed = snapshot
                                .files
                                .iter()
                                .zip(previous)
                                .filter(|(new, old)| new != old)
                                .map(|(entry, _)| entry.0.clone())
                                .collect();
                        }
                        last = Some(snapshot.files.clone());
                        let ready = prepare(snapshot);
                        let wake = pending.lock().unwrap().replace(ready).is_none();
                        let mut rescan = false;
                        if wake {
                            loop {
                                match address.send(Changed(pending.clone()).into()) {
                                    Ok(()) => break,
                                    Err(SendError::Closed(_)) => return,
                                    Err(SendError::Full(_)) => {
                                        match receiver.recv_timeout(Duration::from_millis(10)) {
                                            Ok(()) => rescan = true,
                                            Err(mpsc::RecvTimeoutError::Disconnected) => return,
                                            Err(mpsc::RecvTimeoutError::Timeout) => {}
                                        }
                                    }
                                }
                            }
                        }
                        if rescan {
                            continue;
                        }
                    }
                    if poll {
                        if receiver.recv_timeout(Duration::from_millis(250))
                            == Err(mpsc::RecvTimeoutError::Disconnected)
                        {
                            return;
                        }
                        continue;
                    }
                    if receiver.recv().is_err() {
                        return;
                    }
                    loop {
                        match receiver.recv_timeout(Duration::from_millis(60)) {
                            Ok(()) => continue,
                            Err(mpsc::RecvTimeoutError::Disconnected) => return,
                            Err(mpsc::RecvTimeoutError::Timeout) => break,
                        }
                    }
                }
            })
            .map_err(|error| error.to_string())?;
        Ok(Self {
            watcher,
            polling,
            worker: Some(worker),
        })
    }
}

/// Set on a component root. Protection can change as a draft becomes dirty.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Policy {
    #[default]
    Recreate,
    Preserve,
    Protect,
}

impl Component for Policy {}

#[cfg(test)]
mod tests {
    use {
        super::*,
        syna_messaging::{Handler, Looper},
    };

    struct Sink(Option<Snapshot>);

    impl Handler<Changed, ()> for Sink {
        fn handle(&mut self, change: Changed, _: &mut ()) {
            self.0 = change.take();
        }
    }

    #[test]
    fn full_window_queue_delivers_latest_snapshot_and_closes() {
        let folder = std::env::temp_dir().join(format!("syna-queue-{}", std::process::id()));
        std::fs::create_dir(&folder).unwrap();
        let file = folder.join("watched");
        std::fs::write(&file, "first").unwrap();
        let (wake, ready) = mpsc::channel();
        let mut queue = Looper::new(1, move || {
            let _ = wake.send(());
        });
        let address = queue.messenger();
        address.send(Changed(Arc::new(Mutex::new(None)))).unwrap();
        let (staged, started) = mpsc::channel();
        let watch = Watch::start(vec![file.clone()], address, move |snapshot| {
            let _ = staged.send(());
            snapshot
        })
        .unwrap();
        let timeout = Duration::from_secs(5);
        started.recv_timeout(timeout).unwrap();
        std::fs::write(&file, "second").unwrap();
        let mut sink = Sink(None);
        ready.recv_timeout(timeout).unwrap();
        queue.dispatch(1, &mut sink, &mut ());
        started.recv_timeout(timeout).unwrap();
        ready.recv_timeout(timeout).unwrap();
        queue.dispatch(1, &mut sink, &mut ());
        if sink.0.as_ref().unwrap().files[0].1.as_deref() == Ok(b"first".as_slice()) {
            ready.recv_timeout(timeout).unwrap();
            queue.dispatch(1, &mut sink, &mut ());
        }
        assert_eq!(
            sink.0.unwrap().files[0].1.as_deref(),
            Ok(b"second".as_slice())
        );
        drop(watch);
        std::fs::remove_file(file).unwrap();
        std::fs::remove_dir(folder).unwrap();
    }

    #[test]
    fn watches_rename_and_recovers_after_deletion() {
        let folder = std::env::temp_dir().join(format!("syna-watch-{}", std::process::id()));
        std::fs::create_dir(&folder).unwrap();
        let folder = folder.canonicalize().unwrap();
        let file = folder.join("sample.syna");
        std::fs::write(&file, "first").unwrap();
        let (wake, ready) = mpsc::channel();
        let mut queue = Looper::new(1, move || {
            let _ = wake.send(());
        });
        let watch =
            Watch::start(vec![file.clone()], queue.messenger(), |snapshot| snapshot).unwrap();
        let mut read = || {
            ready.recv_timeout(Duration::from_secs(5)).unwrap();
            let mut sink = Sink(None);
            queue.dispatch(1, &mut sink, &mut ());
            sink.0.unwrap().files.remove(0).1
        };
        assert_eq!(read().unwrap(), b"first");
        let start = std::time::Instant::now();
        let temp = folder.join("saving");
        std::fs::write(&temp, "replacement").unwrap();
        std::fs::rename(temp, &file).unwrap();
        assert_eq!(read().unwrap(), b"replacement");
        eprintln!("rename to delivery {:?}", start.elapsed());
        std::fs::remove_file(&file).unwrap();
        assert!(read().is_err());
        std::fs::write(&file, "recovered").unwrap();
        assert_eq!(read().unwrap(), b"recovered");
        drop(watch);
        std::fs::remove_file(&file).unwrap();
        std::fs::remove_dir(folder).unwrap();
    }
}

#[test]
fn patch_event_invalidates_readers_and_history_stays_bounded() {
    let mut world = World::new();
    let owner = world.spawn();
    let publish = |world: &mut World, revision| {
        Patches::publish(
            world,
            owner,
            HotPatched {
                revision,
                files: vec![],
                outcome: Outcome::Applied,
                details: String::new(),
            },
        )
    };
    publish(&mut world, 1);
    let observed =
        world.computed(move |context| Ok(context.property(owner, Patches::LATEST)?.revision));
    world.commit().unwrap();
    assert_eq!(world.signal_value(observed), Some(&1));
    for revision in 2..=40 {
        publish(&mut world, revision);
    }
    world.commit().unwrap();
    assert_eq!(world.signal_value(observed), Some(&40));
    let history = world.get::<Patches>(owner).unwrap();
    assert_eq!(history.events().count(), 32);
    assert_eq!(history.events().next().unwrap().revision, 9);
}
