#![allow(dead_code)]
use std::{
    fs,
    path::Path,
    time::{SystemTime, UNIX_EPOCH},
};

pub const DISCOVERY_PORT: u16 = 47821;
pub const CONTROL_PORT: u16 = 47822;
pub const CONFIG_MAGIC: &[u8; 8] = b"LNXCFG2\0";

pub fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs()
}

/// Mengubah Unix timestamp (UTC) menjadi format tanggal-waktu lokal dengan offset detik.
pub fn format_timestamp_utc_offset(unix_secs: u64, tz_offset_secs: i64) -> String {
    let local = (unix_secs as i64).saturating_add(tz_offset_secs).max(0) as u64;
    let days = (local / 86_400) as i64;
    let rem = local % 86_400;
    let hh = rem / 3600;
    let mm = (rem % 3600) / 60;
    let ss = rem % 60;

    let z = days + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = (z - era * 146_097) as u64;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146_096) / 365;
    let mut y = (yoe as i64) + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    if m <= 2 {
        y += 1;
    }
    format!("{y:04}-{m:02}-{d:02} {hh:02}:{mm:02}:{ss:02}")
}

pub fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(Some(0)).collect()
}

pub fn text(s: &[u16]) -> String {
    let end = s.iter().position(|&v| v == 0).unwrap_or(s.len());
    String::from_utf16_lossy(&s[..end])
}

pub fn valid(name: &str) -> bool {
    !name.is_empty()
        && name.len() <= 15
        && !name.starts_with('-')
        && !name.ends_with('-')
        && name
            .bytes()
            .all(|c| c.is_ascii_alphanumeric() || c == b'-' || c == b'_')
}

pub fn packet(address: &str) -> Option<[u8; 102]> {
    let clean = address.trim();
    let sep = if clean.contains(':') { ':' } else { '-' };
    let parts = clean
        .split(sep)
        .map(|part| u8::from_str_radix(part, 16))
        .collect::<Result<Vec<_>, _>>()
        .ok()?;
    if parts.len() != 6 || (parts[0] & 1) != 0 || parts.iter().all(|&x| x == 0) {
        return None;
    }
    let mut pkt = [0xFFu8; 102];
    for chunk in pkt[6..].chunks_mut(6) {
        chunk.copy_from_slice(&parts);
    }
    Some(pkt)
}

pub fn format_uptime(minutes: u64) -> String {
    let days = minutes / 1440;
    let hours = (minutes % 1440) / 60;
    let mins = minutes % 60;
    if days > 0 {
        format!("{days}h {hours}j {mins}m")
    } else if hours > 0 {
        format!("{hours}j {mins}m")
    } else {
        format!("{mins} mnt")
    }
}

// ============================================================================
// KRIPTOGRAFI MURNI (ZERO-DEPENDENCY SHA-256 & HMAC-SHA256)
// ============================================================================

const K256: [u32; 64] = [
    0x428a2f98, 0x71374491, 0xb5c0fbcf, 0xe9b5dba5, 0x3956c25b, 0x59f111f1, 0x923f82a4, 0xab1c5ed5,
    0xd807aa98, 0x12835b01, 0x243185be, 0x550c7dc3, 0x72be5d74, 0x80deb1fe, 0x9bdc06a7, 0xc19bf174,
    0xe49b69c1, 0xefbe4786, 0x0fc19dc6, 0x240ca1cc, 0x2de92c6f, 0x4a7484aa, 0x5cb0a9dc, 0x76f988da,
    0x983e5152, 0xa831c66d, 0xb00327c8, 0xbf597fc7, 0xc6e00bf3, 0xd5a79147, 0x06ca6351, 0x14292967,
    0x27b70a85, 0x2e1b2138, 0x4d2c6dfc, 0x53380d13, 0x650a7354, 0x766a0abb, 0x81c2c92e, 0x92722c85,
    0xa2bfe8a1, 0xa81a664b, 0xc24b8b70, 0xc76c51a3, 0xd192e819, 0xd6990624, 0xf40e3585, 0x106aa070,
    0x19a4c116, 0x1e376c08, 0x2748774c, 0x34b0bcb5, 0x391c0cb3, 0x4ed8aa4a, 0x5b9cca4f, 0x682e6ff3,
    0x748f82ee, 0x78a5636f, 0x84c87814, 0x8cc70208, 0x90befffa, 0xa4506ceb, 0xbef9a3f7, 0xc67178f2,
];

pub fn sha256(data: &[u8]) -> [u8; 32] {
    let mut h: [u32; 8] = [
        0x6a09e667, 0xbb67ae85, 0x3c6ef372, 0xa54ff53a, 0x510e527f, 0x9b05688c, 0x1f83d9ab,
        0x5be0cd19,
    ];

    let bit_len = (data.len() as u64).wrapping_mul(8);
    let mut msg = Vec::with_capacity(data.len() + 72);
    msg.extend_from_slice(data);
    msg.push(0x80);
    while (msg.len() % 64) != 56 {
        msg.push(0);
    }
    msg.extend_from_slice(&bit_len.to_be_bytes());

    for chunk in msg.as_chunks::<64>().0 {
        let mut w = [0u32; 64];
        for i in 0..16 {
            w[i] = u32::from_be_bytes([
                chunk[i * 4],
                chunk[i * 4 + 1],
                chunk[i * 4 + 2],
                chunk[i * 4 + 3],
            ]);
        }
        for i in 16..64 {
            let s0 = w[i - 15].rotate_right(7) ^ w[i - 15].rotate_right(18) ^ (w[i - 15] >> 3);
            let s1 = w[i - 2].rotate_right(17) ^ w[i - 2].rotate_right(19) ^ (w[i - 2] >> 10);
            w[i] = w[i - 16]
                .wrapping_add(s0)
                .wrapping_add(w[i - 7])
                .wrapping_add(s1);
        }

        let [mut a, mut b, mut c, mut d, mut e, mut f, mut g, mut hh] = h;
        for i in 0..64 {
            let s1 = e.rotate_right(6) ^ e.rotate_right(11) ^ e.rotate_right(25);
            let ch = (e & f) ^ ((!e) & g);
            let temp1 = hh
                .wrapping_add(s1)
                .wrapping_add(ch)
                .wrapping_add(K256[i])
                .wrapping_add(w[i]);
            let s0 = a.rotate_right(2) ^ a.rotate_right(13) ^ a.rotate_right(22);
            let maj = (a & b) ^ (a & c) ^ (b & c);
            let temp2 = s0.wrapping_add(maj);

            hh = g;
            g = f;
            f = e;
            e = d.wrapping_add(temp1);
            d = c;
            c = b;
            b = a;
            a = temp1.wrapping_add(temp2);
        }

        h[0] = h[0].wrapping_add(a);
        h[1] = h[1].wrapping_add(b);
        h[2] = h[2].wrapping_add(c);
        h[3] = h[3].wrapping_add(d);
        h[4] = h[4].wrapping_add(e);
        h[5] = h[5].wrapping_add(f);
        h[6] = h[6].wrapping_add(g);
        h[7] = h[7].wrapping_add(hh);
    }

    let mut out = [0u8; 32];
    for (i, word) in h.iter().enumerate() {
        out[i * 4..i * 4 + 4].copy_from_slice(&word.to_be_bytes());
    }
    out
}

pub fn hmac_sha256(key: &[u8], data: &[u8]) -> [u8; 32] {
    let mut k_block = [0u8; 64];
    if key.len() > 64 {
        let digest = sha256(key);
        k_block[..32].copy_from_slice(&digest);
    } else {
        k_block[..key.len()].copy_from_slice(key);
    }

    let mut ipad = [0x36u8; 64];
    let mut opad = [0x5cu8; 64];
    for i in 0..64 {
        ipad[i] ^= k_block[i];
        opad[i] ^= k_block[i];
    }

    let mut inner = Vec::with_capacity(64 + data.len());
    inner.extend_from_slice(&ipad);
    inner.extend_from_slice(data);
    let inner_hash = sha256(&inner);

    let mut outer = Vec::with_capacity(96);
    outer.extend_from_slice(&opad);
    outer.extend_from_slice(&inner_hash);
    sha256(&outer)
}

pub fn to_hex(bytes: &[u8]) -> String {
    let mut s = String::with_capacity(bytes.len() * 2);
    for b in bytes {
        s.push_str(&format!("{b:02x}"));
    }
    s
}

pub fn from_hex(s: &str) -> Option<Vec<u8>> {
    let clean: String = s
        .chars()
        .filter(|c| !c.is_whitespace() && *c != '-')
        .collect();
    if !clean.len().is_multiple_of(2) || clean.is_empty() {
        return None;
    }
    let mut out = Vec::with_capacity(clean.len() / 2);
    for i in (0..clean.len()).step_by(2) {
        let b = u8::from_str_radix(&clean[i..i + 2], 16).ok()?;
        out.push(b);
    }
    Some(out)
}

pub fn constant_time_eq(a: &[u8], b: &[u8]) -> bool {
    if a.len() != b.len() {
        return false;
    }
    let mut diff = 0u8;
    for (x, y) in a.iter().zip(b.iter()) {
        diff |= x ^ y;
    }
    diff == 0
}

pub fn sign_text(secret_key: &str, payload: &str) -> String {
    let mac = hmac_sha256(secret_key.as_bytes(), payload.as_bytes());
    to_hex(&mac[..16]) // 128-bit truncated HMAC (32 hex chars)
}

pub fn verify_text(secret_key: &str, payload: &str, sig_hex: &str) -> bool {
    let expected = sign_text(secret_key, payload);
    constant_time_eq(
        expected.as_bytes(),
        sig_hex.trim().to_ascii_lowercase().as_bytes(),
    )
}

pub fn hash_password(salt: &str, password: &str) -> String {
    let mut cur = hmac_sha256(salt.as_bytes(), password.as_bytes());
    for _ in 0..4096 {
        cur = hmac_sha256(&cur, password.as_bytes());
    }
    to_hex(&cur)
}

/// Membuat kunci rahasia lab 128-bit berbentuk mudah dibaca (contoh: `LNX-A1B2-C3D4-E5F6-7890`).
pub fn generate_lab_key() -> String {
    let mut seed = Vec::new();
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_nanos();
    seed.extend_from_slice(&nanos.to_le_bytes());
    seed.extend_from_slice(&std::process::id().to_le_bytes());
    let ptr_addr = (&seed as *const Vec<u8>) as usize;
    seed.extend_from_slice(&ptr_addr.to_le_bytes());
    if let Ok(pc) = std::env::var("COMPUTERNAME") {
        seed.extend_from_slice(pc.as_bytes());
    }
    let h = sha256(&seed);
    let hex = to_hex(&h[..8]).to_ascii_uppercase();
    format!(
        "LNX-{}-{}-{}-{}",
        &hex[0..4],
        &hex[4..8],
        &hex[8..12],
        &hex[12..16]
    )
}

/// Enkripsi/dekripsi stream simetris SHA-256 CTR sederhana untuk payload konfigurasi tersemat.
pub fn xor_stream(key_material: &[u8], data: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(data.len());
    for (blk_idx, chunk) in data.chunks(32).enumerate() {
        let mut inp = Vec::with_capacity(key_material.len() + 8);
        inp.extend_from_slice(key_material);
        inp.extend_from_slice(&(blk_idx as u64).to_le_bytes());
        let pad = sha256(&inp);
        for (i, &b) in chunk.iter().enumerate() {
            out.push(b ^ pad[i]);
        }
    }
    out
}

// ============================================================================
// KONFIGURASI CLIENT TERSEMAT DI DALAM BINARY (SELF-CONTAINED INSTALLER)
// Layout footer di akhir berkas .exe:
//   [Payload terenkripsi (N byte)] [u32 LE panjang N] [8 byte CONFIG_MAGIC "LNXCFG2\0"]
// ============================================================================

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ClientBundleConfig {
    pub lab_name: String,
    pub secret_key: String,
    pub master_host: String, // IP/Hostname opsional (jika kosong, otomatis UDP Discovery)
    pub shared_folder: String, // Folder SMB opsional (mode Hybrid)
    pub tcp_port: u16,
}

const BUNDLE_OBF_KEY: &[u8] = b"LabNexa-v2-ClientBundle-Integrity-Key-2026";

impl ClientBundleConfig {
    pub fn serialize(&self) -> Vec<u8> {
        let plain = format!(
            "{}\n{}\n{}\n{}\n{}",
            self.lab_name.replace(['\r', '\n'], " ").trim(),
            self.secret_key.replace(['\r', '\n'], " ").trim(),
            self.master_host.replace(['\r', '\n'], " ").trim(),
            self.shared_folder.replace(['\r', '\n'], " ").trim(),
            if self.tcp_port == 0 {
                CONTROL_PORT
            } else {
                self.tcp_port
            }
        );
        xor_stream(BUNDLE_OBF_KEY, plain.as_bytes())
    }

    pub fn deserialize(enc: &[u8]) -> Option<Self> {
        let plain = xor_stream(BUNDLE_OBF_KEY, enc);
        let text = String::from_utf8(plain).ok()?;
        let lines: Vec<&str> = text.split('\n').collect();
        if lines.len() < 5 {
            return None;
        }
        let secret_key = lines[1].trim().to_string();
        if secret_key.is_empty() {
            return None;
        }
        Some(Self {
            lab_name: lines[0].trim().to_string(),
            secret_key,
            master_host: lines[2].trim().to_string(),
            shared_folder: lines[3].trim().to_string(),
            tcp_port: lines[4].trim().parse::<u16>().unwrap_or(CONTROL_PORT),
        })
    }
}

/// Membaca konfigurasi tersemat dari akhir berkas executable (jika ada).
pub fn read_embedded_config(exe_path: &Path) -> Option<ClientBundleConfig> {
    let bytes = fs::read(exe_path).ok()?;
    if bytes.len() < 16 {
        return None;
    }
    let tail_magic = &bytes[bytes.len() - 8..];
    if tail_magic != CONFIG_MAGIC {
        return None;
    }
    let len_bytes: [u8; 4] = bytes[bytes.len() - 12..bytes.len() - 8].try_into().ok()?;
    let payload_len = u32::from_le_bytes(len_bytes) as usize;
    if payload_len == 0 || payload_len > 8192 || bytes.len() < 12 + payload_len {
        return None;
    }
    let start = bytes.len() - 12 - payload_len;
    let payload = &bytes[start..bytes.len() - 12];
    ClientBundleConfig::deserialize(payload)
}

/// Memotong footer konfigurasi `LNXCFG2` dari akhir buffer executable jika ada.
pub fn strip_embedded_config(bytes: &mut Vec<u8>) {
    if bytes.len() >= 16 && &bytes[bytes.len() - 8..] == CONFIG_MAGIC {
        if let Ok(len_bytes) = bytes[bytes.len() - 12..bytes.len() - 8].try_into() {
            let old_len = u32::from_le_bytes(len_bytes) as usize;
            if old_len <= 8192 && bytes.len() >= 12 + old_len {
                bytes.truncate(bytes.len() - 12 - old_len);
            }
        }
    }
}

/// Menyematkan konfigurasi terenkripsi `LNXCFG2` di ujung buffer executable.
pub fn append_embedded_config(base: &mut Vec<u8>, cfg: &ClientBundleConfig) {
    strip_embedded_config(base);
    let payload = cfg.serialize();
    let len_u32 = payload.len() as u32;
    base.extend_from_slice(&payload);
    base.extend_from_slice(&len_u32.to_le_bytes());
    base.extend_from_slice(CONFIG_MAGIC);
}

/// Membaca berkas executable dasar (tanpa footer `LNXCFG2`) beserta hash SHA-256 heksadesimalnya.
pub fn base_binary_sha256(exe_path: &Path) -> Option<(Vec<u8>, String)> {
    let mut base = fs::read(exe_path).ok()?;
    strip_embedded_config(&mut base);
    if base.len() < 1024 {
        return None;
    }
    let hash = to_hex(&sha256(&base));
    Some((base, hash))
}

/// Membangun berkas installer mandiri `LabNexa-Client-Setup.exe` dari template `LabNexa-Agent.exe`
/// dengan menyematkan konfigurasi terenkripsi di ujung berkas.
pub fn build_client_installer(
    agent_template: &Path,
    output_path: &Path,
    cfg: &ClientBundleConfig,
) -> std::io::Result<()> {
    let mut base = fs::read(agent_template)?;
    append_embedded_config(&mut base, cfg);
    fs::write(output_path, base)
}

/// Kode Kunci Admin yang dapat diekspor/impor antar PC Guru/Teknisi (format: `LABNEXA-KEY::<lab>|<secret>|<host>|<folder>`).
pub fn export_admin_transfer_code(lab: &str, secret: &str, host: &str, folder: &str) -> String {
    let plain = format!("{lab}\t{secret}\t{host}\t{folder}");
    let enc = xor_stream(b"LabNexa-AdminTransfer-2026", plain.as_bytes());
    format!("LNXKEY2-{}", to_hex(&enc).to_ascii_uppercase())
}

pub fn import_admin_transfer_code(code: &str) -> Option<(String, String, String, String)> {
    let clean = code.trim();
    let hex = clean
        .strip_prefix("LNXKEY2-")
        .or_else(|| clean.strip_prefix("lnxkey2-"))?;
    let enc = from_hex(hex)?;
    let plain = xor_stream(b"LabNexa-AdminTransfer-2026", &enc);
    let s = String::from_utf8(plain).ok()?;
    let parts: Vec<&str> = s.split('\t').collect();
    if parts.len() < 4 || parts[1].trim().is_empty() {
        return None;
    }
    Some((
        parts[0].trim().to_string(),
        parts[1].trim().to_string(),
        parts[2].trim().to_string(),
        parts[3].trim().to_string(),
    ))
}

/// Mengompres frame BGR24 (top-down) ke format biner ringkas RGB565 + PackBits RLE untuk Siaran Layar HD.
pub fn encode_bgr_to_rle565(width: u16, height: u16, bgr: &[u8]) -> Vec<u8> {
    let px_count = (width as usize) * (height as usize);
    if bgr.len() < px_count * 3 {
        return Vec::new();
    }
    let mut pix = Vec::with_capacity(px_count);
    for c in bgr[..px_count * 3].as_chunks::<3>().0 {
        let b = (c[0] >> 3) as u16;
        let g = (c[1] >> 2) as u16;
        let r = (c[2] >> 3) as u16;
        pix.push((r << 11) | (g << 5) | b);
    }

    let mut out = Vec::with_capacity(px_count / 2 + 16);
    out.extend_from_slice(b"LNXB");
    out.extend_from_slice(&width.to_le_bytes());
    out.extend_from_slice(&height.to_le_bytes());

    let mut i = 0usize;
    while i < px_count {
        let mut run = 1usize;
        while i + run < px_count && run < 32768 && pix[i + run] == pix[i] {
            run += 1;
        }
        if run >= 3 {
            let hdr: u16 = 0x8000 | ((run - 1) as u16);
            out.extend_from_slice(&hdr.to_le_bytes());
            out.extend_from_slice(&pix[i].to_le_bytes());
            i += run;
        } else {
            let start = i;
            let mut lit = 0usize;
            while i < px_count && lit < 32768 {
                if i + 2 < px_count && pix[i] == pix[i + 1] && pix[i] == pix[i + 2] {
                    break;
                }
                i += 1;
                lit += 1;
            }
            let hdr: u16 = (lit - 1) as u16;
            out.extend_from_slice(&hdr.to_le_bytes());
            for &v in &pix[start..start + lit] {
                out.extend_from_slice(&v.to_le_bytes());
            }
        }
    }
    out
}

/// Mendekode paket `LNXB` RGB565+RLE kembali menjadi `(width, height, top_down_bgr24)`.
pub fn decode_rle565_to_bgr(data: &[u8]) -> Option<(u32, u32, Vec<u8>)> {
    if data.len() < 8 || &data[0..4] != b"LNXB" {
        return None;
    }
    let w = u16::from_le_bytes([data[4], data[5]]) as u32;
    let h = u16::from_le_bytes([data[6], data[7]]) as u32;
    if w == 0 || h == 0 || w > 1920 || h > 1080 {
        return None;
    }
    let px_total = (w as usize) * (h as usize);
    let mut bgr = Vec::with_capacity(px_total * 3);
    let mut pos = 8usize;
    let push_rgb565 = |out: &mut Vec<u8>, v: u16| {
        let r = (((v >> 11) & 0x1F) * 255 / 31) as u8;
        let g = (((v >> 5) & 0x3F) * 255 / 63) as u8;
        let b = ((v & 0x1F) * 255 / 31) as u8;
        out.push(b);
        out.push(g);
        out.push(r);
    };
    while pos + 2 <= data.len() && bgr.len() < px_total * 3 {
        let hdr = u16::from_le_bytes([data[pos], data[pos + 1]]);
        pos += 2;
        let count = ((hdr & 0x7FFF) as usize) + 1;
        if (hdr & 0x8000) != 0 {
            if pos + 2 > data.len() {
                break;
            }
            let val = u16::from_le_bytes([data[pos], data[pos + 1]]);
            pos += 2;
            for _ in 0..count {
                if bgr.len() >= px_total * 3 {
                    break;
                }
                push_rgb565(&mut bgr, val);
            }
        } else {
            for _ in 0..count {
                if pos + 2 > data.len() || bgr.len() >= px_total * 3 {
                    break;
                }
                let val = u16::from_le_bytes([data[pos], data[pos + 1]]);
                pos += 2;
                push_rgb565(&mut bgr, val);
            }
        }
    }
    if bgr.len() != px_total * 3 {
        return None;
    }
    Some((w, h, bgr))
}

/// Menyimpan frame top-down BGR24 menjadi berkas gambar `.bmp` 24-bit standar Windows.
pub fn write_bmp_24(
    path: &Path,
    width: u32,
    height: u32,
    top_down_bgr: &[u8],
) -> std::io::Result<()> {
    let row_bytes = (width as usize) * 3;
    let pad = (4 - (row_bytes % 4)) % 4;
    let stride = row_bytes + pad;
    let img_size = (stride * (height as usize)) as u32;
    let file_size = 54 + img_size;
    let mut out = Vec::with_capacity(file_size as usize);

    // BITMAPFILEHEADER (14 bytes)
    out.extend_from_slice(b"BM");
    out.extend_from_slice(&file_size.to_le_bytes());
    out.extend_from_slice(&0u32.to_le_bytes());
    out.extend_from_slice(&54u32.to_le_bytes());
    // BITMAPINFOHEADER (40 bytes)
    out.extend_from_slice(&40u32.to_le_bytes());
    out.extend_from_slice(&(width as i32).to_le_bytes());
    out.extend_from_slice(&(height as i32).to_le_bytes()); // bottom-up standard BMP
    out.extend_from_slice(&1u16.to_le_bytes());
    out.extend_from_slice(&24u16.to_le_bytes());
    out.extend_from_slice(&0u32.to_le_bytes());
    out.extend_from_slice(&img_size.to_le_bytes());
    out.extend_from_slice(&2835i32.to_le_bytes());
    out.extend_from_slice(&2835i32.to_le_bytes());
    out.extend_from_slice(&0u32.to_le_bytes());
    out.extend_from_slice(&0u32.to_le_bytes());

    let pad_zeros = [0u8; 3];
    for y in (0..height as usize).rev() {
        let start = y * row_bytes;
        let end = (start + row_bytes).min(top_down_bgr.len());
        if end > start {
            out.extend_from_slice(&top_down_bgr[start..end]);
        }
        if pad > 0 {
            out.extend_from_slice(&pad_zeros[..pad]);
        }
    }
    fs::write(path, out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wol() {
        let p = packet("00-11-22-33-44-55").unwrap();
        assert_eq!(&p[..6], &[255; 6]);
        assert_eq!(&p[96..], &[0, 17, 34, 51, 68, 85]);
        assert!(packet("00:aa:bb:cc:dd:ee").is_some());
        assert!(packet("00").is_none());
        assert!(packet("FF-FF-FF-FF-FF-FF").is_none());
    }

    #[test]
    fn rle565_roundtrip_and_compression() {
        let w = 16u16;
        let h = 8u16;
        let mut bgr = vec![0u8; (w as usize) * (h as usize) * 3];
        for (i, c) in bgr.as_chunks_mut::<3>().0.iter_mut().enumerate() {
            if i < 64 {
                c[0] = 248;
                c[1] = 128;
                c[2] = 32;
            } else {
                c[0] = (i as u8) & 0xF8;
                c[1] = ((i * 3) as u8) & 0xFC;
                c[2] = ((i * 5) as u8) & 0xF8;
            }
        }
        let enc = encode_bgr_to_rle565(w, h, &bgr);
        assert!(enc.len() < bgr.len());
        let (dw, dh, dec) = decode_rle565_to_bgr(&enc).expect("decode failed");
        assert_eq!((dw, dh), (w as u32, h as u32));
        assert_eq!(dec.len(), bgr.len());
    }

    #[test]
    fn sha256_and_hmac_vectors() {
        // NIST SHA-256("abc") = ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad
        assert_eq!(
            to_hex(&sha256(b"abc")),
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
        let key = "LNX-TEST-1234";
        let sig = sign_text(key, "PC01|SHUTDOWN|12345");
        assert!(verify_text(key, "PC01|SHUTDOWN|12345", &sig));
        assert!(!verify_text("LNX-WRONG", "PC01|SHUTDOWN|12345", &sig));
    }

    #[test]
    fn bundle_and_transfer_roundtrip() {
        let cfg = ClientBundleConfig {
            lab_name: "Lab Komputer 1".into(),
            secret_key: "LNX-1122-3344-5566-7788".into(),
            master_host: "192.168.10.1".into(),
            shared_folder: r"\\SERVER\Laporan".into(),
            tcp_port: 47822,
        };
        let ser = cfg.serialize();
        let dec = ClientBundleConfig::deserialize(&ser).unwrap();
        assert_eq!(cfg, dec);

        let code = export_admin_transfer_code(
            &cfg.lab_name,
            &cfg.secret_key,
            &cfg.master_host,
            &cfg.shared_folder,
        );
        let (l, s, h, f) = import_admin_transfer_code(&code).unwrap();
        assert_eq!(l, cfg.lab_name);
        assert_eq!(s, cfg.secret_key);
        assert_eq!(h, cfg.master_host);
        assert_eq!(f, cfg.shared_folder);
    }

    #[test]
    fn names_and_time() {
        assert!(valid("LAB-PC01"));
        assert!(valid("LAB_PC_01"));
        assert!(!valid("../PC"));
        assert_eq!(format_uptime(125), "2j 5m");
        assert_eq!(format_timestamp_utc_offset(0, 0), "1970-01-01 00:00:00");
    }
}
