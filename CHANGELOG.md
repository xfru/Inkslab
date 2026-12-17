# Changelog — InksLab

Seluruh perubahan penting pada proyek **InksLab** didokumentasikan dalam berkas ini.

---

## [2.0.0] — Rilis Keamanan Kunci Lab, Installer Client Mandiri & 100% Custom UI (2026-12-17)

### Ditambahkan (Added)
- **Keamanan Admin & Kriptografi Murni (Zero-Dependency SHA-256 + HMAC-SHA256)**:
  - Layar **Setup Awal & Login Password Admin** berdesain modern untuk mengunci aplikasi Dashboard Master.
  - Pembangkitan **Kunci Rahasia Lab 128-bit (`LNX-XXXX-XXXX-XXXX-XXXX`)** otomatis serta fitur **Salin / Impor Kode Kunci Admin (`LNXKEY2-...`)** agar PC guru/teknisi lain dapat mengelola lab yang sama tanpa instal ulang PC siswa.
- **Generator Installer Client Mandiri (`Buat Installer`)**:
  - Menghasilkan 1 berkas **`InksLab-Client-Setup-<NamaLab>.exe`** yang sudah dibundel Kunci Lab terenkripsi (`LNXCFG2` footer).
  - Saat diklik ganda 1x di PC siswa, installer otomatis menyalin agen ke sistem, mendaftarkan *Auto-Start* Windows (`HKLM`/`HKCU Run`), dan berjalan **diam-diam di latar belakang tanpa jendela konsol** (`#![windows_subsystem = "windows"]`).
- **Komunikasi LAN Hybrid Otomatis (UDP Auto-Discovery :47821 + TCP Server :47822 + SMB)**:
  - Agent otomatis menemukan PC Admin di jaringan LAN (mendukung DHCP), mengirim 24 parameter telemetri bertanda tangan HMAC-SHA256, dan menerima perintah langsung dari Master tanpa repot setting UAC Workgroup Windows.
- **Fitur Kendali Kelas & Daya Baru**:
  - **`Kirim Pesan`**: Mengirim pop-up pengumuman ke layar 1 PC atau seluruh PC Online.
  - **`Kunci Layar` (`LOCK`) & `Buka Layar` (`UNLOCK`)**: Layar kunci *fullscreen overlay* modern yang dapat dibuka kembali secara jarak jauh dalam ≤3 detik tanpa password Windows (dilengkapi *shortcut* darurat `Ctrl+Shift+Alt+U` di PC siswa).
  - **`Buka URL`**: Membuka alamat website ujian/LMS (`https://...`) serentak di browser seluruh PC siswa.
  - **`Tidurkan PC` (`SLEEP`) & `Keluar Akun Siswa` (`LOGOFF`)**: Tambahan aksi daya pada menu klik kanan sesuai spesifikasi School Enterprise.
  - **`Buka Firewall` 1-Klik & Multi-IP Auto-Fill**: Pembukaan aturan Windows Firewall (`UDP 47821`, `TCP 47822`, `TCP Portal`) dalam 1 klik serta pengisian otomatis seluruh IPv4 PC Admin di Pembuat Installer untuk jaringan multi-IP/lintas subnet.
- **Dokumentasi Enterprise Tergabung**:
  - Menambahkan `PROGRESS.md`, `ARCHITECTURE.md`, dan `ROADMAP.md` yang menyatukan rilis produksi v2.0 PRO dengan spesifikasi `update/MASTER_PROMPT.md` serta jalur migrasi pengguna lama `update/MULAI.txt`.
- **Portal Pengumpulan Tugas Lokal (`Portal Tugas` / `file_portal.rs`)**:
  - Server HTTP/1.1 zero-dependency bawaan di PC Admin untuk menggantikan Google Drive secara lokal di lab (mendukung pergantian port secara langsung tanpa restart aplikasi).
  - Mendukung akses melalui **domain lokal yang dapat diubah** (default `inkslab.com:8080` dengan sinkronisasi `HOSTS` otomatis ke PC siswa) maupun langsung melalui **alamat IP PC Admin**.
  - **Panel Pengaturan Portal Khusus (`InksLabPortalModal`)**: dilengkapi tombol aksi cepat 1-klik (`Buka di Browser`, `Salin Link`, `Buka di Semua PC`, `Reset Daftar`), judul/sesi tugas aktif, tombol `Pilih...` folder penyimpanan (Windows Folder Picker), pemilih batas ukuran (`10 / 25 / 50 / 100 MB`), preset filter tipe file (`Semua / Dokumen / Arsip / Gambar` + ekstensi kustom), serta 3 *toggle switch* modern (**Terima Tugas**, **Daftar Pengumpul / Mode Rahasia Penuh**, dan **Izinkan Kirim Ulang / 1x Kirim**).
  - UI Web modern (*Visual Solution Style Guide*) dengan form **Nama Siswa**, **Pilihan Kelas** (daftar kelas dibuat oleh Admin), **Catatan**, dan area *drag-and-drop* upload + *progress bar*.
  - File tersimpan terpisah otomatis ke subfolder per kelas di PC Admin, dengan **isolasi privasi ketat**: siswa hanya dapat melihat daftar nama yang sudah mengumpulkan (`✓ Terkumpul`), tanpa akses melihat/mengunduh file milik temannya (`HTTP 403 Forbidden`).
- **100% Custom Modern UI (Menghapus Seluruh Kontrol Default OS)**:
  - Mengganti `COMBOBOX` standar Windows dengan **Custom Pill Dropdown + Rounded Popup Window** (`InksLabDropdownPopup`).
  - Mengganti `SysListView32` standar Windows dengan **Custom Double-Buffered Table Canvas** (`InksLabTable`) lengkap dengan *rounded status pills*, highlight baris terpilih bergaya Style Guide (`#F2F4FF` + strip kiri `#5A81FA`), header *Click-to-Sort*, scrollbar tipis, dan navigasi keyboard.
  - Mengganti dialog standar dengan **Custom Rounded Modal Dialogs** (`InksLabModal`) untuk Login, Setup Admin, Pembuat Installer, Kirim Pesan, dan Buka URL.

---

## [1.1.0] — Rilis PRO Telemetri 24-Parameter & Diagnostik
- Telemetri CPU/RAM/Disk GB, GPU, Motherboard, OS Windows 10/11, Pengguna Aktif, Gateway, Resolusi, 6 Kartu KPI, Panel Inspeksi Visual 3-Kolom, Tes Ping ICMP, dan Kendali Daya Massal.

## [1.0.0] — Rilis Sistem Desain Visual Solution
- Perombakan desain awal mengikuti *Visual Solution Style Guide* (Poppins, `#5A81FA` & `#2B308B`, Splash Screen, Ikon 32-bit, & Metadata PE).
