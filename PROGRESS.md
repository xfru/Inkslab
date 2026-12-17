# Laporan Progres — InksLab v2.0.0 PRO (Tergabung dengan Spesifikasi School Enterprise)

**Terakhir Diperbarui:** 2026-12-17  
**Versi Aktif:** `v2.0.0 PRO` (berbasis Rust Native Windows x64, *zero external runtime & zero external crate dependencies*)  
**Target Referensi:** Penggabungan rilis produksi `InksLab v2.0 PRO` dengan spesifikasi `update/MASTER_PROMPT.md` (School Enterprise) dan jalur migrasi pengguna lama `update/MULAI.txt` (v0.3).

---

## 1. Ringkasan Audit & Status Saat Ini

| Komponen / Area | Status | Keterangan Aktual |
|---|---|---|
| **Binary Master (`InksLab.exe`)** | ✅ Selesai & Teruji | ~1.24 MB (jauh di bawah target ≤50 MB), 100% custom owner-drawn Win32 UI (Poppins, Visual Solution Style Guide), DPI-aware, embedded 32-bit icon & version metadata. |
| **Binary Client (`InksLab-Agent.exe`)** | ✅ Selesai & Teruji | ~0.97 MB (jauh di bawah target ≤15 MB), `#![windows_subsystem = "windows"]` (tanpa jendela konsol), dapat menjadi installer mandiri (`InksLab-Client-Setup-*.exe`) sekaligus agen latar belakang. |
| **Keamanan & Autentikasi Admin** | ✅ Selesai & Teruji | Password Admin (4096-round HMAC-SHA256 + salt), Kunci Lab 128-bit (`LNX-XXXX-XXXX-XXXX-XXXX`), impor/ekspor Kode Kunci Admin (`LNXKEY2-...`), tanda tangan HMAC-SHA256 pada seluruh paket LAN. |
| **Komunikasi LAN Hybrid & Multi-IP** | ✅ Selesai & Teruji | UDP Auto-Discovery (`:47821`) multi-interface + TCP Authenticated Report & Command (`:47822`) + multi-IP/lintas subnet (`master_host` dipisah koma) + fallback SMB `.nexa` v0.3 + tombol 1-klik **`Buka Firewall`**. |
| **Telemetri 24 Parameter & Diagnostik** | ✅ Selesai & Teruji | CPU model & load %, RAM total/pakai %, Disk C: bebas %/GB, GPU, Motherboard, BIOS, OS Windows 10/11 & Build, pengguna aktif, adaptor & gateway, resolusi, uptime, Keyboard/Mouse Raw Input, ICMP Ping. |
| **Kendali Kelas, Mode & Layar** | ✅ Selesai & Teruji | **`Mode Kelas` & Timer Sesi** (Normal/Presentasi/Praktikum/Ujian + hitung mundur live di Header, pengingat 5 menit & tutup Portal otomatis), `Kirim Pesan`, `Buka URL` serentak, `Kunci Layar` (*fullscreen overlay*) + `Buka Layar` (`UNLOCK` ≤3 dtk + darurat `Ctrl+Shift+Alt+U`). |
| **Kendali Daya & Audit Log** | ✅ Selesai & Teruji | Wake-on-LAN (satuan & massal), Restart, Shutdown (countdown 60 dtk), Batal Mati (`ABORT`), **Sleep**, **Logoff**, pencatatan otomatis ke `%LOCALAPPDATA%\InksLab-daya.log`, ekspor CSV aman dari formula (*anti-CSV injection*). |
| **Portal Pengumpulan Tugas Lokal** | ✅ Selesai & Teruji | Server HTTP/1.1 bawaan (`:8080` / live port rebind), domain lokal (`inkslab.com` + sinkronisasi `HOSTS`), panel pengaturan khusus (Judul Sesi, Pilih Folder, Batas 10–100 MB, Preset Ekstensi, 3 Toggle Privasi, Reset Daftar, Buka di Semua PC), privasi ketat (`HTTP 403` untuk akses file teman). |
| **Jalur Migrasi v0.3 (`.nexa` & CLI)** | ✅ Dipertahankan | Mendukung pembacaan folder SMB `.nexa` lama (termasuk pembersihan UTF-8 BOM) dan argumen CLI `InksLab-Agent.exe "\\SERVER-LAB\Laporan" "Lab 01"`. |

---

## 2. Hasil Build, Pengujian & Performa Terukur

- **Toolchain:** `rustc` stable `x86_64-pc-windows-gnu` (zero-dependency pure Rust `std` + Win32 FFI).
- **Linter:** `cargo clippy --tests -- -D warnings` → **0 warning, 0 error**.
- **Unit Tests:** `cargo test` → **4/4 passed** pada `InksLab` dan **4/4 passed** pada `InksLab-Agent` (`names_and_time`, `wol`, `sha256_and_hmac_vectors`, `bundle_and_transfer_roundtrip`).
- **Uji End-to-End Aktual di Windows x64:**
  - Setup Admin & Login Modal (`InksLabModal`) terverifikasi.
  - TCP Server `:47822` (`TcpTestSucceeded = True`), HTTP Portal `:8080` (`HTTP 200 OK`), `/api/info` & `/api/upload` multipart, blokade akses file teman (`HTTP 403`), auto-fill multi-IP di `Buat Installer`, dan panel pengaturan Portal (`InksLabPortalModal`) terverifikasi secara visual.
- **Ukuran Biner Rilis:**
  - `InksLab.exe`: ~1.24 MB (Target `MASTER_PROMPT.md`: ≤50 MB).
  - `InksLab-Agent.exe`: ~0.97 MB (Target `MASTER_PROMPT.md`: ≤15 MB).

---

## 3. Cakupan Fitur Enterprise Lanjutan (Lihat `ROADMAP.md`)

Fitur skala *School Enterprise* tambahan dari `update/MASTER_PROMPT.md` yang dijadwalkan untuk fase pengembangan berikutnya (tanpa mengganggu kestabilan rilis v2.0 PRO saat ini):
- Arsitektur server terpisah (`InksLab-Server.exe`) + database SQLite WAL & RBAC multi-role (Super Admin, Teknisi, Guru).
- Windows Service + pemisahan `InksLab-Session.exe` dengan IPC lokal.
- Monitoring thumbnail layar live / Remote Assistance & Broadcast layar guru.
- Denah ruang kelas *drag-and-drop*.
- Software Center LAN (repository MSI/EXE bertanda tangan SHA-256).
- Penjadwalan daya & tugas otomatis (cron/scheduler harian).
- Ekstensi browser Manifest V3 (Edge/Chrome) untuk statistik aktivitas belajar.
- Pemaketan MSI berbasis WiX & dukungan Group Policy (GPO).
