# Proton — Master Development Plan & Roadmap (`Plan.md`)

Dokumen ini menjadi panduan utama perencanaan, arsitektur, struktur proyek, dan urutan prioritas pembangunan browser **Proton** untuk Windows.

---

## 1. Ringkasan Proyek

- **Nama Aplikasi:** Proton
- **Direktori Proyek:** `Proton-windows/`
- **Referensi Desain & Fitur:** `../Search-main/` (Search Browser oleh Office Commun)
- **Target Platform:** Windows 10 & Windows 11 (x64), memanfaatkan **Microsoft Edge WebView2 Runtime** bawaan OS.
- **Stack Teknologi:**
  - **Host & Native Shell:** Rust + Win32 API (`windows`, `windows-core`) + WebView2 COM (`webview2-com`).
  - **UI Chrome Layer:** Embedded HTML/CSS/JS ringan (`include_str!`) mengikuti token `Design.md`.
  - **Toolchain Awal:** `rustup` dengan target `x86_64-pc-windows-gnu` (*self-contained linker*, ringan dan langsung berjalan tanpa Visual Studio Build Tools; mendistribusikan `proton.exe` + `WebView2Loader.dll`). Opsi rilis single-binary statis tersedia lewat target `x86_64-pc-windows-msvc`.

---

## 2. Arsitektur Ringkas

1. **1 Frameless Win32 Window:** Mengatur bingkai jendela Windows 11 (*rounded corners*, *snap layout*, DWM Dark/Light mode, `HWND_TOPMOST` untuk Compact Mode) dan meneruskan shortcut global via `AcceleratorKeyPressed`.
2. **1 Chrome UI WebView2:** Merender sidebar, top tab bar, pinned tabs, address/command bar (`Ctrl+L` / `Ctrl+K`), dan panel overlay. Berkomunikasi dengan host Rust secara asinkron lewat `PostWebMessageAsJson` dan `WebMessageReceived`.
3. **Multi-Instance `CoreWebView2` per Tab:**
   - Dibuat secara *lazy* saat tab pertama kali dibuka.
   - Dapat ditidurkan (*Tab Sleep*) dengan melepaskan controller sambil mempertahankan metadata & posisi scroll.
   - Profil terpisah untuk **Private Tab** (`IsInPrivateModeEnabled`) dan **Workspaces** (folder `UserDataFolder` terisolasi per workspace).
4. **Penyimpanan Lokal (Zero Cloud & Zero Telemetry):**
   - Standar: `%APPDATA%\Proton\`
   - **Portable Mode:** `./data/` di sebelah `proton.exe` (aktif otomatis jika terdapat file `portable.flag` atau argumen `--portable`).

---

## 3. Struktur Direktori Target (`Proton-windows/`)

```text
Proton-windows/
├── Design.md               # Aturan tampilan, warna, tipografi, & shortcut
├── Code.md                 # Aturan efektivitas kode, keamanan COM, & performa
├── Plan.md                 # Rencana induk & milestone pengembangan
├── Cargo.toml
├── build.rs                # Auto-copy WebView2Loader.dll & resource ikon
├── .cargo/
│   └── config.toml         # Konfigurasi linker x86_64-pc-windows-gnu
├── assets/
│   ├── proton.svg          # Logomark vektor Proton
│   ├── proton.ico          # Ikon aplikasi Windows
│   └── shield_rules.txt    # Daftar tracker bawaan (referensi Shield.swift)
├── ui/
│   ├── index.html          # Shell UI Chrome (sidebar/top-bar/palette/panels)
│   ├── styles.css          # Implementasi penuh token Design.md
│   └── app.js              # Controller UI modular + IPC bridge
└── src/
    ├── main.rs             # Entry point, STA init, argumen CLI (--portable)
    ├── app.rs              # State coordinator & event loop utama
    ├── window.rs           # Frameless Win32, DWM, hit-test, Always-on-Top
    ├── webview.rs          # WebView2 Environment, Profile, & Controller pool
    ├── ipc.rs              # Protokol pesan JSON Rust <-> UI Chrome
    ├── theme.rs            # Sinkronisasi Light/Dark/System & anti white-flash
    ├── tabs.rs             # Manajemen tab, pin, urutan, & split state
    ├── workspaces.rs       # Workspaces, isolasi profil, & tint warna
    ├── address.rs          # Parser URL vs pencarian, localhost/LAN, Clean Link
    ├── shield.rs           # Network Ad-Blocker, custom filter, & cosmetic CSS
    ├── curtain.rs          # Element Hider per host & injeksi document-start
    ├── reader.rs           # Ekstraktor artikel & CSS Reading Mode
    ├── sleep.rs            # Auto Tab Sleep & Keep Awake exception
    ├── commands.rs         # Universal Command Palette (fuzzy search + aksi)
    ├── session.rs          # Restore sesi debounced & backup atomik (.bak)
    └── storage.rs          # Bookmarks, History, Downloads, Settings, Portable path
```

---

## 4. Roadmap Pengembangan (4 Milestone Terprioritas)

### Milestone 1 (P0) — Fondasi Native & Browsing Inti
- **Tujuan:** Menghasilkan `proton.exe` yang ringan, stabil, bebas white-flash, dan nyaman dipakai browsing harian.
- **Lingkup Kerja:**
  1. Instalasi `rustup` (`x86_64-pc-windows-gnu`), inisialisasi proyek Cargo, dan skrip `build.rs` untuk `WebView2Loader.dll`.
  2. Pembuatan Frameless Win32 Window dengan dukungan DWM rounded corners, drag area, resize tepi, snap layout, serta sinkronisasi tema Light/Dark/System Windows.
  3. Pembuatan UI Chrome (mengikuti `Design.md`): sidebar kiri yang bisa di-resize (`120–440px`) dan dilipat (`Ctrl+S`), opsi pindah ke Top Tab Bar (`Ctrl+Shift+S`), kotak Pinned Tabs, serta tombol `+ New tab`.
  4. Multi-instance `CoreWebView2` *lazy* per tab, kontrol navigasi (`Back`, `Forward`, `Reload`, `Hard Reload`), dan indikator loading/HTTPS.
  5. Modul `address.rs` (mengacu `Address.swift`): satu kolom alamat `Ctrl+L`/`Ctrl+T` dengan resolusi otomatis URL vs mesin pencari, dukungan `localhost`/LAN/`0.0.0.0`, serta fitur **Clean Link Copy** (`Ctrl+Shift+C`).
  6. Modul `session.rs` & `storage.rs`: penyimpanan JSON lokal + **Portable Mode** (`./data`) + auto-restore tab dan pin saat aplikasi dibuka ulang.
- **Kriteria Selesai (DoD):** `proton.exe` ter-compile bersih, lolos `cargo test` + `clippy`, membuka banyak tab tanpa jeda/kilatan putih, dan memulihkan sesi terakhir setelah restart.

### Milestone 2 (P1) — Privasi, Fokus & Efisiensi Memori
- **Tujuan:** Mewujudkan pengalaman browsing tenang, bebas pelacak, dan hemat RAM khas Proton.
- **Lingkup Kerja:**
  1. **Universal Command Palette (`Ctrl+K`):** Pencarian fuzzy untuk tab terbuka, bookmarks, history, serta eksekusi aksi cepat browser langsung dari keyboard.
  2. **Ad-Blocker (`shield.rs`):** Intersepsi request di level jaringan (`WebResourceRequested`) berbasis daftar domain di `Shield.swift`, dukungan impor daftar filter kustom (format EasyList/hosts), *cosmetic filter* penyembunyi ruang iklan kosong, *pause* per situs, dan counter jumlah tracker diblokir.
  3. **Private Tab (`Ctrl+Shift+N`):** Instance WebView2 terpisah dengan `IsInPrivateModeEnabled(true)`, tanpa menulis history, cache permanen, maupun state sesi.
  4. **Reading Mode (`Ctrl+Shift+R`):** Injeksi skrip ekstraksi artikel & stylesheet bersih (mengacu `Reader.swift`) dengan tema serasi Light/Dark.
  5. **Element Hider (`Ctrl+Shift+H` & `Ctrl+Shift+U`):** Pemilih elemen interaktif pada halaman web + penyimpanan selector per situs yang diinjeksi lewat `AddScriptToExecuteOnDocumentCreated` sebelum frame pertama digambar (mengacu `Curtain.swift`).
  6. **Tab Sleep & Keep Awake (`sleep.rs`):** Timer otomatis menidurkan tab pasif dengan melepas `CoreWebView2Controller` sambil menjaga URL/judul/posisi scroll, indikator visual halus pada tab tidur, dan pengecualian *Keep Awake* atau tab ber-audio.
- **Kriteria Selesai (DoD):** Iklan/tracker terblokir sebelum request keluar, selector yang disembunyikan tetap hilang instan saat reload, konsumsi RAM turun saat tab tidur, dan sesi private bersih total di disk.

### Milestone 3 (P2) — Multitasking & Isolasi Power User
- **Tujuan:** Menghadirkan fitur pembeda utama Proton untuk produktivitas dan isolasi akun di Windows.
- **Lingkup Kerja:**
  1. **Split View (`Ctrl+Alt+N`):** Menampilkan 2 halaman berdampingan (kiri-kanan maupun atas-bawah) dengan garis pemisah yang dapat digeser, penanda pane fokus, tombol tukar posisi, dan *drag tab onto tab* untuk membuka split.
  2. **Workspaces Terisolasi:** Ruang terpisah (misalnya *Kerja*, *Kuliah*, *Pribadi*) dengan daftar tab & pin sendiri, aksen warna/tint halus di sidebar, serta profil `UserDataFolder` terpisah agar sesi login/cookie tidak saling bercampur.
  3. **Always-on-Top Compact Mode (`Ctrl+Alt+T`):** Menyematkan jendela di atas aplikasi lain (`HWND_TOPMOST`) sambil menyembunyikan sidebar otomatis.
  4. **Link Peek (`Shift+Klik`):** Membuka pratinjau tautan di lapisan melayang di atas halaman aktif, dengan tombol cepat untuk memindahkan ke tab baru atau menutup (`Esc`).
- **Kriteria Selesai (DoD):** Pengguna dapat login dua akun berbeda pada layanan yang sama di dua Workspace berbeda secara bersamaan, serta menggunakan Split View dan Link Peek tanpa kendala fokus keyboard.

### Milestone 4 (P3) — Panel Utilitas, Polish & Packaging Rilis
- **Tujuan:** Menyempurnakan seluruh utilitas browser, identitas visual Proton, dan paket distribusi siap pakai.
- **Lingkup Kerja:**
  1. **Panel Bookmarks, History & Downloads:** Pencarian cepat, pengelolaan folder bookmark (impor/ekspor HTML/JSON), pembersihan riwayat per rentang waktu, serta progres unduhan dengan tombol buka file/folder.
  2. **Settings Page (`proton://settings`):** Pengaturan tampilan, tema, posisi tab, daftar *Paused Sites* Ad-Blocker, *Custom Filters*, manajemen Workspaces, pengaturan *Tab Sleep*, serta opsi *Portable Mode*.
  3. **Polish & Benchmark:** Finalisasi ikon `.ico`/`.svg` Proton, audit performa 100+ tab ala `PERF-NOTES.md`, verifikasi aksesibilitas High Contrast & Reduce Motion.
  4. **Packaging Rilis:** Bundel `dist/Proton/` berisi `proton.exe`, `WebView2Loader.dll`, dan panduan singkat (serta opsi build single-file via MSVC).
- **Kriteria Selesai (DoD):** Seluruh fitur terverifikasi di Windows 10/11, ukuran binary optimal, dan paket rilis siap digunakan atau dibagikan.

---

## 5. Mitigasi Risiko Teknis Utama

| Risiko | Dampak | Mitigasi |
|---|---|---|
| `WebView2Loader.dll` hilang saat build GNU | Aplikasi gagal start (`0x8007007E`) | Otomatiskan penyalinan DLL via `build.rs` ke folder target & paket rilis; sediakan opsi build MSVC untuk rilis final statis. |
| Konflik fokus keyboard WebView2 vs Chrome UI | Shortcut `Ctrl+L`/`Ctrl+K`/`Ctrl+W` tidak merespons di dalam halaman | Tangkap `AcceleratorKeyPressed` pada setiap `CoreWebView2Controller` tab dan teruskan shortcut browser ke host Rust. |
| White flash saat membuka tab baru di Dark Mode | Layar berkedip putih sesaat | Set `DefaultBackgroundColor` pada controller dan warna jendela Win32 ke token `ground`/`frame` sebelum controller dibuat terlihat. |
| Kebocoran proses WebView2 saat tab ditutup | RAM & audio tetap aktif di latar belakang | Simpan `EventRegistrationToken`, wajib lakukan revoke dan panggil `controller.Close()` saat menutup/menidurkan tab. |
