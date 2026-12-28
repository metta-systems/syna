//! Render-thread ownership, credit accounting and a CPU reference renderer.
#![cfg_attr(not(feature = "std"), no_std)]
extern crate alloc;

mod cpu;
mod vector;
pub use vector::{VectorDraw, replay_vector};

#[cfg(feature = "std")]
pub use syna_scene::Presentation;

#[cfg(all(
    feature = "std",
    not(all(target_family = "wasm", target_os = "unknown"))
))]
mod staging;

pub use cpu::*;
#[cfg(all(
    feature = "std",
    not(all(target_family = "wasm", target_os = "unknown"))
))]
use {
    alloc::sync::Arc,
    core::{
        sync::atomic::{AtomicBool, Ordering},
        time::Duration,
    },
    staging::{Assembly, Chunk, Transfer},
    std::{sync::mpsc, thread, time::Instant},
    syna_scene::Rect,
};
use {
    alloc::{collections::VecDeque, string::String},
    syna_scene::{Error, Op, Scene, Transaction},
};

#[derive(Debug)]
pub enum Event {
    /// Transfer credit only. The published epoch has not changed.
    Staged {
        bytes: usize,
    },
    /// Final credit. For staged journals bytes covers only the final chunk.
    Applied {
        epoch: u64,
        bytes: usize,
        result: Result<(), Error>,
    },
    Retired {
        through: u64,
    },
    Redrawn,
    Failed(String),
}

/// Producer-owned commands survive rejected journals and queue overflow.
/// A recovery snapshot replaces visual state, but cannot reconstruct commands.
#[derive(Default)]
pub struct AnimationCommands(VecDeque<(u64, syna_scene::VisualId, u64)>);

impl AnimationCommands {
    /// Bound unacknowledged commands by their eventual snapshot cost.
    pub fn record(&mut self, journal: &Transaction, limit: usize) -> Result<(), &'static str> {
        let added = journal
            .ops
            .iter()
            .filter(|op| matches!(op, Op::Animate(..)))
            .count();
        if self.0.len() + added > limit / size_of::<Op>() {
            return Err("unacknowledged animation commands exceed the staging budget");
        }
        for op in &journal.ops {
            if let Op::Animate(id, command) = op {
                self.0.push_back((journal.epoch, *id, *command));
            }
        }
        Ok(())
    }

    pub fn acknowledge(&mut self, epoch: u64) {
        while self
            .0
            .front()
            .is_some_and(|(issued, _, _)| *issued <= epoch)
        {
            self.0.pop_front();
        }
    }

    pub fn snapshot(&self, scene: &Scene) -> Transaction {
        let mut snapshot = scene.snapshot();
        let live = self.0.iter().filter_map(|&(epoch, id, command)| {
            (epoch <= scene.epoch && scene.visual(id).is_some()).then_some(Op::Animate(id, command))
        });
        snapshot.ops.reserve_exact(live.clone().count());
        snapshot.ops.extend(live);
        snapshot
    }
}

/// Only Busy can be retried after a credit. All failures return ownership.
#[derive(Debug)]
pub enum OfferError {
    Busy(Transaction),
    TooLarge {
        journal: Transaction,
        bytes: usize,
        limit: usize,
    },
    BudgetTooSmall {
        journal: Transaction,
        minimum: usize,
        limit: usize,
    },
}

impl core::fmt::Display for OfferError {
    fn fmt(&self, formatter: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        match self {
            Self::Busy(_) => formatter.write_str("render queue busy"),
            Self::TooLarge { bytes, limit, .. } => write!(
                formatter,
                "transaction needs {bytes} bytes, increase the {limit}-byte staging limit"
            ),
            Self::BudgetTooSmall { minimum, limit, .. } => write!(
                formatter,
                "increase render queue budget from {limit} to at least {minimum} bytes"
            ),
        }
    }
}

#[cfg(all(
    feature = "std",
    not(all(target_family = "wasm", target_os = "unknown"))
))]
pub struct Worker {
    origin: Instant,
    occluded: Arc<AtomicBool>,
    sender: Option<mpsc::SyncSender<Option<Chunk>>>,
    events: mpsc::Receiver<Event>,
    thread: Option<thread::JoinHandle<()>>,
    limit: usize,
    byte_limit: usize,
    queued: usize,
    bytes: usize,
    pending: Option<Transaction>,
    staging_limit: usize,
    transfer: Option<Transfer>,
    redraw: bool,
}

#[cfg(all(
    feature = "std",
    not(all(target_family = "wasm", target_os = "unknown"))
))]
impl Worker {
    /// The callback owns its renderer. Wake the UI after returning credits,
    /// even if the worker subsequently stalls in GPU submission.
    pub fn spawn(
        limit: usize,
        byte_limit: usize,
        wake: impl Fn() + Send + 'static,
        mut render: impl FnMut(&Scene, &[Rect], &[Op]) -> Result<(), String> + Send + 'static,
    ) -> Self {
        Self::spawn_with_retirement(limit, byte_limit, wake, move |scene, damage, ops| {
            render(scene, damage, ops)?;
            Ok(None)
        })
    }

    /// The callback reports the last fully retired scene epoch, independently
    /// of the applied epoch and any backend submission counter.
    pub fn spawn_with_retirement(
        limit: usize,
        byte_limit: usize,
        wake: impl Fn() + Send + 'static,
        mut render: impl FnMut(&Scene, &[Rect], &[Op]) -> Result<Option<u64>, String> + Send + 'static,
    ) -> Self {
        assert!(limit > 0);
        // Reserve one control slot for a coalesced window expose.
        let (sender, receiver) = mpsc::sync_channel::<Option<Chunk>>(limit + 1);
        let (feedback, events) = mpsc::channel();
        let origin = Instant::now();
        let occluded = Arc::new(AtomicBool::new(false));
        let hidden = occluded.clone();
        let thread = thread::spawn(move || {
            let mut scene = Scene::default();
            let mut retired = 0;
            let mut assembly = Assembly::default();
            let trace = std::env::var_os("SYNA_TRACE_PRESENT").is_some();
            let mut deadline: Option<Duration> = None;
            let mut previous: Option<Scene> = None;
            loop {
                // Timer draws consume neither producer credit nor an epoch.
                let message = if let Some(next) = deadline {
                    match receiver.recv_timeout(next.saturating_sub(origin.elapsed())) {
                        Ok(message) => Some(message),
                        Err(mpsc::RecvTimeoutError::Timeout) => None,
                        Err(mpsc::RecvTimeoutError::Disconnected) => break,
                    }
                } else {
                    let Ok(message) = receiver.recv() else { break };
                    Some(message)
                };
                let autonomous = message.is_none();
                if autonomous && hidden.load(Ordering::Relaxed) {
                    deadline = None;
                    continue;
                }
                let (mut damage, ops) = if let Some(Some(chunk)) = message {
                    let bytes = chunk.journal.bytes();
                    let Some(journal) = assembly.push(chunk) else {
                        if feedback.send(Event::Staged { bytes }).is_err() {
                            break;
                        }
                        wake();
                        continue;
                    };
                    let result = scene.apply(&journal);
                    let event = Event::Applied {
                        epoch: journal.epoch,
                        bytes,
                        result: result.as_ref().map(|_| ()).map_err(|error| *error),
                    };
                    if feedback.send(event).is_err() {
                        break;
                    }
                    wake();
                    let Ok(damage) = result else { continue };
                    (damage, journal.ops)
                } else {
                    if message.is_some() {
                        if feedback.send(Event::Redrawn).is_err() {
                            break;
                        }
                        wake();
                    }
                    if scene.epoch == 0 {
                        continue;
                    }
                    (Vec::new(), Vec::new())
                };
                let now = origin.elapsed();
                let scheduled = deadline;
                let sample = scene.sample(now);
                deadline = sample.as_ref().map(|(_, next)| *next);
                let current = sample.as_ref().map_or(&scene, |(sample, _)| sample);
                if previous.is_some() || sample.is_some() {
                    let before = previous.as_ref().unwrap_or(&scene);
                    match current.damage_since(before) {
                        Ok(changes) => damage.extend(changes),
                        Err(error) => {
                            let _ = feedback
                                .send(Event::Failed(format!("animation geometry {error:?}")));
                            wake();
                            break;
                        }
                    }
                }
                // Rounded samples may already match the endpoint. Keep the
                // deadline, but reserve empty draws for explicit exposes.
                if autonomous && damage.is_empty() {
                    previous = sample.map(|(scene, _)| scene);
                    continue;
                }
                let ready = trace.then(|| origin.elapsed());
                let result = render(current, &damage, &ops);
                if let Some(ready) = ready {
                    let late = if autonomous {
                        now.saturating_sub(scheduled.unwrap())
                    } else {
                        Duration::ZERO
                    };
                    eprintln!(
                        "worker,{},{},{},{},{},{}",
                        scene.epoch,
                        autonomous,
                        now.as_nanos(),
                        late.as_nanos(),
                        (ready - now).as_nanos(),
                        (origin.elapsed() - ready).as_nanos()
                    );
                }
                previous = sample.map(|(scene, _)| scene);
                match result {
                    Ok(Some(through)) if through > retired => {
                        assert!(through < scene.epoch);
                        retired = through;
                        let _ = feedback.send(Event::Retired { through });
                        wake();
                    }
                    Ok(_) => {}
                    Err(error) => {
                        let _ = feedback.send(Event::Failed(error));
                        wake();
                        break;
                    }
                }
            }
        });
        Self {
            origin,
            occluded,
            sender: Some(sender),
            events,
            thread: Some(thread),
            limit,
            byte_limit,
            queued: 0,
            bytes: 0,
            pending: None,
            staging_limit: byte_limit.max(32 * 1024 * 1024),
            transfer: None,
            redraw: false,
        }
    }

    /// Configure the maximum logical journal size before submitting work.
    pub fn with_staging_limit(mut self, bytes: usize) -> Self {
        assert!(bytes >= self.byte_limit && self.transfer.is_none());
        self.staging_limit = bytes;
        self
    }

    /// Use this clock for all absolute track origins submitted to this worker.
    pub fn elapsed(&self) -> Duration {
        self.origin.elapsed()
    }

    /// Suspend autonomous draws while hidden. Catch up on the same timeline
    /// on expose. Transactions still apply and return credit while hidden.
    pub fn set_occluded(&mut self, hidden: bool) {
        if self.occluded.swap(hidden, Ordering::Relaxed) && !hidden {
            self.request_redraw();
        }
    }

    pub fn byte_limit(&self) -> usize {
        self.byte_limit
    }

    pub fn staging_limit(&self) -> usize {
        self.staging_limit
    }

    /// Total logical size reserved for the active staged journal.
    pub fn staging_bytes(&self) -> usize {
        self.transfer.as_ref().map_or(0, |transfer| transfer.bytes)
    }

    fn flush(&mut self) {
        let chunk = if let Some(transfer) = &mut self.transfer {
            // One fragment in flight. Its credit advances the transfer.
            if self.queued != 0 {
                return;
            }
            transfer.next(self.byte_limit)
        } else {
            let Some(transaction) = &self.pending else {
                return;
            };
            if self.queued >= self.limit || transaction.bytes() > self.byte_limit - self.bytes {
                return;
            }
            Chunk::whole(self.pending.take().unwrap())
        };
        let bytes = chunk.journal.bytes();
        // Credits reserve every data slot. One extra slot is reserved for redraw.
        match self.sender.as_ref().unwrap().try_send(Some(chunk)) {
            Ok(()) => {
                self.queued += 1;
                self.bytes += bytes;
            }
            Err(mpsc::TrySendError::Disconnected(_)) => {
                // The worker has already posted Failed.
                self.transfer = None;
            }
            Err(mpsc::TrySendError::Full(_)) => unreachable!("reserved queue slot"),
        }
    }

    /// Oversized journals drain the queue, then stream under the same byte
    /// budget. Poll credits until the final Applied event, including on idle UI.
    pub fn offer(&mut self, mut journal: Transaction) -> Result<(), OfferError> {
        if journal.ops.is_empty() {
            journal.ops.shrink_to_fit();
        }
        let bytes = journal.bytes();
        if bytes > self.staging_limit {
            return Err(OfferError::TooLarge {
                journal,
                bytes,
                limit: self.staging_limit,
            });
        }
        if self.transfer.is_some() {
            return Err(OfferError::Busy(journal));
        }
        if bytes > self.byte_limit {
            let minimum = Transfer::minimum(&journal);
            if self.byte_limit < minimum {
                return Err(OfferError::BudgetTooSmall {
                    journal,
                    minimum,
                    limit: self.byte_limit,
                });
            }
            if self.pending.is_some() {
                return Err(OfferError::Busy(journal));
            }
            self.transfer = Some(Transfer::new(journal));
            self.flush();
            return Ok(());
        }
        if let Some(previous) = &self.pending {
            match (&previous.ops[..], &journal.ops[..]) {
                ([Op::Set(old, _)], [Op::Set(new, _)])
                    if old == new
                        && journal.base == Some(previous.epoch)
                        && journal.epoch > previous.epoch =>
                {
                    journal.base = previous.base;
                }
                _ => return Err(OfferError::Busy(journal)),
            }
        }
        self.pending = Some(journal);
        self.flush();
        Ok(())
    }

    /// Re-present the retained image without advancing the scene epoch.
    pub fn request_redraw(&mut self) {
        if !self.redraw && self.queued == 0 {
            self.redraw = self.sender.as_ref().unwrap().try_send(None).is_ok();
        }
    }

    pub fn queued(&self) -> usize {
        self.queued
    }

    pub fn bytes(&self) -> usize {
        self.bytes
    }

    pub fn pending_bytes(&self) -> usize {
        self.pending.as_ref().map_or(0, Transaction::bytes)
    }

    pub fn poll(&mut self) -> Option<Event> {
        let event = self.events.try_recv().ok()?;
        if matches!(event, Event::Redrawn) {
            self.redraw = false;
        }
        if let Event::Applied { bytes, .. } | Event::Staged { bytes } = &event {
            if matches!(event, Event::Applied { .. })
                && self.transfer.as_ref().is_some_and(Transfer::finished)
            {
                self.transfer = None;
            }
            self.bytes -= bytes;
            self.queued -= 1;
            self.flush();
        }
        Some(event)
    }
}

#[cfg(all(
    feature = "std",
    not(all(target_family = "wasm", target_os = "unknown"))
))]
impl Drop for Worker {
    fn drop(&mut self) {
        self.sender.take();
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

/// Keep each payload alive until both monotonic completion frontiers pass it.
#[derive(Default)]
pub struct Retirement<T> {
    pub submitted: u64,
    pub presented: u64,
    gpu: u64,
    released: u64,
    uses: VecDeque<(u64, T)>,
}

impl<T> Retirement<T> {
    pub fn submit(&mut self, epoch: u64, payload: T) {
        assert!(epoch > self.submitted);
        self.submitted = epoch;
        self.uses.push_back((epoch, payload))
    }

    pub fn present(&mut self, epoch: u64) {
        assert!(epoch <= self.submitted);
        self.presented = self.presented.max(epoch)
    }

    pub fn gpu_done(&mut self, epoch: u64) {
        assert!(epoch <= self.submitted);
        self.gpu = self.gpu.max(epoch)
    }

    pub fn release(&mut self, epoch: u64) {
        // Offscreen and skipped presentations have no compositor use.
        assert!(epoch <= self.submitted);
        self.released = self.released.max(epoch)
    }

    pub fn retired(&mut self) -> impl Iterator<Item = T> + '_ {
        let complete = self.gpu.min(self.released);
        core::iter::from_fn(move || {
            if self.uses.front()?.0 > complete {
                return None;
            }
            self.uses.pop_front().map(|(_, value)| value)
        })
    }
}
