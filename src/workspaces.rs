use serde::{Deserialize, Serialize};

/// Workspace / Space with isolated WebView2 profile folder and subtle visual tint.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Workspace {
    pub id: String,
    pub name: String,
    pub color: WorkspaceColor,
    pub icon: String,
    /// Folder name under `<DataDir>/webview2/` so cookies and logins stay isolated per workspace.
    pub profile_folder: String,
    pub active_tab_id: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub split: Option<SplitLayout>,
}

/// Color tint choices matching Search `Spaces.swift`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum WorkspaceColor {
    #[default]
    None,
    Blue,
    Green,
    Orange,
    Red,
    Violet,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum SplitOrientation {
    #[default]
    Horizontal,
    Vertical,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SplitLayout {
    pub primary_tab: u64,
    pub secondary_tab: u64,
    pub orientation: SplitOrientation,
    /// Primary pane ratio clamped to [0.20, 0.80].
    pub ratio: f64,
    pub focused_tab: u64,
}

impl SplitLayout {
    pub fn new(primary_tab: u64, secondary_tab: u64, orientation: SplitOrientation) -> Self {
        Self {
            primary_tab,
            secondary_tab,
            orientation,
            ratio: 0.5,
            focused_tab: secondary_tab,
        }
    }

    pub fn contains(&self, tab_id: u64) -> bool {
        self.primary_tab == tab_id || self.secondary_tab == tab_id
    }

    pub fn other(&self, tab_id: u64) -> Option<u64> {
        if self.primary_tab == tab_id {
            Some(self.secondary_tab)
        } else if self.secondary_tab == tab_id {
            Some(self.primary_tab)
        } else {
            None
        }
    }

    pub fn set_ratio(&mut self, ratio: f64) {
        self.ratio = ratio.clamp(0.20, 0.80);
    }

    pub fn swap(&mut self) {
        std::mem::swap(&mut self.primary_tab, &mut self.secondary_tab);
    }
}

/// Manages workspaces and their active selection.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WorkspaceStore {
    pub active_id: String,
    pub list: Vec<Workspace>,
}

impl Default for WorkspaceStore {
    fn default() -> Self {
        Self {
            active_id: "personal".to_owned(),
            list: vec![Workspace {
                id: "personal".to_owned(),
                name: "Personal".to_owned(),
                color: WorkspaceColor::None,
                icon: "home".to_owned(),
                profile_folder: "default".to_owned(),
                active_tab_id: None,
                split: None,
            }],
        }
    }
}

impl WorkspaceStore {
    pub fn active(&self) -> &Workspace {
        self.list
            .iter()
            .find(|w| w.id == self.active_id)
            .unwrap_or(&self.list[0])
    }

    pub fn active_mut(&mut self) -> &mut Workspace {
        let idx = self
            .list
            .iter()
            .position(|w| w.id == self.active_id)
            .unwrap_or(0);
        &mut self.list[idx]
    }

    pub fn get(&self, id: &str) -> Option<&Workspace> {
        self.list.iter().find(|w| w.id == id)
    }

    pub fn get_mut(&mut self, id: &str) -> Option<&mut Workspace> {
        self.list.iter_mut().find(|w| w.id == id)
    }

    pub fn create(&mut self, name: &str, color: WorkspaceColor, icon: &str) -> Workspace {
        let next_num = self.list.len() + 1;
        let id = format!("ws-{next_num}-{}", crate::storage::now_unix_secs());
        let profile_folder = format!("ws-{next_num}");
        let ws = Workspace {
            id: id.clone(),
            name: if name.trim().is_empty() {
                format!("Workspace {next_num}")
            } else {
                name.trim().to_owned()
            },
            color,
            icon: if icon.trim().is_empty() {
                "briefcase".to_owned()
            } else {
                icon.trim().to_owned()
            },
            profile_folder,
            active_tab_id: None,
            split: None,
        };
        self.list.push(ws.clone());
        self.active_id = id;
        ws
    }

    pub fn switch(&mut self, id: &str) -> bool {
        if self.list.iter().any(|w| w.id == id) {
            self.active_id = id.to_owned();
            true
        } else {
            false
        }
    }

    pub fn delete(&mut self, id: &str) -> bool {
        if id == "personal" || self.list.len() <= 1 {
            return false;
        }
        let before = self.list.len();
        self.list.retain(|w| w.id != id);
        if self.active_id == id {
            self.active_id = self.list[0].id.clone();
        }
        self.list.len() != before
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn workspaces_isolate_profiles_and_prevent_deleting_last_or_personal() {
        let mut store = WorkspaceStore::default();
        assert!(!store.delete("personal"));
        let work = store.create("Kerja", WorkspaceColor::Blue, "briefcase");
        assert_ne!(work.profile_folder, "default");
        assert_eq!(store.active().id, work.id);
        assert!(store.delete(&work.id));
        assert_eq!(store.active().id, "personal");
    }
}
