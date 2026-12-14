# Proton — Design Rules & System (`Design.md`)

Dokumen ini menetapkan aturan visual, tata letak, tipografi, interaksi, dan pintasan keyboard untuk **Proton** di Windows 11. Desain Proton mengacu langsung pada filosofi dan token [Search](file:///c:/z1Kuliah/111-coba%20project/Search-main/Search-main/Sources/Search/Design.swift) dengan penyesuaian agar menyatu secara *native* di ekosistem Windows 11.

---

## 1. Filosofi Desain: "Quiet Browser"

1. **Halaman Web adalah Kanvas Utama (*The Page is the Ground*):** Seluruh elemen chrome browser (tab, sidebar, kontrol jendela) bersifat tenang, netral, dan menyingkir saat pengguna membaca atau bekerja.
2. **Tanpa Distraksi Permanen:** Tidak ada toolbar permanen yang penuh ikon, tidak ada halaman awal (*start page*) berisi berita/rekomendasi, dan tidak ada notifikasi yang meminta perhatian.
3. **Umpan Balik Non-Intrusif:** Kesalahan ringan (seperti input URL tidak valid) tidak boleh memunculkan dialog modal yang memblokir layar. Gunakan *micro-feedback* seperti getaran halus (*shake*) pada kolom alamat.
4. **Satu Sumber Warna (Light / Dark / System):** Tidak ada komponen UI yang boleh meng-*hardcode* kode warna hex secara langsung. Seluruh elemen membaca token semantik yang mengikuti mode **Light**, **Dark**, atau pengaturan sistem Windows.

---

## 2. Identitas Visual Proton

- **Nama Aplikasi:** Proton
- **Logomark:** Ikon vektor geometris bersih tanpa kotak/latar belakang berat (*bare shape*) ketika dipakai di dalam antarmuka aplikasi. Plat latar solid hanya digunakan pada ikon sistem Windows (`.ico` untuk Taskbar, Start Menu, dan Titlebar).
- **Karakter Warna:** Monokromatik tenang sebagai bawaan utama, dilengkapi aksen halus untuk indikator keamanan (`safe`/`unsafe`) serta dukungan *Workspace Tint* berbasis *translucent greys* agar setiap Workspace tetap terasa serasi dan tidak kusam.

---

## 3. Token Warna & Sistem Permukaan

Mengacu pada `Palette` di `Design.swift`, berikut token warna wajib untuk mode Light dan Dark:

| Token | Light Mode | Dark Mode | Fungsi Semantik |
|---|---|---|---|
| `ground` | `#FFFFFF` | `#1C1C1C` | Latar halaman default, tab aktif (card), permukaan dasar |
| `frame` | `#F4F4F4` | `#131313` | Bingkai luar di sekitar page card & latar sidebar |
| `ink` | `#171717` | `#EDEDED` | Teks utama, ikon aktif, judul tab aktif |
| `muted` | `#8C8C8C` | `#949494` | Judul tab pasif, label sekunder, ikon istirahat |
| `faint` | `#D4D4D4` | `#525252` | Ikon sangat halus, tombol `+ New tab`, grip diam |
| `hairline` | `#E8E8E8` | `#333333` | Garis pemisah tipis (`1px`), batas panel & kartu |
| `wash` | `#EFEFEF` | `#2D2D2D` | Latar tab aktif di atas permukaan netral |
| `hover` | `#F6F6F6` | `#262626` | Latar item saat diarahkan kursor (*hover*) |
| `safe` | `#14803D` | `#4ADE80` | Indikator koneksi HTTPS terenkripsi |
| `unsafe` | `#B5540A` | `#FABF24` | Peringatan HTTP polos atau sertifikat bermasalah |

### 3.1 Translucent Greys (Untuk Permukaan Netral & Workspace Tint)
Agar daftar tab, *pinned tiles*, dan tombol tetap menyatu ketika sebuah Workspace diberi warna/gradien latar, gunakan overlay hitam transparan (Light) atau putih transparan (Dark):

| Token | Over `white/ground` (Light / Dark) | Over `frame` (Light / Dark) | Over `bold` Workspace (Light / Dark) |
|---|---|---|---|
| `wash` | `rgba(0,0,0,0.063)` / `rgba(255,255,255,0.073)` | `rgba(0,0,0,0.063)` / `rgba(255,255,255,0.087)` | `rgba(0,0,0,0.10)` / `rgba(255,255,255,0.28)` |
| `hover` | `rgba(0,0,0,0.035)` / `rgba(255,255,255,0.045)` | `rgba(0,0,0,0.042)` / `rgba(255,255,255,0.060)` | `rgba(0,0,0,0.06)` / `rgba(255,255,255,0.16)` |
| `tile` | `rgba(0,0,0,0.035)` / `rgba(255,255,255,0.040)` | `rgba(0,0,0,0.031)` / `rgba(255,255,255,0.043)` | `rgba(0,0,0,0.07)` / `rgba(255,255,255,0.20)` |
| `pinLive` | `rgba(0,0,0,0.100)` / `rgba(255,255,255,0.112)` | `rgba(0,0,0,0.100)` / `rgba(255,255,255,0.124)` | `rgba(0,0,0,0.16)` / `rgba(255,255,255,0.42)` |

### 3.2 Aturan Anti White-Flash
- Brush latar jendela Win32 (`WNDCLASSEXW.hbrBackground` / `WM_ERASEBKGND`) dan `CoreWebView2Controller2::SetDefaultBackgroundColor` **wajib** disetel ke warna `frame` atau `ground` sebelum jendela maupun tab ditampilkan (`IsVisible = true`).
- Perpindahan antar-tab, pembukaan *Split View*, maupun panel samping di Dark Mode dilarang memunculkan kilatan putih sesaat.

---

## 4. Tipografi & Aksesibilitas Windows 11

- **UI Chrome:** `"Segoe UI Variable Text", "Segoe UI", system-ui, sans-serif`
  - Judul tab: `12.5px`–`13px`, bobot reguler (`400`) untuk tab pasif, medium (`500`) untuk tab aktif.
  - Label sekunder / badge / meta: `11px`–`12px`.
  - Address / Command Field: `14px`–`15px`.
- **Reading Mode (`proton-reader`):** mengacu pada `Reader.swift`:
  - Body artikel: `Georgia, "Times New Roman", ui-serif, serif`, ukuran `18px`, `line-height: 1.72`, `max-width: 38em`, `padding: 72px 24px 160px`.
  - Heading & meta: `"Segoe UI Variable Display", "Segoe UI", sans-serif` (`h1`: `30px` semi-bold; `h2`/`h3`: `20px` semi-bold).
  - Warna Reading Mode: Light (`#FFFFFF` / teks `#171717`) dan Dark (`#1C1C1C` / teks `#E0E0E0` dengan filter gambar `brightness(0.92)` agar tidak menyilaukan).
- **Monospace (URL teknis, kode, filter rules):** `"Cascadia Code", Consolas, ui-monospace, monospace`.
- **High Contrast Mode:** Jika aksesibilitas *Increase Contrast* / *High Contrast* aktif di Windows, tab aktif wajib mendapatkan isi halus tambahan dan garis tepi tegas `1.5px` (`ink` opacity `0.85`).

---

## 5. Tata Letak, Dimensi & Metrik (`Metrics`)

Mengacu pada `Metrics` dan `Grip` di `Design.swift`:

| Komponen | Nilai Standar | Aturan Perilaku |
|---|---|---|
| **Sidebar Kiri (Default)** | Lebar `232px` | Dapat ditarik antara `120px` (`sideMin`) hingga `440px` (`sideMax`). Jika ditarik di bawah `96px` (`sideMin - 24`), beralih ke mode ikon saja (*narrow strip*). Dapat dilipat total (`Ctrl+S`). |
| **Top Tab Bar (`Ctrl+Shift+S`)** | Tinggi `52px` (`36px` mode compact) | Lebar tab tetap `186px` agar posisi tombol tutup (`×`) konsisten saat menutup banyak tab beruntun. Jika penuh, menyusut hingga ikon saja di bawah `104px` (lebar minimum `36px`, jarak antar tab `2px`). Sisakan area drag jendela min `40px` setelah tombol `+`. |
| **Pinned Tabs** | Kotak `30px × 30px` (atau baris kompak) | Menampilkan favicon atau inisial; menampilkan indikator audio/tidur secara halus di sudut/tepi. |
| **Page Card** | Margin/gap `8px` (`cardGap`), radius `~8px` | Dalam mode sidebar, halaman web dibungkus sebagai kartu dengan sudut membulat bertingkat (`windowRadius - cardGap`). Saat sidebar dilipat penuh, dapat tetap ber-card atau *edge-to-edge* sesuai preferensi. |
| **Address / Command Field** | Lebar `560px` | Mengambang terpusat saat `Ctrl+L`, `Ctrl+T`, atau `Ctrl+K` ditekan. Tersedia opsi *toolbar* tipis di atas halaman bagi pengguna yang ingin URL selalu terlihat. |
| **Resize Edge Grip** | Lebar `4px`, tinggi `28px` (diam) → `40px` (aktif) | Berbentuk pil kecil di tengah pembatas sidebar atau *Split View* (tidak memanjang setinggi layar), namun seluruh garis tepi tetap aktif sebagai area *hit-test* tarik. |
| **Split View** | 2 pane (kiri-kanan atau atas-bawah) | Pane yang sedang menerima fokus keyboard ditandai garis tepi halus. Lebar/rasio pembatas disimpan per Workspace. |
| **Always-on-Top Compact** | Jendela mengambang (`HWND_TOPMOST`) | Menyembunyikan sidebar otomatis agar hanya menampilkan konten halaman & kontrol minimal jendela. |

---

## 6. Adaptasi Native Windows 11

1. **Frameless DWM Window:**
   - Gunakan sudut membulat sistem (`DWMWA_WINDOW_CORNER_PREFERENCE = DWMWCP_ROUND`) dan sinkronisasi judul gelap (`DWMWA_USE_IMMERSIVE_DARK_MODE`).
   - Dukung Windows 11 **Snap Layouts** saat kursor diarahkan ke tombol *Maximize*.
2. **Kontrol Jendela (Window Caption Buttons):**
   - Posisi standar Windows di **kanan atas** (`Minimize —`, `Maximize □`, `Close ×`) — bukan tiga titik macOS di kiri.
   - Area kosong di kepala sidebar maupun setelah tombol `+` di top bar berfungsi sebagai `HTCAPTION` (drag untuk memindah jendela, double-click untuk maximize/restore).

---

## 7. Motion & Mikro-Interaksi

Mengacu pada `Motion` di `Design.swift`, animasi harus konsisten, singkat, dan menghormati daya baterai:

- **Hover & Lipat/Buka Kolom (`quick`/`turn`):** `140ms ease-out`.
- **Perpindahan Layout / Panel (`glide`/`settle`):** Spring halus (`~260–300ms`), otomatis turun menjadi `160ms ease-out` ketika Windows dalam mode *Battery Saver*.
- **Tekan Tab (`give`):** Skala tekan `0.97` saat diklik.
- **Address Error Shake:** Ayunan horizontal kecil berpeluruhan lalu berhenti tanpa suara/dialog.
- **Reduce Motion:** Wajib membaca pengaturan aksesibilitas Windows (`SPI_GETCLIENTAREAANIMATION`) dan opsi *Reduce animations* di Settings; bila aktif, semua durasi transisi menjadi `0ms`.

---

## 8. Standar Pintasan Keyboard (Windows)

Mengadaptasi shortcut `Search` ke tombol `Ctrl`/`Alt` Windows dengan menyelesaikan konflik bawaan Chromium:

| Aksi | Pintasan | Catatan |
|---|---|---|
| Buka / Fokus Address Bar | `Ctrl+L` | Membuka kolom tunggal `560px` |
| Universal Command Palette | `Ctrl+K` | Cari tab, bookmarks, history, & aksi cepat |
| Tab Baru / Tutup Tab / Buka Ulang | `Ctrl+T` / `Ctrl+W` / `Ctrl+Shift+T` | — |
| Private Tab Baru | `Ctrl+Shift+N` | Sesi terisolasi tanpa riwayat & cookie |
| Lipat / Tampilkan Sidebar | `Ctrl+S` | — |
| Pindah Layout Sidebar ↔ Top Tabs | `Ctrl+Shift+S` | — |
| Lompat ke Tab 1–9 | `Ctrl+1` .. `Ctrl+9` | `Ctrl+9` menuju tab terakhir |
| Jelajah Tab Berikut / Sebelumnya | `Ctrl+Tab` / `Ctrl+Shift+Tab` | `Tab` tetap milik formulir halaman web |
| Mundur / Maju Halaman | `Alt+Left` / `Alt+Right` | Mendukung tombol samping mouse |
| Muat Ulang / Muat Ulang dari Origin | `Ctrl+R` / `Ctrl+F5` | `Ctrl+F5` bebas konflik dari Reading Mode |
| Reading Mode | `Ctrl+Shift+R` | Mode baca artikel bersih |
| Element Hider / Daftar Tersembunyi | `Ctrl+Shift+H` / `Ctrl+Shift+U` | Sembunyikan elemen persisten per situs |
| Split View / Pindah Pane | `Ctrl+Alt+N` / `Ctrl+Alt+Left\|Right` | Membagi halaman aktif |
| Always-on-Top Compact Mode | `Ctrl+Alt+T` | Pin jendela selalu di atas |
| Bookmark Halaman / Copy Clean Link | `Ctrl+Shift+B` / `Ctrl+Shift+C` | Bersihkan parameter pelacak URL |
| History / Downloads / Settings | `Ctrl+H` / `Ctrl+J` / `Ctrl+,` | — |
| Tutup Overlay / Palette / Picker | `Esc` | Menutup UI mengambang apa pun |
