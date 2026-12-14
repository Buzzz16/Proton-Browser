# Proton — Code Effectiveness & Engineering Rules (`Code.md`)

Dokumen ini menetapkan standar penulisan kode, manajemen memori, keamanan Rust/Win32/COM, serta disiplin performa untuk pengembangan **Proton** di Windows (`Rust + Win32 API + WebView2`).

---

## 1. Prinsip Struktur & Modularitas

1. **One File Per Concern (Mengacu Pola `Sources/Search/`):**
   - Hindari abstraksi berlapis (*over-engineering*) atau framework eksternal yang berat.
   - Setiap modul bertanggung jawab atas satu domain yang jelas:
     - Platform/Host: `window.rs`, `webview.rs`, `ipc.rs`, `theme.rs`, `storage.rs`
     - Domain Logic: `tabs.rs`, `workspaces.rs`, `address.rs`, `shield.rs`, `curtain.rs`, `reader.rs`, `sleep.rs`, `session.rs`, `commands.rs`
2. **Pisahkan Domain Murni dari Platform Adapter:**
   - Modul logika bisnis (`address.rs`, `shield.rs`, `curtain.rs`, `session.rs`, `commands.rs`, `tabs.rs`) **dilarang** mengimpor tipe Win32 (`HWND`) atau COM (`ICoreWebView2`). Dengan begitu, seluruh logika inti dapat diuji dengan `cargo test` secara cepat dan deterministik tanpa membuka jendela GUI.
3. **Ukuran Fungsi & File Terkendali:**
   - Fungsi idealnya < 60–80 baris dengan *nesting* dangkal (utamakan *early return*).
   - Jangan menduplikasi logika; ekstrak helper bersama atau gunakan tabel data/mapping daripada `if/else` berulang.
   - Setiap tipe/fungsi publik baru wajib memiliki doc-comment singkat (`///`), dan komentar kode menjelaskan *mengapa* (bukan *apa*).

---

## 2. Aturan Rust Safety, Error Handling & COM Hygiene

1. **Larangan `.unwrap()` dan `.expect()` di Jalur Produksi:**
   - Gunakan `Result<T, ProtonError>` atau fallback yang aman pada seluruh I/O file, parsing JSON IPC, parsing URL, dan pemanggilan Win32/COM.
   - Browser tidak boleh *panic* atau keluar mendadak hanya karena satu halaman web rusak, file JSON korup, atau satu panggilan COM mengembalikan error.
2. **Isolasi `unsafe` Seketat Mungkin:**
   - Setiap blok `unsafe` wajib dibungkus di dalam fungsi/struct safe di lapisan `window.rs` atau `webview.rs`, dan disertai komentar `// SAFETY: ...` yang menjelaskan invarian handle/pointer.
3. **Disiplin Lifecycle Win32 & WebView2 COM:**
   - Seluruh operasi `HWND` dan `ICoreWebView2` berjalan secara ketat di **STA Main UI Thread** (`CoInitializeEx(COINIT_APARTMENTTHREADED)`).
   - **Wajib Revoke & Close saat Tab Ditutup:** Setiap `EventRegistrationToken` dari WebView2 harus disimpan di struct tab; saat tab ditutup atau ditidurkan (*sleep*), token harus di-`remove_*` lalu panggil `controller.Close()`. Ini mencegah proses renderer WebView2 tertinggal (*zombie process*), kebocoran RAM, dan suara video yang terus berputar setelah tab ditutup.
   - **Cegah Siklus Referensi:** Jangan menyimpan referensi kuat siklik (`Rc<RefCell<...>>`) di dalam COM callback/handler. Gunakan `Weak` atau kirim pesan ringan ke antrean jendela Win32 (`PostMessageW`).

---

## 3. Aturan Performa & Efisiensi Memori (Pelajaran dari `PERF-NOTES.md`)

1. **Lazy Tab Instantiation (Wajib):**
   - Tab yang dipulihkan dari sesi sebelumnya (*session restore*) atau dibuka di latar belakang **dilarang** membuat `CoreWebView2Controller` sebelum pengguna benar-benar beralih ke tab tersebut.
   - Saat aplikasi dibuka ke halaman kosong/restored, hanya ada **1 WebView2 untuk Chrome UI** hingga interaksi pertama pengguna — memastikan startup instan dan konsumsi RAM awal sangat rendah.
2. **Kompleksitas `O(1)` di Jalur Panas (*Hot Path*):**
   - Simpan koleksi tab dengan `HashMap<TabId, TabState>` ditambah daftar urutan `Vec<TabId>` per Workspace. Dilarang melakukan pencarian linear berulang `O(N × G)` saat berpindah tab, memindahkan pin, atau menggambar daftar tab.
3. **IPC Inkremental (Delta Updates):**
   - Komunikasi antara Rust host dan Chrome UI WebView2 via `PostWebMessageAsJson` wajib mengirimkan perubahan kecil (*delta event* seperti `TabTitleChanged`, `TabProgress`, `TabActivated`, `TabClosed`), **bukan** menserialisasi ulang seluruh ratusan tab pada setiap perubahan kecil.
4. **Virtualisasi Daftar Tab Besar:**
   - Sidebar maupun panel History/Bookmarks harus membatasi elemen DOM yang dirender ke area terlihat (*windowed/virtualized list*) agar tetap mulus pada 100–400+ tab tanpa lag scrolling.
5. **Zero Blocking di UI Thread:**
   - Operasi I/O disk (membaca/menulis history, bookmarks, cache filter Ad-Blocker, ekspor file) wajib berjalan di background thread melalui channel; UI thread hanya memproses pesan Win32 dan pembaruan layout.
6. **Penyimpanan Debounced, Atomik & Anti-Korup:**
   - Perubahan sesi (`session.json`) di-debounce (~1000 ms) agar pengetikan/scrolling cepat tidak memicu penulisan disk berulang.
   - Setiap penulisan file state kritis (`session.json`, `bookmarks.json`, `curtain.json`, `workspaces.json`) harus menulis ke file `.tmp` terlebih dahulu, `flush`, menyalin versi lama yang valid ke `.bak`, lalu melakukan `rename` atomik — mencegah hilangnya seluruh tab/pin jika aplikasi tertutup paksa.

---

## 4. Disiplin Dependensi & Ukuran Binary

1. **Minimal Pure-Rust Crates:**
   - Gunakan crate ringan dan minim dependensi: `windows`, `windows-core`, `webview2-com`, `serde`, `serde_json`, `url`.
   - **Hindari** menarik runtime async raksasa (seperti `tokio` dengan fitur penuh) atau crate berbasis C/C++ (`*-sys` yang memerlukan compiler GCC/MSVC terpisah) kecuali benar-benar tidak ada alternatif pure-Rust, agar proyek tetap dapat di-build cepat pada toolchain `x86_64-pc-windows-gnu`.
2. **UI Chrome Tanpa Bundler Berat:**
   - Antarmuka Chrome (HTML/CSS/JS modular di folder `ui/`) di-embed langsung ke dalam binary `.exe` lewat `include_str!` / `include_bytes!` tanpa perlu Node.js/Webpack saat build Rust.
3. **Profil Release Ramping:**
   - Gunakan konfigurasi `[profile.release]` dengan `opt-level = "s"`, `lto = true`, `codegen-units = 1`, `strip = true`, dan `panic = "abort"` untuk menjaga ukuran `proton.exe` tetap ringkas (~3–6 MB).
4. **Kompatibilitas Toolchain Loader WebView2:**
   - Target `x86_64-pc-windows-gnu` menautkan `WebView2Loader.dll` secara dinamis; `build.rs` wajib menyalin `WebView2Loader.dll` x64 ke direktori output `target/...` secara otomatis agar `cargo run` langsung berjalan tanpa error `0x8007007E`.

---

## 5. Standar Verifikasi Wajib

Sebelum setiap milestone atau perubahan besar dinyatakan selesai:

1. **Formatting & Linting:**
   - `cargo fmt --check`
   - `cargo clippy --all-targets -- -D warnings`
2. **Unit & Integration Tests:**
   - `cargo test` harus lulus 100%, mencakup pengujian untuk `address` (URL vs search, IP privat, `.local`, `0.0.0.0`), `shield` (pencocokan host/filter), `curtain` (sanitasi CSS & rule per host), `session` (atomik write + fallback `.bak`), dan `commands`.
3. **Smoke & Resource Verification:**
   - Verifikasi startup bersih tanpa *white flash* di mode Dark.
   - Verifikasi saat tab ditutup atau ditidurkan, jumlah proses renderer WebView2 dan pemakaian RAM benar-benar turun.
   - Verifikasi *Private Tab* tidak menulis entri apa pun ke `history.json` maupun `session.json`.
