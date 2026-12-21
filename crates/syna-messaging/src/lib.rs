//! Single-owner FIFO dispatch. The scheduler supplies a non-blocking wake hook.
#![no_std]
extern crate alloc;

pub use concurrent_queue::PushError as SendError;
use {
    alloc::{
        boxed::Box,
        sync::{Arc, Weak},
    },
    concurrent_queue::ConcurrentQueue,
    core::sync::atomic::{AtomicBool, Ordering},
};

struct Inbox<M> {
    queue: ConcurrentQueue<M>,
    scheduled: AtomicBool,
    wake: Box<dyn Fn() + Send + Sync>,
}

impl<M> Inbox<M> {
    fn schedule(&self) {
        if !self.scheduled.swap(true, Ordering::AcqRel) {
            (self.wake)();
        }
    }
}

/// Cloning an address never keeps its recipient alive.
pub struct Messenger<M>(Weak<Inbox<M>>);

impl<M> Clone for Messenger<M> {
    fn clone(&self) -> Self {
        Self(self.0.clone())
    }
}

impl<M> Messenger<M> {
    /// Non-blocking. Both full and disconnected return the original message.
    pub fn send(&self, message: M) -> Result<(), SendError<M>> {
        let Some(inbox) = self.0.upgrade() else {
            return Err(SendError::Closed(message));
        };
        inbox.queue.push(message)?;
        inbox.schedule();
        Ok(())
    }
}

pub trait Handler<M, Context = ()> {
    fn handle(&mut self, message: M, context: &mut Context);
}

pub struct Looper<M>(Arc<Inbox<M>>);

impl<M> Looper<M> {
    pub fn new(capacity: usize, wake: impl Fn() + Send + Sync + 'static) -> Self {
        Self(Arc::new(Inbox {
            queue: ConcurrentQueue::bounded(capacity),
            scheduled: AtomicBool::new(false),
            wake: Box::new(wake),
        }))
    }

    pub fn messenger(&self) -> Messenger<M> {
        Messenger(Arc::downgrade(&self.0))
    }

    /// Reject new sends immediately, even while the owner is winding down.
    pub fn close(&mut self) {
        self.0.queue.close();
    }

    pub fn pending(&self) -> bool {
        !self.0.queue.is_empty()
    }

    /// Only dispatch messages present at entry. Self-posts get a later turn.
    pub fn dispatch<C>(
        &mut self,
        limit: usize,
        handler: &mut impl Handler<M, C>,
        context: &mut C,
    ) -> usize {
        assert!(limit > 0);
        let count = self.0.queue.len().min(limit);
        for _ in 0..count {
            handler.handle(self.0.queue.pop().unwrap(), context);
        }
        // Recheck after disarming so a concurrent send cannot lose a wake.
        self.0.scheduled.swap(false, Ordering::AcqRel);
        if self.pending() {
            self.0.schedule();
        }
        count
    }
}

impl<M> Drop for Looper<M> {
    fn drop(&mut self) {
        self.close();
    }
}

#[cfg(test)]
mod tests {
    extern crate std;

    use {super::*, alloc::vec::Vec, core::sync::atomic::AtomicUsize};

    struct Receiver(Messenger<u32>);

    impl Handler<u32, Vec<u32>> for Receiver {
        fn handle(&mut self, message: u32, seen: &mut Vec<u32>) {
            seen.push(message);
            if message == 1 {
                self.0.send(3).unwrap();
            }
        }
    }

    #[test]
    fn bounded_fifo_coalesces_wakes_and_rejects_stale_addresses() {
        let wakes = Arc::new(AtomicUsize::new(0));
        let counter = wakes.clone();
        let mut looper = Looper::new(2, move || {
            counter.fetch_add(1, Ordering::Relaxed);
        });
        let mut receiver = Receiver(looper.messenger());
        let sender = receiver.0.clone();
        std::thread::spawn(move || {
            sender.send(1).unwrap();
            sender.send(2).unwrap();
        })
        .join()
        .unwrap();
        assert_eq!(wakes.load(Ordering::Relaxed), 1);
        assert!(matches!(receiver.0.send(4), Err(SendError::Full(4))));
        let mut seen = Vec::new();
        looper.dispatch(1, &mut receiver, &mut seen);
        assert_eq!(seen, [1]);
        assert_eq!(wakes.load(Ordering::Relaxed), 2);
        looper.dispatch(8, &mut receiver, &mut seen);
        assert_eq!(seen, [1, 2, 3]);
        drop(looper);
        assert!(matches!(receiver.0.send(5), Err(SendError::Closed(5))));
    }
}
