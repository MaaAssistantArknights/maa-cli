//! The shared state of a run: the device thread writes it, any number of clients read it.

use std::sync::{
    Mutex, MutexGuard, PoisonError,
    atomic::{AtomicBool, Ordering},
    mpsc::{Receiver, SyncSender, sync_channel},
};

use crate::{Event, RunStatus, RunTracker, TaskPosition, TaskState};

/// Events that a subscriber may lag behind before it is dropped.
const SUBSCRIBER_BUFFER: usize = 4096;

pub(crate) struct Run {
    cancelled: AtomicBool,
    inner: Mutex<Inner>,
}

struct Inner {
    tracker: RunTracker,
    subscribers: Vec<SyncSender<Event>>,
}

impl Run {
    pub fn new(tracker: RunTracker) -> Self {
        Self {
            cancelled: AtomicBool::new(false),
            inner: Mutex::new(Inner {
                tracker,
                subscribers: Vec::new(),
            }),
        }
    }

    /// Ask the run to stop. It ends some time later.
    pub fn cancel(&self) {
        self.cancelled.store(true, Ordering::Relaxed);
    }

    pub fn cancelled(&self) -> &AtomicBool {
        &self.cancelled
    }

    pub fn status(&self) -> RunStatus {
        self.lock().tracker.status().clone()
    }

    pub fn is_finished(&self) -> bool {
        self.lock().tracker.status().state.is_finished()
    }

    pub fn task_state(&self, position: TaskPosition) -> Option<TaskState> {
        self.lock().tracker.task_state(position)
    }

    pub fn round_ended(&self) -> bool {
        self.lock().tracker.round_ended()
    }

    /// Change the state and send the resulting events to all subscribers.
    ///
    /// A subscriber that does not keep up is dropped, so it cannot slow down the tasks.
    pub fn update<E: IntoIterator<Item = Event>>(&self, change: impl FnOnce(&mut RunTracker) -> E) {
        let mut inner = self.lock();
        for event in change(&mut inner.tracker) {
            inner
                .subscribers
                .retain(|subscriber| subscriber.try_send(event.clone()).is_ok());
        }
    }

    /// Settle all tasks. No event follows, so the subscriptions end.
    pub fn finish(&self) {
        let cancelled = self.cancelled.load(Ordering::Relaxed);
        self.update(|tracker| tracker.finish(cancelled));
        self.lock().subscribers.clear();
    }

    /// Get the current status and all events after it.
    ///
    /// The channel is closed when the run has finished, or when the subscriber was too slow. The
    /// last status it knows tells which one it was.
    pub fn subscribe(&self) -> (RunStatus, Receiver<Event>) {
        let (sender, receiver) = sync_channel(SUBSCRIBER_BUFFER);
        let mut inner = self.lock();
        let status = inner.tracker.status().clone();
        if !status.state.is_finished() {
            inner.subscribers.push(sender);
        }
        (status, receiver)
    }

    fn lock(&self) -> MutexGuard<'_, Inner> {
        // The tracker is only changed by its own methods, which leave it in a valid state.
        self.inner.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

#[cfg(test)]
#[cfg_attr(coverage_nightly, coverage(off))]
mod tests {
    use super::*;
    use crate::{EventBody, Outcome, RunState};

    #[test]
    fn subscriber_continues_from_the_status() {
        let run = Run::new(RunTracker::single_task());
        run.update(|tracker| [tracker.set_state(RunState::Preparing)]);

        let (status, events) = run.subscribe();
        assert_eq!((status.seq, status.state), (1, RunState::Preparing));
        run.update(|tracker| [tracker.set_state(RunState::Running)]);
        run.finish();

        let events: Vec<_> = events.iter().collect();
        assert_eq!(events[0].seq, 2);
        assert_eq!(
            events.last().unwrap().body,
            EventBody::Run(RunState::Finished(Outcome::Failed))
        );
        assert!(run.is_finished());

        let (status, events) = run.subscribe();
        assert!(status.state.is_finished());
        assert!(events.recv().is_err());
    }

    #[test]
    fn slow_subscriber_is_dropped() {
        let run = Run::new(RunTracker::single_task());
        let (_, slow) = run.subscribe();
        for _ in 0..=SUBSCRIBER_BUFFER {
            run.update(|tracker| [tracker.set_state(RunState::Running)]);
        }
        assert_eq!(slow.iter().count(), SUBSCRIBER_BUFFER);
        assert!(!run.is_finished());
    }
}
