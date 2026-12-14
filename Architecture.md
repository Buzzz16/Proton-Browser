# Proton — System Architecture (`Architecture.md`)

Dokumen ini menjelaskan arsitektur teknis **Proton** di Windows: model proses, protokol komunikasi IPC antara host Rust dan UI Chrome, siklus hidup tab WebView2, serta skema penyimpanan data lokal.

---

## 1. Gambaran Besar Komponen

Proton memisahkan tanggung jawab menjadi tiga lapisan dalam satu proses host Rust yang ringan:

1. **Native Win32 Host (`window.rs`, `app.rs`):**
   - Mengelola 1 jendela *frameless* utama (`HWND`), area drag/resize (`WM_NCHITTEST`), sudut membulat DWM, sinkronisasi tema Windows (`WM_SETTINGCHANGE`), Always-on-Top (`HWND_TOPMOST`), dan loop pesan STA (`GetMessageW` / `DispatchMessageW`).
   - Memposisikan bounds (`RECT`) dari Chrome UI WebView2 dan instance `CoreWebView2` tab yang sedang terlihat (tunggal, Split View, maupun Link Peek).
2. **Chrome UI Layer (`ui/` di dalam 1 `CoreWebView2` khusus):**
   - Merender sidebar/top bar, pinned tabs, address/command palette (`Ctrl+L` / `Ctrl+K`), kontrol jendela, serta panel Bookmarks, History, Downloads, dan Settings.
   - Aset `ui/` dimuat dari memori melalui `include_str!` / `WebResourceRequested` virtual host (`https://proton.ui/`) sehingga tidak butuh server HTTP lokal dan bebas *file path leak*.
3. **Tab Engine Pool (`webview.rs`):**
   - Mengelola multi-instance `CoreWebView2Controller` untuk halaman web nyata.
   - Menggunakan beberapa `CoreWebView2Environment` / `CoreWebView2Profile` sesuai kebutuhan isolasi (Default, Private Mode, dan Workspace terisolasi).

---

## 2. Alur Komunikasi IPC (Rust Host ↔ Chrome UI)

Komunikasi bersifat asinkron, satu arah per pesan, dan berbasis JSON terstruktur melalui `PostWebMessageAsJson` dan `WebMessageReceived`:

- **Chrome UI → Rust Host (`UiCommand`):**
  - Navigasi & Tab: `Navigate { query, new_tab }`, `ActivateTab { id }`, `CloseTab { id }`, `PinTab { id, pinned }`, `DuplicateTab { id }`, `MoveTab { id, index }`
  - Kontrol Halaman: `GoBack`, `GoForward`, `Reload { hard }`, `ToggleReader`, `ToggleElementHider`, `CopyCleanLink`
  - Multitasking & Workspace: `SwitchWorkspace { id }`, `CreateWorkspace { name, color }`, `ToggleSplit { tab_a, tab_b, orientation }`, `OpenPeek { url }`, `ToggleAlwaysOnTop`
  - Utilitas & Window: `WindowAction { Minimize | Maximize | Close }`, `ResizeSidebar { width }`, `ToggleSidebar`, `ToggleLayoutMode`, `OpenPanel { kind }`, `UpdateSettings { patch }`
- **Rust Host → Chrome UI (`HostEvent`):**
  - Sinkronisasi Awal: `InitState { workspaces, active_workspace, tabs_summary, settings, theme }`
  - Event Delta Tab: `TabCreated`, `TabUpdated { id, title, url, favicon, is_loading, is_audio, security }`, `TabActivated { id }`, `TabSlept { id }`, `TabWoken { id }`, `TabClosed { id }`
  - Event Jendela & Fitur: `ThemeChanged`, `ShieldBlockedCount { tab_id, count }`, `OverlayCommand { OpenAddress | OpenPalette | ShowDownloads | ... }`, `AddressShake`, `DownloadUpdated`

---

## 3. Siklus Hidup Tab (*Lazy → Active → Sleeping → Closed*)

Mengadopsi efisiensi memori `Search` untuk puluhan hingga ratusan tab:

1. **Lazy (Dari Session Restore / Background):**
   - Hanya menyimpan metadata ringan (`id`, `url`, `title`, `favicon`, `scroll_y`, `workspace_id`, `pinned`).
   - `CoreWebView2Controller` bernilai `None` — nol RAM proses renderer WebView2.
2. **Active (Visible):**
   - Dibuat saat pengguna pertama kali mengklik tab tersebut.
   - Diberi `DefaultBackgroundColor` sesuai tema aktif, dipasang listener (`NavigationStarting`, `WebResourceRequested` untuk Ad-Blocker, `AcceleratorKeyPressed`, `DocumentTitleChanged`, dll.), serta skrip `document-start` untuk Element Hider (`curtain.rs`).
3. **Sleeping (Dormant):**
   - Jika tab tidak aktif melebihi batas waktu idle (dan tidak di-*Keep Awake* atau memutar audio), posisi scroll disimpan, `EventRegistrationToken` dilepas, dan `controller.Close()` dipanggil agar RAM renderer dibebaskan ke OS.
   - Saat diklik kembali, controller dibuat ulang ke URL terakhir dan menggulirkan halaman ke `scroll_y` yang tersimpan.
4. **Closed:**
   - Metadata dipindahkan sementara ke stack *Recently Closed* (`Ctrl+Shift+T`), lalu token & controller ditutup total.

---

## 4. Isolasi Profil & Penyimpanan Data Lokal

### Resolusi Direktori Data
- **Portable Mode:** Aktif jika argumen `--portable` diberikan atau file `portable.flag` berada di folder yang sama dengan `proton.exe`. Semua data disimpan di `./data/`.
- **Standard Mode:** Tersimpan di `%APPDATA%\Proton\`.

### Tata Letak Berkas Data
```text
<DataDir>/
├── settings.json           # Preferensi UI, shortcut, tab sleep, ad-block
├── workspaces.json         # Daftar workspace, warna, urutan, & layout split
├── session.json (+ .bak)   # Tab terbuka, pinned tabs, posisi scroll (debounced)
├── bookmarks.json          # Pohon folder & bookmark
├── history.json            # Riwayat kunjungan (non-private)
├── hidden.json             # Daftar CSS selector Element Hider per host
├── filters.txt             # Custom filter Ad-Blocker dari pengguna
└── webview2/
    ├── default/            # UserDataFolder Workspace Default
    └── ws-<id>/            # UserDataFolder terisolasi per Workspace
```
*Catatan:* **Private Tab** selalu menggunakan `CoreWebView2ControllerOptions::SetIsInPrivateModeEnabled(true)` di dalam environment sementara/in-private dan tidak pernah menulis ke `history.json` maupun `session.json`.
