//! In-process hub tracking every long-running, user-visible operation.

use std::collections::{HashMap, VecDeque};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{Duration, Instant};

use tokio::sync::broadcast;

use crate::ops::model::{OpKind, OpSnapshot, OpState};
use crate::store::local_timestamp;

/// How many finished operations are kept for the activity panel.
const RECENT_CAP: usize = 50;
/// `progress` is throttled to at most 4 events per second.
const PROGRESS_MIN_INTERVAL: Duration = Duration::from_millis(250);
/// Broadcast channel capacity; a lagging subscriber drops the oldest events.
const CHANNEL_CAPACITY: usize = 256;

struct RunningOp {
    key: String,
    kind: OpKind,
    label: String,
    stage: String,
    percent: Option<u8>,
    started_at_instant: Instant,
    started_at_label: String,
    last_progress_at: Option<Instant>,
}

struct HubInner {
    running: HashMap<u64, RunningOp>,
    recent: VecDeque<OpSnapshot>,
}

/// Broadcasts and remembers the state of every tracked operation, for the UI's busy map.
pub struct OperationHub {
    inner: Mutex<HubInner>,
    next_id: AtomicU64,
    tx: broadcast::Sender<OpSnapshot>,
}

/// A live handle to one running operation; update it with [`OpHandle::stage`] or
/// [`OpHandle::progress`], end it with [`OpHandle::succeed`] or [`OpHandle::fail`].
/// Dropping it unfinished marks the operation Failed.
pub struct OpHandle {
    hub: Arc<OperationHub>,
    id: u64,
    finished: bool,
}

/// A cheap, cloneable reference for updating an operation's stage or progress from a
/// concurrent task (such as a size-polling ticker), without the finish-on-drop semantics
/// of [`OpHandle`].
#[derive(Clone)]
pub struct OpStageHandle {
    hub: Arc<OperationHub>,
    id: u64,
}

impl OperationHub {
    /// Creates an empty hub with its own broadcast channel.
    pub fn new() -> Arc<Self> {
        let (tx, _rx) = broadcast::channel(CHANNEL_CAPACITY);
        Arc::new(Self {
            inner: Mutex::new(HubInner {
                running: HashMap::new(),
                recent: VecDeque::new(),
            }),
            next_id: AtomicU64::new(1),
            tx,
        })
    }

    /// Starts tracking a new operation under `key` and returns a handle to update it.
    pub fn begin(self: &Arc<Self>, key: &str, kind: OpKind, label: &str) -> OpHandle {
        let id = self.next_id.fetch_add(1, Ordering::Relaxed);
        let op = RunningOp {
            key: key.to_string(),
            kind,
            label: label.to_string(),
            stage: String::new(),
            percent: None,
            started_at_instant: Instant::now(),
            started_at_label: local_timestamp(),
            last_progress_at: None,
        };
        self.lock_inner().running.insert(id, op);
        self.emit(id);
        OpHandle {
            hub: Arc::clone(self),
            id,
            finished: false,
        }
    }

    /// Current state: running operations first (oldest first), then the most recent
    /// finished ones (newest first).
    pub fn snapshot(&self) -> Vec<OpSnapshot> {
        let inner = self.lock_inner();
        let mut running: Vec<OpSnapshot> = inner
            .running
            .iter()
            .map(|(id, op)| to_snapshot(*id, op, OpState::Running, None))
            .collect();
        running.sort_by_key(|s| s.id);
        running.extend(inner.recent.iter().cloned());
        running
    }

    /// Subscribes to live updates; a lagging receiver silently drops the oldest events.
    pub fn subscribe(&self) -> broadcast::Receiver<OpSnapshot> {
        self.tx.subscribe()
    }

    fn lock_inner(&self) -> MutexGuard<'_, HubInner> {
        match self.inner.lock() {
            Ok(guard) => guard,
            Err(poisoned) => poisoned.into_inner(),
        }
    }

    fn emit(&self, id: u64) {
        let snap = {
            let inner = self.lock_inner();
            inner
                .running
                .get(&id)
                .map(|op| to_snapshot(id, op, OpState::Running, None))
        };
        if let Some(snap) = snap {
            let _ = self.tx.send(snap);
        }
    }

    fn set_stage(&self, id: u64, stage: &str) {
        {
            let mut inner = self.lock_inner();
            let Some(op) = inner.running.get_mut(&id) else {
                return;
            };
            op.stage = stage.to_string();
        }
        self.emit(id);
    }

    fn set_progress(&self, id: u64, done: u64, total: u64) {
        if total == 0 {
            return;
        }
        let should_emit = {
            let mut inner = self.lock_inner();
            let Some(op) = inner.running.get_mut(&id) else {
                return;
            };
            let now = Instant::now();
            if op
                .last_progress_at
                .is_some_and(|last| now.duration_since(last) < PROGRESS_MIN_INTERVAL)
            {
                false
            } else {
                op.percent = Some(((done.min(total) * 100) / total) as u8);
                op.last_progress_at = Some(now);
                true
            }
        };
        if should_emit {
            self.emit(id);
        }
    }

    fn finish(&self, id: u64, state: OpState, error: Option<String>) {
        let snap = {
            let mut inner = self.lock_inner();
            let Some(op) = inner.running.remove(&id) else {
                return;
            };
            let snap = to_snapshot(id, &op, state, error);
            inner.recent.push_front(snap.clone());
            while inner.recent.len() > RECENT_CAP {
                inner.recent.pop_back();
            }
            snap
        };
        let _ = self.tx.send(snap);
    }
}

fn to_snapshot(id: u64, op: &RunningOp, state: OpState, error: Option<String>) -> OpSnapshot {
    OpSnapshot {
        id,
        key: op.key.clone(),
        kind: op.kind,
        label: op.label.clone(),
        stage: op.stage.clone(),
        percent: op.percent,
        state,
        error,
        started_at: op.started_at_label.clone(),
        elapsed_ms: op.started_at_instant.elapsed().as_millis() as u64,
    }
}

impl OpHandle {
    /// Updates the human-readable stage text (e.g. `"Dumping · 148 MB"`).
    pub fn stage(&self, s: &str) {
        self.hub.set_stage(self.id, s);
    }

    /// Updates progress as a percentage of `total`, throttled to at most 4 events/second.
    pub fn progress(&self, done: u64, total: u64) {
        self.hub.set_progress(self.id, done, total);
    }

    /// Returns a cheap, cloneable handle for updating stage/progress from a concurrent
    /// task (e.g. a `.part` file size ticker) without taking over this handle's
    /// finish-on-drop responsibility.
    pub fn stage_handle(&self) -> OpStageHandle {
        OpStageHandle {
            hub: Arc::clone(&self.hub),
            id: self.id,
        }
    }

    /// Marks the operation Succeeded and stops tracking it as running.
    pub fn succeed(mut self) {
        self.finished = true;
        self.hub.finish(self.id, OpState::Succeeded, None);
    }

    /// Marks the operation Failed with `err` and stops tracking it as running.
    pub fn fail(mut self, err: &str) {
        self.finished = true;
        self.hub
            .finish(self.id, OpState::Failed, Some(err.to_string()));
    }
}

impl Drop for OpHandle {
    fn drop(&mut self) {
        if !self.finished {
            self.hub.finish(
                self.id,
                OpState::Failed,
                Some("Stopped before it finished".to_string()),
            );
        }
    }
}

impl OpStageHandle {
    /// Updates the human-readable stage text (e.g. `"Dumping · 148 MB"`).
    pub fn stage(&self, s: &str) {
        self.hub.set_stage(self.id, s);
    }

    /// Updates progress as a percentage of `total`, throttled to at most 4 events/second.
    pub fn progress(&self, done: u64, total: u64) {
        self.hub.set_progress(self.id, done, total);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dropping_an_unfinished_handle_marks_it_failed() {
        let hub = OperationHub::new();
        {
            let _handle = hub.begin("backup:direct:1", OpKind::Backup, "Prod");
        }
        let recent = hub.snapshot();
        assert_eq!(recent.len(), 1);
        assert_eq!(recent[0].state, OpState::Failed);
        assert_eq!(
            recent[0].error.as_deref(),
            Some("Stopped before it finished")
        );
    }

    #[test]
    fn succeed_removes_it_from_running_and_into_recent() {
        let hub = OperationHub::new();
        let handle = hub.begin("backup:direct:1", OpKind::Backup, "Prod");
        handle.succeed();
        let snap = hub.snapshot();
        assert_eq!(snap.len(), 1);
        assert_eq!(snap[0].state, OpState::Succeeded);
    }

    #[test]
    fn progress_is_throttled_to_one_update_per_burst() {
        let hub = OperationHub::new();
        let handle = hub.begin("scrub", OpKind::Scrub, "Scrub");
        let mut rx = hub.subscribe();
        // Drain the "begin" event.
        let _ = rx.try_recv();

        for done in 1..=50u64 {
            handle.progress(done, 50);
        }

        let mut received = 0;
        while rx.try_recv().is_ok() {
            received += 1;
        }
        assert!(
            received <= 1,
            "expected at most 1 throttled progress event in a tight burst, got {received}"
        );
        handle.succeed();
    }

    #[test]
    fn stage_order_is_reported_in_sequence() {
        let hub = OperationHub::new();
        let handle = hub.begin("backup:direct:1", OpKind::Backup, "Prod");
        let mut rx = hub.subscribe();
        let _ = rx.try_recv(); // begin

        handle.stage("Checking disk space");
        handle.stage("Dumping");
        handle.stage("Checking the dump");
        handle.stage("Saving");
        handle.succeed();

        let mut stages = Vec::new();
        while let Ok(snap) = rx.try_recv() {
            if snap.state == OpState::Running && !snap.stage.is_empty() {
                stages.push(snap.stage);
            }
        }
        assert_eq!(
            stages,
            vec![
                "Checking disk space",
                "Dumping",
                "Checking the dump",
                "Saving"
            ]
        );
    }
}
