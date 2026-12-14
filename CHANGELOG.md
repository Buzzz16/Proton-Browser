# Changelog

All notable changes to **Proton Browser** are documented in this file.

The format follows [Keep a Changelog](https://keepachangelog.com/en/1.1.0/), and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

---

## [Unreleased]

- Future improvements and fixes will be recorded here before each tagged release.

---

## [0.1.0] — 2026-12-15

Initial public Windows release of **Proton Browser** (Rust + Native Win32 + Microsoft Edge WebView2).

### Added
- **Core Native Browser Shell:** Single frameless Win32 host with lazy per-tab `CoreWebView2` instances, dedicated child Z-order containers (`ProtonWebHost`), and embedded `proton.ico` application resource.
- **Calm, Minimalist UI:**
  - Collapsible & resizable left sidebar (or optional Top Tab Bar), pinned tabs, and narrow icon-only sidebar mode with centered tab favicons.
  - **Liquid Glass Mode (Windows 11 Acrylic):** Translucent frosted glass chrome with specular rims revealing background apps behind Proton.
  - **Simple Tab Titles:** Optional concise site-name tab titles (`YouTube`, `GitHub`, etc.).
  - **Custom UI Font:** Embedded offline Google Sans default with preset selector and custom Windows font input in Settings.
  - **Fluent Overlay & Slim Scrollbars:** Native Windows 11 Fluent Overlay scrollbars on web pages and slim 6px pill scrollbars in Proton UI.
- **Navigation & Productivity:**
  - Unified top URL/address bar above the page stage + `Ctrl+K` Universal Command Palette.
  - Internal `proton://` URLs (`proton://extensions`, `proton://settings`, `proton://bookmarks`, `proton://history`, `proton://downloads`).
  - Split View (horizontal/vertical), Link Peek preview, Automatic Tab Sleep, Always-on-Top Compact Mode, Portable Mode (`--portable`), and isolated Workspaces (header chip auto-hides when only one workspace exists).
- **Privacy & Content Control:**
  - Network-level Ad & Tracker Shield with YouTube ad-blocking and cosmetic hiding.
  - Reading Mode and Element Hider (Curtain).
- **Ecosystem & Distribution:**
  - Local Chromium Bookmark Import & Auto-Sync (Google Chrome, Microsoft Edge, Brave).
  - Unpacked Chrome/Edge MV2 & MV3 Browser Extensions manager (`proton://extensions`).
  - Windows Setup Installer (`ProtonSetup-x64.exe` via Inno Setup 6), Portable ZIP (`Proton-windows-x64.zip`), and `SHA256SUMS.txt` automated via GitHub Actions.

### Fixed
- Resolved Win32 child HWND Z-order occlusion so web pages render cleanly above Chrome UI.
- Prevented duplicate Back/Forward/Refresh buttons when the sidebar is expanded (stage bar navigation now appears only when the sidebar is collapsed or narrow).
- Fixed narrow sidebar flex layout so open tab favicons remain visible when dragged to minimum width.
- Prevented duplicate history visit counts on `HistoryChanged` events.
