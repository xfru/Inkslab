# Roadmap Pengembangan — InksLab

Dokumen ini menggabungkan capaian **InksLab v2.0 PRO** saat ini dengan target arsitektur **School Enterprise** dari `update/MASTER_PROMPT.md`.

---

## Fase 1 — Selesai & Rilis Produksi (`v2.0.0 PRO`)
- [x] **Desain Visual Solution Style Guide (100% Custom UI)**: Poppins, `#5A81FA` & `#2B308B`, Splash Screen modern, Tabel Kustom Double-Buffered, Dropdown Kustom, dan Modal Kustom tanpa kontrol default OS.
- [x] **Keamanan Admin & Kriptografi Murni**: Setup/Login Password Admin, Kunci Lab 128-bit (`LNX-...`), transfer Kode Admin (`LNXKEY2-...`), tanda tangan HMAC-SHA256 di seluruh protokol LAN.
- [x] **Installer Client Mandiri**: Generator `InksLab-Client-Setup-<Lab>.exe` dengan *auto-fill* multi-IP PC Admin, auto-start Windows, tes koneksi saat instal, dan berjalan diam-diam tanpa konsol.
- [x] **Jaringan Multi-IP & Firewall 1-Klik**: Deteksi seluruh IPv4 LAN, UDP discovery multi-interface + lintas subnet, dan tombol 1-klik **`Buka Firewall`** (`UDP 47821`, `TCP 47822`, `TCP Portal`).
- [x] **Telemetri 24 Parameter & Diagnostik**: CPU/RAM/Disk, GPU, Motherboard, BIOS, OS, Pengguna Aktif, Gateway, Resolusi, Keyboard/Mouse, Tes Ping ICMP, Ekspor CSV aman formula, dan Log Daya.
- [x] **Kendali Kelas & Daya Lengkap**: Kirim Pesan, Buka URL serentak, **Kunci Layar (`LOCK`) + Buka Layar (`UNLOCK`)** tanpa password Windows, WoL (satuan & massal), Restart, Shutdown, Abort, **Sleep**, dan **Logoff**.
- [x] **Portal Pengumpulan Tugas Lokal**: Server HTTP/1.1 lokal (domain lokal + IP), panel pengaturan khusus (Sesi Tugas, Folder Picker, Batas 10–100 MB, Preset Ekstensi, 3 Toggle Privasi, Reset Daftar, Buka di Semua PC), privasi ketat anti-intip (`403 Forbidden`).

---

## Fase 2 — Peningkatan Operasional Lab (`v2.1` — Sedang Berjalan)
- [x] **Mode Kelas & Timer Praktikum (`Mode Kelas`)**: Preset 1-klik (Normal, Presentasi, Praktikum, Ujian) + hitung mundur live di Header Dashboard dengan pengingat 5 menit otomatis & penutupan Portal saat waktu habis.
- [ ] **Penjadwalan Otomatis (Scheduler)**: Jadwal harian per ruang (contoh: `06:30` WoL, `15:45` Pengumuman, `16:00` Shutdown otomatis).
- [ ] **Denah Ruang Kelas (Floor Plan)**: Tata letak meja drag-and-drop dengan indikator status PC langsung di denah.
- [ ] **UUID Perangkat Persisten & Deteksi Perubahan Hardware**: Deteksi otomatis jika RAM berkurang, SSD melemah, atau keyboard/mouse tercabut selama sesi.

---

## Fase 3 — Arsitektur School Enterprise (`v3.0` — Skala 100–250+ PC)
- [ ] **Server Terdedikasi & SQLite WAL (`InksLab-Server.exe`)**: Penyimpanan riwayat jangka panjang, RBAC multi-peran (Super Admin, Teknisi, Guru), dan *audit trail* terpusat.
- [ ] **Pemisahan Windows Service & Desktop Session (`InksLab-Session.exe`)**: Dukungan penuh lintas sesi pengguna & UAC.
- [ ] **Monitoring Layar & Remote Assistance**: Thumbnail live (1–2 FPS), View-Only, Remote Control, dan Broadcast Layar Guru.
- [ ] **Software Center LAN**: Repository paket MSI/EXE terverifikasi SHA-256 untuk instalasi/update massal di seluruh lab.
- [ ] **Ekstensi Browser Manifest V3 (Edge & Chrome)**: Statistik penggunaan website pendidikan/ujian secara transparan.
- [ ] **Paket Installer MSI (WiX) & Group Policy (GPO)** serta mekanisme pembaruan otomatis terverifikasi.
