# Proton Browser

A minimalist, fast, privacy-first web browser for Windows built with **Rust**, native **Win32**, and **Microsoft Edge WebView2**.

[![Build & Release Proton](https://github.com/Buzzz16/Proton-Browser/actions/workflows/release.yml/badge.svg)](https://github.com/Buzzz16/Proton-Browser/actions/workflows/release.yml)
[![License: MIT](https://img.shields.io/badge/License-MIT-blue.svg)](LICENSE)

---

## Download & Install (Windows x64)

Download the latest release from the **[GitHub Releases](https://github.com/Buzzz16/Proton-Browser/releases)** page:

1. **Standard Installer (Recommended):** Download and run `ProtonSetup-x64.exe` — installs per-user (no Admin UAC required), adds Start Menu & Desktop shortcuts, and registers a clean Windows Uninstaller.
2. **Portable Edition:** Download `Proton-windows-x64.zip`, extract it, and run `proton.exe --portable` (stores profile data next to the executable in `data/`).
3. **Verify Integrity (SHA-256):**
   ```powershell
   Get-FileHash .\ProtonSetup-x64.exe -Algorithm SHA256
   ```
   Compare the output against `SHA256SUMS.txt` attached to the release.

> **Requirement:** Windows 10 / 11 (x64) with Microsoft Edge WebView2 Runtime (pre-installed on Windows 11 and modern Windows 10).

---

## Highlights

- **Native & Lightweight:** Frameless Win32 host with lazy per-tab `CoreWebView2` instances and embedded application icon.
- **Calm, Distraction-Free UI:**
  - Collapsible vertical sidebar (including narrow icon-only mode) or Top Tab Bar (`Ctrl+Shift+S`).
  - **Liquid Glass Mode (Windows 11 Acrylic):** Translucent frosted glass chrome with specular rims revealing background apps behind Proton.
  - **Custom UI Font:** Offline Google Sans default, plus preset & custom Windows font selection in Settings.
  - **Simple Tab Titles:** Optional concise site names (`YouTube`, `GitHub`, etc.) on tabs.
  - **Fluent Overlay & Slim Scrollbars:** Native Windows 11 Fluent Overlay scrollbars on web pages and slim pill scrollbars in the UI.
- **Productivity Built-In:**
  - Unified Address/Search bar (`Ctrl+L`) & Universal Command Palette (`Ctrl+K`)
  - Split View (two tabs side-by-side) & Link Peek preview
  - Isolated Workspaces & Private Tabs
  - Automatic Tab Sleep & session restore
  - Always-on-Top Compact Mode & Portable Mode (`--portable`)
- **Privacy & Content Control:**
  - Network-level Ad & Tracker Shield (including YouTube ad-blocking & cosmetic hiding)
  - Reading Mode (`Ctrl+Shift+R`) & Element Hider / Curtain (`Ctrl+Shift+H`)
- **Ecosystem Compatibility:**
  - Local bookmark import & auto-sync from Google Chrome, Microsoft Edge, and Brave
  - Unpacked Chrome/Edge MV2 & MV3 Browser Extensions (`proton://extensions`)

---

## Internal `proton://` Pages

Type any of these directly in the address bar:

| Address | Action |
|---|---|
| `proton://extensions` | Open Browser Extensions manager (load/toggle/remove unpacked MV2/MV3 extensions) |
| `proton://settings` | Open Proton Settings |
| `proton://bookmarks` | Open Bookmarks & Chrome/Edge/Brave import |
| `proton://history` | Open Browsing History |
| `proton://downloads` | Open Downloads manager |

---

## Key Keyboard Shortcuts

| Shortcut | Action |
|---|---|
| `Ctrl+L` | Focus Address / Search bar |
| `Ctrl+K` | Open Universal Command Palette |
| `Ctrl+T` / `Ctrl+W` | New Tab / Close Tab |
| `Ctrl+S` | Fold / Unfold Sidebar |
| `Ctrl+Shift+S` | Switch Sidebar / Top Tab Bar |
| `Ctrl+Shift+R` | Toggle Reading Mode |
| `Ctrl+Shift+H` | Toggle Element Hider (Curtain) |
| `Ctrl+Shift+B` | Bookmark Current Page |
| `Ctrl+,` | Open Settings |

---

## Building from Source

```powershell
cargo fmt --check
cargo clippy --all-targets -- -D warnings
cargo test
cargo build --release
```

### Creating a New Release

1. Update version in `Cargo.toml`, `installer/ProtonSetup.iss`, and document changes in [CHANGELOG.md](CHANGELOG.md).
2. Commit and push to `main`, then create and push a semantic version tag:
   ```powershell
   git tag v0.1.0
   git push origin v0.1.0
   ```
3. GitHub Actions automatically runs tests, builds `ProtonSetup-x64.exe`, `Proton-windows-x64.zip`, and `SHA256SUMS.txt`, and publishes the GitHub Release.

---

## Documentation

- [CHANGELOG.md](CHANGELOG.md) — Version-by-version release history
- [Design.md](Design.md) — Visual system, layout, and UX specifications
- [Architecture.md](Architecture.md) — Win32 host, WebView2 Z-order, and IPC architecture
- [Code.md](Code.md) — Rust coding standards and verification gates
- [Security.md](Security.md) — IPC isolation, XSS prevention, and threat model
- [Testing.md](Testing.md) — Automated and manual verification strategy
- [Plan.md](Plan.md) & [Workflow.md](Workflow.md) — Roadmap and development workflow

## License

MIT License — see [LICENSE](LICENSE) for details.
