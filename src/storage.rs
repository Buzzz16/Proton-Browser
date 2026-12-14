use std::collections::{HashMap, HashSet};
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};

use crate::address::SearchEngine;
use crate::error::{ProtonError, Result};
use crate::theme::Look;

/// Layout orientation for tabs (sidebar on left vs compact strip on top).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum TabLayout {
    #[default]
    Side,
    Top,
}

/// Idle sleep intervals matching Search Sleep.swift.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum SleepPace {
    Sooner,
    #[default]
    Normal,
    Later,
    Never,
}

impl SleepPace {
    /// Returns sleep threshold in seconds, or `None` when disabled.
    pub fn threshold_secs(self, battery_saver: bool) -> Option<u64> {
        let base = match self {
            Self::Sooner => 10 * 60,
            Self::Normal => 30 * 60,
            Self::Later => 2 * 60 * 60,
            Self::Never => return None,
        };
        if battery_saver {
            Some(base.min(10 * 60))
        } else {
            Some(base)
        }
    }
}

/// Persistent user settings stored in `settings.json`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub look: Look,
    pub tab_layout: TabLayout,
    pub sidebar_open: bool,
    pub sidebar_width: i32,
    pub compact_top_bar: bool,
    pub always_show_address_bar: bool,
    pub search_engine: SearchEngine,
    pub custom_search_template: String,
    pub shield_enabled: bool,
    pub sleep_pace: SleepPace,
    pub reduce_animations: bool,
    pub glass_mode: bool,
    pub simple_tab_titles: bool,
    pub ui_font: String,
    pub chrome_bookmark_sync: bool,
    pub paused_hosts: Vec<String>,
    pub keep_awake_hosts: Vec<String>,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            look: Look::System,
            tab_layout: TabLayout::Side,
            sidebar_open: true,
            sidebar_width: 232,
            compact_top_bar: false,
            always_show_address_bar: false,
            search_engine: SearchEngine::Google,
            custom_search_template: String::new(),
            shield_enabled: true,
            sleep_pace: SleepPace::Normal,
            reduce_animations: false,
            glass_mode: false,
            simple_tab_titles: false,
            ui_font: String::from("Google Sans"),
            chrome_bookmark_sync: false,
            paused_hosts: Vec::new(),
            keep_awake_hosts: Vec::new(),
        }
    }
}

/// Tree node for bookmarks and folders (`bookmarks.json`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BookmarkNode {
    pub id: String,
    pub title: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub url: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub children: Option<Vec<BookmarkNode>>,
}

impl BookmarkNode {
    pub fn site(id: impl Into<String>, title: impl Into<String>, url: impl Into<String>) -> Self {
        Self {
            id: id.into(),
            title: title.into(),
            url: Some(url.into()),
            children: None,
        }
    }

    pub fn folder(
        id: impl Into<String>,
        title: impl Into<String>,
        children: Vec<BookmarkNode>,
    ) -> Self {
        Self {
            id: id.into(),
            title: title.into(),
            url: None,
            children: Some(children),
        }
    }

    #[cfg(test)]
    pub fn is_folder(&self) -> bool {
        self.url.is_none()
    }
}

/// Discovered local Chromium-based browser profile containing a `Bookmarks` file.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BrowserSourceInfo {
    pub id: String,
    pub browser: String,
    pub profile: String,
    pub bookmark_count: usize,
}

/// Loaded Chromium/WebView2 unpacked browser extension metadata.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ExtensionInfo {
    pub id: String,
    pub name: String,
    pub enabled: bool,
}

/// Flattened bookmark search item.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FlatBookmark {
    pub id: String,
    pub title: String,
    pub url: String,
    pub folder_path: String,
}

/// Single visited URL record (`history.json`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct HistoryEntry {
    pub url: String,
    pub title: String,
    pub visit_count: u64,
    pub last_visited_secs: u64,
}

/// Download item status tracked for the Downloads panel (`downloads.json`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum DownloadState {
    InProgress,
    Paused,
    Completed,
    Interrupted,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DownloadRecord {
    pub id: u64,
    pub url: String,
    pub filename: String,
    pub save_path: String,
    pub bytes_received: i64,
    pub total_bytes: i64,
    pub state: DownloadState,
    pub started_at_secs: u64,
}

/// Resolved local storage locations supporting Standard (`%APPDATA%\Proton`) and Portable (`./data`) modes.
#[derive(Debug, Clone)]
pub struct DataPaths {
    pub root: PathBuf,
    pub portable: bool,
}

impl DataPaths {
    /// Detects Portable Mode (`--portable` CLI arg or `portable.flag` next to executable).
    pub fn resolve(exe_dir: Option<&Path>, force_portable: bool) -> Result<Self> {
        let portable_flag = exe_dir.is_some_and(|dir| dir.join("portable.flag").is_file());
        let portable = force_portable || portable_flag;
        let root = if portable {
            match exe_dir {
                Some(dir) => dir.join("data"),
                None => PathBuf::from("data"),
            }
        } else if let Ok(appdata) = std::env::var("APPDATA") {
            PathBuf::from(appdata).join("Proton")
        } else {
            PathBuf::from("data")
        };
        fs::create_dir_all(&root)?;
        fs::create_dir_all(root.join("webview2"))?;
        fs::create_dir_all(root.join("extensions"))?;
        Ok(Self { root, portable })
    }

    pub fn extensions_dir(&self) -> PathBuf {
        self.root.join("extensions")
    }

    pub fn settings_file(&self) -> PathBuf {
        self.root.join("settings.json")
    }

    pub fn workspaces_file(&self) -> PathBuf {
        self.root.join("workspaces.json")
    }

    pub fn session_file(&self) -> PathBuf {
        self.root.join("session.json")
    }

    pub fn bookmarks_file(&self) -> PathBuf {
        self.root.join("bookmarks.json")
    }

    pub fn history_file(&self) -> PathBuf {
        self.root.join("history.json")
    }

    pub fn hidden_file(&self) -> PathBuf {
        self.root.join("hidden.json")
    }

    pub fn custom_filters_file(&self) -> PathBuf {
        self.root.join("filters.txt")
    }

    pub fn downloads_file(&self) -> PathBuf {
        self.root.join("downloads.json")
    }

    pub fn webview2_dir(&self, profile_folder: &str) -> PathBuf {
        let safe_name: String = profile_folder
            .chars()
            .map(|c| {
                if c.is_ascii_alphanumeric() || c == '-' || c == '_' {
                    c
                } else {
                    '_'
                }
            })
            .collect();
        self.root.join("webview2").join(safe_name)
    }
}

pub fn now_unix_secs() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

/// Atomically writes bytes via `.tmp` + `.bak` preservation so interrupted writes never corrupt state.
pub fn atomic_write_with_backup(path: &Path, bytes: &[u8]) -> Result<()> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    let file_name = path
        .file_name()
        .and_then(|n| n.to_str())
        .ok_or_else(|| ProtonError::from("invalid target file name"))?;
    let tmp_path = path.with_file_name(format!("{file_name}.tmp"));
    let bak_path = path.with_file_name(format!("{file_name}.bak"));

    {
        let mut file = fs::File::create(&tmp_path)?;
        file.write_all(bytes)?;
        file.sync_all()?;
    }

    if path.is_file() {
        let _ = fs::copy(path, &bak_path);
    }

    if path.exists() {
        // On Windows, replacing an existing file atomically via rename can fail if target exists;
        // remove after backup is safely created.
        let _ = fs::remove_file(path);
    }
    fs::rename(&tmp_path, path)?;
    Ok(())
}

/// Reads JSON from primary file, automatically falling back to `.bak` if primary is unreadable or corrupt.
pub fn read_json_with_backup<T: DeserializeOwned>(path: &Path) -> Option<T> {
    if let Ok(raw) = fs::read(path)
        && let Ok(parsed) = serde_json::from_slice::<T>(&raw)
    {
        return Some(parsed);
    }
    let file_name = path.file_name()?.to_str()?;
    let bak_path = path.with_file_name(format!("{file_name}.bak"));
    let raw_bak = fs::read(bak_path).ok()?;
    serde_json::from_slice::<T>(&raw_bak).ok()
}

pub fn write_json_atomic<T: Serialize>(path: &Path, value: &T) -> Result<()> {
    let bytes = serde_json::to_vec_pretty(value)?;
    atomic_write_with_backup(path, &bytes)
}

/// Flattens bookmark tree into searchable records.
pub fn flatten_bookmarks(nodes: &[BookmarkNode]) -> Vec<FlatBookmark> {
    let mut out = Vec::new();
    flatten_rec(nodes, "", &mut out);
    out
}

fn flatten_rec(nodes: &[BookmarkNode], prefix: &str, out: &mut Vec<FlatBookmark>) {
    for node in nodes {
        if let Some(url) = &node.url {
            out.push(FlatBookmark {
                id: node.id.clone(),
                title: if node.title.trim().is_empty() {
                    crate::address::pretty_url(url)
                } else {
                    node.title.clone()
                },
                url: url.clone(),
                folder_path: prefix.to_owned(),
            });
        } else if let Some(children) = &node.children {
            let next_prefix = if prefix.is_empty() {
                node.title.clone()
            } else {
                format!("{prefix} / {}", node.title)
            };
            flatten_rec(children, &next_prefix, out);
        }
    }
}

/// Adds or updates a URL bookmark at the root level (deduplicated by URL).
pub fn upsert_bookmark(roots: &mut Vec<BookmarkNode>, title: &str, url: &str) -> bool {
    if url.trim().is_empty() {
        return false;
    }
    if contains_bookmark_url(roots, url) {
        return false;
    }
    let id = format!("bm-{}-{}", now_unix_secs(), roots.len() + 1);
    let clean_title = if title.trim().is_empty() {
        crate::address::pretty_url(url)
    } else {
        title.trim().to_owned()
    };
    roots.push(BookmarkNode::site(id, clean_title, url.trim()));
    true
}

pub fn remove_bookmark_by_id(nodes: &mut Vec<BookmarkNode>, id: &str) -> bool {
    let before = nodes.len();
    nodes.retain(|n| n.id != id);
    if nodes.len() != before {
        return true;
    }
    for node in nodes.iter_mut() {
        if let Some(children) = &mut node.children
            && remove_bookmark_by_id(children, id)
        {
            return true;
        }
    }
    false
}

pub fn contains_bookmark_url(nodes: &[BookmarkNode], url: &str) -> bool {
    nodes.iter().any(|n| {
        n.url.as_deref() == Some(url)
            || n.children
                .as_deref()
                .is_some_and(|c| contains_bookmark_url(c, url))
    })
}

/// Exports bookmarks in Netscape Bookmark HTML format compatible with Chrome/Firefox/Edge.
pub fn export_bookmarks_html(nodes: &[BookmarkNode]) -> String {
    let mut out = String::from(
        "<!DOCTYPE NETSCAPE-Bookmark-file-1>\n<META HTTP-EQUIV=\"Content-Type\" CONTENT=\"text/html; charset=UTF-8\">\n<TITLE>Proton Bookmarks</TITLE>\n<H1>Bookmarks</H1>\n<DL><p>\n",
    );
    write_bookmark_html_items(nodes, 1, &mut out);
    out.push_str("</DL><p>\n");
    out
}

fn write_bookmark_html_items(nodes: &[BookmarkNode], depth: usize, out: &mut String) {
    let indent = "  ".repeat(depth);
    for node in nodes {
        if let Some(url) = &node.url {
            out.push_str(&format!(
                "{indent}<DT><A HREF=\"{}\">{}</A>\n",
                html_escape(url),
                html_escape(&node.title)
            ));
        } else {
            out.push_str(&format!(
                "{indent}<DT><H3>{}</H3>\n{indent}<DL><p>\n",
                html_escape(&node.title)
            ));
            if let Some(children) = &node.children {
                write_bookmark_html_items(children, depth + 1, out);
            }
            out.push_str(&format!("{indent}</DL><p>\n"));
        }
    }
}

fn html_escape(input: &str) -> String {
    input
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

fn collect_bookmark_urls(nodes: &[BookmarkNode], out: &mut HashSet<String>) {
    for node in nodes {
        if let Some(url) = &node.url {
            out.insert(url.clone());
        } else if let Some(children) = &node.children {
            collect_bookmark_urls(children, out);
        }
    }
}

fn chromium_profile_candidates() -> Vec<(String, String, String, PathBuf)> {
    let Some(local) = std::env::var_os("LOCALAPPDATA").filter(|v| !v.is_empty()) else {
        return Vec::new();
    };
    let base = PathBuf::from(local);
    let specs = [
        (
            "chrome",
            "Google Chrome",
            base.join("Google").join("Chrome").join("User Data"),
        ),
        (
            "edge",
            "Microsoft Edge",
            base.join("Microsoft").join("Edge").join("User Data"),
        ),
        (
            "brave",
            "Brave",
            base.join("BraveSoftware")
                .join("Brave-Browser")
                .join("User Data"),
        ),
    ];
    let mut found = Vec::new();
    for (prefix, browser_name, user_data_dir) in specs {
        let Ok(entries) = fs::read_dir(&user_data_dir) else {
            continue;
        };
        let mut profiles: Vec<PathBuf> = entries
            .filter_map(|e| e.ok().map(|x| x.path()))
            .filter(|p| p.is_dir())
            .filter(|p| {
                p.file_name()
                    .and_then(|n| n.to_str())
                    .is_some_and(|n| n == "Default" || n.starts_with("Profile "))
            })
            .collect();
        profiles.sort();
        for prof_dir in profiles {
            let bm_file = prof_dir.join("Bookmarks");
            if bm_file.is_file() {
                let profile = prof_dir
                    .file_name()
                    .and_then(|n| n.to_str())
                    .unwrap_or("Default")
                    .to_owned();
                let id = format!("{prefix}:{profile}");
                found.push((id, browser_name.to_owned(), profile, bm_file));
            }
        }
    }
    found
}

fn count_chromium_node_urls(val: &serde_json::Value) -> usize {
    match val.get("type").and_then(|v| v.as_str()) {
        Some("url") => usize::from(
            val.get("url")
                .and_then(|u| u.as_str())
                .is_some_and(|s| !s.trim().is_empty()),
        ),
        _ => val
            .get("children")
            .and_then(|c| c.as_array())
            .map(|arr| arr.iter().map(count_chromium_node_urls).sum())
            .unwrap_or(0),
    }
}

/// Scans standard Windows Chromium browser locations (`Chrome`, `Edge`, `Brave`) for bookmarks.
pub fn detect_bookmark_sources() -> Vec<BrowserSourceInfo> {
    let mut out = Vec::new();
    for (id, browser, profile, path) in chromium_profile_candidates() {
        let Ok(raw) = fs::read_to_string(&path) else {
            continue;
        };
        let Ok(root_val) = serde_json::from_str::<serde_json::Value>(&raw) else {
            continue;
        };
        let Some(roots) = root_val.get("roots").and_then(|r| r.as_object()) else {
            continue;
        };
        let count: usize = ["bookmark_bar", "other", "synced"]
            .iter()
            .filter_map(|k| roots.get(*k))
            .map(count_chromium_node_urls)
            .sum();
        if count > 0 {
            out.push(BrowserSourceInfo {
                id,
                browser,
                profile,
                bookmark_count: count,
            });
        }
    }
    out
}

fn merge_chromium_node(
    val: &serde_json::Value,
    seen: &mut HashSet<String>,
    dest: &mut Vec<BookmarkNode>,
    seq: &mut usize,
    stamp: u64,
) -> usize {
    let node_type = val.get("type").and_then(|t| t.as_str()).unwrap_or("");
    if node_type == "url" {
        let Some(url) = val
            .get("url")
            .and_then(|u| u.as_str())
            .map(str::trim)
            .filter(|s| !s.is_empty())
        else {
            return 0;
        };
        if !seen.insert(url.to_owned()) {
            return 0;
        }
        let raw_title = val
            .get("name")
            .and_then(|n| n.as_str())
            .unwrap_or("")
            .trim();
        let title = if raw_title.is_empty() {
            crate::address::pretty_url(url)
        } else {
            raw_title.to_owned()
        };
        *seq += 1;
        dest.push(BookmarkNode::site(
            format!("imp-{stamp}-{}", *seq),
            title,
            url,
        ));
        return 1;
    }

    let Some(children) = val.get("children").and_then(|c| c.as_array()) else {
        return 0;
    };
    let folder_title = val
        .get("name")
        .and_then(|n| n.as_str())
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or("Imported Folder");

    let mut sub_added = 0usize;
    if let Some(existing_folder) = dest
        .iter_mut()
        .find(|n| n.url.is_none() && n.title == folder_title)
    {
        let target_children = existing_folder.children.get_or_insert_with(Vec::new);
        for child in children {
            sub_added += merge_chromium_node(child, seen, target_children, seq, stamp);
        }
        return sub_added;
    }

    let mut new_children = Vec::new();
    for child in children {
        sub_added += merge_chromium_node(child, seen, &mut new_children, seq, stamp);
    }
    if !new_children.is_empty() {
        *seq += 1;
        dest.push(BookmarkNode::folder(
            format!("impf-{stamp}-{}", *seq),
            folder_title,
            new_children,
        ));
    }
    sub_added
}

/// Parses a Chromium `Bookmarks` JSON payload and merges unseen URLs into `target_roots`.
pub fn merge_chromium_bookmarks_str(
    raw: &str,
    folder_title: &str,
    target_roots: &mut Vec<BookmarkNode>,
) -> Result<usize> {
    let val: serde_json::Value = serde_json::from_str(raw)?;
    let roots = val
        .get("roots")
        .and_then(|r| r.as_object())
        .ok_or_else(|| ProtonError::from("Invalid Chromium Bookmarks JSON: missing roots"))?;

    let mut seen = HashSet::new();
    collect_bookmark_urls(target_roots, &mut seen);
    let stamp = now_unix_secs();
    let mut seq = 0usize;
    let mut added = 0usize;

    let mut bucket = if let Some(existing_idx) = target_roots
        .iter()
        .position(|n| n.url.is_none() && n.title == folder_title)
    {
        target_roots[existing_idx]
            .children
            .take()
            .unwrap_or_default()
    } else {
        Vec::new()
    };

    for key in ["bookmark_bar", "other", "synced"] {
        if let Some(root_node) = roots.get(key) {
            added += merge_chromium_node(root_node, &mut seen, &mut bucket, &mut seq, stamp);
        }
    }

    if let Some(existing_idx) = target_roots
        .iter()
        .position(|n| n.url.is_none() && n.title == folder_title)
    {
        target_roots[existing_idx].children = Some(bucket);
    } else if !bucket.is_empty() {
        seq += 1;
        target_roots.push(BookmarkNode::folder(
            format!("impf-{stamp}-{seq}"),
            folder_title,
            bucket,
        ));
    }

    Ok(added)
}

/// Imports unseen bookmarks from a discovered source ID (`chrome:Default`, `edge:Default`, etc.).
pub fn import_bookmarks_from_source(
    source_id: &str,
    target_roots: &mut Vec<BookmarkNode>,
) -> Result<usize> {
    let (_, browser, profile, path) = chromium_profile_candidates()
        .into_iter()
        .find(|(id, _, _, _)| id == source_id)
        .ok_or_else(|| ProtonError::from(format!("Browser source not found: {source_id}")))?;
    let raw = fs::read_to_string(&path)?;
    let label = format!("{browser} ({profile})");
    merge_chromium_bookmarks_str(&raw, &label, target_roots)
}

/// One-way sync of new bookmarks from all local Google Chrome profiles into `target_roots`.
pub fn sync_all_chrome_bookmarks(target_roots: &mut Vec<BookmarkNode>) -> usize {
    let mut total = 0usize;
    for (id, browser, profile, path) in chromium_profile_candidates() {
        if !id.starts_with("chrome:") {
            continue;
        }
        if let Ok(raw) = fs::read_to_string(&path)
            && let Ok(n) =
                merge_chromium_bookmarks_str(&raw, &format!("{browser} ({profile})"), target_roots)
        {
            total += n;
        }
    }
    total
}

/// Updates or inserts a visit into the in-memory history map (capped to prevent unbounded growth).
pub fn record_history_visit(entries: &mut HashMap<String, HistoryEntry>, url: &str, title: &str) {
    if !(url.starts_with("http://") || url.starts_with("https://")) {
        return;
    }
    let now = now_unix_secs();
    if let Some(existing) = entries.get_mut(url) {
        existing.visit_count = existing.visit_count.saturating_add(1);
        existing.last_visited_secs = now;
        if !title.trim().is_empty() {
            existing.title = title.trim().to_owned();
        }
    } else {
        if entries.len() >= 10_000
            && let Some(oldest_key) = entries
                .iter()
                .min_by_key(|(_, e)| e.last_visited_secs)
                .map(|(k, _)| k.clone())
        {
            entries.remove(&oldest_key);
        }
        entries.insert(
            url.to_owned(),
            HistoryEntry {
                url: url.to_owned(),
                title: if title.trim().is_empty() {
                    crate::address::pretty_url(url)
                } else {
                    title.trim().to_owned()
                },
                visit_count: 1,
                last_visited_secs: now,
            },
        );
    }
}

/// Clears history entries newer than `since_secs` (or all if `since_secs == 0`).
pub fn clear_history_since(entries: &mut HashMap<String, HistoryEntry>, since_secs: u64) {
    if since_secs == 0 {
        entries.clear();
    } else {
        entries.retain(|_, v| v.last_visited_secs < since_secs);
    }
}

/// Returns sorted history entries (most recent first), optionally filtered by query.
pub fn query_history(
    entries: &HashMap<String, HistoryEntry>,
    query: &str,
    limit: usize,
) -> Vec<HistoryEntry> {
    let q = query.trim().to_ascii_lowercase();
    let mut seen_urls = HashSet::new();
    let mut list: Vec<HistoryEntry> = entries
        .values()
        .filter(|e| {
            if !seen_urls.insert(&e.url) {
                return false;
            }
            if q.is_empty() {
                true
            } else {
                e.title.to_ascii_lowercase().contains(&q) || e.url.to_ascii_lowercase().contains(&q)
            }
        })
        .cloned()
        .collect();
    list.sort_by_key(|a| std::cmp::Reverse(a.last_visited_secs));
    list.truncate(limit);
    list
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn portable_mode_resolves_to_local_data_dir() {
        let tmp = std::env::temp_dir().join(format!("proton-test-portable-{}", now_unix_secs()));
        let _ = fs::create_dir_all(&tmp);
        fs::write(tmp.join("portable.flag"), b"").ok();

        let paths = DataPaths::resolve(Some(&tmp), false).expect("resolve portable");
        assert!(paths.portable);
        assert_eq!(paths.root, tmp.join("data"));
        assert!(paths.root.join("webview2").is_dir());

        let _ = fs::remove_dir_all(&tmp);
    }

    #[test]
    fn atomic_write_recovers_from_corrupt_primary_using_backup() {
        let tmp = std::env::temp_dir().join(format!("proton-test-backup-{}", now_unix_secs()));
        let _ = fs::create_dir_all(&tmp);
        let file = tmp.join("settings.json");

        let s1 = Settings {
            sidebar_width: 280,
            ..Settings::default()
        };
        write_json_atomic(&file, &s1).expect("write v1");

        let s2 = Settings {
            sidebar_width: 310,
            ..Settings::default()
        };
        write_json_atomic(&file, &s2).expect("write v2 creates bak of v1");

        fs::write(&file, b"{broken json").expect("corrupt primary");
        let recovered: Settings = read_json_with_backup(&file).expect("recover from .bak");
        assert_eq!(recovered.sidebar_width, 280);

        let _ = fs::remove_dir_all(&tmp);
    }

    #[test]
    fn bookmark_tree_and_history_operations_work() {
        let mut roots = vec![BookmarkNode::folder(
            "f1",
            "Dev",
            vec![BookmarkNode::site("s1", "Docs", "https://docs.rs")],
        )];
        assert!(roots[0].is_folder());
        assert!(upsert_bookmark(
            &mut roots,
            "Rust",
            "https://www.rust-lang.org"
        ));
        assert!(!upsert_bookmark(
            &mut roots,
            "Rust Dup",
            "https://www.rust-lang.org"
        ));
        assert_eq!(flatten_bookmarks(&roots).len(), 2);
        let html = export_bookmarks_html(&roots);
        assert!(html.contains("https://www.rust-lang.org"));
        assert!(html.contains("<H3>Dev</H3>"));

        let mut history = HashMap::new();
        record_history_visit(&mut history, "https://example.com", "Example");
        record_history_visit(&mut history, "https://example.com", "Example Updated");
        let results = query_history(&history, "example", 10);
        assert_eq!(results.len(), 1);
        assert_eq!(results[0].visit_count, 2);
    }

    #[test]
    fn imports_and_deduplicates_chromium_bookmarks_json() {
        let sample = r#"{
          "roots": {
            "bookmark_bar": {
              "type": "folder",
              "name": "Bookmarks bar",
              "children": [
                { "type": "url", "name": "Rust", "url": "https://www.rust-lang.org/" },
                {
                  "type": "folder",
                  "name": "Dev",
                  "children": [
                    { "type": "url", "name": "Docs.rs", "url": "https://docs.rs/" }
                  ]
                }
              ]
            },
            "other": {
              "type": "folder",
              "name": "Other bookmarks",
              "children": [
                { "type": "url", "name": "Duplicate", "url": "https://docs.rs/" }
              ]
            }
          }
        }"#;
        let mut roots = Vec::new();
        let added = merge_chromium_bookmarks_str(sample, "Google Chrome (Default)", &mut roots)
            .expect("first chrome import");
        assert_eq!(added, 2);
        assert_eq!(flatten_bookmarks(&roots).len(), 2);

        let added_again =
            merge_chromium_bookmarks_str(sample, "Google Chrome (Default)", &mut roots)
                .expect("idempotent re-sync");
        assert_eq!(added_again, 0);
        assert_eq!(flatten_bookmarks(&roots).len(), 2);
    }
}
