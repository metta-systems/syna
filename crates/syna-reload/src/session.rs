use super::*;

/// One coherent set of inputs. An error rejects every resource in the batch.
pub struct Batch<T, E> {
    pub revision: u64,
    pub files: Vec<PathBuf>,
    pub result: Result<T, E>,
}

pub struct Session<T, E> {
    watch: Option<Watch>,
    pending: Option<Batch<T, E>>,
    revision: u64,
}

impl<T, E> Default for Session<T, E> {
    fn default() -> Self {
        Self {
            watch: None,
            pending: None,
            revision: 0,
        }
    }
}

impl<T: Send + 'static, E: Send + core::fmt::Display + 'static> Session<T, E> {
    pub fn watch<M: From<Changed<Batch<T, E>>> + Send + 'static>(
        &mut self,
        paths: Vec<PathBuf>,
        address: Messenger<M>,
        prepare: impl Fn(&Snapshot) -> Result<T, E> + Send + 'static,
    ) -> Result<(), String> {
        self.watch = Some(Watch::start(paths, address, move |snapshot| Batch {
            revision: snapshot.revision,
            result: prepare(&snapshot),
            files: snapshot.changed,
        })?);
        self.revision = 0;
        self.pending = None;
        Ok(())
    }
}

impl<T, E: core::fmt::Display> Session<T, E> {
    pub fn pending(&self) -> bool {
        self.pending.is_some()
    }

    /// Supply a new batch or pass None to explicitly accept the last protected edit.
    /// A newer revision always invalidates an older approval, even on failure.
    pub fn apply(
        &mut self,
        incoming: Option<Batch<T, E>>,
        commit: impl FnOnce(&T, bool) -> Result<(Outcome, String), E>,
    ) -> Option<(HotPatched, Option<E>)> {
        let accept = incoming.is_none();
        let batch = if let Some(batch) = incoming {
            if batch.revision <= self.revision {
                return None;
            }
            self.revision = batch.revision;
            self.pending = None;
            batch
        } else {
            self.pending.take()?
        };
        let Batch {
            revision,
            files,
            result,
        } = batch;
        let result = result.and_then(|candidate| {
            let (outcome, details) = commit(&candidate, accept)?;
            if outcome == Outcome::Protected {
                self.pending = Some(Batch {
                    revision,
                    files: files.clone(),
                    result: Ok(candidate),
                });
            }
            Ok((outcome, details))
        });
        let (outcome, details, error) = match result {
            Ok((outcome, details)) => (outcome, details, None),
            Err(error) => (Outcome::Rejected, error.to_string(), Some(error)),
        };
        Some((
            HotPatched {
                revision,
                files,
                outcome,
                details,
            },
            error,
        ))
    }
}
