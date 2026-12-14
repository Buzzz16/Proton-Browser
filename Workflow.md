# Proton — Development & Build Workflow (`Workflow.md`)

Dokumen ini mendefinisikan alur kerja pengembangan harian, aturan eksekusi otonom, dan pipeline verifikasi hingga rilis untuk proyek **Proton** di Windows.

---

## 1. Sumber Kebenaran (*Source of Truth*)

Sebelum menulis atau mengubah kode apa pun di `Proton-windows/`, setiap kontributor atau agen wajib mengacu pada hierarki dokumen berikut:
1. [Plan.md](file:///c:/z1Kuliah/111-coba%20project/Search-main/Proton-windows/Plan.md) — cakupan fitur, struktur modul, dan prioritas milestone (`P0` → `P3`).
2. [Design.md](file:///c:/z1Kuliah/111-coba%20project/Search-main/Proton-windows/Design.md) — token warna, metrik piksel, tipografi, animasi, dan pintasan keyboard.
3. [Code.md](file:///c:/z1Kuliah/111-coba%20project/Search-main/Proton-windows/Code.md) — aturan arsitektur modular, safety Rust/COM, performa, dan zero-panic.
4. [Architecture.md](file:///c:/z1Kuliah/111-coba%20project/Search-main/Proton-windows/Architecture.md), [Security.md](file:///c:/z1Kuliah/111-coba%20project/Search-main/Proton-windows/Security.md), dan [Testing.md](file:///c:/z1Kuliah/111-coba%20project/Search-main/Proton-windows/Testing.md) — detail teknis IPC, isolasi keamanan, dan standar pengujian.

---

## 2. Alur Kerja Eksekusi Otonom (*Autonomous Build Loop*)

Pengembangan dijalankan secara berurutan per milestone (`M1` → `M2` → `M3` → `M4`) tanpa menunda untuk konfirmasi hal-hal teknis yang sudah diputuskan di `Plan.md`.

### Kapan Harus Berjalan Otonom (Tanpa Bertanya)
- Penyiapan toolchain user-space (`rustup` ke `%USERPROFILE%\.cargo` / `.rustup`), manajemen dependensi Cargo, dan skrip `build.rs`.
- Pembuatan struktur modul Rust, aset UI embedded (`ui/`), implementasi logika domain, serta unit test.
- Penyelesaian error kompilasi, warning `clippy`, atau kegagalan test secara mandiri.
- Kemajuan bertahap antar fitur selama masih selaras dengan spesifikasi `Design.md`, `Code.md`, dan `Plan.md`.

### Kapan Wajib Berhenti dan Bertanya ke Pengguna
- Jika suatu langkah membutuhkan **hak Administrator / UAC** yang diblokir oleh sistem atau kebijakan keamanan.
- Jika muncul kebutuhan perubahan arsitektur besar atau penghapusan fitur inti yang bertentangan dengan `Plan.md`.
- Jika target rilis membutuhkan kredensial/sertifikat eksternal (misalnya *code signing certificate*).

---

## 3. Siklus Pengerjaan Setiap Fitur

Setiap fitur di dalam milestone mengikuti 5 langkah baku:

1. **Rujuk Referensi:** Baca implementasi/filosofi terkait di `../Search-main/Sources/Search/` (jika ada) dan pastikan aturan `Design.md` & `Security.md` terpenuhi.
2. **Domain Logic + Unit Test:** Implementasikan logika murni (bebas Win32/COM) terlebih dahulu, lengkapi unit test di modul terkait, dan jalankan `cargo test`.
3. **Platform & UI Integration:** Hubungkan ke `window.rs` / `webview.rs` / `ipc.rs` serta komponen `ui/` dengan pembaruan delta (bukan re-render penuh).
4. **Static Analysis & Compile Gate:**
   - `cargo fmt --check`
   - `cargo clippy --all-targets -- -D warnings`
   - `cargo test`
5. **Runtime Smoke Check:** Jalankan `proton.exe`, verifikasi tidak ada *white flash*, tidak ada kebocoran proses WebView2 saat tab ditutup, dan pintasan keyboard bekerja sesuai `Design.md`.

---

## 4. Pipeline Build & Rilis Lokal

1. **Build Debug (Iterasi Cepat):**
   ```powershell
   cargo build
   ```
   `build.rs` otomatis menyalin `WebView2Loader.dll` (x64) ke direktori output `target\x86_64-pc-windows-gnu\debug\`.
2. **Quality Gate Lengkap:**
   ```powershell
   cargo fmt --check
   cargo clippy --all-targets -- -D warnings
   cargo test
   ```
3. **Build Release & Packaging:**
   ```powershell
   cargo build --release
   ```
   Lalu paketkan hasil akhir ke `dist\Proton\`:
   - `proton.exe` (di-strip & LTO aktif)
   - `WebView2Loader.dll` (untuk build toolchain GNU)
   - Uji coba **Portable Mode** dengan menaruh file kosong `portable.flag` atau menjalankan `proton.exe --portable`.
