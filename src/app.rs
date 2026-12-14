use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::rc::Rc;

use url::Url;
use windows::Win32::Foundation::HWND;

use crate::address::{AddressResolution, clean_link, is_secure_url, pretty_url, resolve_input};
use crate::commands::query_palette;
use crate::curtain::{CurtainStore, picker_toggle_script};
use crate::ipc::{HostEvent, OverlayCommand, UiCommand, WindowCommand};
use crate::reader::reader_toggle_script;
use crate::session::{restore_into, save_session};
use crate::shield::{ShieldEngine, normalize_host};
use crate::storage::{
    BookmarkNode, DataPaths, DownloadRecord, HistoryEntry, Settings, TabLayout,
    clear_history_since, detect_bookmark_sources, export_bookmarks_html, flatten_bookmarks,
    import_bookmarks_from_source, now_unix_secs, query_history, read_json_with_backup,
    record_history_visit, remove_bookmark_by_id, sync_all_chrome_bookmarks, upsert_bookmark,
    write_json_atomic,
};
use crate::tabs::{TabManager, TabStatus};
use crate::theme::{Look, ThemeSnapshot};
use crate::webview::{
    HostMsg, PEEK_VIRTUAL_TAB_ID, PendingTabSpawn, SharedWebState, WebViewManager, drain_msgs,
};
use crate::window::{
    LayoutParams, ShortcutAction, TIMER_SESSION_DEBOUNCE, TIMER_TAB_SLEEP, WindowCallbacks,
    apply_dwm_attributes, close_window, compute_layout_geometry, copy_text_to_clipboard,
    destroy_child_host_window, get_client_size, is_window_maximized, minimize_window,
    open_in_shell, schedule_timer, set_always_on_top, start_window_drag, stop_timer,
    toggle_maximize_window, window_dpi,
};
use crate::workspaces::{SplitLayout, SplitOrientation, WorkspaceStore};

/// Central coordinator connecting Win32 Window, WebView2 controllers, and Proton domain state.
pub struct ProtonApp {
    pub hwnd: HWND,
    pub paths: DataPaths,
    pub settings: Settings,
    pub theme: ThemeSnapshot,
    pub workspaces: WorkspaceStore,
    pub tabs: TabManager,
    pub bookmarks: Vec<BookmarkNode>,
    pub history: HashMap<String, HistoryEntry>,
    pub downloads: Vec<DownloadRecord>,
    pub custom_filters: String,
    pub shared: Rc<RefCell<SharedWebState>>,
    pub webview: WebViewManager,
    pub always_on_top: bool,
    pub session_dirty: bool,
    pub peek_url: Option<String>,
    pub peek_title: String,
    pub ui_ready: bool,
}

impl ProtonApp {
    pub fn initialize(hwnd: HWND, paths: DataPaths) -> Self {
        let settings: Settings = read_json_with_backup(&paths.settings_file()).unwrap_or_default();
        let mut workspaces = WorkspaceStore::default();
        let mut tabs = TabManager::new();
        restore_into(&paths, &mut tabs, &mut workspaces);

        let mut bookmarks: Vec<BookmarkNode> =
            read_json_with_backup(&paths.bookmarks_file()).unwrap_or_default();
        if settings.chrome_bookmark_sync && sync_all_chrome_bookmarks(&mut bookmarks) > 0 {
            let _ = write_json_atomic(&paths.bookmarks_file(), &bookmarks);
        }
        let history_vec: Vec<HistoryEntry> =
            read_json_with_backup(&paths.history_file()).unwrap_or_default();
        let mut history = HashMap::with_capacity(history_vec.len());
        for entry in history_vec {
            history.insert(entry.url.clone(), entry);
        }
        let downloads: Vec<DownloadRecord> =
            read_json_with_backup(&paths.downloads_file()).unwrap_or_default();
        let curtain: CurtainStore = read_json_with_backup(&paths.hidden_file()).unwrap_or_default();
        let custom_filters =
            std::fs::read_to_string(paths.custom_filters_file()).unwrap_or_default();

        let shield = ShieldEngine::new(
            settings.shield_enabled,
            &settings.paused_hosts,
            &custom_filters,
        );
        let theme = ThemeSnapshot::resolve(settings.look, settings.reduce_animations);
        let shared = Rc::new(RefCell::new(SharedWebState::new(shield, curtain)));
        let mut webview = WebViewManager::new(hwnd, shared.clone());

        // Start default environment immediately so Chrome UI appears without delay.
        webview.ensure_environment("default", &paths.webview2_dir("default"), true);
        schedule_timer(hwnd, TIMER_TAB_SLEEP, 60_000);

        Self {
            hwnd,
            paths,
            settings,
            theme,
            workspaces,
            tabs,
            bookmarks,
            history,
            downloads,
            custom_filters,
            shared,
            webview,
            always_on_top: false,
            session_dirty: false,
            peek_url: None,
            peek_title: String::new(),
            ui_ready: false,
        }
    }

    fn active_workspace_id(&self) -> String {
        self.workspaces.active().id.clone()
    }

    fn active_tab_id(&self) -> Option<u64> {
        let ws = self.workspaces.active();
        if let Some(split) = &ws.split {
            return Some(split.focused_tab);
        }
        ws.active_tab_id
    }

    fn mark_session_dirty(&mut self) {
        if !self.session_dirty {
            self.session_dirty = true;
            schedule_timer(self.hwnd, TIMER_SESSION_DEBOUNCE, 1_000);
        }
    }

    fn flush_all_persistence(&mut self) {
        let _ = save_session(&self.paths, &self.tabs, &self.workspaces);
        let _ = write_json_atomic(&self.paths.settings_file(), &self.settings);
        let _ = write_json_atomic(&self.paths.bookmarks_file(), &self.bookmarks);
        let hist_vec: Vec<&HistoryEntry> = self.history.values().collect();
        let _ = write_json_atomic(&self.paths.history_file(), &hist_vec);
        let _ = write_json_atomic(&self.paths.downloads_file(), &self.downloads);
        let curtain = self.shared.borrow().curtain.clone();
        let _ = write_json_atomic(&self.paths.hidden_file(), &curtain);
        self.session_dirty = false;
    }

    fn sync_layout(&mut self) {
        let (w, h) = get_client_size(self.hwnd);
        let dpi = window_dpi(self.hwnd);
        let ws = self.workspaces.active().clone();
        let (orient, ratio) = ws
            .split
            .as_ref()
            .map(|s| (s.orientation, s.ratio))
            .unwrap_or((SplitOrientation::Horizontal, 0.5));

        let geo = compute_layout_geometry(LayoutParams {
            client_width: w,
            client_height: h,
            dpi,
            layout: self.settings.tab_layout,
            sidebar_open: self.settings.sidebar_open,
            sidebar_width_dip: self.settings.sidebar_width,
            compact_top: self.settings.compact_top_bar,
            split_orientation: orient,
            split_ratio: ratio,
        });

        if let Some(chrome) = &self.webview.chrome {
            chrome.set_layout(geo.client, true);
        }

        let (overlay_active, peek_open) = {
            let st = self.shared.borrow();
            (st.overlay_active, st.peek_open)
        };

        if peek_open {
            for inst in self.webview.tabs.values() {
                inst.hide();
            }
            if let Some(peek) = &self.webview.peek {
                peek.set_layout(geo.peek, true);
            }
            return;
        } else if let Some(peek) = &self.webview.peek {
            peek.hide();
        }

        if overlay_active {
            for inst in self.webview.tabs.values() {
                inst.hide();
            }
            return;
        }

        let mut visible_bounds: HashMap<u64, windows::Win32::Foundation::RECT> = HashMap::new();
        if let Some(split) = &ws.split {
            visible_bounds.insert(split.primary_tab, geo.split_primary);
            visible_bounds.insert(split.secondary_tab, geo.split_secondary);
        } else if let Some(active_id) = ws.active_tab_id {
            visible_bounds.insert(active_id, geo.card);
        }

        for (&tab_id, inst) in &self.webview.tabs {
            if let Some(&rect) = visible_bounds.get(&tab_id) {
                let is_newtab = self
                    .tabs
                    .get(tab_id)
                    .is_some_and(|t| t.url == "proton://newtab" || t.url == "about:blank");
                if is_newtab {
                    inst.hide();
                } else {
                    inst.set_layout(rect, true);
                }
            } else {
                inst.hide();
            }
        }
    }

    fn ensure_tab_materialized(&mut self, tab_id: u64) {
        let Some(tab) = self.tabs.get(tab_id).cloned() else {
            return;
        };
        if tab.url == "proton://newtab" || tab.url == "about:blank" {
            return;
        }
        if self.webview.tabs.contains_key(&tab_id) {
            return;
        }
        let profile_folder = self
            .workspaces
            .get(&tab.workspace_id)
            .map(|w| w.profile_folder.clone())
            .unwrap_or_else(|| String::from("default"));
        let env_dir = self.paths.webview2_dir(&profile_folder);
        let (w, h) = get_client_size(self.hwnd);
        let dpi = window_dpi(self.hwnd);
        let geo = compute_layout_geometry(LayoutParams {
            client_width: w,
            client_height: h,
            dpi,
            layout: self.settings.tab_layout,
            sidebar_open: self.settings.sidebar_open,
            sidebar_width_dip: self.settings.sidebar_width,
            compact_top: self.settings.compact_top_bar,
            split_orientation: SplitOrientation::Horizontal,
            split_ratio: 0.5,
        });

        let spawn = PendingTabSpawn {
            tab_id,
            url: tab.url.clone(),
            is_private: tab.is_private,
            is_peek: false,
            bg_color: self.theme.webview_ground_color(),
            bounds: geo.card,
            visible: false,
            muted: tab.is_muted,
        };
        self.shared.borrow_mut().tab_urls.insert(tab_id, tab.url);
        if let Some(t) = self.tabs.get_mut(tab_id) {
            t.status = TabStatus::Active;
            t.last_active_secs = now_unix_secs();
        }
        self.webview.spawn_tab(&profile_folder, &env_dir, spawn);
    }

    fn activate_tab(&mut self, tab_id: u64) {
        let Some(tab) = self.tabs.get(tab_id).cloned() else {
            return;
        };
        if tab.workspace_id != self.workspaces.active_id {
            self.switch_workspace(&tab.workspace_id);
        }
        if let Some(ws) = self.workspaces.get_mut(&tab.workspace_id) {
            if let Some(split) = &mut ws.split {
                if split.contains(tab_id) {
                    split.focused_tab = tab_id;
                } else {
                    ws.split = None;
                    ws.active_tab_id = Some(tab_id);
                }
            } else {
                ws.active_tab_id = Some(tab_id);
            }
        }
        self.tabs.touch(tab_id);
        self.ensure_tab_materialized(tab_id);
        self.webview
            .post_to_chrome(&HostEvent::TabActivated { id: tab_id });
        if let Some(t) = self.tabs.get(tab_id).cloned() {
            self.webview
                .post_to_chrome(&HostEvent::TabUpdated { tab: t });
        }
        self.sync_layout();
        self.mark_session_dirty();
    }

    fn navigate_query(&mut self, query: &str, force_new_tab: bool) {
        let lower = query.trim().to_ascii_lowercase();
        let internal_cmd = match lower.as_str() {
            "proton://extensions" | "proton://extension" | "proton/extensions" => {
                Some(OverlayCommand::OpenExtensions)
            }
            "proton://settings" | "proton/settings" => Some(OverlayCommand::OpenSettings),
            "proton://bookmarks" | "proton/bookmarks" => Some(OverlayCommand::OpenBookmarks),
            "proton://history" | "proton/history" => Some(OverlayCommand::OpenHistory),
            "proton://downloads" | "proton/downloads" => Some(OverlayCommand::OpenDownloads),
            _ => None,
        };
        if let Some(command) = internal_cmd {
            if matches!(command, OverlayCommand::OpenExtensions) {
                self.webview.refresh_extensions();
            }
            self.webview
                .post_to_chrome(&HostEvent::UiOverlayCommand { command });
            return;
        }
        match resolve_input(
            query,
            &self.settings.search_engine,
            &self.settings.custom_search_template,
        ) {
            AddressResolution::Navigate(url) | AddressResolution::Search(url) => {
                let target_id = if force_new_tab || self.active_tab_id().is_none() {
                    let ws_id = self.active_workspace_id();
                    let tab = self
                        .tabs
                        .create_tab(&ws_id, &url, None, false, false, false);
                    let id = tab.id;
                    self.workspaces.active_mut().active_tab_id = Some(id);
                    self.webview.post_to_chrome(&HostEvent::TabCreated { tab });
                    id
                } else {
                    self.active_tab_id().unwrap_or(0)
                };

                if let Some(tab) = self.tabs.get_mut(target_id) {
                    tab.url = url.clone();
                    tab.title = pretty_url(&url);
                    tab.is_secure = is_secure_url(&url);
                    tab.status = TabStatus::Active;
                    tab.last_active_secs = now_unix_secs();
                    tab.reader_active = false;
                }
                self.shared
                    .borrow_mut()
                    .tab_urls
                    .insert(target_id, url.clone());
                self.webview
                    .post_to_chrome(&HostEvent::TabActivated { id: target_id });
                if let Some(t) = self.tabs.get(target_id).cloned() {
                    self.webview
                        .post_to_chrome(&HostEvent::TabUpdated { tab: t });
                }

                if let Some(inst) = self.webview.tabs.get(&target_id) {
                    inst.navigate(&url);
                } else {
                    self.ensure_tab_materialized(target_id);
                }
                self.sync_layout();
                self.mark_session_dirty();
            }
            AddressResolution::Internal(page) => {
                let cmd = match page.to_ascii_lowercase().as_str() {
                    "proton://settings" => Some(OverlayCommand::OpenSettings),
                    "proton://bookmarks" => Some(OverlayCommand::OpenBookmarks),
                    "proton://history" => Some(OverlayCommand::OpenHistory),
                    "proton://downloads" => Some(OverlayCommand::OpenDownloads),
                    "proton://newtab" => {
                        self.open_new_tab(None, false);
                        None
                    }
                    _ => None,
                };
                if let Some(command) = cmd {
                    self.webview
                        .post_to_chrome(&HostEvent::UiOverlayCommand { command });
                }
            }
            AddressResolution::ExternalApp(uri) => {
                open_in_shell(&uri);
            }
            AddressResolution::Empty => {
                self.webview.post_to_chrome(&HostEvent::UiOverlayCommand {
                    command: OverlayCommand::AddressShake,
                });
            }
        }
    }

    fn open_new_tab(&mut self, url: Option<String>, private: bool) {
        let ws_id = self.active_workspace_id();
        let target_url = url.unwrap_or_else(|| String::from("proton://newtab"));
        let tab = self
            .tabs
            .create_tab(&ws_id, &target_url, None, false, private, false);
        let id = tab.id;
        self.workspaces.active_mut().split = None;
        self.workspaces.active_mut().active_tab_id = Some(id);
        self.webview.post_to_chrome(&HostEvent::TabCreated { tab });
        self.activate_tab(id);
        if target_url == "proton://newtab" {
            self.mark_session_dirty();
        }
    }

    fn close_tab(&mut self, id: u64) {
        let ws_id = self
            .tabs
            .get(id)
            .map(|t| t.workspace_id.clone())
            .unwrap_or_else(|| self.active_workspace_id());

        if let Some(ws) = self.workspaces.get_mut(&ws_id)
            && let Some(split) = &ws.split
            && split.contains(id)
        {
            let remaining = split.other(id);
            ws.split = None;
            ws.active_tab_id = remaining;
        }

        let (_, mut next_active) = self.tabs.close_tab(id);
        self.webview.close_tab(id);

        if next_active.is_none() {
            let fresh = self.tabs.create_tab(
                &ws_id,
                "proton://newtab",
                Some("New Tab"),
                false,
                false,
                false,
            );
            next_active = Some(fresh.id);
            self.webview
                .post_to_chrome(&HostEvent::TabCreated { tab: fresh });
        }

        if let Some(ws) = self.workspaces.get_mut(&ws_id) {
            ws.active_tab_id = next_active;
        }
        self.webview.post_to_chrome(&HostEvent::TabClosed {
            id,
            next_active_id: next_active,
        });
        if let Some(next_id) = next_active {
            self.ensure_tab_materialized(next_id);
        }
        self.sync_layout();
        self.mark_session_dirty();
    }

    fn switch_workspace(&mut self, id: &str) {
        if !self.workspaces.switch(id) {
            return;
        }
        let ws = self.workspaces.active().clone();
        let ws_tabs = self.tabs.tabs_for_workspace(&ws.id);
        let active_tab_id = ws.active_tab_id.or_else(|| ws_tabs.first().map(|t| t.id));
        if let Some(tid) = active_tab_id {
            self.ensure_tab_materialized(tid);
        }
        if let Some(split) = &ws.split {
            self.ensure_tab_materialized(split.primary_tab);
            self.ensure_tab_materialized(split.secondary_tab);
        }
        self.webview.post_to_chrome(&HostEvent::WorkspacesUpdated {
            workspaces: self.workspaces.list.clone(),
            active_workspace_id: ws.id,
            tabs: ws_tabs,
            active_tab_id,
        });
        self.sync_layout();
        self.mark_session_dirty();
    }

    fn toggle_split(
        &mut self,
        tab_a: Option<u64>,
        tab_b: Option<u64>,
        orientation: SplitOrientation,
    ) {
        let ws_id = self.active_workspace_id();
        let ws_tabs = self.tabs.tabs_for_workspace(&ws_id);
        let current = self.active_tab_id();

        if let Some(existing) = self.workspaces.active().split.clone()
            && tab_a.is_none()
            && tab_b.is_none()
        {
            if existing.orientation == orientation {
                let focused = existing.focused_tab;
                self.workspaces.active_mut().split = None;
                self.workspaces.active_mut().active_tab_id = Some(focused);
                self.push_workspaces_snapshot();
                self.sync_layout();
                return;
            } else {
                if let Some(s) = &mut self.workspaces.active_mut().split {
                    s.orientation = orientation;
                }
                self.push_workspaces_snapshot();
                self.sync_layout();
                return;
            }
        }

        let a = tab_a.or(current).unwrap_or_else(|| ws_tabs[0].id);
        let b = match tab_b {
            Some(id) if id != a => id,
            _ => {
                let sibling = ws_tabs.iter().find(|t| t.id != a).map(|t| t.id);
                match sibling {
                    Some(id) => id,
                    None => {
                        let created = self.tabs.create_tab(
                            &ws_id,
                            "proton://newtab",
                            Some("New Tab"),
                            false,
                            false,
                            false,
                        );
                        let cid = created.id;
                        self.webview
                            .post_to_chrome(&HostEvent::TabCreated { tab: created });
                        cid
                    }
                }
            }
        };

        self.ensure_tab_materialized(a);
        self.ensure_tab_materialized(b);
        self.workspaces.active_mut().split = Some(SplitLayout::new(a, b, orientation));
        self.workspaces.active_mut().active_tab_id = Some(b);
        self.push_workspaces_snapshot();
        self.sync_layout();
        self.mark_session_dirty();
    }

    fn push_workspaces_snapshot(&self) {
        let ws = self.workspaces.active();
        let ws_tabs = self.tabs.tabs_for_workspace(&ws.id);
        self.webview.post_to_chrome(&HostEvent::WorkspacesUpdated {
            workspaces: self.workspaces.list.clone(),
            active_workspace_id: ws.id.clone(),
            tabs: ws_tabs,
            active_tab_id: ws.active_tab_id,
        });
    }

    fn open_peek(&mut self, url: &str) {
        self.peek_url = Some(url.to_owned());
        self.peek_title = pretty_url(url);
        self.shared.borrow_mut().peek_open = true;

        let profile_folder = self.workspaces.active().profile_folder.clone();
        let env_dir = self.paths.webview2_dir(&profile_folder);
        let (w, h) = get_client_size(self.hwnd);
        let dpi = window_dpi(self.hwnd);
        let geo = compute_layout_geometry(LayoutParams {
            client_width: w,
            client_height: h,
            dpi,
            layout: self.settings.tab_layout,
            sidebar_open: self.settings.sidebar_open,
            sidebar_width_dip: self.settings.sidebar_width,
            compact_top: self.settings.compact_top_bar,
            split_orientation: SplitOrientation::Horizontal,
            split_ratio: 0.5,
        });
        let spawn = PendingTabSpawn {
            tab_id: PEEK_VIRTUAL_TAB_ID,
            url: url.to_owned(),
            is_private: self
                .active_tab_id()
                .and_then(|id| self.tabs.get(id))
                .is_some_and(|t| t.is_private),
            is_peek: true,
            bg_color: self.theme.webview_ground_color(),
            bounds: geo.peek,
            visible: true,
            muted: false,
        };
        self.webview.spawn_tab(&profile_folder, &env_dir, spawn);
        self.webview.post_to_chrome(&HostEvent::PeekChanged {
            open: true,
            url: url.to_owned(),
            title: self.peek_title.clone(),
        });
        self.sync_layout();
    }

    fn close_peek(&mut self) {
        self.peek_url = None;
        self.peek_title.clear();
        self.shared.borrow_mut().peek_open = false;
        self.webview.close_peek();
        self.webview.post_to_chrome(&HostEvent::PeekChanged {
            open: false,
            url: String::new(),
            title: String::new(),
        });
        self.sync_layout();
    }

    fn send_site_info(&self) {
        let Some(tab_id) = self.active_tab_id() else {
            return;
        };
        let Some(tab) = self.tabs.get(tab_id) else {
            return;
        };
        let host = Url::parse(&tab.url)
            .ok()
            .and_then(|u| u.host_str().and_then(normalize_host))
            .unwrap_or_else(|| pretty_url(&tab.url));
        let st = self.shared.borrow();
        let shield_paused = st.shield.is_paused_on(Some(&host));
        let blocked_count = st.shield.blocked_count(tab_id);
        let veils = st.curtain.rules_for_host(Some(&host)).to_vec();
        self.webview.post_to_chrome(&HostEvent::SiteInfo {
            host,
            shield_paused,
            blocked_count,
            veils,
        });
    }

    fn update_theme(&mut self) {
        self.theme = ThemeSnapshot::resolve(self.settings.look, self.settings.reduce_animations);
        apply_dwm_attributes(self.hwnd, self.theme.is_dark, self.settings.glass_mode);
        let ground = self.theme.webview_ground_color();
        let chrome_bg = self.theme.webview_chrome_color(self.settings.glass_mode);
        if let Some(chrome) = &self.webview.chrome {
            chrome.set_background_color(chrome_bg);
        }
        for inst in self.webview.tabs.values() {
            inst.set_background_color(ground);
        }
        self.webview
            .post_to_chrome(&HostEvent::ThemeChanged { theme: self.theme });
    }

    fn execute_palette_action(&mut self, action: &str) {
        if let Some(id_str) = action.strip_prefix("activate_tab:") {
            if let Ok(id) = id_str.parse::<u64>() {
                self.activate_tab(id);
            }
            return;
        }
        if let Some(ws_id) = action.strip_prefix("switch_workspace:") {
            self.switch_workspace(ws_id);
            return;
        }
        if let Some(url) = action.strip_prefix("open_url:") {
            self.navigate_query(url, true);
            return;
        }
        let act = action.strip_prefix("action:").unwrap_or(action);
        match act {
            "new_tab" => self.open_new_tab(None, false),
            "new_private_tab" => self.open_new_tab(None, true),
            "toggle_split" => self.toggle_split(None, None, SplitOrientation::Horizontal),
            "toggle_split_vertical" => self.toggle_split(None, None, SplitOrientation::Vertical),
            "swap_split" => {
                if let Some(s) = &mut self.workspaces.active_mut().split {
                    s.swap();
                }
                self.push_workspaces_snapshot();
                self.sync_layout();
            }
            "separate_split" => {
                if let Some(s) = self.workspaces.active_mut().split.take() {
                    self.workspaces.active_mut().active_tab_id = Some(s.focused_tab);
                }
                self.push_workspaces_snapshot();
                self.sync_layout();
            }
            "toggle_reader" => self.handle_shortcut(ShortcutAction::ToggleReader),
            "toggle_veil_picker" => self.handle_shortcut(ShortcutAction::ToggleVeilPicker),
            "toggle_shield_site" => {
                if let Some(id) = self.active_tab_id()
                    && let Some(tab) = self.tabs.get(id)
                    && let Some(host) = Url::parse(&tab.url)
                        .ok()
                        .and_then(|u| u.host_str().and_then(normalize_host))
                {
                    self.toggle_shield_for_host(&host);
                }
            }
            "copy_clean_link" => self.handle_shortcut(ShortcutAction::CopyCleanLink),
            "toggle_keep_awake" => {
                if let Some(id) = self.active_tab_id() {
                    self.toggle_keep_awake(id);
                }
            }
            "sleep_current_tab" => {
                if let Some(id) = self.active_tab_id() {
                    self.sleep_tab(id);
                }
            }
            "toggle_sidebar" => self.handle_shortcut(ShortcutAction::ToggleSidebar),
            "toggle_layout" => self.handle_shortcut(ShortcutAction::ToggleLayout),
            "toggle_always_on_top" => self.handle_shortcut(ShortcutAction::ToggleAlwaysOnTop),
            "cycle_theme" => {
                self.settings.look = match self.settings.look {
                    Look::System => Look::Light,
                    Look::Light => Look::Dark,
                    Look::Dark => Look::System,
                };
                self.update_theme();
                self.webview.post_to_chrome(&HostEvent::SettingsUpdated {
                    settings: self.settings.clone(),
                });
                let _ = write_json_atomic(&self.paths.settings_file(), &self.settings);
            }
            "toggle_glass" => {
                self.settings.glass_mode = !self.settings.glass_mode;
                self.update_theme();
                self.webview.post_to_chrome(&HostEvent::SettingsUpdated {
                    settings: self.settings.clone(),
                });
                let _ = write_json_atomic(&self.paths.settings_file(), &self.settings);
            }
            "toggle_simple_titles" => {
                self.settings.simple_tab_titles = !self.settings.simple_tab_titles;
                self.webview.post_to_chrome(&HostEvent::SettingsUpdated {
                    settings: self.settings.clone(),
                });
                let _ = write_json_atomic(&self.paths.settings_file(), &self.settings);
            }
            "bookmark_page" => self.handle_shortcut(ShortcutAction::BookmarkPage),
            "panel_bookmarks" => self.webview.post_to_chrome(&HostEvent::UiOverlayCommand {
                command: OverlayCommand::OpenBookmarks,
            }),
            "panel_history" => self.handle_shortcut(ShortcutAction::OpenHistory),
            "panel_downloads" => self.handle_shortcut(ShortcutAction::OpenDownloads),
            "panel_settings" => self.handle_shortcut(ShortcutAction::OpenSettings),
            _ => {}
        }
    }

    fn toggle_shield_for_host(&mut self, host: &str) {
        let now_paused = {
            let mut st = self.shared.borrow_mut();
            let paused = !st.shield.is_paused_on(Some(host));
            st.shield.set_paused(host, paused);
            self.settings.paused_hosts = st.shield.paused_hosts.iter().cloned().collect();
            paused
        };
        self.webview.refresh_all_doc_scripts();
        let _ = write_json_atomic(&self.paths.settings_file(), &self.settings);
        self.send_site_info();
        if let Some(id) = self.active_tab_id()
            && let Some(inst) = self.webview.tabs.get(&id)
        {
            inst.reload(false);
        }
        self.webview.post_to_chrome(&HostEvent::Toast {
            message: if now_paused {
                format!("Shield paused on {host}")
            } else {
                format!("Shield enabled on {host}")
            },
        });
    }

    fn toggle_keep_awake(&mut self, id: u64) {
        if let Some(tab) = self.tabs.get_mut(id) {
            tab.keep_awake = !tab.keep_awake;
            let cloned = tab.clone();
            self.webview
                .post_to_chrome(&HostEvent::TabUpdated { tab: cloned });
        }
        self.send_site_info();
        self.mark_session_dirty();
    }

    fn sleep_tab(&mut self, id: u64) {
        if let Some(tab) = self.tabs.get_mut(id) {
            if tab.status == TabStatus::Sleeping {
                return;
            }
            tab.status = TabStatus::Sleeping;
            let cloned = tab.clone();
            self.webview.close_tab(id);
            self.webview
                .post_to_chrome(&HostEvent::TabUpdated { tab: cloned });
        }
    }

    fn handle_shortcut(&mut self, action: ShortcutAction) {
        match action {
            ShortcutAction::OpenAddress => {
                self.webview.post_to_chrome(&HostEvent::UiOverlayCommand {
                    command: OverlayCommand::OpenAddress,
                });
                if let Some(chrome) = &self.webview.chrome {
                    chrome.focus();
                }
            }
            ShortcutAction::OpenPalette => {
                self.webview.post_to_chrome(&HostEvent::UiOverlayCommand {
                    command: OverlayCommand::OpenPalette,
                });
                if let Some(chrome) = &self.webview.chrome {
                    chrome.focus();
                }
            }
            ShortcutAction::NewTab => self.open_new_tab(None, false),
            ShortcutAction::NewPrivateTab => self.open_new_tab(None, true),
            ShortcutAction::CloseCurrentTab => {
                if let Some(id) = self.active_tab_id() {
                    self.close_tab(id);
                }
            }
            ShortcutAction::ReopenClosedTab => {
                if let Some(closed) = self.tabs.pop_closed() {
                    let tab = self.tabs.create_tab(
                        &closed.workspace_id,
                        &closed.url,
                        Some(&closed.title),
                        closed.pinned,
                        false,
                        false,
                    );
                    let tid = tab.id;
                    self.webview.post_to_chrome(&HostEvent::TabCreated { tab });
                    self.activate_tab(tid);
                }
            }
            ShortcutAction::ToggleSidebar => {
                self.settings.sidebar_open = !self.settings.sidebar_open;
                self.webview.post_to_chrome(&HostEvent::SettingsUpdated {
                    settings: self.settings.clone(),
                });
                self.sync_layout();
                let _ = write_json_atomic(&self.paths.settings_file(), &self.settings);
            }
            ShortcutAction::ToggleLayout => {
                self.settings.tab_layout = match self.settings.tab_layout {
                    TabLayout::Side => TabLayout::Top,
                    TabLayout::Top => TabLayout::Side,
                };
                self.webview.post_to_chrome(&HostEvent::SettingsUpdated {
                    settings: self.settings.clone(),
                });
                self.sync_layout();
                let _ = write_json_atomic(&self.paths.settings_file(), &self.settings);
            }
            ShortcutAction::Reload(hard) => {
                if let Some(id) = self.active_tab_id()
                    && let Some(inst) = self.webview.tabs.get(&id)
                {
                    inst.reload(hard);
                }
            }
            ShortcutAction::ToggleReader => {
                if let Some(id) = self.active_tab_id()
                    && let Some(inst) = self.webview.tabs.get(&id)
                {
                    inst.execute_script(&reader_toggle_script(self.theme.is_dark));
                }
            }
            ShortcutAction::ToggleVeilPicker => {
                if let Some(id) = self.active_tab_id()
                    && let Some(inst) = self.webview.tabs.get(&id)
                {
                    inst.execute_script(&picker_toggle_script(id, true));
                    inst.focus();
                }
            }
            ShortcutAction::OpenSiteCard => {
                self.send_site_info();
                self.webview.post_to_chrome(&HostEvent::UiOverlayCommand {
                    command: OverlayCommand::OpenSiteCard,
                });
                if let Some(chrome) = &self.webview.chrome {
                    chrome.focus();
                }
            }
            ShortcutAction::ToggleSplit => {
                self.toggle_split(None, None, SplitOrientation::Horizontal);
            }
            ShortcutAction::ToggleAlwaysOnTop => {
                self.always_on_top = !self.always_on_top;
                self.settings.sidebar_open = !self.always_on_top;
                set_always_on_top(self.hwnd, self.always_on_top, true);
                self.webview.post_to_chrome(&HostEvent::SettingsUpdated {
                    settings: self.settings.clone(),
                });
                self.webview.post_to_chrome(&HostEvent::WindowStateChanged {
                    is_maximized: is_window_maximized(self.hwnd),
                    always_on_top: self.always_on_top,
                });
                self.sync_layout();
            }
            ShortcutAction::SwitchSplitFocus => {
                if let Some(s) = &mut self.workspaces.active_mut().split
                    && let Some(other) = s.other(s.focused_tab)
                {
                    s.focused_tab = other;
                    self.webview
                        .post_to_chrome(&HostEvent::TabActivated { id: other });
                    self.push_workspaces_snapshot();
                }
            }
            ShortcutAction::BookmarkPage => {
                if let Some(id) = self.active_tab_id()
                    && let Some(tab) = self.tabs.get(id).cloned()
                    && upsert_bookmark(&mut self.bookmarks, &tab.title, &tab.url)
                {
                    let _ = write_json_atomic(&self.paths.bookmarks_file(), &self.bookmarks);
                    self.webview.post_to_chrome(&HostEvent::BookmarksUpdated {
                        bookmarks: self.bookmarks.clone(),
                    });
                    self.webview.post_to_chrome(&HostEvent::Toast {
                        message: format!("Bookmarked {}", tab.title),
                    });
                }
            }
            ShortcutAction::CopyCleanLink => {
                if let Some(id) = self.active_tab_id()
                    && let Some(tab) = self.tabs.get(id)
                {
                    let cleaned = clean_link(&tab.url);
                    if copy_text_to_clipboard(&cleaned).is_ok() {
                        self.webview.post_to_chrome(&HostEvent::Toast {
                            message: String::from("Clean link copied"),
                        });
                    }
                }
            }
            ShortcutAction::OpenHistory => {
                self.webview.post_to_chrome(&HostEvent::UiOverlayCommand {
                    command: OverlayCommand::OpenHistory,
                });
                if let Some(chrome) = &self.webview.chrome {
                    chrome.focus();
                }
            }
            ShortcutAction::OpenDownloads => {
                self.webview.post_to_chrome(&HostEvent::UiOverlayCommand {
                    command: OverlayCommand::OpenDownloads,
                });
                if let Some(chrome) = &self.webview.chrome {
                    chrome.focus();
                }
            }
            ShortcutAction::OpenSettings => {
                self.webview.post_to_chrome(&HostEvent::UiOverlayCommand {
                    command: OverlayCommand::OpenSettings,
                });
                if let Some(chrome) = &self.webview.chrome {
                    chrome.focus();
                }
            }
            ShortcutAction::JumpTab(idx) => {
                let ws_tabs = self.tabs.tabs_for_workspace(&self.active_workspace_id());
                let target = if idx == 8 {
                    ws_tabs.last()
                } else {
                    ws_tabs.get(idx)
                };
                if let Some(t) = target {
                    self.activate_tab(t.id);
                }
            }
            ShortcutAction::CycleTab(forward) => {
                let ws_tabs = self.tabs.tabs_for_workspace(&self.active_workspace_id());
                if ws_tabs.len() > 1 {
                    let curr = self.active_tab_id();
                    let pos = ws_tabs.iter().position(|t| Some(t.id) == curr).unwrap_or(0);
                    let next = if forward {
                        (pos + 1) % ws_tabs.len()
                    } else {
                        (pos + ws_tabs.len() - 1) % ws_tabs.len()
                    };
                    self.activate_tab(ws_tabs[next].id);
                }
            }
            ShortcutAction::NavBack => {
                if let Some(id) = self.active_tab_id()
                    && let Some(inst) = self.webview.tabs.get(&id)
                {
                    inst.go_back();
                }
            }
            ShortcutAction::NavForward => {
                if let Some(id) = self.active_tab_id()
                    && let Some(inst) = self.webview.tabs.get(&id)
                {
                    inst.go_forward();
                }
            }
            ShortcutAction::Escape => {
                if self.peek_url.is_some() {
                    self.close_peek();
                } else {
                    self.webview.post_to_chrome(&HostEvent::UiOverlayCommand {
                        command: OverlayCommand::CloseOverlays,
                    });
                }
            }
        }
    }

    fn handle_ui_command(&mut self, cmd: UiCommand) {
        match cmd {
            UiCommand::UiReady => {
                self.ui_ready = true;
                let ws = self.workspaces.active().clone();
                let ws_tabs = self.tabs.tabs_for_workspace(&ws.id);
                let active_id = ws.active_tab_id.or_else(|| ws_tabs.first().map(|t| t.id));
                self.webview.post_to_chrome(&HostEvent::InitState {
                    theme: self.theme,
                    settings: self.settings.clone(),
                    workspaces: self.workspaces.list.clone(),
                    active_workspace_id: ws.id,
                    tabs: ws_tabs,
                    active_tab_id: active_id,
                    bookmarks: self.bookmarks.clone(),
                    bookmark_sources: detect_bookmark_sources(),
                    downloads: self.downloads.clone(),
                    custom_filters: self.custom_filters.clone(),
                    portable_mode: self.paths.portable,
                    always_on_top: self.always_on_top,
                    is_maximized: is_window_maximized(self.hwnd),
                });
                if let Some(split) = &ws.split {
                    self.ensure_tab_materialized(split.primary_tab);
                    self.ensure_tab_materialized(split.secondary_tab);
                } else if let Some(tid) = active_id {
                    self.ensure_tab_materialized(tid);
                }
                self.webview.refresh_extensions();
                self.sync_layout();
            }
            UiCommand::Navigate { query, new_tab } => self.navigate_query(&query, new_tab),
            UiCommand::ActivateTab { id } => self.activate_tab(id),
            UiCommand::NewTab { url, private } => self.open_new_tab(url, private),
            UiCommand::CloseTab { id } => self.close_tab(id),
            UiCommand::ReopenClosedTab => self.handle_shortcut(ShortcutAction::ReopenClosedTab),
            UiCommand::PinTab { id, pinned } => {
                if self.tabs.set_pinned(id, pinned) {
                    self.push_workspaces_snapshot();
                    self.mark_session_dirty();
                }
            }
            UiCommand::RenameTab { id, name } => {
                if let Some(tab) = self.tabs.get_mut(id) {
                    tab.custom_name = name.filter(|s| !s.trim().is_empty());
                    let cloned = tab.clone();
                    self.webview
                        .post_to_chrome(&HostEvent::TabUpdated { tab: cloned });
                    self.mark_session_dirty();
                }
            }
            UiCommand::MoveTab { id, index } => {
                if self.tabs.move_tab(id, index) {
                    self.push_workspaces_snapshot();
                    self.mark_session_dirty();
                }
            }
            UiCommand::DuplicateTab { id } => {
                if let Some(src) = self.tabs.get(id).cloned() {
                    self.open_new_tab(Some(src.url), src.is_private);
                }
            }
            UiCommand::ToggleMuteTab { id } => {
                if let Some(tab) = self.tabs.get_mut(id) {
                    tab.is_muted = !tab.is_muted;
                    let muted = tab.is_muted;
                    let cloned = tab.clone();
                    if let Some(inst) = self.webview.tabs.get(&id) {
                        inst.set_muted(muted);
                    }
                    self.webview
                        .post_to_chrome(&HostEvent::TabUpdated { tab: cloned });
                }
            }
            UiCommand::ToggleKeepAwake { id } => self.toggle_keep_awake(id),
            UiCommand::SleepTab { id } => self.sleep_tab(id),
            UiCommand::NavBack => self.handle_shortcut(ShortcutAction::NavBack),
            UiCommand::NavForward => self.handle_shortcut(ShortcutAction::NavForward),
            UiCommand::NavReload { hard } => self.handle_shortcut(ShortcutAction::Reload(hard)),
            UiCommand::ToggleReader => self.handle_shortcut(ShortcutAction::ToggleReader),
            UiCommand::ToggleVeilPicker => self.handle_shortcut(ShortcutAction::ToggleVeilPicker),
            UiCommand::RestoreVeil { host, selector } => {
                let changed = self.shared.borrow_mut().curtain.restore(&host, &selector);
                if changed {
                    self.webview.refresh_all_doc_scripts();
                    let curtain = self.shared.borrow().curtain.clone();
                    let _ = write_json_atomic(&self.paths.hidden_file(), &curtain);
                    self.send_site_info();
                    if let Some(id) = self.active_tab_id()
                        && let Some(inst) = self.webview.tabs.get(&id)
                    {
                        inst.reload(false);
                    }
                }
            }
            UiCommand::RestoreAllVeils { host } => {
                let changed = self.shared.borrow_mut().curtain.restore_all(&host);
                if changed {
                    self.webview.refresh_all_doc_scripts();
                    let curtain = self.shared.borrow().curtain.clone();
                    let _ = write_json_atomic(&self.paths.hidden_file(), &curtain);
                    self.send_site_info();
                    if let Some(id) = self.active_tab_id()
                        && let Some(inst) = self.webview.tabs.get(&id)
                    {
                        inst.reload(false);
                    }
                }
            }
            UiCommand::ToggleShieldSite { host } => self.toggle_shield_for_host(&host),
            UiCommand::UpdateCustomFilters { text } => {
                self.custom_filters = text.clone();
                let _ = std::fs::write(self.paths.custom_filters_file(), &text);
                self.shared.borrow_mut().shield.reload_custom(&text);
                self.webview.refresh_all_doc_scripts();
                self.webview.post_to_chrome(&HostEvent::Toast {
                    message: String::from("Custom Shield filters updated"),
                });
            }
            UiCommand::CopyCleanLink { url } => {
                let raw = url.or_else(|| {
                    self.active_tab_id()
                        .and_then(|id| self.tabs.get(id))
                        .map(|t| t.url.clone())
                });
                if let Some(raw_url) = raw {
                    let cleaned = clean_link(&raw_url);
                    if copy_text_to_clipboard(&cleaned).is_ok() {
                        self.webview.post_to_chrome(&HostEvent::Toast {
                            message: String::from("Clean link copied"),
                        });
                    }
                }
            }
            UiCommand::ToggleSplit {
                tab_a,
                tab_b,
                orientation,
            } => self.toggle_split(tab_a, tab_b, orientation),
            UiCommand::FocusSplitPane { tab_id } => {
                if let Some(s) = &mut self.workspaces.active_mut().split
                    && s.contains(tab_id)
                {
                    s.focused_tab = tab_id;
                }
                self.webview
                    .post_to_chrome(&HostEvent::TabActivated { id: tab_id });
            }
            UiCommand::ResizeSplit { ratio } => {
                if let Some(s) = &mut self.workspaces.active_mut().split {
                    s.set_ratio(ratio);
                }
                self.sync_layout();
            }
            UiCommand::SwapSplit => self.execute_palette_action("swap_split"),
            UiCommand::SeparateSplit => self.execute_palette_action("separate_split"),
            UiCommand::SwitchWorkspace { id } => self.switch_workspace(&id),
            UiCommand::CreateWorkspace { name, color, icon } => {
                let ws = self.workspaces.create(&name, color, &icon);
                let first = self.tabs.create_tab(
                    &ws.id,
                    "proton://newtab",
                    Some("New Tab"),
                    false,
                    false,
                    false,
                );
                self.workspaces.active_mut().active_tab_id = Some(first.id);
                self.webview.ensure_environment(
                    &ws.profile_folder,
                    &self.paths.webview2_dir(&ws.profile_folder),
                    false,
                );
                self.push_workspaces_snapshot();
                self.sync_layout();
                self.mark_session_dirty();
            }
            UiCommand::DeleteWorkspace { id } => {
                let ws_tabs = self.tabs.tabs_for_workspace(&id);
                if self.workspaces.delete(&id) {
                    for t in ws_tabs {
                        self.tabs.close_tab(t.id);
                        self.webview.close_tab(t.id);
                    }
                    self.push_workspaces_snapshot();
                    self.sync_layout();
                    self.mark_session_dirty();
                }
            }
            UiCommand::OpenPeek { url } => self.open_peek(&url),
            UiCommand::PromotePeekToTab => {
                if let Some(url) = self.peek_url.clone() {
                    self.close_peek();
                    self.open_new_tab(Some(url), false);
                }
            }
            UiCommand::ClosePeek => self.close_peek(),
            UiCommand::ToggleAlwaysOnTop => self.handle_shortcut(ShortcutAction::ToggleAlwaysOnTop),
            UiCommand::ToggleSidebar => self.handle_shortcut(ShortcutAction::ToggleSidebar),
            UiCommand::ResizeSidebar { width } => {
                self.settings.sidebar_width = width.clamp(56, 440);
                self.sync_layout();
            }
            UiCommand::ToggleLayout => self.handle_shortcut(ShortcutAction::ToggleLayout),
            UiCommand::SetOverlayActive { active } => {
                self.shared.borrow_mut().overlay_active = active;
                if active {
                    self.send_site_info();
                }
                self.sync_layout();
            }
            UiCommand::QueryPalette { query } => {
                let flat_bm = flatten_bookmarks(&self.bookmarks);
                let hist = query_history(&self.history, &query, 50);
                let all_tabs = self.tabs.all_tabs();
                let items = query_palette(
                    &query,
                    &all_tabs,
                    &self.workspaces.list,
                    &flat_bm,
                    &hist,
                    18,
                );
                self.webview
                    .post_to_chrome(&HostEvent::PaletteResults { items });
            }
            UiCommand::ExecuteAction { action } => self.execute_palette_action(&action),
            UiCommand::BookmarkCurrent => self.handle_shortcut(ShortcutAction::BookmarkPage),
            UiCommand::ImportBrowserBookmarks { source_id } => {
                match import_bookmarks_from_source(&source_id, &mut self.bookmarks) {
                    Ok(added) => {
                        if added > 0 {
                            let _ =
                                write_json_atomic(&self.paths.bookmarks_file(), &self.bookmarks);
                            self.webview.post_to_chrome(&HostEvent::BookmarksUpdated {
                                bookmarks: self.bookmarks.clone(),
                            });
                        }
                        self.webview.post_to_chrome(&HostEvent::Toast {
                            message: if added > 0 {
                                format!("Imported {added} bookmarks")
                            } else {
                                String::from("Bookmarks already up to date")
                            },
                        });
                    }
                    Err(err) => {
                        self.webview.post_to_chrome(&HostEvent::Toast {
                            message: format!("Import failed: {err}"),
                        });
                    }
                }
            }
            UiCommand::RefreshBrowserSources => {
                self.webview
                    .post_to_chrome(&HostEvent::BrowserSourcesUpdated {
                        sources: detect_bookmark_sources(),
                    });
            }
            UiCommand::LoadExtension { folder_path } => {
                self.webview.load_extension(&folder_path);
            }
            UiCommand::ToggleExtension { id, enabled } => {
                self.webview.set_extension_enabled(&id, enabled);
            }
            UiCommand::RemoveExtension { id } => {
                self.webview.remove_extension(&id);
            }
            UiCommand::RefreshExtensions => {
                self.webview.refresh_extensions();
            }
            UiCommand::OpenExtensionsFolder => {
                let dir = self.paths.extensions_dir();
                let _ = std::fs::create_dir_all(&dir);
                open_in_shell(&dir.to_string_lossy());
            }
            UiCommand::AddBookmark { title, url } => {
                if upsert_bookmark(&mut self.bookmarks, &title, &url) {
                    let _ = write_json_atomic(&self.paths.bookmarks_file(), &self.bookmarks);
                    self.webview.post_to_chrome(&HostEvent::BookmarksUpdated {
                        bookmarks: self.bookmarks.clone(),
                    });
                    self.webview.post_to_chrome(&HostEvent::Toast {
                        message: format!("Bookmarked {title}"),
                    });
                }
            }
            UiCommand::RemoveBookmark { id } => {
                if remove_bookmark_by_id(&mut self.bookmarks, &id) {
                    let _ = write_json_atomic(&self.paths.bookmarks_file(), &self.bookmarks);
                    self.webview.post_to_chrome(&HostEvent::BookmarksUpdated {
                        bookmarks: self.bookmarks.clone(),
                    });
                }
            }
            UiCommand::ExportBookmarksHtml => {
                let html = export_bookmarks_html(&self.bookmarks);
                let out_path = self.paths.root.join("bookmarks-export.html");
                if std::fs::write(&out_path, html).is_ok() {
                    self.webview.post_to_chrome(&HostEvent::Toast {
                        message: format!("Exported to {}", out_path.display()),
                    });
                    if let Some(parent) = out_path.parent() {
                        open_in_shell(&parent.to_string_lossy());
                    }
                }
            }
            UiCommand::QueryHistory { query } => {
                let entries = query_history(&self.history, &query, 200);
                self.webview
                    .post_to_chrome(&HostEvent::HistoryResults { entries });
            }
            UiCommand::ClearHistory { range } => {
                let now = now_unix_secs();
                let since = match range.as_str() {
                    "1h" => now.saturating_sub(3600),
                    "24h" => now.saturating_sub(24 * 3600),
                    _ => 0,
                };
                clear_history_since(&mut self.history, since);
                let hist_vec: Vec<&HistoryEntry> = self.history.values().collect();
                let _ = write_json_atomic(&self.paths.history_file(), &hist_vec);
                let entries = query_history(&self.history, "", 200);
                self.webview
                    .post_to_chrome(&HostEvent::HistoryResults { entries });
            }
            UiCommand::OpenDownloadFolder { path } => {
                let p = std::path::Path::new(&path);
                let dir = p.parent().unwrap_or(p);
                open_in_shell(&dir.to_string_lossy());
            }
            UiCommand::UpdateSettings {
                look,
                tab_layout,
                always_show_address_bar,
                compact_top_bar,
                shield_enabled,
                reduce_animations,
                glass_mode,
                simple_tab_titles,
                ui_font,
                chrome_bookmark_sync,
                search_engine,
                custom_search_template,
                sleep_pace,
            } => {
                let mut theme_dirty = false;
                if let Some(v) = look {
                    self.settings.look = v;
                    theme_dirty = true;
                }
                if let Some(v) = tab_layout {
                    self.settings.tab_layout = v;
                }
                if let Some(v) = always_show_address_bar {
                    self.settings.always_show_address_bar = v;
                }
                if let Some(v) = compact_top_bar {
                    self.settings.compact_top_bar = v;
                }
                if let Some(v) = shield_enabled {
                    self.settings.shield_enabled = v;
                    self.shared.borrow_mut().shield.enabled = v;
                    self.webview.refresh_all_doc_scripts();
                }
                if let Some(v) = reduce_animations {
                    self.settings.reduce_animations = v;
                    theme_dirty = true;
                }
                if let Some(v) = glass_mode {
                    self.settings.glass_mode = v;
                    theme_dirty = true;
                }
                if let Some(v) = simple_tab_titles {
                    self.settings.simple_tab_titles = v;
                }
                if let Some(v) = ui_font {
                    let clean: String = v
                        .trim()
                        .chars()
                        .filter(|c| !matches!(c, '"' | '\'' | ';' | '{' | '}' | '\r' | '\n'))
                        .take(80)
                        .collect();
                    self.settings.ui_font = if clean.is_empty() {
                        String::from("Google Sans")
                    } else {
                        clean
                    };
                }
                if let Some(v) = chrome_bookmark_sync {
                    self.settings.chrome_bookmark_sync = v;
                    if v {
                        let added = sync_all_chrome_bookmarks(&mut self.bookmarks);
                        if added > 0 {
                            let _ =
                                write_json_atomic(&self.paths.bookmarks_file(), &self.bookmarks);
                            self.webview.post_to_chrome(&HostEvent::BookmarksUpdated {
                                bookmarks: self.bookmarks.clone(),
                            });
                        }
                        self.webview.post_to_chrome(&HostEvent::Toast {
                            message: format!("Chrome Bookmark Sync enabled ({added} added)"),
                        });
                    }
                }
                if let Some(v) = search_engine {
                    self.settings.search_engine = v;
                }
                if let Some(v) = custom_search_template {
                    self.settings.custom_search_template = v;
                }
                if let Some(v) = sleep_pace {
                    self.settings.sleep_pace = v;
                }
                if theme_dirty {
                    self.update_theme();
                }
                self.webview.post_to_chrome(&HostEvent::SettingsUpdated {
                    settings: self.settings.clone(),
                });
                self.sync_layout();
                let _ = write_json_atomic(&self.paths.settings_file(), &self.settings);
            }
            UiCommand::WindowAction { action } => match action {
                WindowCommand::Minimize => minimize_window(self.hwnd),
                WindowCommand::MaximizeRestore => {
                    let is_maximized = toggle_maximize_window(self.hwnd);
                    self.webview.post_to_chrome(&HostEvent::WindowStateChanged {
                        is_maximized,
                        always_on_top: self.always_on_top,
                    });
                }
                WindowCommand::Close => close_window(self.hwnd),
            },
            UiCommand::StartWindowDrag => start_window_drag(self.hwnd),
        }
    }

    pub fn process_host_messages(&mut self) {
        for msg in drain_msgs() {
            match msg {
                HostMsg::EnvReady {
                    profile_folder,
                    env,
                    is_default,
                } => {
                    self.webview.pending_env_creating.remove(&profile_folder);
                    self.webview
                        .environments
                        .insert(profile_folder.clone(), env.clone());
                    if is_default && self.webview.chrome.is_none() {
                        let (w, h) = get_client_size(self.hwnd);
                        let rect = windows::Win32::Foundation::RECT {
                            left: 0,
                            top: 0,
                            right: w,
                            bottom: h,
                        };
                        let _ = self.webview.spawn_chrome_ui(&env, rect);
                    }
                    if let Some(queued) = self.webview.pending_tabs.remove(&profile_folder) {
                        let data_dir = self.paths.webview2_dir(&profile_folder);
                        for spawn in queued {
                            self.webview.spawn_tab(&profile_folder, &data_dir, spawn);
                        }
                    }
                }
                HostMsg::ChromeReady {
                    host_hwnd,
                    controller,
                    webview,
                } => {
                    if let Some(env) = self.webview.environments.get("default").cloned() {
                        let (w, h) = get_client_size(self.hwnd);
                        let rect = windows::Win32::Foundation::RECT {
                            left: 0,
                            top: 0,
                            right: w,
                            bottom: h,
                        };
                        let _ = self.webview.wire_chrome_ui(
                            host_hwnd,
                            controller,
                            webview,
                            &env,
                            rect,
                            self.theme.webview_chrome_color(self.settings.glass_mode),
                        );
                        self.sync_layout();
                    } else {
                        // SAFETY: Releasing orphan Chrome controller if default environment is absent.
                        unsafe {
                            let _ = controller.Close();
                        }
                        destroy_child_host_window(host_hwnd);
                    }
                }
                HostMsg::TabReady {
                    tab_id,
                    host_hwnd,
                    controller,
                    webview,
                    is_peek,
                } => {
                    if !is_peek && self.tabs.get(tab_id).is_none() {
                        self.webview.spawning_tabs.remove(&tab_id);
                        // SAFETY: Tab was closed before async WebView2 creation completed.
                        unsafe {
                            let _ = controller.Close();
                        }
                        destroy_child_host_window(host_hwnd);
                        continue;
                    }
                    let profile = if is_peek {
                        self.workspaces.active().profile_folder.clone()
                    } else {
                        self.tabs
                            .get(tab_id)
                            .and_then(|t| self.workspaces.get(&t.workspace_id))
                            .map(|w| w.profile_folder.clone())
                            .unwrap_or_else(|| String::from("default"))
                    };
                    if let Some(env) = self.webview.environments.get(&profile).cloned() {
                        let url = if is_peek {
                            self.peek_url.clone().unwrap_or_default()
                        } else {
                            self.tabs
                                .get(tab_id)
                                .map(|t| t.url.clone())
                                .unwrap_or_default()
                        };
                        let (w, h) = get_client_size(self.hwnd);
                        let dpi = window_dpi(self.hwnd);
                        let ws = self.workspaces.active().clone();
                        let (orient, ratio) = ws
                            .split
                            .as_ref()
                            .map(|s| (s.orientation, s.ratio))
                            .unwrap_or((SplitOrientation::Horizontal, 0.5));
                        let geo = compute_layout_geometry(LayoutParams {
                            client_width: w,
                            client_height: h,
                            dpi,
                            layout: self.settings.tab_layout,
                            sidebar_open: self.settings.sidebar_open,
                            sidebar_width_dip: self.settings.sidebar_width,
                            compact_top: self.settings.compact_top_bar,
                            split_orientation: orient,
                            split_ratio: ratio,
                        });
                        let spawn = PendingTabSpawn {
                            tab_id,
                            url,
                            is_private: !is_peek
                                && self.tabs.get(tab_id).is_some_and(|t| t.is_private),
                            is_peek,
                            bg_color: self.theme.webview_ground_color(),
                            bounds: if is_peek { geo.peek } else { geo.card },
                            visible: false,
                            muted: !is_peek && self.tabs.get(tab_id).is_some_and(|t| t.is_muted),
                        };
                        let _ = self
                            .webview
                            .wire_tab(&spawn, host_hwnd, controller, webview, &env);
                        self.sync_layout();
                        let overlay_active = self.shared.borrow().overlay_active;
                        if !overlay_active {
                            if is_peek && self.peek_url.is_some() {
                                if let Some(peek) = &self.webview.peek {
                                    peek.focus();
                                }
                            } else if !is_peek && self.active_tab_id() == Some(tab_id) {
                                let is_newtab = self.tabs.get(tab_id).is_some_and(|t| {
                                    t.url == "proton://newtab" || t.url == "about:blank"
                                });
                                if !is_newtab && let Some(inst) = self.webview.tabs.get(&tab_id) {
                                    inst.focus();
                                }
                            }
                        }
                    } else {
                        self.webview.spawning_tabs.remove(&tab_id);
                        // SAFETY: Releasing orphan controller when workspace environment is absent.
                        unsafe {
                            let _ = controller.Close();
                        }
                        destroy_child_host_window(host_hwnd);
                    }
                }
                HostMsg::TabSpawnFailed { tab_id } => {
                    self.webview.spawning_tabs.remove(&tab_id);
                }
                HostMsg::UiCommand(cmd) => self.handle_ui_command(cmd),
                HostMsg::Shortcut(action) => self.handle_shortcut(action),
                HostMsg::NavigationStarting { tab_id, url } => {
                    if tab_id == PEEK_VIRTUAL_TAB_ID {
                        self.peek_url = Some(url.clone());
                        self.webview.post_to_chrome(&HostEvent::PeekChanged {
                            open: true,
                            url,
                            title: self.peek_title.clone(),
                        });
                    } else if let Some(tab) = self.tabs.get_mut(tab_id) {
                        tab.is_loading = true;
                        tab.url = url.clone();
                        tab.is_secure = is_secure_url(&url);
                        tab.blocked_count = 0;
                        self.shared.borrow_mut().shield.reset_tab_count(tab_id);
                        let cloned = tab.clone();
                        self.webview
                            .post_to_chrome(&HostEvent::TabUpdated { tab: cloned });
                    }
                }
                HostMsg::NavigationCompleted {
                    tab_id,
                    can_back,
                    can_forward,
                } => {
                    if let Some(tab) = self.tabs.get_mut(tab_id) {
                        tab.is_loading = false;
                        tab.can_go_back = can_back;
                        tab.can_go_forward = can_forward;
                        if !tab.is_private {
                            record_history_visit(&mut self.history, &tab.url, &tab.title);
                        }
                        let cloned = tab.clone();
                        self.webview
                            .post_to_chrome(&HostEvent::TabUpdated { tab: cloned });
                        self.mark_session_dirty();
                    }
                }
                HostMsg::HistoryStateChanged {
                    tab_id,
                    can_back,
                    can_forward,
                } => {
                    if let Some(tab) = self.tabs.get_mut(tab_id) {
                        tab.can_go_back = can_back;
                        tab.can_go_forward = can_forward;
                        let cloned = tab.clone();
                        self.webview
                            .post_to_chrome(&HostEvent::TabUpdated { tab: cloned });
                    }
                }
                HostMsg::SourceChanged { tab_id, url } => {
                    if tab_id == PEEK_VIRTUAL_TAB_ID {
                        self.peek_url = Some(url);
                    } else if let Some(tab) = self.tabs.get_mut(tab_id) {
                        tab.url = url.clone();
                        tab.is_secure = is_secure_url(&url);
                        let cloned = tab.clone();
                        self.webview
                            .post_to_chrome(&HostEvent::TabUpdated { tab: cloned });
                    }
                }
                HostMsg::TitleChanged { tab_id, title } => {
                    if tab_id == PEEK_VIRTUAL_TAB_ID {
                        self.peek_title = title.clone();
                        self.webview.post_to_chrome(&HostEvent::PeekChanged {
                            open: true,
                            url: self.peek_url.clone().unwrap_or_default(),
                            title,
                        });
                    } else if let Some(tab) = self.tabs.get_mut(tab_id)
                        && !title.trim().is_empty()
                    {
                        tab.title = title.clone();
                        if !tab.is_private {
                            record_history_visit(&mut self.history, &tab.url, &tab.title);
                        }
                        let cloned = tab.clone();
                        self.webview
                            .post_to_chrome(&HostEvent::TabUpdated { tab: cloned });
                        self.mark_session_dirty();
                    }
                }
                HostMsg::FaviconChanged { tab_id, favicon } => {
                    if let Some(tab) = self.tabs.get_mut(tab_id) {
                        tab.favicon = favicon;
                        let cloned = tab.clone();
                        self.webview
                            .post_to_chrome(&HostEvent::TabUpdated { tab: cloned });
                    }
                }
                HostMsg::AudioChanged { tab_id, playing } => {
                    if let Some(tab) = self.tabs.get_mut(tab_id) {
                        tab.is_playing_audio = playing;
                        let cloned = tab.clone();
                        self.webview
                            .post_to_chrome(&HostEvent::TabUpdated { tab: cloned });
                    }
                }
                HostMsg::ShieldBlocked { tab_id, count } => {
                    if let Some(tab) = self.tabs.get_mut(tab_id) {
                        tab.blocked_count = count;
                        let cloned = tab.clone();
                        self.webview
                            .post_to_chrome(&HostEvent::TabUpdated { tab: cloned });
                    }
                }
                HostMsg::NewWindow { url, peek } => {
                    if peek {
                        self.open_peek(&url);
                    } else {
                        let priv_mode = self
                            .active_tab_id()
                            .and_then(|id| self.tabs.get(id))
                            .is_some_and(|t| t.is_private);
                        self.open_new_tab(Some(url), priv_mode);
                    }
                }
                HostMsg::PageVeilPicked {
                    tab_id,
                    selector,
                    label,
                    note,
                } => {
                    if let Some(url) = self.tabs.get(tab_id).map(|t| t.url.clone())
                        && let Some(host) = Url::parse(&url)
                            .ok()
                            .and_then(|u| u.host_str().and_then(normalize_host))
                    {
                        self.shared
                            .borrow_mut()
                            .curtain
                            .hide(&host, &selector, &label, &note);
                        self.webview.refresh_all_doc_scripts();
                        let curtain = self.shared.borrow().curtain.clone();
                        let _ = write_json_atomic(&self.paths.hidden_file(), &curtain);
                        self.webview.post_to_chrome(&HostEvent::Toast {
                            message: format!("Hidden on {host}: {label}"),
                        });
                    }
                }
                HostMsg::PageVeilStopped => {}
                HostMsg::DownloadUpdated(rec) => {
                    if let Some(existing) = self.downloads.iter_mut().find(|d| d.id == rec.id) {
                        *existing = rec;
                    } else {
                        self.downloads.insert(0, rec);
                        if self.downloads.len() > 200 {
                            self.downloads.truncate(200);
                        }
                    }
                    self.webview.post_to_chrome(&HostEvent::DownloadsUpdated {
                        downloads: self.downloads.clone(),
                    });
                }
                HostMsg::ExtensionsLoaded(extensions) => {
                    self.webview
                        .post_to_chrome(&HostEvent::ExtensionsUpdated { extensions });
                }
                HostMsg::ExtensionToast(message) => {
                    self.webview.post_to_chrome(&HostEvent::Toast { message });
                }
                HostMsg::InitError(err) => {
                    eprintln!("Proton WebView2 error: {err}");
                }
            }
        }
    }
}

impl WindowCallbacks for ProtonApp {
    fn on_resize(&mut self, _width: i32, _height: i32) {
        self.sync_layout();
    }

    fn on_dpi_changed(&mut self, _dpi: u32) {
        self.sync_layout();
    }

    fn on_system_theme_changed(&mut self) {
        self.update_theme();
    }

    fn on_timer(&mut self, timer_id: usize) {
        match timer_id {
            TIMER_SESSION_DEBOUNCE => {
                stop_timer(self.hwnd, TIMER_SESSION_DEBOUNCE);
                if self.session_dirty {
                    let _ = save_session(&self.paths, &self.tabs, &self.workspaces);
                    let hist_vec: Vec<&HistoryEntry> = self.history.values().collect();
                    let _ = write_json_atomic(&self.paths.history_file(), &hist_vec);
                    self.session_dirty = false;
                }
            }
            TIMER_TAB_SLEEP => {
                let mut visible = HashSet::new();
                let ws = self.workspaces.active();
                if let Some(split) = &ws.split {
                    visible.insert(split.primary_tab);
                    visible.insert(split.secondary_tab);
                } else if let Some(active) = ws.active_tab_id {
                    visible.insert(active);
                }
                let candidates = self.tabs.sleep_candidates(
                    &visible,
                    &ws.id,
                    &self.settings.keep_awake_hosts,
                    self.settings.sleep_pace,
                    self.theme.battery_saver,
                    now_unix_secs(),
                );
                for id in candidates {
                    self.sleep_tab(id);
                }
            }
            _ => {}
        }
    }

    fn on_proton_events(&mut self) {
        self.process_host_messages();
    }

    fn on_close_requested(&mut self) {
        self.flush_all_persistence();
    }
}
