use std::collections::HashMap;

use serde::{Deserialize, Serialize};

use crate::error::Result;
use crate::storage::{DataPaths, read_json_with_backup, write_json_atomic};
use crate::tabs::{TabManager, TabRecord, TabStatus};
use crate::workspaces::{SplitLayout, WorkspaceStore};

/// Persisted snapshot of non-private tabs and split states (`session.json`).
#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct SessionSnapshot {
    pub tabs: Vec<TabSnapshot>,
    #[serde(default)]
    pub active_by_workspace: HashMap<String, usize>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TabSnapshot {
    pub workspace_id: String,
    pub url: String,
    pub title: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub custom_name: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub favicon: Option<String>,
    pub pinned: bool,
    pub keep_awake: bool,
    pub is_muted: bool,
    pub scroll_y: i32,
}

/// Captures non-private tabs and workspace ordering into serializable snapshot.
pub fn capture_session(tabs: &TabManager, workspaces: &WorkspaceStore) -> SessionSnapshot {
    let mut snapshot = SessionSnapshot::default();
    let mut id_to_snapshot_idx: HashMap<u64, usize> = HashMap::new();

    for ws in &workspaces.list {
        let ws_tabs = tabs.tabs_for_workspace(&ws.id);
        for tab in ws_tabs {
            if tab.is_private {
                continue;
            }
            let idx = snapshot.tabs.len();
            id_to_snapshot_idx.insert(tab.id, idx);
            snapshot.tabs.push(TabSnapshot {
                workspace_id: tab.workspace_id,
                url: tab.url,
                title: tab.title,
                custom_name: tab.custom_name,
                favicon: tab.favicon,
                pinned: tab.pinned,
                keep_awake: tab.keep_awake,
                is_muted: tab.is_muted,
                scroll_y: tab.scroll_y,
            });
        }
        if let Some(active_id) = ws.active_tab_id
            && let Some(&idx) = id_to_snapshot_idx.get(&active_id)
        {
            snapshot.active_by_workspace.insert(ws.id.clone(), idx);
        }
    }
    snapshot
}

/// Restores tabs lazily from `session.json` (plus `.bak` fallback) into `TabManager`.
pub fn restore_into(paths: &DataPaths, tabs: &mut TabManager, workspaces: &mut WorkspaceStore) {
    if let Some(ws_store) = read_json_with_backup::<WorkspaceStore>(&paths.workspaces_file())
        && !ws_store.list.is_empty()
    {
        *workspaces = ws_store;
    }

    let snapshot = read_json_with_backup::<SessionSnapshot>(&paths.session_file());
    let mut snapshot_idx_to_id: HashMap<usize, u64> = HashMap::new();

    if let Some(snap) = snapshot {
        for (idx, entry) in snap.tabs.into_iter().enumerate() {
            let ws_exists = workspaces.get(&entry.workspace_id).is_some();
            let ws_id = if ws_exists {
                entry.workspace_id
            } else {
                workspaces.list[0].id.clone()
            };
            let mut rec: TabRecord = tabs.create_tab(
                &ws_id,
                &entry.url,
                Some(&entry.title),
                entry.pinned,
                false,
                true,
            );
            rec.custom_name = entry.custom_name;
            rec.favicon = entry.favicon;
            rec.keep_awake = entry.keep_awake;
            rec.is_muted = entry.is_muted;
            rec.scroll_y = entry.scroll_y;
            rec.status = TabStatus::Lazy;
            let tab_id = rec.id;
            tabs.by_id.insert(tab_id, rec);
            snapshot_idx_to_id.insert(idx, tab_id);
        }

        for (ws_id, snap_idx) in snap.active_by_workspace {
            if let (Some(ws), Some(&tab_id)) = (
                workspaces.get_mut(&ws_id),
                snapshot_idx_to_id.get(&snap_idx),
            ) {
                ws.active_tab_id = Some(tab_id);
            }
        }
    }

    // Ensure every workspace has at least one tab and valid split references.
    for ws in &mut workspaces.list {
        let ws_tabs = tabs.tabs_for_workspace(&ws.id);
        if ws_tabs.is_empty() {
            let first = tabs.create_tab(
                &ws.id,
                "proton://newtab",
                Some("New Tab"),
                false,
                false,
                true,
            );
            ws.active_tab_id = Some(first.id);
        } else if ws.active_tab_id.is_none_or(|id| tabs.get(id).is_none()) {
            ws.active_tab_id = Some(ws_tabs[0].id);
        }
        if let Some(SplitLayout {
            primary_tab,
            secondary_tab,
            ..
        }) = ws.split
            && (tabs.get(primary_tab).is_none() || tabs.get(secondary_tab).is_none())
        {
            ws.split = None;
        }
    }
}

pub fn save_session(
    paths: &DataPaths,
    tabs: &TabManager,
    workspaces: &WorkspaceStore,
) -> Result<()> {
    let snap = capture_session(tabs, workspaces);
    write_json_atomic(&paths.session_file(), &snap)?;
    write_json_atomic(&paths.workspaces_file(), workspaces)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn restore_skips_private_tabs_and_keeps_restored_tabs_lazy() {
        let tmp = std::env::temp_dir().join(format!(
            "proton-test-session-{}",
            crate::storage::now_unix_secs()
        ));
        let paths = DataPaths::resolve(Some(&tmp), true).expect("paths");

        let mut tabs = TabManager::new();
        let mut ws = WorkspaceStore::default();
        let t1 = tabs.create_tab(
            "personal",
            "https://example.com",
            Some("Example"),
            true,
            false,
            false,
        );
        let _priv = tabs.create_tab(
            "personal",
            "https://secret.test",
            Some("Secret"),
            false,
            true,
            false,
        );
        ws.active_mut().active_tab_id = Some(t1.id);

        save_session(&paths, &tabs, &ws).expect("save session");

        let mut tabs2 = TabManager::new();
        let mut ws2 = WorkspaceStore::default();
        restore_into(&paths, &mut tabs2, &mut ws2);
        let restored = tabs2.tabs_for_workspace("personal");
        assert_eq!(restored.len(), 1);
        assert_eq!(restored[0].url, "https://example.com");
        assert_eq!(restored[0].status, TabStatus::Lazy);

        let _ = std::fs::remove_dir_all(&tmp);
    }
}
