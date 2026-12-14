# Proton — Security & Privacy Rules (`Security.md`)

Dokumen ini menetapkan batas kepercayaan (*trust boundaries*), standar privasi, dan aturan pengamanan untuk **Proton** (mengacu pada prinsip privasi dan pengamanan di [Search Security](file:///c:/z1Kuliah/111-coba%20project/Search-main/Search-main/SECURITY.md)).

---

## 1. Prinsip Privasi Inti

1. **Zero Telemetry & Zero Cloud:** Tidak ada analitik, laporan crash otomatis, pelacakan penggunaan, atau sinkronisasi server pihak ketiga. Koneksi jaringan keluar hanya terjadi untuk halaman yang diminta pengguna (atau favicon/pencarian yang eksplisit dijalankan saat menekan `Enter`).
2. **Pengetikan Privat di Address Bar:** Keystroke yang diketik di kolom alamat hanya dicocokkan dengan history dan bookmark lokal di mesin pengguna — tidak dikirim ke mesin pencari sebelum `Enter` ditekan.
3. **Private Tab Sejati:** Tab private menggunakan mode `InPrivate` WebView2 yang terisolasi; tidak menyimpan riwayat, tidak masuk ke `session.json`, dan menghapus seluruh jejak *storage* sementara saat tab ditutup.

---

## 2. Batas Kepercayaan IPC & Chrome UI

1. **Pemisahan Ketat Channel IPC:**
   - **Hanya** WebView2 Chrome UI (`https://proton.ui/`) yang memiliki izin memanggil host Rust via `WebMessageReceived`.
   - WebView2 halaman web publik **dilarang keras** menerima handler `WebMessageReceived` yang dapat memicu aksi host (membuka file, mengubah settings, mengakses tab lain).
   - Skrip injeksi halaman (*Reading Mode*, *Element Hider*) hanya boleh mengirim pesan sangat terbatas melalui channel terpisah yang divalidasi ketepatan struktur & tipe datanya (misal hanya selector CSS atau posisi scroll).
2. **Pencegahan XSS di Chrome UI:**
   - Seluruh judul tab, URL, nama bookmark, dan query history dari situs eksternal **wajib** dirender menggunakan `textContent` (atau di-escape ketat), dilarang memakai `innerHTML` dengan data mentah dari web.

---

## 3. Keamanan Navigasi, Protokol & Skrip Injeksi

1. **Validasi Skema URL (`address.rs`):**
   - Skema yang boleh dimuat langsung di tab hanyalah `http://`, `https://`, `file://`, `about:`, `data:`, dan halaman internal `proton://`.
   - Skema `javascript:` tidak pernah dieksekusi dari omnibox/navigasi eksternal.
   - Permintaan membuka aplikasi eksternal (seperti `mailto:`, `vscode://`, `slack://`) dari halaman web harus mendapat konfirmasi eksplisit pengguna — tidak boleh berjalan diam-diam.
2. **Sanitasi Selector Element Hider (`curtain.rs`):**
   - Setiap selector CSS yang disimpan ke `hidden.json` dan disuntikkan ke halaman harus di-escape aman (mencegah *template/script injection* ke dalam payload JavaScript `AddScriptToExecuteOnDocumentCreated`).
3. **Perlindungan File & Path Traversal:**
   - Resolver halaman internal `proton://` dan handler download harus memvalidasi path agar tidak dapat diakses keluar dari direktori tujuan yang sah.
4. **Indikator Keamanan Jujur:**
   - Situs HTTP non-terenkripsi atau ber-sertifikat bermasalah harus menampilkan status `unsafe` secara jelas pada address bar/site badge.
