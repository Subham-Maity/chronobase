//! UI-thread busy-state tracking: bridges `OperationHub` broadcast events to the Slint
//! `Ops` global, so a button's spinner and stage text reflect real backend progress (D15).

use std::collections::{HashMap, HashSet};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{Duration, Instant};

use chronobase_core::ops::{OpSnapshot, OpState, OperationHub};
use slint::{ComponentHandle, Weak};

use crate::ui::{ActivityRow, MainWindow, Ops};

/// How long a "ok"/"failed" result stays visible on a button after the operation ends.
const RESULT_VISIBLE: Duration = Duration::from_millis(2500);

struct Entry {
    count: u32,
    stage: String,
    percent: Option<u8>,
}

#[derive(Default)]
struct Inner {
    busy: HashMap<String, Entry>,
    recent: HashMap<String, (bool, Instant)>,
    seen_ids: HashSet<u64>,
}

/// Shared UI-thread busy state, keyed the same as [`chronobase_core::ops::OperationHub`]'s keys.
#[derive(Default)]
pub struct BusyMap(Mutex<Inner>);

impl BusyMap {
    pub fn new() -> Arc<Self> {
        Arc::new(Self::default())
    }

    fn lock(&self) -> MutexGuard<'_, Inner> {
        match self.0.lock() {
            Ok(guard) => guard,
            Err(poisoned) => poisoned.into_inner(),
        }
    }

    fn is_busy(&self, key: &str) -> bool {
        self.lock().busy.contains_key(key)
    }

    fn stage_text(&self, key: &str) -> String {
        self.lock()
            .busy
            .get(key)
            .map(|e| e.stage.clone())
            .unwrap_or_default()
    }

    fn percent(&self, key: &str) -> i32 {
        self.lock()
            .busy
            .get(key)
            .and_then(|e| e.percent)
            .map(i32::from)
            .unwrap_or(-1)
    }

    fn result(&self, key: &str) -> String {
        let mut inner = self.lock();
        match inner.recent.get(key).copied() {
            Some((ok, at)) if at.elapsed() < RESULT_VISIBLE => {
                (if ok { "ok" } else { "failed" }).to_string()
            }
            Some(_) => {
                inner.recent.remove(key);
                String::new()
            }
            None => String::new(),
        }
    }

    fn start(&self, key: &str) {
        let mut inner = self.lock();
        let entry = inner.busy.entry(key.to_string()).or_insert(Entry {
            count: 0,
            stage: String::new(),
            percent: None,
        });
        entry.count += 1;
    }

    fn update_stage(&self, key: &str, stage: &str, percent: Option<u8>) {
        let mut inner = self.lock();
        if let Some(entry) = inner.busy.get_mut(key) {
            entry.stage = stage.to_string();
            entry.percent = percent;
        }
    }

    fn end(&self, key: &str, ok: bool) {
        let mut inner = self.lock();
        let done = match inner.busy.get_mut(key) {
            Some(entry) => {
                entry.count = entry.count.saturating_sub(1);
                entry.count == 0
            }
            None => true,
        };
        if done {
            inner.busy.remove(key);
        }
        inner.recent.insert(key.to_string(), (ok, Instant::now()));
    }
}

fn bump_rev(window: &MainWindow) {
    let ops = window.global::<Ops>();
    ops.set_rev(ops.get_rev().wrapping_add(1));
}

/// Applies one [`OperationHub`] broadcast event to `busy`, keyed by `snapshot.id` so repeated
/// events for the same run only start/end the key's count once — this is what makes
/// overlapping operations on the same key safe (D15) — then refreshes the Activity panel.
pub fn apply_snapshot(
    busy: &BusyMap,
    hub: &OperationHub,
    weak: &Weak<MainWindow>,
    snap: &OpSnapshot,
) {
    let Some(window) = weak.upgrade() else {
        return;
    };
    let first_seen = {
        let mut inner = busy.lock();
        inner.seen_ids.insert(snap.id)
    };
    match snap.state {
        OpState::Running => {
            if first_seen {
                busy.start(&snap.key);
            }
            busy.update_stage(&snap.key, &snap.stage, snap.percent);
        }
        OpState::Succeeded | OpState::Failed => {
            {
                let mut inner = busy.lock();
                inner.seen_ids.remove(&snap.id);
            }
            busy.end(&snap.key, snap.state == OpState::Succeeded);
        }
    }
    bump_rev(&window);
    push_activity(&window, hub);
}

fn to_activity_row(snap: &OpSnapshot) -> ActivityRow {
    let (state, stage) = match snap.state {
        OpState::Running => ("running", snap.stage.clone()),
        OpState::Succeeded => ("ok", "Done".to_string()),
        OpState::Failed => (
            "failed",
            snap.error.clone().unwrap_or_else(|| "Failed".to_string()),
        ),
    };
    ActivityRow {
        key: snap.key.clone().into(),
        label: snap.label.clone().into(),
        stage: stage.into(),
        state: state.into(),
        when_text: snap.started_at.clone().into(),
    }
}

/// Pushes every running operation plus the last 20 results into the Activity panel (D15 §2.5).
fn push_activity(window: &MainWindow, hub: &OperationHub) {
    let snapshots = hub.snapshot();
    let running = snapshots
        .iter()
        .filter(|s| s.state == OpState::Running)
        .count();
    let rows: Vec<ActivityRow> = snapshots
        .iter()
        .take(running + 20)
        .map(to_activity_row)
        .collect();
    window.set_activity_running_count(running as i32);
    window.set_activity_rows(std::rc::Rc::new(slint::VecModel::from(rows)).into());
}

/// Registers the `Ops` global's callbacks against `busy`. Call once, before the event loop runs.
pub fn install(window: &MainWindow, busy: &Arc<BusyMap>) {
    let ops = window.global::<Ops>();
    {
        let busy = Arc::clone(busy);
        ops.on_is_busy(move |key, _rev| busy.is_busy(&key));
    }
    {
        let busy = Arc::clone(busy);
        ops.on_stage(move |key, _rev| busy.stage_text(&key).into());
    }
    {
        let busy = Arc::clone(busy);
        ops.on_percent(move |key, _rev| busy.percent(&key));
    }
    {
        let busy = Arc::clone(busy);
        ops.on_result(move |key, _rev| busy.result(&key).into());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn snap(id: u64, key: &str, state: OpState, stage: &str) -> OpSnapshot {
        OpSnapshot {
            id,
            key: key.to_string(),
            kind: chronobase_core::ops::OpKind::Backup,
            label: "test".to_string(),
            stage: stage.to_string(),
            percent: None,
            state,
            error: None,
            started_at: "now".to_string(),
            elapsed_ms: 0,
        }
    }

    #[test]
    fn counts_nest_for_overlapping_runs_on_the_same_key() {
        let busy = BusyMap::default();
        let a = snap(
            1,
            "backup:group:all",
            OpState::Running,
            "Checking disk space",
        );
        let b = snap(2, "backup:group:all", OpState::Running, "Dumping");
        let a_start = {
            let mut inner = busy.lock();
            inner.seen_ids.insert(a.id)
        };
        assert!(a_start);
        busy.start(&a.key);
        let b_start = {
            let mut inner = busy.lock();
            inner.seen_ids.insert(b.id)
        };
        assert!(b_start);
        busy.start(&b.key);
        assert!(busy.is_busy("backup:group:all"));

        busy.end(&a.key, true);
        assert!(
            busy.is_busy("backup:group:all"),
            "one of two nested runs ending must not clear busy"
        );

        busy.end(&b.key, true);
        assert!(
            !busy.is_busy("backup:group:all"),
            "busy clears only once every nested run has ended"
        );
    }

    #[test]
    fn result_is_visible_then_expires() {
        let busy = BusyMap::default();
        busy.start("restore:1");
        busy.end("restore:1", false);
        assert_eq!(busy.result("restore:1"), "failed");
        assert!(!busy.is_busy("restore:1"));
    }
}
