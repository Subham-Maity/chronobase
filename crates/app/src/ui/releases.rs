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
                let compact_notes = format_release_notes(&r.body);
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

fn format_release_notes(raw: &str) -> String {
    let mut items = Vec::new();
    for line in raw.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() || trimmed == "---" {
            continue;
        }
        // Skip markdown headings and repeated boilerplate intro lines.
        if trimmed.starts_with('#') {
            continue;
        }
        let plain = strip_markdown_inline(trimmed);
        let lower = plain.to_ascii_lowercase();
        if lower.starts_with("chronobase is the native rust rewrite")
            || lower == "added"
            || lower == "changed"
            || lower == "fixed"
            || lower.starts_with("security & reliability fixes")
        {
            continue;
        }
        let body = plain
            .strip_prefix("- ")
            .or_else(|| plain.strip_prefix("* "))
            .unwrap_or(&plain)
            .trim();
        if !body.is_empty() {
            items.push(format!("• {body}"));
            if items.len() >= 4 {
                break;
            }
        }
    }
    items.join("\n")
}

fn strip_markdown_inline(input: &str) -> String {
    // Convert [label](url) -> label, and remove ** and ` markers.
    let mut out = String::with_capacity(input.len());
    let chars: Vec<char> = input.chars().collect();
    let mut i = 0;
    while i < chars.len() {
        if chars[i] == '['
            && let Some(close_bracket) = chars[i + 1..].iter().position(|&c| c == ']')
        {
            let label_end = i + 1 + close_bracket;
            if chars.get(label_end + 1) == Some(&'(')
                && let Some(close_paren) = chars[label_end + 2..].iter().position(|&c| c == ')')
            {
                for &ch in &chars[i + 1..label_end] {
                    out.push(ch);
                }
                i = label_end + 2 + close_paren + 1;
                continue;
            }
        }
        if chars[i] == '*' && chars.get(i + 1) == Some(&'*') {
            i += 2;
            continue;
        }
        if chars[i] == '`' {
            i += 1;
            continue;
        }
        out.push(chars[i]);
        i += 1;
    }
    out
}
