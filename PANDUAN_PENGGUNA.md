# Panduan Pengguna & Administrasi InksLab v1.1 PRO

Dokumen ini berisi panduan langkah demi langkah bagi teknisi, administrator jaringan, maupun guru/operator laboratorium untuk memasang, mengonfigurasi, mengamankan, dan mengoperasikan **InksLab v1.1 PRO** pada lingkungan laboratorium komputer Windows 10/11.

---

## Daftar Isi
1. [Kebutuhan Sistem](#1-kebutuhan-sistem)
2. [Persiapan Folder Bersama (Shared Folder SMB)](#2-persiapan-folder-bersama-shared-folder-smb)
3. [Pemasangan Otomatis InksLab-Agent di PC Klien](#3-pemasangan-otomatis-inkslab-agent-di-pc-klien)
4. [Menggunakan Dashboard Master (InksLab.exe)](#4-menggunakan-dashboard-master-inkslabexe)
5. [Konfigurasi Wake-on-LAN (Menyalakan PC Jarak Jauh)](#5-konfigurasi-wake-on-lan-menyalakan-pc-jarak-jauh)
6. [Konfigurasi Remote Shutdown & Restart Windows](#6-konfigurasi-remote-shutdown--restart-windows)
7. [Penyimpanan Data Lokal, CSV, & Audit Log](#7-penyimpanan-data-lokal-csv--audit-log)
8. [Pemecahan Masalah (Troubleshooting)](#8-pemecahan-masalah-troubleshooting)

---

## 1. Kebutuhan Sistem

- **Sistem Operasi**: Windows 10 (64-bit) atau Windows 11 (64-bit).
- **Jaringan**: LAN (Ethernet direkomendasikan untuk fitur *Wake-on-LAN*) atau Wi-Fi dalam satu jaringan lokal / VLAN yang memiliki akses ke folder bersama SMB.
- **Penamaan Komputer**: Setiap PC klien wajib memiliki **Nama Komputer Windows unik** (maksimal 15 karakter berupa huruf, angka, tanda hubung `-`, atau garis bawah `_`, contoh: `LAB1-PC01`, `LAB1-PC02`).
- **Sinkronisasi Jam**: Pastikan jam dan zona waktu seluruh komputer serta server selaras (gunakan sinkronisasi waktu otomatis Windows / NTP) karena status **Online** dihitung dari selisih waktu laporan maksimal **60 detik**.

---

## 2. Persiapan Folder Bersama (Shared Folder SMB)

InksLab tidak membutuhkan instalasi server database khusus; seluruh komunikasi berjalan melalui sebuah folder bersama (*Shared Folder*) di PC Server/Operator.

1. Buat folder di komputer server/operator, misalnya `D:\InksLabLaporan`.
2. Klik kanan folder tersebut → **Properties** → tab **Sharing** → **Advanced Sharing**.
3. Centang **Share this folder**, beri nama share misalnya `Laporan` (sehingga alamat jaringannya menjadi `\\NAMA-SERVER\Laporan`).
4. Atur **Permissions** & tab **Security (NTFS ACL)**:
   - **Akun Operator / Guru**: Berikan hak **Read** (cukup membaca berkas `.nexa`).
   - **Akun PC Siswa / Agen**: Berikan hak **Read & Write / Modify** pada folder tersebut agar `InksLab-Agent.exe` dapat membuat `<NAMA-PC>.tmp` dan memperbarui `<NAMA-PC>.nexa`.
   - *Rekomendasi Keamanan*: Nonaktifkan izin hapus berkas milik pengguna lain (*Creator Owner* saja yang boleh mengubah berkasnya) apabila lingkungan lab memerlukan isolasi ketat.

---

## 3. Pemasangan Otomatis InksLab-Agent di PC Klien

Salin berkas `InksLab-Agent.exe` ke folder lokal di setiap PC klien, misalnya `C:\Program Files\InksLab\InksLab-Agent.exe`.

### Opsi A: Otomatis Berjalan Saat Login Menggunakan Task Scheduler (Disarankan)
Jalankan perintah berikut di **PowerShell (Run as Administrator)** pada setiap PC klien (sesuaikan alamat server dan nama lab):

```powershell
$Action = New-ScheduledTaskAction -Execute "C:\Program Files\InksLab\InksLab-Agent.exe" `
    -Argument '"\\SERVER-LAB\Laporan" "Lab Komputer 1"'
$Trigger = New-ScheduledTaskTrigger -AtLogOn
$Settings = New-ScheduledTaskSettingsSet -AllowStartIfOnBatteries -DontStopIfGoingOnBatteries -ExecutionTimeLimit 0
Register-ScheduledTask -TaskName "InksLabAgent" -Action $Action -Trigger $Trigger -Settings $Settings -Description "Agen Inventaris InksLab"
```

> **Tips Menyembunyikan Konsol Agen**: Jika Anda tidak ingin siswa menutup jendela konsol hitam `InksLab-Agent.exe`, atur Task Scheduler agar berjalan di bawah akun sistem/service lokal (`-User "SYSTEM"` dengan `-AtStartup`) **asalkan** *Computer Account* pada domain memiliki akses tulis ke folder SMB, atau gunakan akun khusus agen non-interaktif.

### Opsi B: Pintasan Folder Startup Windows
1. Tekan `Win + R`, ketik `shell:common startup`, lalu tekan **Enter**.
2. Buat *Shortcut* menuju `C:\Program Files\InksLab\InksLab-Agent.exe`.
3. Klik kanan *Shortcut* → **Properties** → pada kotak **Target**, tambahkan argumen di belakangnya:
   ```text
   "C:\Program Files\InksLab\InksLab-Agent.exe" "\\SERVER-LAB\Laporan" "Lab Komputer 1"
   ```

---

## 4. Menggunakan Dashboard Master (`InksLab.exe`)

1. **Layar Pemuatan (*Loading Screen*) & Kontrol Header**:
   - Saat dijalankan, *Splash Screen* akan menyiapkan komponen tampilan High-DPI dan memindai laporan awal.
   - Di kanan atas Header tersedia 3 tombol:
     - **`Bersih Usang`**: Menghapus berkas `.nexa` milik komputer yang sudah tidak aktif lebih dari **24 jam** agar daftar lab tetap bersih.
     - **`● Sync 15d`**: Menampilkan hitung mundur pembaruan otomatis setiap detik. Klik tombol ini jika ingin **menjeda (`❚❚ Dijeda`)** atau melanjutkan sinkronisasi otomatis.
     - **`Tentang v1.1`**: Menampilkan ringkasan fitur dan pintasan keyboard.
2. **Enam Kartu KPI Analitik**:
   - Menampilkan ringkasan laboratorium secara instan: **Total Unit** (jumlah ruang lab & baris tampil), **Unit Online** (% aktif), **Unit Offline**, **Perlu Dicek** (skor kesehatan lab %), **Rata Beban Lab** (rata-rata CPU% & RAM% live), serta **Rata Sisa Disk C** (% kapasitas kosong).
3. **Toolbar Folder, Pemilih Ruang Lab, Pencarian & Pengurutan Tabel**:
   - Klik **`Folder...`** untuk memilih folder laporan bersama (lokal atau SMB), atau ketik jalurnya lalu tekan **`Enter`** / **`F5`** / **`Segarkan`**.
   - Gunakan dropdown **`Semua Ruang Lab`** untuk memfokuskan tampilan pada satu ruang laboratorium saja.
   - Ketik kata kunci di kapsul **`Cari PC, user, IP, GPU...`** (tekan `Ctrl+F` untuk fokus cepat, dan `Esc` untuk mengosongkan pencarian).
   - Klik tab **`Semua`**, **`Online`**, **`Offline`**, atau **`Perlu Cek`** untuk menyaring status.
   - **Klik Header Kolom** mana pun pada tabel (*Komputer, Ruang Lab, Pengguna, Status, IP, CPU, RAM, Disk C, Periferal, Sistem OS, Uptime*) untuk mengurutkan data naik (`↑`) atau turun (`↓`).
4. **Panel Inspeksi Visual 3-Kolom & Alat Diagnostik Cepat**:
   - Klik baris komputer pada tabel untuk melihat:
     - *Kolom Kiri*: Grafik batang (*gauge bar*) **Beban CPU (%)**, **Pemakaian RAM (% & GB)**, dan **Penyimpanan Disk C (% & GB)**.
     - *Kolom Tengah*: Model **Prosesor**, **Kartu Grafis (GPU)**, **Edisi Windows + Resolusi Layar**, serta **Motherboard + BIOS + Uptime**.
     - *Kolom Kanan*: **IPv4 + Default Gateway**, **MAC + Kesiapan WoL**, **Nama Adaptor LAN/Wi-Fi**, serta **Status Keyboard/Mouse & Diagnostik**.
   - Gunakan tombol **`Tes Ping`** (mengukur waktu respons ICMP Echo ms / port TCP), **`Salin IP`**, atau **`Salin Spek`** (menyalin laporan lengkap 15 baris ke Clipboard).
   - **Klik Kanan** pada baris tabel untuk membuka menu cepat: *Tes Ping*, *Salin IP*, *Salin MAC*, *Salin Spesifikasi*, *Buka Remote Desktop (`mstsc`)*, *Buka Network Share (`\\PC`)*, serta aksi daya.
5. **Kendali Daya Satuan & Massal**:
   - **Satuan**: `Nyalakan (WoL)`, `Restart PC`, `Matikan PC` (jeda peringatan 60 detik), serta **`Batal Mati`** untuk membatalkan hitung mundur shutdown/restart yang sedang berjalan di PC target.
   - **Massal (*Batch*)**: **`WoL Semua`** mengirim Magic Packet serentak ke seluruh PC yang tampil di filter saat ini, sedangkan **`Matikan Lab`** mematikan seluruh PC klien Online yang tampil (otomatis mengecualikan PC operator sendiri demi keamanan).

---

## 5. Konfigurasi Wake-on-LAN (Menyalakan PC Jarak Jauh)

Agar tombol **`Nyalakan (WoL)`** dapat menghidupkan PC klien yang sedang mati (*Shutdown*):

1. **Pengaturan BIOS / UEFI PC Klien**:
   - Masuk ke BIOS/UEFI → aktifkan opsi **Wake on LAN**, **Power On By PCI-E / LAN**, dan nonaktifkan **ErP / EuP Ready** (karena mode hemat daya ErP mematikan arus standby kartu LAN saat PC mati).
2. **Pengaturan Driver Kartu LAN di Windows**:
   - Buka **Device Manager** → **Network adapters** → klik kanan kartu Ethernet PC → **Properties**.
   - Pada tab **Advanced**, pastikan **Wake on Magic Packet** diatur ke **Enabled**.
   - Pada tab **Power Management**, centang **Allow this device to wake the computer** dan **Only allow a magic packet to wake the computer**.
3. **Matikan Fast Startup Windows (Penting di Windows 10/11)**:
   - Pada banyak motherboard, *Windows Fast Startup* (hibernasi hibrida S4) memblokir Wake-on-LAN. Buka **Control Panel → Power Options → Choose what the power buttons do**, lalu hilangkan centang **Turn on fast startup**.

---

## 6. Konfigurasi Remote Shutdown & Restart Windows

Tombol **`Restart PC`** dan **`Matikan PC`** menggunakan API standar Windows (`InitiateSystemShutdownExW`) dengan waktu tunda **60 detik** agar pengguna PC target sempat menyimpan pekerjaannya. Agar perintah ini diizinkan oleh PC target:

1. **Akun Administrator yang Selaras**:
   - Pada jaringan **Active Directory (Domain)**: Jalankan `InksLab.exe` menggunakan akun Domain Admin atau akun operator yang masuk ke grup *Administrators* pada PC klien.
   - Pada jaringan **Workgroup (Tanpa Domain)**:
     1. Buat akun administrator lokal dengan **username dan password yang sama persis** di PC Operator dan seluruh PC Klien.
     2. Buka izin token UAC jarak jauh pada PC Klien dengan menjalankan perintah ini sekali di **PowerShell (Admin)** PC Klien:
        ```powershell
        New-ItemProperty -Path "HKLM:\SOFTWARE\Microsoft\Windows\CurrentVersion\Policies\System" `
            -Name "LocalAccountTokenFilterPolicy" -PropertyType DWord -Value 1 -Force
        ```
2. **Aturan Windows Firewall pada PC Klien**:
   - Aktifkan aturan bawaan **Remote Service Management / Windows Management Instrumentation (WMI) / File and Printer Sharing**:
     ```powershell
     Enable-NetFirewallRule -DisplayGroup "File and Printer Sharing"
     ```
3. **Resolusi Nama Komputer**:
   - Pastikan PC Operator dapat memanggil nama PC Klien (uji dengan `ping NAMA-PC-KLIEN`).

---

## 7. Penyimpanan Data Lokal, CSV, & Audit Log

Seluruh berkas operasional milik operator disimpan secara aman di folder profil pengguna `%LOCALAPPDATA%` (contoh: `C:\Users\<NamaAnda>\AppData\Local\`):

- **`InksLab-folder.txt`**: Menyimpan path folder laporan bersama yang terakhir dibuka.
- **`InksLab-<timestamp>.csv`**: Hasil ekspor tabel inventaris saat Anda menekan tombol **`Ekspor CSV`**. Menggunakan encoding UTF-8 dengan BOM sehingga seluruh kolom langsung terpisah rapi saat dibuka dengan klik ganda di Microsoft Excel.
- **`InksLab-daya.log`**: Catatan audit setiap perintah *Nyalakan*, *Restart*, dan *Matikan* beserta waktu Unix, IP, MAC, dan status keberhasilannya. Dapat dibuka kapan saja melalui tombol **`Buka Log Daya`**.

---

## 8. Pemecahan Masalah (Troubleshooting)

| Gejala / Masalah | Penyebab Umum | Solusi |
|---|---|---|
| PC Klien tampil **Offline** padahal menyala | Jam sistem tidak sinkron lebih dari 60 detik, atau Agent tertutup | Sinkronkan jam Windows (*Sync now* di pengaturan Date & Time) dan pastikan `InksLab-Agent.exe` berjalan. |
| Tombol **Restart / Matikan** menampilkan `Access is denied (os error 5)` | Akun operator tidak memiliki hak Admin Remote pada PC target | Terapkan konfigurasi bagian [6. Konfigurasi Remote Shutdown](#6-konfigurasi-remote-shutdown--restart-windows) (khususnya `LocalAccountTokenFilterPolicy` pada jaringan Workgroup). |
| Tombol **Restart / Matikan** menampilkan `The network path was not found (os error 53)` | Firewall memblokir SMB/RPC atau nama PC tidak ditemukan lewat DNS/NetBIOS | Aktifkan *File and Printer Sharing* di Firewall PC target dan pastikan `ping <NAMA-PC>` berhasil. |
| Tombol **Nyalakan (WoL)** terkirim tetapi PC tidak menyala | PC terhubung lewat Wi-Fi, ErP aktif di BIOS, atau *Fast Startup* Windows aktif | Gunakan kabel LAN Ethernet, aktifkan *Wake on PCI-E/LAN* di BIOS, dan matikan *Fast Startup* Windows. |
| Keyboard/Mouse selalu terdeteksi **OK** meskipun dilepas pada laptop/PC tertentu | Perangkat virtual (*Remote Desktop*, *PS/2 internal motherboard*, atau *dongle wireless*) masih terdaftar di sistem | Perilaku normal Windows Raw Input API: selama dongle USB penerima sinyal masih tertancap atau port PS/2 aktif, Windows tetap melaporkan antarmuka HID tersebut ada. |
