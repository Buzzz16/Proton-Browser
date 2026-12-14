use serde::{Deserialize, Serialize};

use crate::commands::PaletteItem;
use crate::curtain::VeilRule;
use crate::storage::{
    BookmarkNode, BrowserSourceInfo, DownloadRecord, ExtensionInfo, HistoryEntry, Settings,
    TabLayout,
};
use crate::tabs::TabRecord;
use crate::theme::{Look, ThemeSnapshot};
use crate::workspaces::{SplitOrientation, Workspace, WorkspaceColor};

/// Commands sent from Chrome UI WebView2 to Rust Win32 Host.
#[derive(Debug, Clone, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum UiCommand {
    UiReady,
    Navigate {
        query: String,
        #[serde(default)]
        new_tab: bool,
    },
    ActivateTab {
        id: u64,
    },
    NewTab {
        #[serde(default)]
        url: Option<String>,
        #[serde(default)]
        private: bool,
    },
    CloseTab {
        id: u64,
    },
    ReopenClosedTab,
    PinTab {
        id: u64,
        pinned: bool,
    },
    RenameTab {
        id: u64,
        name: Option<String>,
    },
    MoveTab {
        id: u64,
        index: usize,
    },
    DuplicateTab {
        id: u64,
    },
    ToggleMuteTab {
        id: u64,
    },
    ToggleKeepAwake {
        id: u64,
    },
    SleepTab {
        id: u64,
    },
    NavBack,
    NavForward,
    NavReload {
        #[serde(default)]
        hard: bool,
    },
    ToggleReader,
    ToggleVeilPicker,
    RestoreVeil {
        host: String,
        selector: String,
    },
    RestoreAllVeils {
        host: String,
    },
    ToggleShieldSite {
        host: String,
    },
    UpdateCustomFilters {
        text: String,
    },
    CopyCleanLink {
        #[serde(default)]
        url: Option<String>,
    },
    ToggleSplit {
        #[serde(default)]
        tab_a: Option<u64>,
        #[serde(default)]
        tab_b: Option<u64>,
        #[serde(default)]
        orientation: SplitOrientation,
    },
    FocusSplitPane {
        tab_id: u64,
    },
    ResizeSplit {
        ratio: f64,
    },
    SwapSplit,
    SeparateSplit,
    SwitchWorkspace {
        id: String,
    },
    CreateWorkspace {
        name: String,
        color: WorkspaceColor,
        icon: String,
    },
    DeleteWorkspace {
        id: String,
    },
    OpenPeek {
        url: String,
    },
    PromotePeekToTab,
    ClosePeek,
    ToggleAlwaysOnTop,
    ToggleSidebar,
    ResizeSidebar {
        width: i32,
    },
    ToggleLayout,
    SetOverlayActive {
        active: bool,
    },
    QueryPalette {
        query: String,
    },
    ExecuteAction {
        action: String,
    },
    BookmarkCurrent,
    ImportBrowserBookmarks {
        source_id: String,
    },
    RefreshBrowserSources,
    LoadExtension {
        folder_path: String,
    },
    ToggleExtension {
        id: String,
        enabled: bool,
    },
    RemoveExtension {
        id: String,
    },
    RefreshExtensions,
    OpenExtensionsFolder,
    AddBookmark {
        title: String,
        url: String,
    },
    RemoveBookmark {
        id: String,
    },
    ExportBookmarksHtml,
    QueryHistory {
        query: String,
    },
    ClearHistory {
        range: String,
    },
    OpenDownloadFolder {
        path: String,
    },
    UpdateSettings {
        #[serde(default)]
        look: Option<Look>,
        #[serde(default)]
        tab_layout: Option<TabLayout>,
        #[serde(default)]
        always_show_address_bar: Option<bool>,
        #[serde(default)]
        compact_top_bar: Option<bool>,
        #[serde(default)]
        shield_enabled: Option<bool>,
        #[serde(default)]
        reduce_animations: Option<bool>,
        #[serde(default)]
        glass_mode: Option<bool>,
        #[serde(default)]
        simple_tab_titles: Option<bool>,
        #[serde(default)]
        ui_font: Option<String>,
        #[serde(default)]
        chrome_bookmark_sync: Option<bool>,
        #[serde(default)]
        search_engine: Option<crate::address::SearchEngine>,
        #[serde(default)]
        custom_search_template: Option<String>,
        #[serde(default)]
        sleep_pace: Option<crate::storage::SleepPace>,
    },
    WindowAction {
        action: WindowCommand,
    },
    StartWindowDrag,
}

#[derive(Debug, Clone, Copy, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum WindowCommand {
    Minimize,
    MaximizeRestore,
    Close,
}

/// Incremental and snapshot events sent from Rust Win32 Host to Chrome UI WebView2.
#[derive(Debug, Clone, Serialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum HostEvent {
    InitState {
        theme: ThemeSnapshot,
        settings: Settings,
        workspaces: Vec<Workspace>,
        active_workspace_id: String,
        tabs: Vec<TabRecord>,
        active_tab_id: Option<u64>,
        bookmarks: Vec<BookmarkNode>,
        bookmark_sources: Vec<BrowserSourceInfo>,
        downloads: Vec<DownloadRecord>,
        custom_filters: String,
        portable_mode: bool,
        always_on_top: bool,
        is_maximized: bool,
    },
    BrowserSourcesUpdated {
        sources: Vec<BrowserSourceInfo>,
    },
    ExtensionsUpdated {
        extensions: Vec<ExtensionInfo>,
    },
    ThemeChanged {
        theme: ThemeSnapshot,
    },
    SettingsUpdated {
        settings: Settings,
    },
    WorkspacesUpdated {
        workspaces: Vec<Workspace>,
        active_workspace_id: String,
        tabs: Vec<TabRecord>,
        active_tab_id: Option<u64>,
    },
    TabCreated {
        tab: TabRecord,
    },
    TabUpdated {
        tab: TabRecord,
    },
    TabActivated {
        id: u64,
    },
    TabClosed {
        id: u64,
        next_active_id: Option<u64>,
    },
    BookmarksUpdated {
        bookmarks: Vec<BookmarkNode>,
    },
    HistoryResults {
        entries: Vec<HistoryEntry>,
    },
    DownloadsUpdated {
        downloads: Vec<DownloadRecord>,
    },
    PaletteResults {
        items: Vec<PaletteItem>,
    },
    SiteInfo {
        host: String,
        shield_paused: bool,
        blocked_count: u64,
        veils: Vec<VeilRule>,
    },
    PeekChanged {
        open: bool,
        url: String,
        title: String,
    },
    UiOverlayCommand {
        command: OverlayCommand,
    },
    WindowStateChanged {
        is_maximized: bool,
        always_on_top: bool,
    },
    Toast {
        message: String,
    },
}

#[derive(Debug, Clone, Copy, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum OverlayCommand {
    OpenAddress,
    OpenPalette,
    OpenBookmarks,
    OpenHistory,
    OpenDownloads,
    OpenExtensions,
    OpenSettings,
    OpenSiteCard,
    CloseOverlays,
    AddressShake,
}
