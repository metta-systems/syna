use {
    crate::{Generation, Module, Scope, compiler, launch},
    std::{
        fs,
        io::Write,
        path::{Path, PathBuf},
        sync::Arc,
        time::Instant,
    },
    syna_messaging::{Handler, Looper},
    syna_reload::{Changed, HotPatched, Outcome, Snapshot, Watch},
};

enum Candidate {
    Load(Arc<Generation>),
    Restart(PathBuf),
    Original,
}

struct Delivery {
    revision: u64,
    files: Vec<PathBuf>,
    result: Result<Candidate, String>,
    started: Instant,
}

#[derive(Default)]
struct Next(Option<Delivery>);

impl Handler<Changed<Delivery>> for Next {
    fn handle(&mut self, change: Changed<Delivery>, _: &mut ()) {
        self.0 = change.take();
    }
}

pub struct Update {
    pub event: HotPatched,
    pub restart: bool,
}

pub struct Session {
    _watch: Watch,
    inbox: Looper<Changed<Delivery>>,
    current: Option<Arc<Generation>>,
    directory: PathBuf,
    restored: bool,
    last: u64,
}

impl Session {
    pub fn start(
        module: Module,
        path: &Path,
        wake: Arc<dyn Fn() + Send + Sync>,
    ) -> Result<Self, String> {
        let directory =
            PathBuf::from(std::env::var_os("SYNA_DEV_DIR").ok_or("run through just dev")?);
        let binary =
            PathBuf::from(std::env::var_os("SYNA_DEV_BINARY").ok_or("missing development binary")?);
        let package = std::env::var("SYNA_DEV_PACKAGE").map_err(|error| error.to_string())?;
        let path = path.canonicalize().map_err(|error| error.to_string())?;
        let paths = launch::sources(&binary, &path).map_err(|error| error.to_string())?;
        let baseline = Snapshot::read(0, &paths);
        let cache = directory.join("incremental");
        let inbox = Looper::new(1, move || wake());
        let watch = Watch::start(paths.clone(), inbox.messenger(), move |snapshot| {
            let started = Instant::now();
            let result = (|| {
                if snapshot.files == baseline.files {
                    return Ok(Candidate::Original);
                }
                if snapshot.files[1..] == baseline.files[1..] {
                    let bytes = snapshot.files[0].1.as_ref().map_err(Clone::clone)?;
                    let source = core::str::from_utf8(bytes).map_err(|error| error.to_string())?;
                    if let Some(generation) = compiler::compile(module, source, &cache)? {
                        return Ok(Candidate::Load(generation));
                    }
                }
                launch::build(&package).map(Candidate::Restart)
            })();
            let revision =
                if snapshot.revision > 1 && Snapshot::read(0, &paths).files != snapshot.files {
                    0
                } else {
                    snapshot.revision
                };
            Delivery {
                revision,
                files: snapshot.changed,
                result,
                started,
            }
        })?;
        Ok(Self {
            _watch: watch,
            inbox,
            current: None,
            directory,
            restored: false,
            last: 0,
        })
    }

    pub fn pending(&self) -> bool {
        self.inbox.pending()
    }

    pub fn enter(&self) -> Scope {
        Scope::enter(self.current.clone())
    }

    pub fn restore(
        &mut self,
        restore: impl FnOnce(&[u8]) -> Result<(), String>,
    ) -> Result<bool, String> {
        let path = self.directory.join("state.json");
        if !path.exists() {
            return Ok(false);
        }
        let data = fs::read(path).map_err(|error| error.to_string())?;
        restore(&data)?;
        self.restored = true;
        Ok(true)
    }

    pub fn presented(&mut self) {
        if self.restored && fs::remove_file(self.directory.join("state.json")).is_ok() {
            self.restored = false;
        }
    }

    pub fn dispatch(&mut self, save: impl FnOnce() -> Result<Vec<u8>, String>) -> Option<Update> {
        let mut next = Next::default();
        self.inbox.dispatch(1, &mut next, &mut ());
        let delivery = next.0?;
        if delivery.revision <= self.last {
            return None;
        }
        self.last = delivery.revision;
        if delivery.revision == 1 && matches!(delivery.result, Ok(Candidate::Original)) {
            return None;
        }
        let result = delivery.result.and_then(|candidate| match candidate {
            Candidate::Load(generation) => {
                self.current = Some(generation);
                Ok(("Rust module installed", false))
            }
            Candidate::Original => {
                self.current = None;
                Ok(("Rust module reverted", false))
            }
            Candidate::Restart(executable) => {
                if self.directory.join("state.json").exists() {
                    return Err("previous checkpoint still pending".into());
                }
                let state = save()?;
                let executable =
                    serde_json::to_vec(&executable).map_err(|error| error.to_string())?;
                checkpoint(&self.directory, &state, &executable)
                    .map_err(|error| error.to_string())?;
                Ok(("Rust rebuilt, checkpoint saved", true))
            }
        });
        let (outcome, details, restart) = match result {
            Ok((message, restart)) => (
                Outcome::Applied,
                format!("{message} in {:?}", delivery.started.elapsed()),
                restart,
            ),
            Err(error) => (Outcome::Rejected, format!("Rust patch: {error}"), false),
        };
        Some(Update {
            event: HotPatched {
                revision: delivery.revision,
                files: delivery.files,
                outcome,
                details,
            },
            restart,
        })
    }
}

// Publish the restart marker last. A short write must never instruct the
// supervisor to replace a working window with a partial checkpoint.
fn checkpoint(directory: &Path, state: &[u8], executable: &[u8]) -> std::io::Result<()> {
    let mut data = tempfile::NamedTempFile::new_in(directory)?;
    let mut marker = tempfile::NamedTempFile::new_in(directory)?;
    data.write_all(state)?;
    data.as_file().sync_all()?;
    marker.write_all(executable)?;
    let path = directory.join("state.json");
    data.persist_noclobber(&path)?;
    if let Err(error) = marker.persist_noclobber(directory.join("restart")) {
        fs::remove_file(path)?;
        return Err(error.into());
    }
    Ok(())
}

#[test]
fn handoff_never_overwrites_an_unrestored_draft() {
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path();
    fs::write(path.join("state.json"), b"previous").unwrap();
    assert!(checkpoint(path, b"new", b"binary").is_err());
    assert_eq!(fs::read(path.join("state.json")).unwrap(), b"previous");
    assert!(!path.join("restart").exists());
}
