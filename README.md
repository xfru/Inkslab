<p align="center">
  <img src="docs/logo-inkslab.png" alt="InksLab Logo" width="120" />
</p>

<h1 align="center">InksLab v2.0 PRO</h1>

<p align="center">
  <strong>Sistem Manajemen, Monitoring Layar HD, & Kendali Laboratorium Komputer Terpusat</strong><br/>
  Dikembangkan oleh <strong>Inkscod</strong> · Native Rust + Win32 Windows x64 · Zero Dependency · 100% LAN Lokal
</p>

<p align="center">
  <img src="https://img.shields.io/badge/Platform-Windows%2010%2F11%20x64-111113?style=flat-square" alt="Windows x64" />
  <img src="https://img.shields.io/badge/Engine-Native%20Rust%20%2B%20Win32-111113?style=flat-square" alt="Rust Win32" />
  <img src="https://img.shields.io/badge/Security-HMAC--SHA256-16A34A?style=flat-square" alt="HMAC-SHA256" />
  <img src="https://img.shields.io/badge/Dependencies-Zero-16A34A?style=flat-square" alt="Zero Dependency" />
</p>

---

## Ringkasan

**InksLab** adalah aplikasi manajemen laboratorium komputer modern buatan **Inkscod** yang dirancang ringan, instan, dan berjalan **100% di jaringan lokal (LAN/WiFi)** tanpa membutuhkan internet maupun server eksternal. Dibangun menggunakan **Rust + Win32 API murni**, InksLab hadir dengan antarmuka **Hitam-Putih Monokrom** yang bersih dan aksen status **Hijau / Kuning / Merah** agar kondisi seluruh komputer siswa terbaca dalam sekilas pandang.

---

## Tangkapan Layar (Screenshots)

### 1. Dashboard Ringkasan Real-Time
Menampilkan 4 kartu KPI klik-langsung (**Total PC**, **Online**, **Offline**, **Peringatan**), grafik aktivitas komputer, donut kesehatan perangkat, status PC terbaru, dan daftar peringatan.

![Dashboard InksLab](docs/screenshots/01-dashboard.png)

### 2. Ruang Lab Terpadu + Panel Inspektor Kanan
Satu halaman terpusat untuk beralih antara **`Grid Layar`**, **`Tabel`**, dan **`Denah Lab` (Drag-and-Drop)**. Klik 1 PC di kiri langsung menampilkan beban CPU/RAM/Disk (indikator Hijau/Kuning/Merah) serta tombol kendali cepat di kanan. Klik ganda langsung membuka **Tampil Layar & Remote**.

![Ruang Lab InksLab](docs/screenshots/02-ruang-lab.png)

### 3. Tugas & Materi (Portal Tugas Lokal & Distribusi File)
Form pengaturan langsung di dalam halaman (tanpa pop-up berlapis). Siswa mengumpulkan tugas lewat browser lokal (`http://inkslab.com:8080`) dengan **Mode Privasi Ketat**—siswa hanya dapat melihat daftar nama yang sudah mengumpulkan dan tidak bisa melihat/mengunduh file milik temannya.

![Tugas dan Materi InksLab](docs/screenshots/03-tugas-materi.png)

### 4. Pengaturan Terpadu (Pasang Klien, Blokir Situs, Jadwal & Mobile PWA)
Empat sub-tab langsung di dalam halaman untuk pemasangan klien cepat via LAN, pemblokiran situs ujian ketat, penjadwalan daya otomatis, hingga akses **Mobile Admin PWA** dari HP.

![Pengaturan InksLab](docs/screenshots/04-pengaturan.png)

---

## Fitur Utama

| Kategori | Fitur | Keterangan |
| :--- | :--- | :--- |
| **Pemantauan & Layar** | **Siaran Layar Guru HD (`1280×720`)** | Bagikan layar PC Guru ke seluruh PC siswa secara penuh (seperti Zoom/Meet) via kompresi `LNXB` cepat di LAN. |
| | **Pantau Layar Live & Simpan Bukti** | Pratinjau layar seluruh siswa sekaligus & simpan bukti tangkapan layar `.bmp` 24-bit ke `Documents\InksLab-Bukti\`. |
| | **Peta Denah Meja Lab** | Seret dan atur posisi kartu PC sesuai denah meja fisik ruang lab (tersimpan otomatis). |
| **Kendali & Remote** | **Remote 2-Mode** | Pilih **Kendali Langsung** (mouse & keyboard real-time tanpa keluar layar) atau **Remote Desktop (RDP)**. |
| | **Kunci & Buka Layar** | Kunci layar 1 PC atau seluruh kelas dengan pesan kustom dan buka kembali dalam 1 klik. |
| | **Blokir Situs (Mode Ujian)** | Blokir domain pengganggu (`youtube.com`, `tiktok.com`, `chatgpt.com`, situs game, dll.) ke seluruh PC siswa sekaligus. |
| | **Manajemen Daya & Jadwal** | Wake-on-LAN (nyalakan massal), Restart, Shutdown, Sleep, Logoff, serta jadwal otomatis harian. |
| **Tugas & Materi** | **Portal Pengumpulan Tugas Lokal** | Upload tugas per kelas lewat browser lokal dengan isolasi privasi antar siswa. |
| | **Kirim Materi 2-in-1** | Dorong file langsung ke `Desktop\Materi-InksLab` di PC siswa atau publikasikan di Portal Web. |
| **Distribusi & Mobile** | **Pasang Klien Cepat & Auto-Update OTA** | Pasang klien lewat link `/install`, perintah `Win+R` zero-click, atau file `.exe` mandiri. Agent otomatis update via OTA. |
| | **Mobile Admin PWA (`/admin`)** | Pantau & kendalikan lab langsung dari HP (1 WiFi) dengan proteksi password hash, rate-limit, cookie `HttpOnly`, dan CSRF token. |
| **Pengawasan** | **Riwayat Aktivitas & Audit Log** | Mencatat aplikasi & tab browser yang dibuka siswa secara otomatis, peringatan situs/game, dan ekspor laporan CSV. |

---

## Panduan Cepat Mulai

### A. Di Komputer Guru / Admin
1. Jalankan **`InksLab.exe`** (tidak perlu instalasi, cukup klik ganda).
2. Pada penggunaan pertama, buat **Password Admin** dan nama laboratorium.
3. Buka menu **Pengaturan → Pasang Klien** untuk mendapatkan link pemasangan lokal.

### B. Memasang Agent di Komputer Siswa (3 Cara)
1. **Paling Cepat (Lewat Browser LAN):**  
   Buka `http://<IP-PC-GURU>:8080/install` di browser PC siswa lalu klik **Unduh & Pasang**.
2. **Zero-Click (`Win + R`):**  
   Salin perintah PowerShell yang tampil di tab **Pengaturan → Pasang Klien**, lalu jalankan di `Win + R` PC siswa.
3. **Offline / Flashdisk:**  
   Klik **Buat Installer .exe** untuk menghasilkan `InksLab-Client-Setup.exe` yang sudah membawa kunci rahasia lab Anda.

> Setelah terpasang, komputer siswa akan otomatis muncul **Online** di halaman **Ruang Lab** dalam hitungan detik dan menerima pembaruan **Auto-Update OTA** secara otomatis di masa mendatang.

---

## Arsitektur Jaringan & Keamanan

| Port | Protokol | Fungsi |
| :--- | :--- | :--- |
| `47821` | UDP | Penemuan otomatis (*Auto-Discovery*) PC siswa di jaringan LAN |
| `47822` | TCP | Telemetri real-time, perintah kendali, transfer file, dan OTA Agent (terautentikasi **HMAC-SHA256**) |
| `8080` | HTTP | Portal Tugas Lokal, distribusi materi, halaman `/install`, stream siaran HD, dan Mobile Admin PWA (`/admin`) |

---

## Build dari Source Code

Memerlukan Rust toolchain target Windows GNU (`stable-x86_64-pc-windows-gnu`):

```powershell
cd native
cargo +stable-x86_64-pc-windows-gnu test
cargo +stable-x86_64-pc-windows-gnu build --release
```

Hasil kompilasi berada di:
- `native\target\release\InksLab.exe`
- `native\target\release\InksLab-Agent.exe`

---

## Lisensi & Pengembang

Dikembangkan oleh **Inkscod**.  
Verifikasi integritas binary rilis dapat dicek pada berkas [`SHA256SUMS.txt`](SHA256SUMS.txt).
