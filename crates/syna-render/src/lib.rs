//! Render-thread ownership, credit accounting and a CPU reference renderer.
mod cpu;
pub use cpu::*;
use std::{collections::VecDeque, sync::mpsc, thread};
use syna_scene::{Error, Op, Rect, Scene, Transaction};

#[derive(Debug)]
pub enum Event {
    Applied {
        epoch: u64,
        bytes: usize,
        result: Result<(), Error>,
    },
    Failed(String),
}
pub struct Worker {
    sender: Option<mpsc::SyncSender<Transaction>>,
    events: mpsc::Receiver<Event>,
    thread: Option<thread::JoinHandle<()>>,
    limit: usize,
    byte_limit: usize,
    queued: usize,
    bytes: usize,
    pending: Option<Transaction>,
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
        assert!(limit > 0);
        let (sender, receiver) = mpsc::sync_channel::<Transaction>(limit);
        let (feedback, events) = mpsc::channel();
        let thread = thread::spawn(move || {
            let mut scene = Scene::default();
            for journal in receiver {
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
                if let Ok(damage) = result
                    && let Err(error) = render(&scene, &damage, &journal.ops)
                {
                    let _ = feedback.send(Event::Failed(error));
                    wake();
                    break;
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
        }
    }

    fn flush(&mut self) {
        if let Some(transaction) = &self.pending {
            let bytes = transaction.bytes();
            if self.queued < self.limit && bytes <= self.byte_limit - self.bytes {
                let message = self.pending.take().unwrap();
                match self.sender.as_ref().unwrap().try_send(message) {
                    Ok(()) => {
                        self.queued += 1;
                        self.bytes += bytes;
                    }
                    Err(
                        mpsc::TrySendError::Full(message)
                        | mpsc::TrySendError::Disconnected(message),
                    ) => self.pending = Some(message),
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
        std::iter::from_fn(move || {
            if self.uses.front()?.0 > complete {
                return None;
            }
            self.uses.pop_front().map(|(_, value)| value)
        })
    }
}
