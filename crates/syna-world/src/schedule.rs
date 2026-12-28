//! Deterministic worklists. Lower bits denote earlier passes.
use {
    crate::{Entity, World},
    alloc::{
        collections::{BTreeMap, VecDeque},
        vec::Vec,
    },
    core::time::Duration,
    hashbrown::HashMap,
};

#[derive(Default)]
pub struct Worklists {
    pending: HashMap<Entity, u32>,
    queues: [VecDeque<Entity>; 32],
}

impl Worklists {
    pub fn invalidate(&mut self, entity: Entity, flags: u32) {
        if flags == 0 {
            return;
        }
        let current = self.pending.entry(entity).or_default();
        let mut added = flags & !*current;
        *current |= flags;
        while added != 0 {
            self.queues[added.trailing_zeros() as usize].push_back(entity);
            added &= added - 1;
        }
    }

    fn pop(&mut self, index: usize) -> Option<Entity> {
        let entity = self.queues[index].pop_front()?;
        let flags = self.pending.get_mut(&entity).unwrap();
        *flags &= !(1 << index);
        if *flags == 0 {
            self.pending.remove(&entity);
        }
        Some(entity)
    }
}

#[derive(Debug, PartialEq, Eq)]
pub struct NonConvergent {
    pub entity: Entity,
    pub pass: u32,
    pub rounds: usize,
}

#[derive(Default)]
pub struct Scheduler {
    work: Worklists,
    animation: Option<Duration>,
    timers: BTreeMap<Duration, Vec<(Entity, u32)>>,
}

impl Scheduler {
    pub fn invalidate(&mut self, entity: Entity, flags: u32) {
        self.work.invalidate(entity, flags);
    }

    /// Replace the previous frame request, including cancellation on teardown.
    pub fn set_animation_deadline(&mut self, deadline: Option<Duration>) {
        self.animation = deadline;
    }

    /// Absolute deadline in the caller's monotonic clock.
    pub fn schedule_at(&mut self, deadline: Duration, entity: Entity, flags: u32) {
        if flags != 0 {
            self.timers
                .entry(deadline)
                .or_default()
                .push((entity, flags));
        }
    }

    /// Drain ready work before publication. The caller owns sleeping and waking.
    pub fn run(
        &mut self,
        world: &World,
        now: Duration,
        mut process: impl FnMut(Entity, u32, &mut Worklists),
    ) -> Result<Option<Duration>, NonConvergent> {
        while self
            .timers
            .first_key_value()
            .is_some_and(|(&deadline, _)| deadline <= now)
        {
            for (entity, flags) in self.timers.pop_first().unwrap().1 {
                self.invalidate(entity, flags);
            }
        }
        const LIMIT: usize = 32;
        for _ in 0..LIMIT {
            if self.work.pending.is_empty() {
                break;
            }
            for index in 0..self.work.queues.len() {
                // Work added to this pass belongs to the next round.
                for _ in 0..self.work.queues[index].len() {
                    let entity = self.work.pop(index).unwrap();
                    if world.contains(entity) {
                        process(entity, 1 << index, &mut self.work);
                    }
                }
            }
        }
        for (index, queue) in self.work.queues.iter().enumerate() {
            if let Some(&entity) = queue.front() {
                return Err(NonConvergent {
                    entity,
                    pass: 1 << index,
                    rounds: LIMIT,
                });
            }
        }
        self.animation = self.animation.filter(|deadline| *deadline > now);
        // A despawned entity must not keep the host awake.
        while let Some(earliest) = self.timers.first_entry() {
            if earliest
                .get()
                .iter()
                .any(|(entity, _)| world.contains(*entity))
            {
                return Ok(Some(
                    self.animation
                        .map_or(*earliest.key(), |frame| frame.min(*earliest.key())),
                ));
            }
            earliest.remove();
        }
        Ok(self.animation)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn requeue_during_processing_survives_and_stale_slots_are_skipped() {
        let mut world = World::new();
        let stale = world.spawn();
        let mut scheduler = Scheduler::default();
        scheduler.invalidate(stale, 1);
        scheduler.schedule_at(Duration::from_secs(5), stale, 1);
        world.despawn(stale);
        let live = world.spawn();
        scheduler.invalidate(live, 2);
        scheduler.invalidate(live, 2);
        let mut seen = Vec::new();
        scheduler
            .run(&world, Duration::ZERO, |entity, pass, work| {
                assert_eq!(entity, live);
                seen.push(pass);
                if seen.len() == 1 {
                    work.invalidate(entity, 1 | 2);
                }
            })
            .unwrap();
        assert_eq!(seen, [2, 1, 2]);
        assert_eq!(
            scheduler.run(&world, Duration::ZERO, |_, _, _| panic!()),
            Ok(None)
        );
    }

    #[test]
    fn oscillation_reports_the_pending_pass() {
        let mut world = World::new();
        let entity = world.spawn();
        let mut scheduler = Scheduler::default();
        scheduler.invalidate(entity, 1);
        let error = scheduler
            .run(&world, Duration::ZERO, |entity, pass, work| {
                work.invalidate(entity, if pass == 1 { 2 } else { 1 });
            })
            .unwrap_err();
        assert_eq!(
            error,
            NonConvergent {
                entity,
                pass: 1,
                rounds: 32
            }
        );
    }
}
