//! Render-thread ownership, credit accounting and a CPU reference renderer.
extern crate alloc;

mod cpu;
use alloc::collections::VecDeque;
pub use cpu::*;
use std::{sync::mpsc, thread};
use syna_scene::{Error, Op, Rect, Scene, Transaction};

#[derive(Debug)]
pub enum Event {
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
    pub fn record(&mut self, journal: &Transaction) {
        for op in &journal.ops {
            if let Op::Animate(id, command) = op {
                self.0.push_back((journal.epoch, *id, *command));
            }
        }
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
        for &(epoch, id, command) in &self.0 {
            if epoch <= scene.epoch && scene.visual(id).is_some() {
                snapshot.ops.push(Op::Animate(id, command));
            }
        }
        snapshot
    }
}

pub struct Worker {
    sender: Option<mpsc::SyncSender<Option<Transaction>>>,
    events: mpsc::Receiver<Event>,
    thread: Option<thread::JoinHandle<()>>,
    limit: usize,
    byte_limit: usize,
    queued: usize,
    bytes: usize,
    pending: Option<Transaction>,
    redraw: bool,
}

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
        let (sender, receiver) = mpsc::sync_channel::<Option<Transaction>>(limit + 1);
        let (feedback, events) = mpsc::channel();
        let thread = thread::spawn(move || {
            let mut scene = Scene::default();
            let mut retired = 0;
            for message in receiver {
                let (damage, ops) = if let Some(journal) = message {
                    let result = scene.apply(&journal);
                    let event = Event::Applied {
                        epoch: journal.epoch,
                        bytes: journal.bytes(),
                        result: result.as_ref().map(|_| ()).map_err(|error| *error),
                    };
                    if feedback.send(event).is_err() {
                        break;
                    }
                    wake();
                    let Ok(damage) = result else { continue };
                    (damage, journal.ops)
                } else {
                    if feedback.send(Event::Redrawn).is_err() {
                        break;
                    }
                    wake();
                    if scene.epoch == 0 {
                        continue;
                    }
                    (Vec::new(), Vec::new())
                };
                match render(&scene, &damage, &ops) {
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
            sender: Some(sender),
            events,
            thread: Some(thread),
            limit,
            byte_limit,
            queued: 0,
            bytes: 0,
            pending: None,
            redraw: false,
        }
    }

    fn flush(&mut self) {
        if let Some(transaction) = &self.pending {
            let bytes = transaction.bytes();
            if self.queued < self.limit && bytes <= self.byte_limit - self.bytes {
                let message = self.pending.take().unwrap();
                match self.sender.as_ref().unwrap().try_send(Some(message)) {
                    Ok(()) => {
                        self.queued += 1;
                        self.bytes += bytes;
                    }
                    Err(
                        mpsc::TrySendError::Full(message)
                        | mpsc::TrySendError::Disconnected(message),
                    ) => self.pending = message,
                }
            }
        }
    }
    /// At most one extra journal of byte_limit bytes. Return ordered overflow
    /// to its owner for retry. Only adjacent writes to one visual can collapse.
    pub fn offer(&mut self, mut journal: Transaction) -> Result<(), Transaction> {
        if journal.bytes() > self.byte_limit {
            return Err(journal);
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
                _ => return Err(journal),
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
        if let Event::Applied { bytes, .. } = &event {
            self.bytes -= bytes;
            self.queued -= 1;
            self.flush();
        }
        Some(event)
    }
}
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
