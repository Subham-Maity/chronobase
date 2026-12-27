//! Toast notification helper: errors stay 10s, other toasts 4s, a click dismisses one early,
//! and at most 4 are shown at once (the oldest is dropped first).

use std::rc::Rc;
use std::sync::atomic::{AtomicI32, Ordering};
use std::time::Duration;

use slint::{Model, VecModel, Weak};

use crate::ui::{MainWindow, ToastMessage};

static NEXT_TOAST_ID: AtomicI32 = AtomicI32::new(1);

/// How long a toast stays before it auto-dismisses.
const ERROR_DISMISS: Duration = Duration::from_secs(10);
const DEFAULT_DISMISS: Duration = Duration::from_secs(4);

/// The most toasts shown at once; pushing a further one drops the oldest.
const MAX_VISIBLE_TOASTS: usize = 4;

/// Semantic toast severity.
#[derive(Debug, Clone, Copy)]
pub enum ToastKind {
    Success,
    Error,
    Info,
}

impl ToastKind {
    fn as_str(self) -> &'static str {
        match self {
            Self::Success => "success",
            Self::Error => "error",
            Self::Info => "info",
        }
    }
}

/// Removes the toast with the given id, if it is still showing.
fn remove_toast(win: &MainWindow, id: i32) {
    let model = win.get_toasts();
    if let Some(vm) = model.as_any().downcast_ref::<VecModel<ToastMessage>>() {
        for i in 0..vm.row_count() {
            if let Some(row) = vm.row_data(i)
                && row.id == id
            {
                vm.remove(i);
                break;
            }
        }
    }
}

/// Dismisses the toast with the given id immediately, for example on a click.
pub fn dismiss_toast(weak: &Weak<MainWindow>, id: i32) {
    if let Some(win) = weak.upgrade() {
        remove_toast(&win, id);
    }
}

/// Pushes a toast notification on the Slint UI thread and schedules its auto-dismiss: errors
/// stay 10s, everything else 4s. At most `MAX_VISIBLE_TOASTS` show at once; a further toast
/// drops the oldest.
pub fn show_toast(weak: &Weak<MainWindow>, message: String, kind: ToastKind) {
    let weak_clone = weak.clone();
    // Intentionally ignore: UI may have already closed.
    let _ = slint::invoke_from_event_loop(move || {
        let Some(win) = weak_clone.upgrade() else {
            return;
        };
        let id = NEXT_TOAST_ID.fetch_add(1, Ordering::Relaxed);
        let model = win.get_toasts();
        let vec_model = if let Some(vm) = model.as_any().downcast_ref::<VecModel<ToastMessage>>() {
            vm.push(ToastMessage {
                id,
                text: message.into(),
                kind: kind.as_str().into(),
            });
            while vm.row_count() > MAX_VISIBLE_TOASTS {
                vm.remove(0);
            }
            None
        } else {
            let vm = Rc::new(VecModel::from(vec![ToastMessage {
                id,
                text: message.into(),
                kind: kind.as_str().into(),
            }]));
            Some(vm)
        };
        if let Some(vm) = vec_model {
            win.set_toasts(vm.into());
        }

        let weak_rm = weak_clone.clone();
        let dismiss_after = match kind {
            ToastKind::Error => ERROR_DISMISS,
            ToastKind::Success | ToastKind::Info => DEFAULT_DISMISS,
        };
        slint::Timer::single_shot(dismiss_after, move || {
            let Some(win) = weak_rm.upgrade() else {
                return;
            };
            remove_toast(&win, id);
        });
    });
}
