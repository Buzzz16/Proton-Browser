# Proton — Testing & Performance Standards (`Testing.md`)

Dokumen ini menetapkan strategi pengujian otomatis, metrik performa target, dan daftar periksa QA sebelum rilis **Proton** di Windows (mengacu pada praktik pengujian dan benchmark di [PERF-NOTES.md](file:///c:/z1Kuliah/111-coba%20project/Search-main/Search-main/PERF-NOTES.md)).

---

## 1. Piramida Pengujian Otomatis (`cargo test`)

Seluruh logika domain murni wajib memiliki unit test yang berjalan cepat tanpa GUI:

1. **`address.rs`:**
   - Membedakan URL valid (`example.com`, `localhost:3000`, `192.168.1.1`, `[::1]:8080`, `printer.local`) vs kata kunci pencarian (`belajar rust`, `todo`).
   - Memetakan `0.0.0.0` ke `localhost` agar kompatibel dengan dev server lokal.
   - Menghapus parameter pelacak pada **Clean Link Copy** (`utm_*`, `fbclid`, `gclid`, `mc_cid`, `igshid`) tanpa merusak query fungsional (`?v=...`, `?q=...`).
2. **`shield.rs`:**
   - Pencocokan domain tracker bawaan dan rule EasyList/hosts kustom.
   - Pengecualian *Paused Sites* per domain & subdomain tanpa membocorkan pengecualian ke host lain.
3. **`curtain.rs`:**
   - Generasi aturan CSS `:is(...)` dengan *specificity* tinggi dan sanitasi karakter khusus agar satu selector invalid tidak merusak rule lain di domain yang sama.
4. **`session.rs` & `storage.rs`:**
   - Uji tulis atomik (`.tmp` → `.bak` → rename), pemulihan otomatis dari `.bak` jika file utama korup, serta verifikasi jalur **Portable Mode**.
5. **`commands.rs` & `tabs.rs`:**
   - Pencarian fuzzy pada Command Palette, urutan *pinned tabs*, penutupan/pembukaan ulang tab (`Ctrl+Shift+T`), serta state *Split View*.

---

## 2. Gerbang Kualitas Wajib (*CI / Pre-Release Gate*)

Setiap perubahan kode harus lolos seluruh perintah berikut dengan nol error dan nol warning:
```powershell
cargo fmt --check
cargo clippy --all-targets -- -D warnings
cargo test
cargo build --release
```

---

## 3. Target Performa & Pengujian Sumber Daya

Mengacu pada tolok ukur efisiensi *Search*:
- **Cold Startup Time:** Jendela utama tampil dan siap menerima input dalam `< 300 ms`.
- **Idle Memory (Host + Chrome UI, tanpa tab web aktif):** Target host Rust serendah mungkin (`~10–25 MB`), dan **nol** proses WebContent halaman sebelum tab dikunjungi (setelah session restore dengan 50+ tab tersimpan).
- **Tab Sleep Recovery:** Menidurkan tab harus menghentikan proses renderer WebView2 terkait dan menurunkan total RAM secara nyata.
- **Zero Zombie Processes:** Setelah tab ditutup, cek via Task Manager / Process Explorer bahwa proses WebView2 tab tersebut benar-benar berhenti dalam beberapa detik.

---

## 4. Checklist QA Manual (Windows 10 / 11)

- [ ] **Window & DWM:** Sudut membulat, Snap Layouts saat hover Maximize, drag titlebar, dan resize di semua sisi berjalan mulus pada DPI 100%, 125%, dan 150%.
- [ ] **Zero White-Flash:** Buka aplikasi, buat tab baru, pindah tab, dan buka Split View dalam **Dark Mode** — tidak ada kedipan putih.
- [ ] **Keyboard Focus:** Shortcut `Ctrl+L`, `Ctrl+K`, `Ctrl+W`, `Ctrl+T`, `Ctrl+S`, dan `Esc` bekerja konsisten baik saat fokus berada di sidebar maupun di dalam halaman web (mis. kotak teks situs).
- [ ] **Privasi & Ad-Block:** Situs berita/video dengan iklan menampilkan tracker terblokir; fitur *Pause Shield* pada situs tersebut langsung memulihkan muatan saat reload; *Private Tab* tidak tercatat di `history.json` atau `session.json`.
- [ ] **Multitasking:** Dua Workspace terpisah dapat login dua akun Google/GitHub berbeda bersamaan; Always-on-Top (`Ctrl+Alt+T`) tetap mengambang di atas jendela lain.
- [ ] **Portable Mode:** Menjalankan `proton.exe --portable` menulis seluruh profil dan data hanya ke `./data/` tanpa menyentuh `%APPDATA%\Proton\`.
