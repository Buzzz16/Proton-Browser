use serde::{Deserialize, Serialize};

use crate::storage::{FlatBookmark, HistoryEntry};
use crate::tabs::TabRecord;
use crate::workspaces::Workspace;

/// Result kinds returned by Universal Command Palette (`Ctrl+K` Plus).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CommandItemKind {
    Action,
    OpenTab,
    Bookmark,
    History,
    Workspace,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PaletteItem {
    pub id: String,
    pub kind: CommandItemKind,
    pub title: String,
    pub subtitle: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub shortcut: Option<String>,
    pub action: String,
}

struct BuiltinAction {
    id: &'static str,
    title: &'static str,
    subtitle: &'static str,
    shortcut: &'static str,
}

const BUILTIN_ACTIONS: &[BuiltinAction] = &[
    BuiltinAction {
        id: "new_tab",
        title: "New Tab",
        subtitle: "Open a fresh tab",
        shortcut: "Ctrl+T",
    },
    BuiltinAction {
        id: "new_private_tab",
        title: "New Private Tab",
        subtitle: "Open an isolated InPrivate tab",
        shortcut: "Ctrl+Shift+N",
    },
    BuiltinAction {
        id: "toggle_split",
        title: "Split View (Side by Side)",
        subtitle: "Place two tabs side by side",
        shortcut: "Ctrl+Alt+N",
    },
    BuiltinAction {
        id: "toggle_split_vertical",
        title: "Split View (Top & Bottom)",
        subtitle: "Stack two tabs vertically",
        shortcut: "",
    },
    BuiltinAction {
        id: "swap_split",
        title: "Swap Split Panes",
        subtitle: "Exchange left and right panes",
        shortcut: "",
    },
    BuiltinAction {
        id: "separate_split",
        title: "Separate Split Tabs",
        subtitle: "Exit Split View keeping both tabs",
        shortcut: "",
    },
    BuiltinAction {
        id: "toggle_reader",
        title: "Reading Mode",
        subtitle: "Strip page clutter to article view",
        shortcut: "Ctrl+Shift+R",
    },
    BuiltinAction {
        id: "toggle_veil_picker",
        title: "Hide Element on Page",
        subtitle: "Click elements to hide permanently on this site",
        shortcut: "Ctrl+Shift+H",
    },
    BuiltinAction {
        id: "toggle_shield_site",
        title: "Pause / Resume Ad-Blocker on This Site",
        subtitle: "Toggle Proton Shield for current host",
        shortcut: "",
    },
    BuiltinAction {
        id: "copy_clean_link",
        title: "Copy Clean Link",
        subtitle: "Copy URL without tracking parameters",
        shortcut: "Ctrl+Shift+C",
    },
    BuiltinAction {
        id: "toggle_keep_awake",
        title: "Keep Current Tab Awake",
        subtitle: "Prevent automatic tab sleep",
        shortcut: "",
    },
    BuiltinAction {
        id: "sleep_current_tab",
        title: "Put Tab to Sleep",
        subtitle: "Free renderer memory immediately",
        shortcut: "",
    },
    BuiltinAction {
        id: "toggle_sidebar",
        title: "Toggle Sidebar",
        subtitle: "Fold or expand the sidebar",
        shortcut: "Ctrl+S",
    },
    BuiltinAction {
        id: "toggle_layout",
        title: "Switch Sidebar / Top Tabs",
        subtitle: "Move tabs between left column and top bar",
        shortcut: "Ctrl+Shift+S",
    },
    BuiltinAction {
        id: "toggle_always_on_top",
        title: "Always-on-Top Compact Mode",
        subtitle: "Pin floating compact window above other apps",
        shortcut: "Ctrl+Alt+T",
    },
    BuiltinAction {
        id: "cycle_theme",
        title: "Switch Theme (Light / Dark / System)",
        subtitle: "Cycle Proton window appearance",
        shortcut: "",
    },
    BuiltinAction {
        id: "toggle_glass",
        title: "Toggle Liquid Glass Mode (Acrylic)",
        subtitle: "Enable or disable translucent backdrop over running apps",
        shortcut: "",
    },
    BuiltinAction {
        id: "toggle_simple_titles",
        title: "Toggle Simple Tab Titles",
        subtitle: "Show concise site names like YouTube or GitHub on tabs",
        shortcut: "",
    },
    BuiltinAction {
        id: "bookmark_page",
        title: "Bookmark This Page",
        subtitle: "Save current page to bookmarks",
        shortcut: "Ctrl+Shift+B",
    },
    BuiltinAction {
        id: "panel_bookmarks",
        title: "Open Bookmarks",
        subtitle: "Browse and search saved bookmarks",
        shortcut: "",
    },
    BuiltinAction {
        id: "panel_history",
        title: "Open History",
        subtitle: "Search visited pages",
        shortcut: "Ctrl+H",
    },
    BuiltinAction {
        id: "panel_downloads",
        title: "Open Downloads",
        subtitle: "View active and finished downloads",
        shortcut: "Ctrl+J",
    },
    BuiltinAction {
        id: "panel_settings",
        title: "Open Settings",
        subtitle: "Configure Proton appearance, Shield, and sleep",
        shortcut: "Ctrl+,",
    },
];

/// Searches across open tabs, workspaces, built-in actions, bookmarks, and history.
pub fn query_palette(
    query: &str,
    tabs: &[TabRecord],
    workspaces: &[Workspace],
    bookmarks: &[FlatBookmark],
    history: &[HistoryEntry],
    limit: usize,
) -> Vec<PaletteItem> {
    let q = query.trim().to_ascii_lowercase();
    let mut scored: Vec<(i32, PaletteItem)> = Vec::new();

    for tab in tabs {
        let title = tab.custom_name.as_deref().unwrap_or(&tab.title);
        if let Some(score) = fuzzy_score(&q, title, &tab.url) {
            scored.push((
                score + 40,
                PaletteItem {
                    id: format!("tab:{}", tab.id),
                    kind: CommandItemKind::OpenTab,
                    title: title.to_owned(),
                    subtitle: crate::address::pretty_url(&tab.url),
                    shortcut: if tab.pinned {
                        Some(String::from("Pinned"))
                    } else {
                        None
                    },
                    action: format!("activate_tab:{}", tab.id),
                },
            ));
        }
    }

    for act in BUILTIN_ACTIONS {
        if let Some(score) = fuzzy_score(&q, act.title, act.subtitle) {
            scored.push((
                score + 30,
                PaletteItem {
                    id: format!("act:{}", act.id),
                    kind: CommandItemKind::Action,
                    title: act.title.to_owned(),
                    subtitle: act.subtitle.to_owned(),
                    shortcut: (!act.shortcut.is_empty()).then(|| act.shortcut.to_owned()),
                    action: format!("action:{}", act.id),
                },
            ));
        }
    }

    for ws in workspaces {
        if let Some(score) = fuzzy_score(&q, &ws.name, "Workspace") {
            scored.push((
                score + 20,
                PaletteItem {
                    id: format!("ws:{}", ws.id),
                    kind: CommandItemKind::Workspace,
                    title: format!("Switch Workspace: {}", ws.name),
                    subtitle: format!("Profile: {}", ws.profile_folder),
                    shortcut: None,
                    action: format!("switch_workspace:{}", ws.id),
                },
            ));
        }
    }

    for bm in bookmarks {
        if let Some(score) = fuzzy_score(&q, &bm.title, &bm.url) {
            scored.push((
                score + 15,
                PaletteItem {
                    id: format!("bm:{}", bm.id),
                    kind: CommandItemKind::Bookmark,
                    title: bm.title.clone(),
                    subtitle: bm.url.clone(),
                    shortcut: (!bm.folder_path.is_empty()).then(|| bm.folder_path.clone()),
                    action: format!("open_url:{}", bm.url),
                },
            ));
        }
    }

    for h in history.iter().take(250) {
        if let Some(score) = fuzzy_score(&q, &h.title, &h.url) {
            scored.push((
                score,
                PaletteItem {
                    id: format!("hist:{}", h.url),
                    kind: CommandItemKind::History,
                    title: h.title.clone(),
                    subtitle: h.url.clone(),
                    shortcut: None,
                    action: format!("open_url:{}", h.url),
                },
            ));
        }
    }

    scored.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| a.1.title.cmp(&b.1.title)));
    scored
        .into_iter()
        .take(limit)
        .map(|(_, item)| item)
        .collect()
}

/// Computes fuzzy match score (`None` when query does not match either primary or secondary text).
pub fn fuzzy_score(query: &str, primary: &str, secondary: &str) -> Option<i32> {
    if query.is_empty() {
        return Some(10);
    }
    let p = primary.to_ascii_lowercase();
    let s = secondary.to_ascii_lowercase();

    if p == query {
        return Some(200);
    }
    if p.starts_with(query) {
        return Some(150);
    }
    if p.contains(query) {
        return Some(110);
    }
    if s.contains(query) {
        return Some(80);
    }
    subsequence_score(query, &p)
        .map(|v| v + 40)
        .or_else(|| subsequence_score(query, &s))
}

fn subsequence_score(needle: &str, haystack: &str) -> Option<i32> {
    let mut n_chars = needle.chars();
    let mut cur = n_chars.next()?;
    let mut score = 0;
    let mut streak = 0;

    for ch in haystack.chars() {
        if ch == cur {
            streak += 1;
            score += 4 + streak * 2;
            match n_chars.next() {
                Some(next) => cur = next,
                None => return Some(score),
            }
        } else {
            streak = 0;
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn palette_ranks_matching_actions_and_tabs() {
        let items = query_palette("split", &[], &[], &[], &[], 10);
        assert!(!items.is_empty());
        assert!(items.iter().any(|i| i.action == "action:toggle_split"));
    }
}
