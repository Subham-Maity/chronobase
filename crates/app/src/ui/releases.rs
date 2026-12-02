//! Releases & in-app auto-updater view-model mapping.

use std::rc::Rc;

use slint::{VecModel, Weak};

use chronobase_core::updater::UpdateCheckResult;

use crate::ui::{MainWindow, ReleaseRow, fmt_size};

/// Pushes GitHub release check results and bottom update popup state to the UI thread.
pub fn push_releases(weak: &Weak<MainWindow>, res: UpdateCheckResult, show_bottom_popup: bool) {
    let weak = weak.clone();
    let _ = slint::invoke_from_event_loop(move || {
        let Some(win) = weak.upgrade() else {
            return;
        };
        win.set_current_version(res.current_version.into());
        win.set_rel_status_note(res.status_note.into());
        win.set_rel_update_available(res.update_available);
        win.set_rel_latest_tag(res.latest_tag.unwrap_or_default().into());
        win.set_rel_check_busy(false);

        if show_bottom_popup && res.update_available {
            win.set_update_popup_open(true);
        } else if !res.update_available {
            win.set_update_popup_open(false);
        }

        let rows: Vec<ReleaseRow> = res
            .releases
            .into_iter()
            .map(|r| {
                let (has_package, asset_name, asset_size) = match r.matched_asset {
                    Some(a) => (true, a.name, fmt_size(a.size)),
                    None => (false, String::new(), String::new()),
                };
                let compact_notes = r
                    .body
                    .lines()
                    .map(str::trim)
                    .filter(|l| !l.is_empty())
                    .take(3)
                    .collect::<Vec<_>>()
                    .join(" · ");
                ReleaseRow {
                    tag_name: r.tag_name.into(),
                    version: r.version.into(),
                    title: r.name.into(),
                    published_at: r.published_at.into(),
                    notes: compact_notes.into(),
                    asset_name: asset_name.into(),
                    asset_size: asset_size.into(),
                    is_newer: r.is_newer,
                    is_current: r.is_current,
                    has_package,
                }
            })
            .collect();
        win.set_release_rows(Rc::new(VecModel::from(rows)).into());
    });
}
