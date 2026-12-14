use std::collections::{HashMap, HashSet};

use serde::{Deserialize, Serialize};

use crate::address::{is_secure_url, pretty_url};
use crate::storage::{SleepPace, now_unix_secs};

/// Runtime instantiation status for a tab (`Architecture.md`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum TabStatus {
    #[default]
    Lazy,
    Active,
    Sleeping,
}

/// Complete domain record for a browser tab.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TabRecord {
    pub id: u64,
    pub workspace_id: String,
    pub url: String,
    pub title: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub custom_name: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub favicon: Option<String>,
    pub pinned: bool,
    pub is_private: bool,
    pub is_loading: bool,
    pub is_playing_audio: bool,
    pub is_muted: bool,
    pub keep_awake: bool,
    pub is_secure: bool,
    pub blocked_count: u64,
    pub scroll_y: i32,
    pub last_active_secs: u64,
    pub status: TabStatus,
    pub can_go_back: bool,
    pub can_go_forward: bool,
    pub reader_active: bool,
}

/// Snapshot kept on stack for `Ctrl+Shift+T` reopen closed tab.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ClosedTab {
    pub workspace_id: String,
    pub url: String,
    pub title: String,
    pub pinned: bool,
}

/// O(1) indexed tab collection partitioned by workspace.
#[derive(Debug, Default)]
pub struct TabManager {
    pub next_id: u64,
    pub by_id: HashMap<u64, TabRecord>,
    pub order_by_workspace: HashMap<String, Vec<u64>>,
    pub closed_stack: Vec<ClosedTab>,
}

impl TabManager {
    pub fn new() -> Self {
        Self {
            next_id: 1,
            by_id: HashMap::new(),
            order_by_workspace: HashMap::new(),
            closed_stack: Vec::new(),
        }
    }

    pub fn alloc_id(&mut self) -> u64 {
        let id = self.next_id;
        self.next_id = self.next_id.saturating_add(1);
        id
    }

    pub fn create_tab(
        &mut self,
        workspace_id: &str,
        url: &str,
        title: Option<&str>,
        pinned: bool,
        is_private: bool,
        lazy: bool,
    ) -> TabRecord {
        let id = self.alloc_id();
        let display_title = title
            .filter(|t| !t.trim().is_empty())
            .map(|t| t.trim().to_owned())
            .unwrap_or_else(|| {
                if url == "about:blank" || url == "proton://newtab" {
                    String::from("New Tab")
                } else {
                    pretty_url(url)
                }
            });

        let tab = TabRecord {
            id,
            workspace_id: workspace_id.to_owned(),
            url: url.to_owned(),
            title: display_title,
            custom_name: None,
            favicon: None,
            pinned,
            is_private,
            is_loading: false,
            is_playing_audio: false,
            is_muted: false,
            keep_awake: false,
            is_secure: is_secure_url(url),
            blocked_count: 0,
            scroll_y: 0,
            last_active_secs: now_unix_secs(),
            status: if lazy {
                TabStatus::Lazy
            } else {
                TabStatus::Active
            },
            can_go_back: false,
            can_go_forward: false,
            reader_active: false,
        };

        self.by_id.insert(id, tab.clone());
        let list = self
            .order_by_workspace
            .entry(workspace_id.to_owned())
            .or_default();
        if pinned {
            let insert_idx = list
                .iter()
                .position(|tid| self.by_id.get(tid).is_some_and(|t| !t.pinned))
                .unwrap_or(list.len());
            list.insert(insert_idx, id);
        } else {
            list.push(id);
        }
        tab
    }

    pub fn tabs_for_workspace(&self, workspace_id: &str) -> Vec<TabRecord> {
        self.order_by_workspace
            .get(workspace_id)
            .map(|ids| {
                ids.iter()
                    .filter_map(|id| self.by_id.get(id).cloned())
                    .collect()
            })
            .unwrap_or_default()
    }

    pub fn all_tabs(&self) -> Vec<TabRecord> {
        let mut out = Vec::with_capacity(self.by_id.len());
        for ids in self.order_by_workspace.values() {
            for id in ids {
                if let Some(tab) = self.by_id.get(id) {
                    out.push(tab.clone());
                }
            }
        }
        out
    }

    pub fn get(&self, id: u64) -> Option<&TabRecord> {
        self.by_id.get(&id)
    }

    pub fn get_mut(&mut self, id: u64) -> Option<&mut TabRecord> {
        self.by_id.get_mut(&id)
    }

    pub fn touch(&mut self, id: u64) {
        if let Some(tab) = self.by_id.get_mut(&id) {
            tab.last_active_secs = now_unix_secs();
        }
    }

    pub fn set_pinned(&mut self, id: u64, pinned: bool) -> bool {
        let Some(workspace_id) = self.by_id.get(&id).map(|t| t.workspace_id.clone()) else {
            return false;
        };
        if let Some(tab) = self.by_id.get_mut(&id) {
            tab.pinned = pinned;
        }
        if let Some(list) = self.order_by_workspace.get_mut(&workspace_id) {
            list.retain(|&tid| tid != id);
            if pinned {
                let insert_idx = list
                    .iter()
                    .position(|tid| self.by_id.get(tid).is_some_and(|t| !t.pinned))
                    .unwrap_or(list.len());
                list.insert(insert_idx, id);
            } else {
                let first_unpinned = list
                    .iter()
                    .position(|tid| self.by_id.get(tid).is_some_and(|t| !t.pinned))
                    .unwrap_or(list.len());
                list.insert(first_unpinned, id);
            }
        }
        true
    }

    pub fn move_tab(&mut self, id: u64, target_index: usize) -> bool {
        let Some(workspace_id) = self.by_id.get(&id).map(|t| t.workspace_id.clone()) else {
            return false;
        };
        let Some(list) = self.order_by_workspace.get_mut(&workspace_id) else {
            return false;
        };
        let Some(curr) = list.iter().position(|&tid| tid == id) else {
            return false;
        };
        list.remove(curr);
        let idx = target_index.min(list.len());
        list.insert(idx, id);
        true
    }

    /// Closes a tab and returns a suggested replacement tab id in the same workspace.
    pub fn close_tab(&mut self, id: u64) -> (Option<TabRecord>, Option<u64>) {
        let Some(removed) = self.by_id.remove(&id) else {
            return (None, None);
        };
        if !removed.is_private && removed.url != "proton://newtab" && removed.url != "about:blank" {
            self.closed_stack.push(ClosedTab {
                workspace_id: removed.workspace_id.clone(),
                url: removed.url.clone(),
                title: removed.title.clone(),
                pinned: removed.pinned,
            });
            if self.closed_stack.len() > 50 {
                self.closed_stack.remove(0);
            }
        }
        let mut next_active = None;
        if let Some(list) = self.order_by_workspace.get_mut(&removed.workspace_id)
            && let Some(pos) = list.iter().position(|&tid| tid == id)
        {
            list.remove(pos);
            if !list.is_empty() {
                let next_idx = pos.min(list.len() - 1);
                next_active = Some(list[next_idx]);
            }
        }
        (Some(removed), next_active)
    }

    pub fn pop_closed(&mut self) -> Option<ClosedTab> {
        self.closed_stack.pop()
    }

    /// Returns tab IDs eligible for automatic sleeping to reclaim WebView2 renderer memory.
    pub fn sleep_candidates(
        &self,
        visible_tab_ids: &HashSet<u64>,
        active_workspace_id: &str,
        keep_awake_hosts: &[String],
        pace: SleepPace,
        battery_saver: bool,
        now_secs: u64,
    ) -> Vec<u64> {
        let Some(threshold) = pace.threshold_secs(battery_saver) else {
            return Vec::new();
        };

        let mut out = Vec::new();
        for tab in self.by_id.values() {
            if tab.status != TabStatus::Active {
                continue;
            }
            if visible_tab_ids.contains(&tab.id)
                || tab.keep_awake
                || tab.is_playing_audio
                || tab.is_private
            {
                continue;
            }
            // Pinned tabs in the currently viewed workspace stay awake unless in another workspace.
            if tab.pinned && tab.workspace_id == active_workspace_id {
                continue;
            }
            if is_host_kept_awake(&tab.url, keep_awake_hosts) {
                continue;
            }
            if now_secs.saturating_sub(tab.last_active_secs) >= threshold {
                out.push(tab.id);
            }
        }
        out
    }
}

fn is_host_kept_awake(raw_url: &str, hosts: &[String]) -> bool {
    let Ok(parsed) = url::Url::parse(raw_url) else {
        return false;
    };
    let Some(host) = parsed.host_str().and_then(crate::shield::normalize_host) else {
        return false;
    };
    hosts.iter().any(|h| {
        crate::shield::normalize_host(h)
            .is_some_and(|clean| crate::shield::host_matches_domain(&host, &clean))
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pinned_tabs_stay_grouped_and_sleep_candidates_respect_rules() {
        let mut mgr = TabManager::new();
        let t1 = mgr.create_tab("personal", "https://example.com", None, false, false, false);
        let t2 = mgr.create_tab(
            "personal",
            "https://mail.example.com",
            None,
            true,
            false,
            false,
        );
        let order = &mgr.order_by_workspace["personal"];
        assert_eq!(order, &[t2.id, t1.id]);

        if let Some(tab) = mgr.get_mut(t1.id) {
            tab.last_active_secs = 100;
        }
        if let Some(tab) = mgr.get_mut(t2.id) {
            tab.last_active_secs = 100;
        }

        let visible = HashSet::new();
        let to_sleep = mgr.sleep_candidates(
            &visible,
            "personal",
            &[],
            SleepPace::Sooner,
            false,
            100 + 601,
        );
        // Pinned tab in active workspace stays awake; unpinned t1 sleeps.
        assert_eq!(to_sleep, vec![t1.id]);
    }
}
