# Proton Browser

A minimalist, fast, privacy-first web browser for Windows built with **Rust**, native **Win32**, and **Microsoft Edge WebView2**.

## Highlights

- **Native & Lightweight:** Single frameless Win32 host with lazy per-tab `CoreWebView2` instances and embedded Google Sans UI typography.
- **Calm, Distraction-Free UI:** Collapsible vertical sidebar or top tab bar, pinned tabs, optional **Simple Tab Titles**, persistent Back/Forward/Refresh controls, and **Liquid Glass Mode (Windows Acrylic)**.
- **Productivity Built-In:**
  - Unified Address/Search bar + `Ctrl+K` Universal Command Palette
  - Split View (two tabs side-by-side) & Link Peek preview
  - Workspaces with isolated profiles & Private Tabs
  - Automatic Tab Sleep & session restore
  - Always-on-Top Compact Mode & Portable Mode (`--portable`)
- **Privacy & Content Control:**
  - Network-level Ad & Tracker Shield (including YouTube ad-blocking & cosmetic hiding)
  - Reading Mode & Element Hider (Curtain)
- **Ecosystem Compatibility:**
  - Local bookmark import & auto-sync from Google Chrome, Microsoft Edge, and Brave
  - Unpacked Chrome/Edge MV2 & MV3 Browser Extensions (`Settings → Extensions`)

## Requirements

- Windows 10 / 11 (x64)
- Microsoft Edge WebView2 Runtime (pre-installed on Windows 11 and modern Windows 10)

## Building from Source

```powershell
cargo test
cargo build --release
```

Run in portable mode (stores profile data next to the executable in `data/`):

```powershell
.\target\release\proton.exe --portable
```

## Documentation

- [Design.md](Design.md) — Visual system, layout, and UX specifications
- [Architecture.md](Architecture.md) — Win32 host, WebView2 Z-order, and IPC architecture
- [Code.md](Code.md) — Rust coding standards and verification gates
- [Security.md](Security.md) — IPC isolation, XSS prevention, and threat model
- [Testing.md](Testing.md) — Automated and manual verification strategy
- [Plan.md](Plan.md) & [Workflow.md](Workflow.md) — Roadmap and development workflow

## License

MIT License — see [LICENSE](LICENSE) for details.
