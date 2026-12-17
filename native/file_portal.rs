use crate::common::*;
use crate::lan_server::LanHub;
use std::{
    collections::HashMap,
    fs,
    io::{Read, Write},
    net::{TcpListener, TcpStream, UdpSocket},
    os::windows::process::CommandExt,
    path::{Path, PathBuf},
    process::Command,
    sync::{
        atomic::{AtomicBool, Ordering},
        Arc, Mutex,
    },
    thread,
    time::Duration,
};

#[link(name = "iphlpapi")]
extern "system" {
    fn GetAdaptersInfo(data: *mut u8, length: *mut u32) -> u32;
}

const CREATE_NO_WINDOW: u32 = 0x0800_0000;

const HARD_MAX_UPLOAD_BYTES: usize = 200 * 1024 * 1024; // Batas keras memori HTTP

#[derive(Clone, Debug)]
pub struct PortalConfig {
    pub domain: String,
    pub port: u16,
    pub storage_dir: PathBuf,
    pub classes: Vec<String>,
    pub lab_title: String,
    pub accepting_uploads: bool,
    pub assignment_title: String,
    pub max_file_mb: u32,
    pub allowed_exts: String,
    pub show_submitters_list: bool,
    pub allow_resubmit: bool,
}

impl Default for PortalConfig {
    fn default() -> Self {
        let base = std::env::var_os("USERPROFILE")
            .map(|p| PathBuf::from(p).join("Documents").join("InksLab-Tugas"))
            .unwrap_or_else(|| PathBuf::from(r"C:\InksLab-Tugas"));
        Self {
            domain: "inkslab.com".into(),
            port: 8080,
            storage_dir: base,
            classes: vec![
                "X-RPL-1".into(),
                "X-RPL-2".into(),
                "XI-TKJ-1".into(),
                "XII-MM-1".into(),
            ],
            lab_title: "Lab Komputer".into(),
            accepting_uploads: true,
            assignment_title: "Tugas Praktikum".into(),
            max_file_mb: 50,
            allowed_exts: String::new(),
            show_submitters_list: true,
            allow_resubmit: true,
        }
    }
}

#[derive(Clone, Debug)]
pub struct SubmissionMeta {
    pub student_name: String,
    pub class_name: String,
    pub note: String,
    pub file_ext: String,
    pub file_size: u64,
    pub timestamp: u64,
    pub client_ip: String,
}

pub struct PortalHub {
    pub config: PortalConfig,
    pub running: bool,
    pub active_port: u16,
    pub local_ip: String,
    pub submissions: Vec<SubmissionMeta>,
    pub agent_template_path: Option<PathBuf>,
    pub installer_bundle: Option<ClientBundleConfig>,
    pub lan_hub: Option<Arc<Mutex<LanHub>>>,
    pub admin_pw_salt: String,
    pub admin_pw_hash: String,
    /// session_token -> (csrf_token, last_seen_unix)
    admin_sessions: HashMap<String, (String, u64)>,
    /// peer_ip -> (failed_attempts, lock_until_unix)
    login_fails: HashMap<String, (u32, u64)>,
    pub broadcast_active: bool,
    pub broadcast_frame: Option<Vec<u8>>,
    stop_flag: Option<Arc<AtomicBool>>,
}

impl PortalHub {
    pub fn new(cfg: PortalConfig) -> Arc<Mutex<Self>> {
        let local_ip = detect_local_ipv4().unwrap_or_else(|| "127.0.0.1".into());
        let subs = load_submissions_index(&cfg.storage_dir);
        Arc::new(Mutex::new(Self {
            config: cfg,
            running: false,
            active_port: 0,
            local_ip,
            submissions: subs,
            agent_template_path: None,
            installer_bundle: None,
            lan_hub: None,
            admin_pw_salt: String::new(),
            admin_pw_hash: String::new(),
            admin_sessions: HashMap::new(),
            login_fails: HashMap::new(),
            broadcast_active: false,
            broadcast_frame: None,
            stop_flag: None,
        }))
    }
}

/// Memperbarui status & frame HD (`LNXB`) Siaran Layar Guru untuk ditarik seluruh PC siswa lewat `/api/broadcast/frame`.
pub fn set_broadcast_frame(hub: &Arc<Mutex<PortalHub>>, active: bool, frame: Option<Vec<u8>>) {
    if let Ok(mut g) = hub.lock() {
        g.broadcast_active = active;
        if active {
            if frame.is_some() {
                g.broadcast_frame = frame;
            }
        } else {
            g.broadcast_frame = None;
        }
    }
}

/// Menghubungkan server LAN & kredensial Admin agar Mobile Admin PWA (`/admin`) aktif dengan keamanan ekstra.
pub fn attach_mobile_admin(
    hub: &Arc<Mutex<PortalHub>>,
    lan_hub: Arc<Mutex<LanHub>>,
    pw_salt: String,
    pw_hash: String,
) {
    if let Ok(mut g) = hub.lock() {
        g.lan_hub = Some(lan_hub);
        g.admin_pw_salt = pw_salt;
        g.admin_pw_hash = pw_hash;
    }
}

/// Menetapkan template biner `InksLab-Agent.exe` beserta konfigurasi lab aktif agar bisa diunduh cepat lewat `/install` dan `/download/installer`.
pub fn set_installer_source(
    hub: &Arc<Mutex<PortalHub>>,
    template_path: PathBuf,
    bundle: ClientBundleConfig,
) {
    if let Ok(mut g) = hub.lock() {
        g.agent_template_path = Some(template_path);
        g.installer_bundle = Some(bundle);
    }
}

/// Mengosongkan daftar pengumpul yang tampil di web untuk sesi baru (file tugas lama di folder tetap aman).
pub fn reset_submissions_index(hub: &Arc<Mutex<PortalHub>>) {
    if let Ok(mut g) = hub.lock() {
        let index_path = g.config.storage_dir.join("_daftar_pengumpul.tsv");
        let _ = fs::write(index_path, "");
        g.submissions.clear();
    }
}

/// Mengumpulkan seluruh IPv4 aktif non-loopback & non-APIPA dari seluruh adapter jaringan PC Admin
/// (prioritas adapter fisik LAN/Wi-Fi, lalu fallback rute UDP).
pub fn detect_all_local_ipv4() -> Vec<String> {
    let mut scored: Vec<(u8, String)> = Vec::new();

    let mut size: u32 = 0;
    let first = unsafe { GetAdaptersInfo(std::ptr::null_mut(), &mut size) };
    if first == 111 || first == 0 {
        let alloc_len = (size as usize).max(32768);
        let mut buf = vec![0u8; alloc_len];
        let mut actual_size = alloc_len as u32;
        if unsafe { GetAdaptersInfo(buf.as_mut_ptr(), &mut actual_size) } == 0 {
            let mut ptr = buf.as_ptr();
            while !ptr.is_null() {
                unsafe {
                    let adapter_type = std::ptr::read_unaligned(ptr.add(420) as *const u32);
                    let desc_bytes = std::slice::from_raw_parts(ptr.add(272), 132);
                    let desc_end = desc_bytes
                        .iter()
                        .position(|&b| b == 0)
                        .unwrap_or(desc_bytes.len());
                    let desc =
                        String::from_utf8_lossy(&desc_bytes[..desc_end]).to_ascii_lowercase();
                    let is_virt = [
                        "virtual",
                        "vmware",
                        "vbox",
                        "hyper-v",
                        "loopback",
                        "bluetooth",
                        "npcap",
                        "wintun",
                        "wireguard",
                        "tap-",
                    ]
                    .iter()
                    .any(|kw| desc.contains(kw));

                    // Baca seluruh daftar IP pada adapter ini (IP_ADDR_STRING linked list di offset 440)
                    let mut ip_node = ptr.add(440);
                    let mut guard_cnt = 0;
                    while !ip_node.is_null() && guard_cnt < 16 {
                        guard_cnt += 1;
                        let ip_bytes = std::slice::from_raw_parts(ip_node.add(8), 16);
                        let ip_end = ip_bytes
                            .iter()
                            .position(|&b| b == 0)
                            .unwrap_or(ip_bytes.len());
                        let ip = String::from_utf8_lossy(&ip_bytes[..ip_end])
                            .trim()
                            .to_string();
                        if !ip.is_empty()
                            && ip != "0.0.0.0"
                            && !ip.starts_with("127.")
                            && !ip.starts_with("169.254.")
                        {
                            let is_private = ip.starts_with("192.168.")
                                || ip.starts_with("10.")
                                || ip.starts_with("172.");
                            let rank = match (adapter_type, is_virt, is_private) {
                                (6, false, true) => 1,
                                (71, false, true) => 2,
                                (6, false, false) => 3,
                                (71, false, false) => 4,
                                (_, false, _) => 5,
                                _ => 8,
                            };
                            if !scored.iter().any(|(_, existing)| existing == &ip) {
                                scored.push((rank, ip));
                            }
                        }
                        ip_node = std::ptr::read_unaligned(ip_node as *const *const u8);
                    }
                    ptr = std::ptr::read_unaligned(ptr as *const *const u8);
                }
            }
        }
    }

    // Tambahkan juga IP rute utama UDP jika belum masuk daftar
    if let Ok(sock) = UdpSocket::bind("0.0.0.0:0") {
        let _ = sock.connect("8.8.8.8:80");
        if let Ok(addr) = sock.local_addr() {
            let ip = addr.ip().to_string();
            if ip != "0.0.0.0"
                && !ip.starts_with("127.")
                && !ip.starts_with("169.254.")
                && !scored.iter().any(|(_, existing)| existing == &ip)
            {
                scored.push((6, ip));
            }
        }
    }

    scored.sort_by_key(|(r, _)| *r);
    scored.into_iter().map(|(_, ip)| ip).collect()
}

/// Mendeteksi IPv4 LAN utama PC Admin.
pub fn detect_local_ipv4() -> Option<String> {
    detect_all_local_ipv4().into_iter().next()
}

/// Memeriksa apakah aturan Windows Firewall untuk InksLab sudah terdaftar.
pub fn is_firewall_configured() -> bool {
    Command::new("netsh")
        .args([
            "advfirewall",
            "firewall",
            "show",
            "rule",
            "name=InksLab LAN Control",
        ])
        .creation_flags(CREATE_NO_WINDOW)
        .output()
        .map(|o| o.status.success())
        .unwrap_or(false)
}

/// Membangun argumen perintah netsh untuk membuka seluruh port InksLab (UDP 47821, TCP 47822, TCP Portal).
pub fn firewall_netsh_batch_cmd(portal_port: u16) -> String {
    let p = if portal_port == 0 { 8080 } else { portal_port };
    format!(
        "netsh advfirewall firewall delete rule name=\"InksLab LAN Discovery\" >nul 2>&1 & \
         netsh advfirewall firewall delete rule name=\"InksLab LAN Control\" >nul 2>&1 & \
         netsh advfirewall firewall delete rule name=\"InksLab Portal Tugas\" >nul 2>&1 & \
         netsh advfirewall firewall add rule name=\"InksLab LAN Discovery\" dir=in action=allow protocol=UDP localport={DISCOVERY_PORT} profile=any & \
         netsh advfirewall firewall add rule name=\"InksLab LAN Control\" dir=in action=allow protocol=TCP localport={CONTROL_PORT} profile=any & \
         netsh advfirewall firewall add rule name=\"InksLab Portal Tugas\" dir=in action=allow protocol=TCP localport={p} profile=any"
    )
}

/// Mencoba mendaftarkan aturan Windows Firewall secara diam-diam (berhasil otomatis bila InksLab dijalankan sebagai Admin).
pub fn ensure_firewall_rules_silent(portal_port: u16) -> bool {
    let batch = firewall_netsh_batch_cmd(portal_port);
    Command::new("cmd.exe")
        .args(["/C", &batch])
        .creation_flags(CREATE_NO_WINDOW)
        .status()
        .map(|s| s.success())
        .unwrap_or(false)
}

/// Memetakan domain lokal pada berkas hosts Windows lokal (memerlukan hak Admin; gagal dengan aman jika non-Admin).
pub fn try_update_windows_hosts(domain: &str, target_ip: &str) -> bool {
    let clean_dom = sanitize_domain(domain);
    if clean_dom.is_empty() || target_ip.is_empty() {
        return false;
    }
    let hosts_path = PathBuf::from(r"C:\Windows\System32\drivers\etc\hosts");
    let Ok(existing) = fs::read_to_string(&hosts_path) else {
        return false;
    };
    let marker = "# InksLab-Portal";
    let mut lines: Vec<String> = existing
        .lines()
        .filter(|l| !l.contains(marker))
        .map(|s| s.to_string())
        .collect();
    lines.push(format!("{target_ip}\t{clean_dom}\t{marker}"));
    let mut out = lines.join("\r\n");
    out.push_str("\r\n");
    fs::write(&hosts_path, out).is_ok()
}

pub fn sanitize_domain(raw: &str) -> String {
    raw.trim()
        .trim_start_matches("http://")
        .trim_start_matches("https://")
        .split('/')
        .next()
        .unwrap_or("")
        .split(':')
        .next()
        .unwrap_or("")
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || *c == '.' || *c == '-')
        .collect::<String>()
        .to_ascii_lowercase()
}

fn sanitize_path_segment(raw: &str, fallback: &str, max_len: usize) -> String {
    let mut cleaned: String = raw
        .trim()
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || matches!(c, ' ' | '-' | '_' | '.') {
                c
            } else {
                '_'
            }
        })
        .collect();
    while cleaned.contains("..") {
        cleaned = cleaned.replace("..", ".");
    }
    cleaned = cleaned
        .trim_matches(|c| c == '.' || c == ' ' || c == '_')
        .to_string();
    if cleaned.len() > max_len {
        cleaned.truncate(max_len);
    }
    if cleaned.is_empty() {
        fallback.to_string()
    } else {
        cleaned
    }
}

fn json_escape(s: &str) -> String {
    let mut out = String::with_capacity(s.len() + 8);
    for c in s.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if (c as u32) < 0x20 => {}
            c => out.push(c),
        }
    }
    out
}

fn load_submissions_index(storage_dir: &Path) -> Vec<SubmissionMeta> {
    let index_path = storage_dir.join("_daftar_pengumpul.tsv");
    let Ok(raw) = fs::read_to_string(index_path) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for line in raw.lines() {
        let p: Vec<&str> = line.split('\t').collect();
        if p.len() >= 7 {
            out.push(SubmissionMeta {
                timestamp: p[0].parse::<u64>().unwrap_or(0),
                class_name: p[1].to_string(),
                student_name: p[2].to_string(),
                note: p[3].to_string(),
                file_ext: p[4].to_string(),
                file_size: p[5].parse::<u64>().unwrap_or(0),
                client_ip: p[6].to_string(),
            });
        }
    }
    out
}

fn append_submission_index(storage_dir: &Path, sub: &SubmissionMeta) {
    let _ = fs::create_dir_all(storage_dir);
    let index_path = storage_dir.join("_daftar_pengumpul.tsv");
    if let Ok(mut f) = fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(index_path)
    {
        let _ = writeln!(
            f,
            "{}\t{}\t{}\t{}\t{}\t{}\t{}",
            sub.timestamp,
            sub.class_name.replace(['\t', '\r', '\n'], " "),
            sub.student_name.replace(['\t', '\r', '\n'], " "),
            sub.note.replace(['\t', '\r', '\n'], " "),
            sub.file_ext.replace(['\t', '\r', '\n'], " "),
            sub.file_size,
            sub.client_ip
        );
    }
}

/// Menjalankan atau memperbarui HTTP Server Portal Tugas (mendukung pergantian port langsung tanpa restart).
pub fn start_or_update_portal(
    hub: Arc<Mutex<PortalHub>>,
    new_cfg: PortalConfig,
) -> Result<u16, String> {
    let _ = fs::create_dir_all(&new_cfg.storage_dir);
    for cls in &new_cfg.classes {
        let safe_cls = sanitize_path_segment(cls, "Umum", 40);
        let _ = fs::create_dir_all(new_cfg.storage_dir.join(safe_cls));
    }

    let subs = load_submissions_index(&new_cfg.storage_dir);
    let local_ip = detect_local_ipv4().unwrap_or_else(|| "127.0.0.1".into());

    // Coba petakan domain lokal di PC Admin sendiri (berhasil otomatis bila Admin)
    let _ = try_update_windows_hosts(&new_cfg.domain, &local_ip);

    let req_port = if new_cfg.port == 0 {
        8080
    } else {
        new_cfg.port
    };

    let (already_running, current_port, old_stop) = {
        let mut g = hub.lock().map_err(|_| "Gagal mengunci state portal.")?;
        g.config = new_cfg.clone();
        g.local_ip = local_ip;
        g.submissions = subs;
        (g.running, g.active_port, g.stop_flag.clone())
    };

    // Jika server sudah aktif pada port yang sama, konfigurasi baru langsung berlaku seketika
    if already_running && current_port == req_port {
        return Ok(current_port);
    }

    // Jika port berubah, hentikan listener lama lalu buka port baru
    if let Some(flag) = old_stop {
        flag.store(true, Ordering::SeqCst);
        thread::sleep(Duration::from_millis(160));
    }

    let listener = TcpListener::bind(("0.0.0.0", req_port))
        .or_else(|_| TcpListener::bind(("0.0.0.0", 8080)))
        .or_else(|_| TcpListener::bind(("0.0.0.0", 8088)))
        .map_err(|e| format!("Gagal membuka port HTTP Portal Tugas: {e}"))?;
    let _ = listener.set_nonblocking(true);

    let bound_port = listener.local_addr().map(|a| a.port()).unwrap_or(req_port);
    let stop_flag = Arc::new(AtomicBool::new(false));

    {
        let mut g = hub.lock().map_err(|_| "Gagal mengunci state portal.")?;
        g.running = true;
        g.active_port = bound_port;
        g.config.port = bound_port;
        g.stop_flag = Some(Arc::clone(&stop_flag));
    }

    let hub_clone = Arc::clone(&hub);
    thread::spawn(move || {
        while !stop_flag.load(Ordering::Relaxed) {
            match listener.accept() {
                Ok((stream, _)) => {
                    let _ = stream.set_nonblocking(false);
                    let h = Arc::clone(&hub_clone);
                    thread::spawn(move || handle_http_connection(stream, h));
                }
                Err(ref e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                    thread::sleep(Duration::from_millis(80));
                }
                Err(_) => {
                    thread::sleep(Duration::from_millis(120));
                }
            }
        }
    });

    Ok(bound_port)
}

fn find_subsequence(haystack: &[u8], needle: &[u8]) -> Option<usize> {
    if needle.is_empty() || haystack.len() < needle.len() {
        return None;
    }
    haystack.windows(needle.len()).position(|w| w == needle)
}

fn send_http_response(stream: &mut TcpStream, status: &str, content_type: &str, body: &[u8]) {
    let header = format!(
        "HTTP/1.1 {status}\r\n\
         Content-Type: {content_type}\r\n\
         Content-Length: {}\r\n\
         Cache-Control: no-store, no-cache, must-revalidate\r\n\
         X-Content-Type-Options: nosniff\r\n\
         X-Frame-Options: DENY\r\n\
         Referrer-Policy: no-referrer\r\n\
         Connection: close\r\n\r\n",
        body.len()
    );
    let _ = stream.write_all(header.as_bytes());
    let _ = stream.write_all(body);
    let _ = stream.flush();
}

fn send_http_with_cookie(
    stream: &mut TcpStream,
    status: &str,
    content_type: &str,
    cookie: &str,
    body: &[u8],
) {
    let header = format!(
        "HTTP/1.1 {status}\r\n\
         Content-Type: {content_type}\r\n\
         Set-Cookie: {cookie}\r\n\
         Content-Length: {}\r\n\
         Cache-Control: no-store, no-cache, must-revalidate\r\n\
         X-Content-Type-Options: nosniff\r\n\
         X-Frame-Options: DENY\r\n\
         Connection: close\r\n\r\n",
        body.len()
    );
    let _ = stream.write_all(header.as_bytes());
    let _ = stream.write_all(body);
    let _ = stream.flush();
}

fn extract_cookie_val(cookie_hdr: &str, name: &str) -> Option<String> {
    let pref = format!("{name}=");
    for part in cookie_hdr.split(';') {
        let t = part.trim();
        if let Some(v) = t.strip_prefix(&pref) {
            return Some(v.trim().to_string());
        }
    }
    None
}

fn extract_json_str(body: &str, key: &str) -> String {
    let pat = format!("\"{key}\"");
    let Some(pos) = body.find(&pat) else {
        return String::new();
    };
    let rest = &body[pos + pat.len()..];
    let Some(colon) = rest.find(':') else {
        return String::new();
    };
    let after = rest[colon + 1..].trim_start();
    if !after.starts_with('"') {
        return String::new();
    }
    let mut out = String::new();
    let mut chars = after[1..].chars();
    while let Some(c) = chars.next() {
        if c == '\\' {
            if let Some(nc) = chars.next() {
                match nc {
                    'n' => out.push('\n'),
                    'r' => out.push('\r'),
                    't' => out.push('\t'),
                    '"' => out.push('"'),
                    '\\' => out.push('\\'),
                    other => out.push(other),
                }
            }
        } else if c == '"' {
            break;
        } else {
            out.push(c);
        }
    }
    out
}

fn read_small_body(
    stream: &mut TcpStream,
    buf: &[u8],
    hdr_end: usize,
    content_length: usize,
) -> String {
    let cl = content_length.min(16_384);
    let body_start = hdr_end + 4;
    let mut body = Vec::with_capacity(cl);
    if buf.len() > body_start {
        let take = (buf.len() - body_start).min(cl);
        body.extend_from_slice(&buf[body_start..body_start + take]);
    }
    let mut chunk = [0u8; 4096];
    while body.len() < cl {
        let to_read = (cl - body.len()).min(chunk.len());
        match stream.read(&mut chunk[..to_read]) {
            Ok(0) | Err(_) => break,
            Ok(n) => body.extend_from_slice(&chunk[..n]),
        }
    }
    String::from_utf8_lossy(&body).into_owned()
}

fn send_http_download(stream: &mut TcpStream, filename: &str, body: &[u8]) {
    let safe_hdr_name: String = filename
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_' | ' '))
        .collect();
    let disp_name = if safe_hdr_name.is_empty() {
        "materi.bin"
    } else {
        safe_hdr_name.as_str()
    };
    let header = format!(
        "HTTP/1.1 200 OK\r\n\
         Content-Type: application/octet-stream\r\n\
         Content-Disposition: attachment; filename=\"{disp_name}\"\r\n\
         Content-Length: {}\r\n\
         Cache-Control: no-store, no-cache, must-revalidate\r\n\
         X-Content-Type-Options: nosniff\r\n\
         Connection: close\r\n\r\n",
        body.len()
    );
    let _ = stream.write_all(header.as_bytes());
    let _ = stream.write_all(body);
    let _ = stream.flush();
}

fn percent_decode_segment(raw: &str) -> String {
    let bytes = raw.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' && i + 2 < bytes.len() {
            let hi = (bytes[i + 1] as char).to_digit(16);
            let lo = (bytes[i + 2] as char).to_digit(16);
            if let (Some(h), Some(l)) = (hi, lo) {
                out.push(((h << 4) | l) as u8);
                i += 3;
                continue;
            }
        }
        out.push(bytes[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

fn list_materials(storage_dir: &Path) -> Vec<(String, u64)> {
    let mat_dir = storage_dir.join("_Materi");
    let Ok(rd) = fs::read_dir(&mat_dir) else {
        return Vec::new();
    };
    let mut items = Vec::new();
    for entry in rd.flatten() {
        let Ok(meta) = entry.metadata() else {
            continue;
        };
        if !meta.is_file() {
            continue;
        }
        let name = entry.file_name().to_string_lossy().into_owned();
        if name.starts_with('.') {
            continue;
        }
        items.push((name, meta.len()));
    }
    items.sort_by_key(|a| a.0.to_ascii_lowercase());
    items
}

fn extract_boundary(content_type: &str) -> Option<String> {
    for part in content_type.split(';') {
        let trimmed = part.trim();
        if let Some(rest) = trimmed
            .strip_prefix("boundary=")
            .or_else(|| trimmed.strip_prefix("BOUNDARY="))
        {
            return Some(rest.trim_matches('"').to_string());
        }
    }
    None
}

fn parse_header_param(header_val: &str, key: &str) -> Option<String> {
    let pat = format!("{key}=\"");
    let start = header_val.find(&pat)? + pat.len();
    let rest = &header_val[start..];
    let end = rest.find('"')?;
    Some(rest[..end].to_string())
}

struct ParsedUpload {
    student_name: String,
    class_name: String,
    note: String,
    filename: String,
    file_bytes: Vec<u8>,
}

fn parse_multipart(body: &[u8], boundary: &str) -> Option<ParsedUpload> {
    let delim = format!("--{boundary}");
    let delim_bytes = delim.as_bytes();

    let mut pos = find_subsequence(body, delim_bytes)?;
    let mut student_name = String::new();
    let mut class_name = String::new();
    let mut note = String::new();
    let mut filename = String::new();
    let mut file_bytes: Vec<u8> = Vec::new();

    loop {
        pos += delim_bytes.len();
        if pos + 2 <= body.len() && &body[pos..pos + 2] == b"--" {
            break; // Akhir multipart
        }
        if pos + 2 <= body.len() && &body[pos..pos + 2] == b"\r\n" {
            pos += 2;
        }
        let next_rel = find_subsequence(&body[pos..], delim_bytes)?;
        let part = &body[pos..pos + next_rel];
        pos += next_rel;

        // Pisahkan header part dan isi part oleh \r\n\r\n
        let hdr_sep = find_subsequence(part, b"\r\n\r\n")?;
        let hdr_str = String::from_utf8_lossy(&part[..hdr_sep]);
        let mut content = &part[hdr_sep + 4..];
        if content.ends_with(b"\r\n") {
            content = &content[..content.len() - 2];
        }

        let mut field_name = String::new();
        let mut fname = None;
        for line in hdr_str.lines() {
            if line
                .to_ascii_lowercase()
                .starts_with("content-disposition:")
            {
                if let Some(n) = parse_header_param(line, "name") {
                    field_name = n;
                }
                fname = parse_header_param(line, "filename");
            }
        }

        match field_name.as_str() {
            "nama" => student_name = String::from_utf8_lossy(content).trim().to_string(),
            "kelas" => class_name = String::from_utf8_lossy(content).trim().to_string(),
            "catatan" => note = String::from_utf8_lossy(content).trim().to_string(),
            "file" => {
                if let Some(f) = fname {
                    filename = f;
                }
                file_bytes = content.to_vec();
            }
            _ => {}
        }
    }

    if student_name.is_empty() || class_name.is_empty() || file_bytes.is_empty() {
        return None;
    }

    Some(ParsedUpload {
        student_name,
        class_name,
        note,
        filename,
        file_bytes,
    })
}

fn handle_http_connection(mut stream: TcpStream, hub: Arc<Mutex<PortalHub>>) {
    let _ = stream.set_read_timeout(Some(Duration::from_secs(60)));
    let _ = stream.set_write_timeout(Some(Duration::from_secs(30)));
    let client_ip = stream
        .peer_addr()
        .map(|a| a.ip().to_string())
        .unwrap_or_default();

    // 1. Baca header HTTP hingga \r\n\r\n
    let mut buf = Vec::with_capacity(8192);
    let mut temp = [0u8; 4096];
    let mut header_end = None;

    while buf.len() < 65_536 {
        let n = match stream.read(&mut temp) {
            Ok(0) | Err(_) => break,
            Ok(n) => n,
        };
        buf.extend_from_slice(&temp[..n]);
        if let Some(idx) = find_subsequence(&buf, b"\r\n\r\n") {
            header_end = Some(idx);
            break;
        }
    }

    let Some(hdr_end) = header_end else {
        return;
    };

    let header_str = String::from_utf8_lossy(&buf[..hdr_end]).to_string();
    let mut lines = header_str.lines();
    let req_line = lines.next().unwrap_or("");
    let req_parts: Vec<&str> = req_line.split_whitespace().collect();
    if req_parts.len() < 2 {
        return;
    }
    let method = req_parts[0];
    let path = req_parts[1].split('?').next().unwrap_or("/");

    let mut content_length: usize = 0;
    let mut content_type = String::new();
    let mut req_host = String::new();
    let mut req_cookie = String::new();
    let mut req_csrf = String::new();
    for line in lines {
        if let Some((k, v)) = line.split_once(':') {
            let kl = k.trim().to_ascii_lowercase();
            if kl == "content-length" {
                content_length = v.trim().parse::<usize>().unwrap_or(0);
            } else if kl == "content-type" {
                content_type = v.trim().to_string();
            } else if kl == "host" {
                req_host = v.trim().to_string();
            } else if kl == "cookie" {
                req_cookie = v.trim().to_string();
            } else if kl == "x-inkslab-csrf" {
                req_csrf = v.trim().to_string();
            }
        }
    }
    let peer_ip = stream
        .peer_addr()
        .map(|a| a.ip().to_string())
        .unwrap_or_default();

    // 2. Routing Aman: File tugas siswa tetap 100% privat; Mobile Admin PWA (`/admin`) terproteksi Password + Rate Limit + CSRF
    match (method, path) {
        ("GET", "/") | ("GET", "/index.html") => {
            send_http_response(
                &mut stream,
                "200 OK",
                "text/html; charset=utf-8",
                PORTAL_HTML.as_bytes(),
            );
        }
        ("GET", "/admin") | ("GET", "/admin/") => {
            send_http_response(
                &mut stream,
                "200 OK",
                "text/html; charset=utf-8",
                ADMIN_PWA_HTML.as_bytes(),
            );
        }
        ("GET", "/manifest.webmanifest") => {
            send_http_response(
                &mut stream,
                "200 OK",
                "application/manifest+json; charset=utf-8",
                PWA_MANIFEST.as_bytes(),
            );
        }
        ("GET", "/sw.js") => {
            send_http_response(
                &mut stream,
                "200 OK",
                "application/javascript; charset=utf-8",
                PWA_SW_JS.as_bytes(),
            );
        }
        ("GET", "/live") => {
            let html = r#"<!doctype html>
<html lang="id"><head><meta charset="utf-8"><meta name="viewport" content="width=device-width,initial-scale=1">
<title>Siaran Layar HD · InksLab by Inkscod</title>
<style>
*{box-sizing:border-box;margin:0;padding:0;font-family:'Plus Jakarta Sans',system-ui,-apple-system,Segoe UI,sans-serif}
body{background:#09090b;color:#fafafa;height:100vh;display:flex;flex-direction:column;overflow:hidden}
header{height:48px;background:#141417;border-bottom:1px solid #27272a;padding:0 18px;display:flex;align-items:center;justify-content:space-between}
.brand{display:flex;align-items:center;gap:10px;font-weight:700;font-size:14px}
.dot{width:9px;height:9px;border-radius:50%;background:#22c55e;box-shadow:0 0 8px #22c55e}
.pill{font-size:12px;padding:4px 10px;border-radius:6px;background:#143322;color:#22c55e;font-weight:600}
.pill.off{background:#3f1518;color:#ef4444}
main{flex:1;display:flex;align-items:center;justify-content:center;padding:12px;position:relative}
canvas{max-width:100%;max-height:100%;background:#111113;border-radius:8px;box-shadow:0 12px 36px rgba(0,0,0,.5)}
#msg{position:absolute;color:#a1a1aa;font-size:14px}
button,.btn,.tab{transition:all .22s cubic-bezier(.22,1,.36,1)!important}button:active,.btn:active,.tab:active{transform:scale(.97)!important}body,.card,.panel{transition:background-color .28s ease,color .28s ease,border-color .28s ease!important}</style></head><body>
<header>
  <div class="brand"><span class="dot"></span> InksLab · Siaran Layar Guru Full HD</div>
  <div id="st" class="pill">Menghubungkan...</div>
</header>
<main><div id="msg">Menunggu frame siaran HD dari PC Guru...</div><canvas id="cv" width="1280" height="720"></canvas></main>
<script>
const cv=document.getElementById('cv'),ctx=cv.getContext('2d'),st=document.getElementById('st'),msg=document.getElementById('msg');
function decodeLNXB(buf){
  const u=new Uint8Array(buf);
  if(u.length<8||u[0]!==76||u[1]!==78||u[2]!==88||u[3]!==66)return null;
  const w=u[4]|(u[5]<<8),h=u[6]|(u[7]<<8);
  const img=ctx.createImageData(w,h),d=img.data;
  let i=8,p=0,tot=w*h;
  while(i+1<u.length&&p<tot){
    const hdr=u[i]|(u[i+1]<<8);i+=2;
    if(hdr&0x8000){
      const n=(hdr&0x7fff)+1;
      if(i+1>=u.length)break;
      const v=u[i]|(u[i+1]<<8);i+=2;
      const r=((v>>11)&31)*255/31|0,g=((v>>5)&63)*255/63|0,b=(v&31)*255/31|0;
      for(let k=0;k<n&&p<tot;k++,p++){const o=p*4;d[o]=r;d[o+1]=g;d[o+2]=b;d[o+3]=255;}
    }else{
      const n=(hdr&0x7fff)+1;
      for(let k=0;k<n&&p<tot&&i+1<u.length;k++,p++){
        const v=u[i]|(u[i+1]<<8);i+=2;
        const o=p*4;d[o]=((v>>11)&31)*255/31|0;d[o+1]=((v>>5)&63)*255/63|0;d[o+2]=(v&31)*255/31|0;d[o+3]=255;
      }
    }
  }
  return {w,h,img};
}
async function poll(){
  try{
    const r=await fetch('/api/broadcast/frame?_='+Date.now(),{cache:'no-store'});
    if(r.status===204){st.textContent='Siaran Berhenti';st.className='pill off';msg.style.display='block';msg.textContent='Siaran Layar HD belum aktif atau sudah dihentikan oleh Guru.';}
    else if(r.status===200){
      const dec=decodeLNXB(await r.arrayBuffer());
      if(dec){if(cv.width!==dec.w||cv.height!==dec.h){cv.width=dec.w;cv.height=dec.h;}ctx.putImageData(dec.img,0,0);msg.style.display='none';st.textContent='LIVE HD · '+dec.w+'×'+dec.h;st.className='pill';}
    }
  }catch(e){st.textContent='Terputus';st.className='pill off';}
  setTimeout(poll,200);
}
poll();
</script></body></html>"#;
            send_http_response(
                &mut stream,
                "200 OK",
                "text/html; charset=utf-8",
                html.as_bytes(),
            );
        }
        ("GET", "/api/broadcast/frame") => {
            let (active, frame_opt) = {
                let Ok(g) = hub.lock() else {
                    send_http_response(&mut stream, "500 Internal Server Error", "text/plain", b"");
                    return;
                };
                (g.broadcast_active, g.broadcast_frame.clone())
            };
            if !active {
                send_http_response(&mut stream, "204 No Content", "text/plain", b"");
                return;
            }
            if let Some(bytes) = frame_opt {
                send_http_response(&mut stream, "200 OK", "application/octet-stream", &bytes);
            } else {
                send_http_response(&mut stream, "202 Accepted", "text/plain", b"");
            }
        }
        ("POST", "/api/agent/report") => {
            let body_txt = read_small_body(&mut stream, &buf, hdr_end, content_length);
            let trimmed = body_txt.trim();
            let parts: Vec<&str> = trimmed.splitn(4, '|').collect();
            if parts.len() != 4 || parts[0] != "REPORT" {
                send_http_response(&mut stream, "400 Bad Request", "text/plain", b"BAD\n");
                return;
            }
            let r_ts = parts[1].parse::<u64>().unwrap_or(0);
            let r_sig = parts[2];
            let tsv = parts[3];
            let first_col = tsv.split('\t').next().unwrap_or("").trim();
            if !valid(first_col) {
                send_http_response(&mut stream, "400 Bad Request", "text/plain", b"BAD\n");
                return;
            }
            let lh_opt = hub.lock().ok().and_then(|g| g.lan_hub.clone());
            let Some(lh) = lh_opt else {
                send_http_response(
                    &mut stream,
                    "503 Service Unavailable",
                    "text/plain",
                    b"NO_HUB\n",
                );
                return;
            };
            let pc_key = first_col.to_ascii_uppercase();
            let pending = {
                let Ok(mut guard) = lh.lock() else {
                    send_http_response(
                        &mut stream,
                        "500 Internal Server Error",
                        "text/plain",
                        b"ERR\n",
                    );
                    return;
                };
                if !verify_text(&guard.secret_key, &format!("REPORT|{r_ts}|{tsv}"), r_sig) {
                    send_http_response(&mut stream, "403 Forbidden", "text/plain", b"DENY\n");
                    return;
                }
                guard
                    .live_reports
                    .insert(pc_key.clone(), (tsv.to_string(), peer_ip.clone(), now()));
                let cur = now();
                let cmds = guard.cmd_queues.remove(&pc_key).unwrap_or_default();
                let fresh: Vec<_> = cmds
                    .into_iter()
                    .filter(|c| cur.saturating_sub(c.created_at) <= 120)
                    .collect();
                (guard.secret_key.clone(), fresh)
            };
            let (secret_key, cmds) = pending;
            let mut resp = String::new();
            if cmds.is_empty() {
                resp.push_str("OK\n");
            } else {
                for c in cmds {
                    let ts = now();
                    let body = format!("CMD|{}|{ts}|{}|{}", c.id, c.action, c.payload);
                    let sig = sign_text(&secret_key, &body);
                    resp.push_str(&format!(
                        "CMD|{}|{ts}|{sig}|{}|{}\n",
                        c.id, c.action, c.payload
                    ));
                }
                resp.push_str("END\n");
            }
            send_http_response(
                &mut stream,
                "200 OK",
                "text/plain; charset=utf-8",
                resp.as_bytes(),
            );
        }
        ("POST", "/api/admin/login") => {
            let body_txt = read_small_body(&mut stream, &buf, hdr_end, content_length);
            let pw = extract_json_str(&body_txt, "password");
            let cur = now();
            let res: Result<(String, String), (u16, String)> = {
                let Ok(mut g) = hub.lock() else {
                    send_http_response(
                        &mut stream,
                        "500 Internal Server Error",
                        "application/json",
                        b"{}",
                    );
                    return;
                };
                if let Some((_, lock_until)) = g.login_fails.get(&peer_ip).copied() {
                    if cur < lock_until {
                        let rem = lock_until - cur;
                        Err((
                            429,
                            format!("Terlalu banyak percobaan gagal. Coba lagi dalam {rem} detik."),
                        ))
                    } else {
                        g.login_fails.remove(&peer_ip);
                        Ok((String::new(), String::new()))
                    }
                } else {
                    Ok((String::new(), String::new()))
                }
                .and_then(|_| {
                    if g.admin_pw_hash.is_empty() {
                        return Err((503, "Password Admin belum dikonfigurasi.".to_string()));
                    }
                    let cand = hash_password(&g.admin_pw_salt, pw.trim());
                    if !constant_time_eq(cand.as_bytes(), g.admin_pw_hash.as_bytes()) {
                        let entry = g.login_fails.entry(peer_ip.clone()).or_insert((0, 0));
                        entry.0 += 1;
                        if entry.0 >= 5 {
                            entry.1 = cur + 60;
                            return Err((
                                429,
                                "5x gagal. Akses IP dikunci 60 detik demi keamanan.".to_string(),
                            ));
                        }
                        return Err((
                            401,
                            format!("Password Admin salah ({}/5 percobaan).", entry.0),
                        ));
                    }
                    g.login_fails.remove(&peer_ip);
                    let tok = generate_lab_key();
                    let csrf = generate_lab_key();
                    g.admin_sessions
                        .retain(|_, (_, ts)| cur.saturating_sub(*ts) < 1800);
                    g.admin_sessions.insert(tok.clone(), (csrf.clone(), cur));
                    Ok((tok, csrf))
                })
            };
            match res {
                Ok((tok, csrf)) => {
                    let cookie =
                        format!("lnx_adm={tok}; Path=/; HttpOnly; SameSite=Strict; Max-Age=3600");
                    let body = format!("{{\"ok\":true,\"csrf\":\"{}\"}}", json_escape(&csrf));
                    send_http_with_cookie(
                        &mut stream,
                        "200 OK",
                        "application/json; charset=utf-8",
                        &cookie,
                        body.as_bytes(),
                    );
                }
                Err((code, msg)) => {
                    let st = if code == 429 {
                        "429 Too Many Requests"
                    } else if code == 401 {
                        "401 Unauthorized"
                    } else {
                        "503 Service Unavailable"
                    };
                    let body = format!("{{\"ok\":false,\"message\":\"{}\"}}", json_escape(&msg));
                    send_http_response(
                        &mut stream,
                        st,
                        "application/json; charset=utf-8",
                        body.as_bytes(),
                    );
                }
            }
        }
        ("POST", "/api/admin/logout") => {
            if let Some(tok) = extract_cookie_val(&req_cookie, "lnx_adm") {
                if let Ok(mut g) = hub.lock() {
                    g.admin_sessions.remove(&tok);
                }
            }
            send_http_with_cookie(
                &mut stream,
                "200 OK",
                "application/json; charset=utf-8",
                "lnx_adm=; Path=/; HttpOnly; SameSite=Strict; Max-Age=0",
                br#"{"ok":true}"#,
            );
        }
        ("GET", "/api/admin/state") => {
            let cur = now();
            let sess = extract_cookie_val(&req_cookie, "lnx_adm").and_then(|tok| {
                let mut g = hub.lock().ok()?;
                let (csrf, last_ts) = g.admin_sessions.get_mut(&tok)?;
                if cur.saturating_sub(*last_ts) > 1800 {
                    g.admin_sessions.remove(&tok);
                    return None;
                }
                *last_ts = cur;
                Some((csrf.clone(), g.config.lab_title.clone(), g.lan_hub.clone()))
            });
            let Some((csrf, lab_title, lh_opt)) = sess else {
                send_http_response(
                    &mut stream,
                    "401 Unauthorized",
                    "application/json; charset=utf-8",
                    br#"{"ok":false,"auth":false}"#,
                );
                return;
            };
            let mut pcs_json = Vec::new();
            let mut acts_json = Vec::new();
            let mut total = 0usize;
            let mut online = 0usize;
            let mut warnings = 0usize;
            if let Some(lh) = lh_opt {
                let reports = LanHub::snapshot_reports(&lh);
                for (tsv, ip, recv_ts) in reports {
                    let f: Vec<&str> = tsv.split('\t').collect();
                    if f.len() < 15 {
                        continue;
                    }
                    total += 1;
                    let is_on = cur.saturating_sub(recv_ts) <= 25;
                    if is_on {
                        online += 1;
                    }
                    let kb_bad = f[7].eq_ignore_ascii_case("TIDAK") || f[7] == "0";
                    let ms_bad = f[8].eq_ignore_ascii_case("TIDAK") || f[8] == "0";
                    let disk_pct = f[6].parse::<u32>().unwrap_or(100);
                    let warn = !is_on || kb_bad || ms_bad || disk_pct < 12;
                    if warn {
                        warnings += 1;
                    }
                    pcs_json.push(format!(
                        "{{\"pc\":\"{}\",\"lab\":\"{}\",\"ip\":\"{}\",\"user\":\"{}\",\"cpu\":\"{}\",\"ram\":\"{}\",\"disk\":\"{}\",\"online\":{},\"warn\":{}}}",
                        json_escape(f[0]),
                        json_escape(f[1]),
                        json_escape(&ip),
                        json_escape(f[13]),
                        json_escape(f[14]),
                        json_escape(f.get(15).copied().unwrap_or("0")),
                        json_escape(f[6]),
                        if is_on { "true" } else { "false" },
                        if warn { "true" } else { "false" }
                    ));
                }
                let mut acts = LanHub::list_activities(&lh);
                acts.reverse();
                for a in acts.into_iter().take(40) {
                    let w = format_timestamp_utc_offset(a.timestamp, 7 * 3600);
                    acts_json.push(format!(
                        "{{\"waktu\":\"{}\",\"pc\":\"{}\",\"app\":\"{}\",\"title\":\"{}\",\"flagged\":{}}}",
                        json_escape(&w),
                        json_escape(&a.pc),
                        json_escape(&a.app),
                        json_escape(&a.title),
                        if a.flagged { "true" } else { "false" }
                    ));
                }
            }
            let offline = total.saturating_sub(online);
            let body = format!(
                "{{\"ok\":true,\"csrf\":\"{}\",\"lab\":\"{}\",\"total\":{total},\"online\":{online},\"offline\":{offline},\"warnings\":{warnings},\"pcs\":[{}],\"activities\":[{}]}}",
                json_escape(&csrf),
                json_escape(&lab_title),
                pcs_json.join(","),
                acts_json.join(",")
            );
            send_http_response(
                &mut stream,
                "200 OK",
                "application/json; charset=utf-8",
                body.as_bytes(),
            );
        }
        ("POST", "/api/admin/cmd") => {
            let cur = now();
            let lh_opt = extract_cookie_val(&req_cookie, "lnx_adm").and_then(|tok| {
                let mut g = hub.lock().ok()?;
                let (csrf, last_ts) = g.admin_sessions.get_mut(&tok)?;
                if cur.saturating_sub(*last_ts) > 1800
                    || req_csrf.is_empty()
                    || !constant_time_eq(csrf.as_bytes(), req_csrf.as_bytes())
                {
                    return None;
                }
                *last_ts = cur;
                g.lan_hub.clone()
            });
            let Some(lh) = lh_opt else {
                send_http_response(
                    &mut stream,
                    "401 Unauthorized",
                    "application/json; charset=utf-8",
                    br#"{"ok":false,"message":"Sesi tidak valid atau kedaluwarsa."}"#,
                );
                return;
            };
            let body_txt = read_small_body(&mut stream, &buf, hdr_end, content_length);
            let target = extract_json_str(&body_txt, "target");
            let action = extract_json_str(&body_txt, "action").to_ascii_uppercase();
            let payload = extract_json_str(&body_txt, "payload");
            let allowed = matches!(
                action.as_str(),
                "LOCK"
                    | "UNLOCK"
                    | "MSG"
                    | "URL"
                    | "KILLAPP"
                    | "RUNAPP"
                    | "RESTART"
                    | "SHUTDOWN"
                    | "SLEEP"
                    | "LOGOFF"
                    | "UPDATE"
            );
            if !allowed {
                send_http_response(
                    &mut stream,
                    "400 Bad Request",
                    "application/json; charset=utf-8",
                    br#"{"ok":false,"message":"Aksi tidak diizinkan."}"#,
                );
                return;
            }
            let mut count = 0usize;
            if target.eq_ignore_ascii_case("ALL") || target.is_empty() {
                let pcs: Vec<String> = LanHub::snapshot_reports(&lh)
                    .into_iter()
                    .filter(|(_, _, ts)| cur.saturating_sub(*ts) <= 25)
                    .filter_map(|(tsv, _, _)| tsv.split('\t').next().map(|s| s.to_string()))
                    .collect();
                for pc in pcs {
                    LanHub::enqueue_command(&lh, &pc, &action, &payload);
                    count += 1;
                }
            } else {
                LanHub::enqueue_command(&lh, &target, &action, &payload);
                count = 1;
            }
            let resp = format!("{{\"ok\":true,\"sent\":{count},\"message\":\"Perintah {action} dikirim ke {count} PC.\"}}");
            send_http_response(
                &mut stream,
                "200 OK",
                "application/json; charset=utf-8",
                resp.as_bytes(),
            );
        }
        ("GET", "/install") | ("GET", "/agent") | ("GET", "/setup") => {
            let (lab_name, fallback_host) = {
                let Ok(g) = hub.lock() else {
                    send_http_response(
                        &mut stream,
                        "500 Internal Server Error",
                        "text/plain",
                        b"Error",
                    );
                    return;
                };
                let lab = g
                    .installer_bundle
                    .as_ref()
                    .map(|b| b.lab_name.clone())
                    .unwrap_or_else(|| g.config.lab_title.clone());
                let fh = format!("{}:{}", g.local_ip, g.active_port);
                (lab, fh)
            };
            let host_display = if req_host.is_empty() {
                fallback_host
            } else {
                req_host.clone()
            };
            let ps_cmd = format!(
                "powershell -ep bypass -w hidden \"irm http://{host_display}/install.ps1 | iex\""
            );
            let html = INSTALL_HTML
                .replace("{{LAB_NAME}}", &lab_name)
                .replace("{{PS_CMD}}", &ps_cmd);
            send_http_response(
                &mut stream,
                "200 OK",
                "text/html; charset=utf-8",
                html.as_bytes(),
            );
        }
        ("GET", "/install.ps1") => {
            let fallback_host = {
                let Ok(g) = hub.lock() else {
                    send_http_response(&mut stream, "500 Internal Server Error", "text/plain", b"");
                    return;
                };
                format!("{}:{}", g.local_ip, g.active_port)
            };
            let host_use = if req_host.is_empty() {
                fallback_host
            } else {
                req_host.clone()
            };
            let script = format!(
                "$ErrorActionPreference='Stop'\r\n\
                 $u='http://{host_use}/download/installer'\r\n\
                 $f=Join-Path $env:TEMP 'InksLab-Client-Setup.exe'\r\n\
                 Invoke-WebRequest -Uri $u -OutFile $f -UseBasicParsing\r\n\
                 Start-Process -FilePath $f\r\n"
            );
            send_http_response(
                &mut stream,
                "200 OK",
                "text/plain; charset=utf-8",
                script.as_bytes(),
            );
        }
        ("GET", "/download/installer") | ("GET", "/InksLab-Client-Setup.exe") => {
            let (tpl_opt, bundle_opt) = {
                let Ok(g) = hub.lock() else {
                    send_http_response(
                        &mut stream,
                        "500 Internal Server Error",
                        "text/plain",
                        b"Error",
                    );
                    return;
                };
                (g.agent_template_path.clone(), g.installer_bundle.clone())
            };
            let (Some(tpl), Some(bundle)) = (tpl_opt, bundle_opt) else {
                send_http_response(
                    &mut stream,
                    "503 Service Unavailable",
                    "text/plain; charset=utf-8",
                    b"Template InksLab-Agent.exe belum siap di komputer Admin.",
                );
                return;
            };
            let Ok(mut out_bytes) = fs::read(&tpl) else {
                send_http_response(
                    &mut stream,
                    "404 Not Found",
                    "text/plain; charset=utf-8",
                    b"File InksLab-Agent.exe tidak ditemukan di komputer Admin.",
                );
                return;
            };
            strip_embedded_config(&mut out_bytes);
            append_embedded_config(&mut out_bytes, &bundle);
            let safe_lab: String = bundle
                .lab_name
                .chars()
                .map(|c| if c.is_ascii_alphanumeric() { c } else { '-' })
                .collect();
            let dl_name = if safe_lab.is_empty() {
                "InksLab-Client-Setup.exe".to_string()
            } else {
                format!("InksLab-Client-Setup-{safe_lab}.exe")
            };
            send_http_download(&mut stream, &dl_name, &out_bytes);
        }
        ("GET", "/api/materials") => {
            let storage_dir = {
                let Ok(g) = hub.lock() else {
                    send_http_response(
                        &mut stream,
                        "500 Internal Server Error",
                        "application/json",
                        b"[]",
                    );
                    return;
                };
                g.config.storage_dir.clone()
            };
            let items: Vec<String> = list_materials(&storage_dir)
                .into_iter()
                .map(|(name, size)| {
                    format!("{{\"name\":\"{}\",\"size\":{size}}}", json_escape(&name))
                })
                .collect();
            let json = format!("[{}]", items.join(","));
            send_http_response(
                &mut stream,
                "200 OK",
                "application/json; charset=utf-8",
                json.as_bytes(),
            );
        }
        ("GET", p) if p.starts_with("/materials/") => {
            let raw_name = &p["/materials/".len()..];
            let decoded = percent_decode_segment(raw_name);
            if decoded.is_empty()
                || decoded.contains('/')
                || decoded.contains('\\')
                || decoded.contains("..")
                || decoded.contains('\0')
                || decoded.starts_with('.')
            {
                send_http_response(
                    &mut stream,
                    "403 Forbidden",
                    "text/plain; charset=utf-8",
                    b"Akses ditolak.",
                );
                return;
            }
            let storage_dir = {
                let Ok(g) = hub.lock() else {
                    send_http_response(
                        &mut stream,
                        "500 Internal Server Error",
                        "text/plain",
                        b"Error",
                    );
                    return;
                };
                g.config.storage_dir.clone()
            };
            let target = storage_dir.join("_Materi").join(&decoded);
            if !target.is_file() {
                send_http_response(
                    &mut stream,
                    "404 Not Found",
                    "text/plain; charset=utf-8",
                    b"Materi tidak ditemukan.",
                );
                return;
            }
            match fs::read(&target) {
                Ok(bytes) => send_http_download(&mut stream, &decoded, &bytes),
                Err(_) => send_http_response(
                    &mut stream,
                    "500 Internal Server Error",
                    "text/plain",
                    b"Gagal membaca materi.",
                ),
            }
        }
        ("GET", "/api/info") => {
            let json = {
                let Ok(g) = hub.lock() else {
                    send_http_response(
                        &mut stream,
                        "500 Internal Server Error",
                        "application/json",
                        b"{}",
                    );
                    return;
                };
                let classes_json: Vec<String> = g
                    .config
                    .classes
                    .iter()
                    .map(|c| format!("\"{}\"", json_escape(c)))
                    .collect();

                // PENTING: Hanya kirim Nama, Kelas, Waktu WIB, Ekstensi & Ukuran — TIDAK PERNAH mengirim path/link unduh file!
                let subs_json: Vec<String> = if g.config.show_submitters_list {
                    let mut subs_rev = g.submissions.clone();
                    subs_rev.reverse();
                    subs_rev
                        .iter()
                        .take(200)
                        .map(|s| {
                            let waktu = format_timestamp_utc_offset(s.timestamp, 7 * 3600);
                            format!(
                                "{{\"nama\":\"{}\",\"kelas\":\"{}\",\"catatan\":\"{}\",\"ext\":\"{}\",\"size\":{},\"waktu\":\"{} WIB\"}}",
                                json_escape(&s.student_name),
                                json_escape(&s.class_name),
                                json_escape(&s.note),
                                json_escape(&s.file_ext),
                                s.file_size,
                                waktu
                            )
                        })
                        .collect()
                } else {
                    Vec::new()
                };

                format!(
                    "{{\"lab\":\"{}\",\"assignment\":\"{}\",\"accepting\":{},\"max_mb\":{},\"allowed_exts\":\"{}\",\"show_list\":{},\"allow_resubmit\":{},\"domain\":\"{}\",\"ip\":\"{}\",\"port\":{},\"classes\":[{}],\"total\":{},\"submissions\":[{}]}}",
                    json_escape(&g.config.lab_title),
                    json_escape(&g.config.assignment_title),
                    if g.config.accepting_uploads { "true" } else { "false" },
                    g.config.max_file_mb.max(1),
                    json_escape(&g.config.allowed_exts),
                    if g.config.show_submitters_list { "true" } else { "false" },
                    if g.config.allow_resubmit { "true" } else { "false" },
                    json_escape(&g.config.domain),
                    json_escape(&g.local_ip),
                    g.active_port,
                    classes_json.join(","),
                    g.submissions.len(),
                    subs_json.join(",")
                )
            };
            send_http_response(
                &mut stream,
                "200 OK",
                "application/json; charset=utf-8",
                json.as_bytes(),
            );
        }
        ("POST", "/api/upload") => {
            let (accepting, max_mb, allowed_exts_raw, allow_resubmit, storage_dir, allowed_classes) = {
                let Ok(g) = hub.lock() else {
                    return;
                };
                (
                    g.config.accepting_uploads,
                    g.config.max_file_mb.max(1),
                    g.config.allowed_exts.clone(),
                    g.config.allow_resubmit,
                    g.config.storage_dir.clone(),
                    g.config.classes.clone(),
                )
            };

            if !accepting {
                send_http_response(
                    &mut stream,
                    "403 Forbidden",
                    "application/json; charset=utf-8",
                    r#"{"ok":false,"message":"Pengumpulan tugas sedang ditutup oleh Guru/Admin."}"#
                        .as_bytes(),
                );
                return;
            }

            let max_bytes =
                ((max_mb as usize) * 1024 * 1024 + 512 * 1024).min(HARD_MAX_UPLOAD_BYTES);
            if content_length == 0 || content_length > max_bytes {
                let msg = format!(
                    "{{\"ok\":false,\"message\":\"Ukuran file kosong atau melebihi batas {} MB.\"}}",
                    max_mb
                );
                send_http_response(
                    &mut stream,
                    "413 Payload Too Large",
                    "application/json; charset=utf-8",
                    msg.as_bytes(),
                );
                return;
            }
            let Some(boundary) = extract_boundary(&content_type) else {
                send_http_response(
                    &mut stream,
                    "400 Bad Request",
                    "application/json; charset=utf-8",
                    r#"{"ok":false,"message":"Format unggahan multipart tidak valid."}"#.as_bytes(),
                );
                return;
            };

            let body_start = hdr_end + 4;
            let mut body = Vec::with_capacity(content_length);
            if buf.len() > body_start {
                body.extend_from_slice(&buf[body_start..]);
            }
            let mut chunk = [0u8; 16_384];
            while body.len() < content_length {
                let to_read = (content_length - body.len()).min(chunk.len());
                match stream.read(&mut chunk[..to_read]) {
                    Ok(0) | Err(_) => break,
                    Ok(n) => body.extend_from_slice(&chunk[..n]),
                }
            }

            let Some(up) = parse_multipart(&body, &boundary) else {
                send_http_response(
                    &mut stream,
                    "400 Bad Request",
                    "application/json; charset=utf-8",
                    r#"{"ok":false,"message":"Harap lengkapi Nama, Kelas, dan pilih file tugas."}"#
                        .as_bytes(),
                );
                return;
            };

            // Pastikan kelas valid sesuai daftar yang dibuat Admin
            let matched_class = allowed_classes
                .iter()
                .find(|c| c.eq_ignore_ascii_case(&up.class_name))
                .cloned()
                .unwrap_or_else(|| sanitize_path_segment(&up.class_name, "Umum", 40));

            let safe_class_dir = sanitize_path_segment(&matched_class, "Umum", 40);
            let safe_student = sanitize_path_segment(&up.student_name, "Siswa", 50);
            let orig_name_only = Path::new(&up.filename)
                .file_name()
                .and_then(|s| s.to_str())
                .unwrap_or("tugas.bin");
            let safe_orig = sanitize_path_segment(orig_name_only, "tugas.bin", 80);
            let ext = Path::new(&safe_orig)
                .extension()
                .and_then(|e| e.to_str())
                .unwrap_or("FILE")
                .to_ascii_uppercase();

            // Validasi ekstensi yang diizinkan (bila diatur Guru)
            let allowed_list: Vec<String> = allowed_exts_raw
                .split([',', ';', ' '])
                .map(|s| s.trim().trim_start_matches('.').to_ascii_uppercase())
                .filter(|s| !s.is_empty())
                .collect();
            if !allowed_list.is_empty() && !allowed_list.iter().any(|e| e == &ext) {
                let msg = format!(
                    "{{\"ok\":false,\"message\":\"Tipe file .{} tidak diizinkan. Format diterima: {}\"}}",
                    json_escape(&ext.to_ascii_lowercase()),
                    json_escape(&allowed_list.join(", "))
                );
                send_http_response(
                    &mut stream,
                    "400 Bad Request",
                    "application/json; charset=utf-8",
                    msg.as_bytes(),
                );
                return;
            }

            // Validasi pengiriman ulang (bila mode 1x kirim aktif)
            if !allow_resubmit {
                let already = hub
                    .lock()
                    .map(|g| {
                        g.submissions.iter().any(|s| {
                            s.student_name.eq_ignore_ascii_case(&up.student_name)
                                && s.class_name.eq_ignore_ascii_case(&matched_class)
                        })
                    })
                    .unwrap_or(false);
                if already {
                    send_http_response(
                        &mut stream,
                        "409 Conflict",
                        "application/json; charset=utf-8",
                        r#"{"ok":false,"message":"Anda sudah mengumpulkan tugas sebelumnya (mode 1x kirim aktif). Hubungi Guru jika perlu revisi."}"#
                            .as_bytes(),
                    );
                    return;
                }
            }

            let ts = now();
            let stamp_str = format_timestamp_utc_offset(ts, 7 * 3600)
                .replace(['-', ':'], "")
                .replace(' ', "_");
            let target_dir = storage_dir.join(&safe_class_dir);
            if let Err(e) = fs::create_dir_all(&target_dir) {
                let msg = format!(
                    "{{\"ok\":false,\"message\":\"Gagal membuat folder kelas: {}\"}}",
                    json_escape(&e.to_string())
                );
                send_http_response(
                    &mut stream,
                    "500 Internal Server Error",
                    "application/json; charset=utf-8",
                    msg.as_bytes(),
                );
                return;
            }

            let saved_filename = format!("{stamp_str}_{safe_student}_{safe_orig}");
            let target_file = target_dir.join(&saved_filename);
            if let Err(e) = fs::write(&target_file, &up.file_bytes) {
                let msg = format!(
                    "{{\"ok\":false,\"message\":\"Gagal menyimpan file: {}\"}}",
                    json_escape(&e.to_string())
                );
                send_http_response(
                    &mut stream,
                    "500 Internal Server Error",
                    "application/json; charset=utf-8",
                    msg.as_bytes(),
                );
                return;
            }

            let meta = SubmissionMeta {
                student_name: up.student_name.clone(),
                class_name: matched_class.clone(),
                note: if up.note.is_empty() {
                    "-".into()
                } else {
                    up.note.clone()
                },
                file_ext: ext,
                file_size: up.file_bytes.len() as u64,
                timestamp: ts,
                client_ip,
            };

            append_submission_index(&storage_dir, &meta);
            if let Ok(mut g) = hub.lock() {
                g.submissions.push(meta);
            }

            let resp = format!(
                "{{\"ok\":true,\"message\":\"Tugas atas nama {} ({}) berhasil dikumpulkan!\"}}",
                json_escape(&up.student_name),
                json_escape(&matched_class)
            );
            send_http_response(
                &mut stream,
                "200 OK",
                "application/json; charset=utf-8",
                resp.as_bytes(),
            );
        }
        _ => {
            // Semua jalur lain ditolak (403/404) agar siswa tidak bisa mengakses direktori atau file teman!
            send_http_response(
                &mut stream,
                "403 Forbidden",
                "text/plain; charset=utf-8",
                b"Akses ditolak. File tugas hanya dapat dibuka langsung oleh Guru/Admin.",
            );
        }
    }
}

// ============================================================================
// ANTARMUKA WEB PORTAL PENGUMPULAN TUGAS (VISUAL SOLUTION STYLE GUIDE — POPPINS)
// ============================================================================
const PORTAL_HTML: &str = r##"<!DOCTYPE html>
<html lang="id">
<head>
<meta charset="UTF-8">
<meta name="viewport" content="width=device-width, initial-scale=1.0">
<title>InksLab · Portal Tugas & Materi</title>
<style>
  :root {
    --bg: #F4F4F5;
    --surface: #FFFFFF;
    --surface-2: #FAFAFA;
    --pale: #F0F0F2;
    --line: #E4E4E7;
    --text: #09090B;
    --muted: #52525B;
    --primary: #111113;
    --primary-h: #27272A;
    --ok: #16A34A;
    --ok-bg: #DCFCE7;
    --warn: #D97706;
    --warn-bg: #FEF3C7;
    --err: #DC2626;
    --err-bg: #FEE2E2;
    --shadow: 0 1px 3px rgba(0,0,0,.05), 0 8px 24px rgba(0,0,0,.04);
  }
  body.dark {
    --bg: #09090B;
    --surface: #141417;
    --surface-2: #1B1B1F;
    --pale: #232329;
    --line: #27272A;
    --text: #FAFAFA;
    --muted: #A1A1AA;
    --primary: #FAFAFA;
    --primary-h: #E4E4E7;
    --ok: #22C55E;
    --ok-bg: #143322;
    --warn: #FACC15;
    --warn-bg: #3B2E0D;
    --err: #EF4444;
    --err-bg: #3F1518;
    --shadow: 0 1px 3px rgba(0,0,0,.3), 0 12px 28px rgba(0,0,0,.35);
  }
  * { box-sizing: border-box; margin: 0; padding: 0; }
  body {
    font-family: 'Plus Jakarta Sans', 'Segoe UI', system-ui, -apple-system, sans-serif;
    background: var(--bg);
    color: var(--text);
    min-height: 100vh;
    padding: 20px 16px 48px;
    transition: background .25s ease, color .25s ease;
  }
  .wrap { max-width: 1120px; margin: 0 auto; }
  .topbar {
    background: var(--surface);
    border: 1px solid var(--line);
    border-radius: 12px;
    padding: 14px 20px;
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 14px;
    flex-wrap: wrap;
    box-shadow: var(--shadow);
    margin-bottom: 18px;
  }
  .brand { display: flex; align-items: center; gap: 12px; }
  .logo {
    width: 40px; height: 40px; border-radius: 10px;
    background: #111113; color: #fff;
    display: grid; place-items: center; position: relative;
    font-weight: 800; font-size: 15px; letter-spacing: -.5px;
  }
  .logo::after {
    content: ""; position: absolute; top: 6px; right: 6px;
    width: 7px; height: 7px; border-radius: 50%;
    background: #22C55E; box-shadow: 0 0 8px #22C55E;
  }
  .brand-title { font-size: 16px; font-weight: 800; letter-spacing: -.3px; }
  .brand-sub { font-size: 12px; color: var(--muted); margin-top: 2px; }
  .top-right { display: flex; align-items: center; gap: 8px; flex-wrap: wrap; }
  .badge {
    display: inline-flex; align-items: center; gap: 6px;
    padding: 6px 12px; border-radius: 8px; font-size: 12px; font-weight: 700;
  }
  .badge-ok { background: var(--ok-bg); color: var(--ok); }
  .badge-warn { background: var(--warn-bg); color: var(--warn); }
  .badge-err { background: var(--err-bg); color: var(--err); }
  .btn-icon {
    height: 36px; padding: 0 13px; border-radius: 9px;
    border: 1px solid var(--line); background: var(--surface-2); color: var(--text);
    font-size: 12.5px; font-weight: 700; font-family: inherit; cursor: pointer;
    text-decoration: none;
    display: inline-flex; align-items: center; justify-content: center; gap: 7px;
    transition: all .2s cubic-bezier(.22,1,.36,1);
  }
  .btn-icon:hover { background: var(--pale); border-color: var(--muted); transform: translateY(-1px); }
  .btn-icon:active { transform: scale(.97); }
  .btn-icon svg, .tab svg, .btn-submit svg, .btn-dl svg, .m-btn svg, .fc-rm svg { flex-shrink: 0; }
  .tabs {
    display: inline-flex; gap: 6px; padding: 5px;
    background: var(--surface); border: 1px solid var(--line);
    border-radius: 10px; margin-bottom: 18px;
  }
  .tab {
    border: none; background: transparent; color: var(--muted);
    padding: 9px 18px; border-radius: 7px; font-size: 13px; font-weight: 700; font-family: inherit;
    display: inline-flex; align-items: center; gap: 7px;
    cursor: pointer; transition: all .2s cubic-bezier(.22,1,.36,1);
  }
  .tab.active { background: var(--primary); color: var(--surface); }
  body.dark .tab.active { color: #09090B; }
  .grid { display: grid; grid-template-columns: 1.15fr .85fr; gap: 18px; align-items: start; }
  @media (max-width: 860px) { .grid { grid-template-columns: 1fr; } }
  .card {
    background: var(--surface); border: 1px solid var(--line);
    border-radius: 12px; padding: 22px; box-shadow: var(--shadow);
  }
  .card-hdr { display: flex; align-items: flex-start; justify-content: space-between; gap: 10px; margin-bottom: 16px; }
  .card-title { font-size: 16px; font-weight: 800; letter-spacing: -.2px; }
  .card-desc { font-size: 12.5px; color: var(--muted); margin-top: 3px; line-height: 1.45; }
  .field { margin-bottom: 14px; }
  .field label { display: block; font-size: 12px; font-weight: 700; color: var(--text); margin-bottom: 6px; }
  .inp, .sel {
    width: 100%; height: 42px; padding: 0 14px; border-radius: 8px;
    border: 1px solid var(--line); background: var(--surface-2); color: var(--text);
    font-size: 13.5px; font-family: inherit; outline: none;
    transition: border-color .18s, box-shadow .18s, background .18s;
  }
  .inp:focus { border-color: var(--primary); box-shadow: 0 0 0 3px rgba(17,17,19,.08); }
  .cdd { position: relative; width: 100%; }
  .cdd-btn {
    width: 100%; height: 42px; padding: 0 14px; border-radius: 8px;
    border: 1px solid var(--line); background: var(--surface-2); color: var(--text);
    font-size: 13.5px; font-weight: 600; font-family: inherit; cursor: pointer;
    display: flex; align-items: center; justify-content: space-between; gap: 8px;
    transition: all .2s cubic-bezier(.22,1,.36,1);
  }
  .cdd-btn:hover { background: var(--pale); border-color: var(--muted); }
  .cdd.open .cdd-btn { border-color: var(--primary); box-shadow: 0 0 0 3px rgba(17,17,19,.08); }
  .cdd-chev { transition: transform .2s ease; flex-shrink: 0; }
  .cdd.open .cdd-chev { transform: rotate(180deg); }
  .cdd-menu {
    position: absolute; left: 0; right: 0; top: calc(100% + 6px); z-index: 40;
    background: var(--surface); border: 1px solid var(--line); border-radius: 10px;
    padding: 6px; box-shadow: 0 12px 32px rgba(0,0,0,.14);
    max-height: 220px; overflow-y: auto;
    opacity: 0; transform: translateY(-6px) scale(.98); pointer-events: none;
    transition: all .18s cubic-bezier(.22,1,.36,1);
  }
  .cdd.open .cdd-menu { opacity: 1; transform: translateY(0) scale(1); pointer-events: auto; }
  .cdd-opt {
    width: 100%; border: none; background: transparent; color: var(--text);
    padding: 9px 12px; border-radius: 7px; font-size: 13px; font-weight: 600;
    text-align: left; cursor: pointer; display: flex; align-items: center; justify-content: space-between;
    transition: background .15s ease;
  }
  .cdd-opt:hover { background: var(--pale); }
  .cdd-opt.active { background: var(--primary); color: var(--surface); }
  body.dark .cdd-opt.active { color: #09090B; }
  .dropzone {
    border: 2px dashed var(--line); border-radius: 12px;
    background: var(--surface-2); padding: 28px 18px; text-align: center;
    cursor: pointer; position: relative;
    transition: all .22s cubic-bezier(.22,1,.36,1);
  }
  .dropzone:hover, .dropzone.drag {
    border-color: var(--primary); background: var(--pale); transform: translateY(-1px);
  }
  .dropzone input[type=file] {
    position: absolute; inset: 0; opacity: 0; cursor: pointer; width: 100%; height: 100%;
  }
  .dz-ico {
    width: 48px; height: 48px; border-radius: 10px; margin: 0 auto 12px;
    background: var(--pale); color: var(--text);
    display: grid; place-items: center;
  }
  .dz-title { font-size: 14px; font-weight: 700; }
  .dz-sub { font-size: 12px; color: var(--muted); margin-top: 4px; }
  .file-chip {
    display: none; margin-top: 12px; padding: 12px 14px; border-radius: 10px;
    background: var(--ok-bg); border: 1px solid rgba(22,163,74,.25);
    align-items: center; justify-content: space-between; gap: 10px;
  }
  .file-chip.show { display: flex; }
  .fc-name { font-size: 13px; font-weight: 700; color: var(--ok); word-break: break-all; }
  .fc-meta { font-size: 11.5px; color: var(--muted); margin-top: 2px; }
  .fc-rm {
    border: 1px solid rgba(220,38,38,.2); background: var(--surface); color: var(--err);
    padding: 6px 11px; border-radius: 7px; font-size: 12px; font-weight: 700; font-family: inherit;
    display: inline-flex; align-items: center; gap: 5px; cursor: pointer;
    transition: all .18s ease;
  }
  .fc-rm:hover { background: var(--err-bg); }
  .prog-wrap {
    display: none; margin-top: 14px; background: var(--pale);
    border-radius: 6px; height: 8px; overflow: hidden;
  }
  .prog-fill {
    height: 100%; width: 0%; background: var(--ok);
    transition: width .15s ease;
  }
  .btn-submit {
    width: 100%; height: 46px; margin-top: 16px; border: none; border-radius: 10px;
    background: var(--primary); color: var(--surface); font-family: inherit;
    font-size: 14px; font-weight: 800; cursor: pointer;
    display: inline-flex; align-items: center; justify-content: center; gap: 8px;
    transition: all .2s cubic-bezier(.22,1,.36,1);
  }
  body.dark .btn-submit { color: #09090B; }
  .btn-submit:hover { background: var(--primary-h); transform: translateY(-1px); }
  .btn-submit:active { transform: scale(.985); }
  .btn-submit:disabled { opacity: .55; cursor: not-allowed; transform: none; }
  .btn-dl {
    padding: 8px 14px; border-radius: 8px; background: var(--primary); color: var(--surface);
    text-decoration: none; font-size: 12.5px; font-weight: 700; white-space: nowrap;
    display: inline-flex; align-items: center; gap: 6px;
    transition: all .18s ease;
  }
  .btn-dl:hover { background: var(--primary-h); transform: translateY(-1px); }
  body.dark .btn-dl { color: #09090B; }
  dialog.ink-modal {
    margin: auto; border: 1px solid var(--line); border-radius: 14px;
    background: var(--surface); color: var(--text); padding: 24px;
    width: min(440px, calc(100vw - 32px)); box-shadow: 0 20px 50px rgba(0,0,0,.22);
    font-family: inherit;
  }
  dialog.ink-modal:modal { overscroll-behavior: contain; }
  dialog.ink-modal::backdrop {
    background: rgba(9,9,11,.52); backdrop-filter: blur(4px);
    overflow: hidden; overscroll-behavior: contain;
  }
  .m-hdr { display: flex; align-items: center; gap: 12px; margin-bottom: 12px; }
  .m-ico {
    width: 40px; height: 40px; border-radius: 10px; flex-shrink: 0;
    background: var(--ok-bg); color: var(--ok); display: grid; place-items: center;
  }
  .m-title { font-size: 16px; font-weight: 800; letter-spacing: -.2px; }
  .m-desc { font-size: 13px; color: var(--muted); line-height: 1.5; margin-bottom: 14px; }
  .m-info {
    background: var(--surface-2); border: 1px solid var(--line); border-radius: 10px;
    padding: 12px 14px; font-size: 12.5px; line-height: 1.65; margin-bottom: 18px;
  }
  .m-info strong { color: var(--text); }
  .m-actions { display: flex; justify-content: flex-end; gap: 10px; }
  .m-btn {
    height: 40px; padding: 0 16px; border-radius: 9px; font-family: inherit;
    font-size: 13px; font-weight: 700; cursor: pointer; border: 1px solid transparent;
    display: inline-flex; align-items: center; justify-content: center; gap: 7px;
    transition: all .18s cubic-bezier(.22,1,.36,1);
  }
  .m-btn:active { transform: scale(.97); }
  .m-btn-sec { background: var(--surface-2); color: var(--text); border-color: var(--line); }
  .m-btn-sec:hover { background: var(--pale); }
  .m-btn-pri { background: var(--primary); color: var(--surface); }
  body.dark .m-btn-pri { color: #09090B; }
  .m-btn-pri:hover { background: var(--primary-h); }
  .alert {
    display: none; margin-top: 14px; padding: 12px 14px; border-radius: 8px;
    font-size: 13px; font-weight: 600; line-height: 1.4;
  }
  .alert.ok { display: block; background: var(--ok-bg); color: var(--ok); }
  .alert.err { display: block; background: var(--err-bg); color: var(--err); }
  .privacy-box {
    margin-top: 16px; padding: 12px 14px; border-radius: 8px;
    background: var(--surface-2); border: 1px solid var(--line);
    font-size: 12px; color: var(--muted); line-height: 1.5;
  }
  .list-tools { display: flex; gap: 8px; margin-bottom: 12px; }
  .list { display: flex; flex-direction: column; gap: 8px; max-height: 440px; overflow-y: auto; }
  .row {
    display: flex; align-items: center; justify-content: space-between; gap: 10px;
    padding: 11px 14px; border-radius: 8px; background: var(--surface-2);
    border: 1px solid var(--line);
  }
  .row-name { font-size: 13.5px; font-weight: 700; }
  .row-sub { font-size: 11.5px; color: var(--muted); margin-top: 2px; }
  .row-right { display: flex; align-items: center; gap: 8px; flex-shrink: 0; }
  .pill-ok { padding: 3px 8px; border-radius: 6px; font-size: 11px; font-weight: 700; background: var(--ok-bg); color: var(--ok); }
  .row-time { font-size: 11.5px; color: var(--muted); font-variant-numeric: tabular-nums; }
  .empty { text-align: center; padding: 32px 12px; color: var(--muted); font-size: 13px; }
  .mat-card {
    display: flex; align-items: center; justify-content: space-between; gap: 12px;
    padding: 14px 16px; border-radius: 10px; background: var(--surface-2);
    border: 1px solid var(--line); margin-bottom: 10px;
  }
</style>
</head>
<body>
<div class="wrap">
  <header class="topbar">
    <div class="brand">
      <div class="logo">IL</div>
      <div>
        <div class="brand-title" id="portalTitle">InksLab · Portal Tugas</div>
        <div class="brand-sub" id="portalAddr">Menghubungkan ke server lokal...</div>
      </div>
    </div>
    <div class="top-right">
      <span class="badge badge-ok" id="statusPill">Mode Privasi Aktif</span>
      <a class="btn-icon" href="/live" target="_blank"><svg width="15" height="15" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.2"><rect x="2" y="3" width="20" height="14" rx="2"/><line x1="8" y1="21" x2="16" y2="21"/><line x1="12" y1="17" x2="12" y2="21"/></svg><span>Siaran Live</span></a>
      <button class="btn-icon" id="themeToggle" type="button"><svg width="15" height="15" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.2"><path d="M21 12.79A9 9 0 1 1 11.21 3 7 7 0 0 0 21 12.79z"/></svg><span>Tema</span></button>
    </div>
  </header>

  <div class="tabs">
    <button class="tab active" id="tabTugas" type="button"><svg width="15" height="15" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.2"><path d="M21 15v4a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2v-4"/><polyline points="17 8 12 3 7 8"/><line x1="12" y1="3" x2="12" y2="15"/></svg><span>Kumpul Tugas</span></button>
    <button class="tab" id="tabMateri" type="button"><svg width="15" height="15" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.2"><path d="M14 2H6a2 2 0 0 0-2 2v16a2 2 0 0 0 2 2h12a2 2 0 0 0 2-2V8z"/><polyline points="14 2 14 8 20 8"/><line x1="16" y1="13" x2="8" y2="13"/><line x1="16" y1="17" x2="8" y2="17"/></svg><span>Materi dari Guru</span></button>
  </div>

  <section id="secTugas" class="grid">
    <div class="card">
      <div class="card-hdr">
        <div>
          <div class="card-title" id="formTitle">Unggah Tugas Praktikum</div>
          <div class="card-desc">File otomatis dipisahkan ke folder kelas masing-masing di PC Guru dan tidak dapat dilihat teman.</div>
        </div>
      </div>
      <form id="uploadForm">
        <div class="field">
          <label for="nama">Nama Lengkap Siswa *</label>
          <input class="inp" id="nama" name="nama" required placeholder="Contoh: Budi Santoso" autocomplete="off">
        </div>
        <div class="field">
          <label for="kelas">Pilih Kelas *</label>
          <input type="hidden" id="kelas" name="kelas" required>
          <div class="cdd" id="cddKelas">
            <button type="button" class="cdd-btn" id="cddKelasBtn"><span id="cddKelasLbl">Pilih kelas...</span><svg class="cdd-chev" width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.2"><polyline points="6 9 12 15 18 9"/></svg></button>
            <div class="cdd-menu" id="cddKelasMenu"></div>
          </div>
        </div>
        <div class="field">
          <label for="catatan">Judul Tugas / Keterangan (Opsional)</label>
          <input class="inp" id="catatan" name="catatan" placeholder="Contoh: Praktikum Bab 3 - Desain Web" autocomplete="off">
        </div>
        <div class="field">
          <label id="fileLbl">File Tugas *</label>
          <div class="dropzone" id="dropZone">
            <input type="file" id="fileInput" name="file">
            <div class="dz-ico">
              <svg width="24" height="24" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2"><path d="M21 15v4a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2v-4"/><polyline points="17 8 12 3 7 8"/><line x1="12" y1="3" x2="12" y2="15"/></svg>
            </div>
            <div class="dz-title">Tarik file ke sini atau klik untuk memilih</div>
            <div class="dz-sub" id="dzSub">Semua tipe file didukung · Aman & privat</div>
          </div>
          <div class="file-chip" id="fileChip">
            <div>
              <div class="fc-name" id="fcName">-</div>
              <div class="fc-meta" id="fcMeta">-</div>
            </div>
            <button type="button" class="fc-rm" id="fcRm"><svg width="13" height="13" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.4"><line x1="18" y1="6" x2="6" y2="18"/><line x1="6" y1="6" x2="18" y2="18"/></svg><span>Ganti</span></button>
          </div>
        </div>
        <div class="prog-wrap" id="progWrap"><div class="prog-fill" id="progFill"></div></div>
        <button class="btn-submit" id="submitBtn" type="submit"><svg width="17" height="17" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.2"><line x1="22" y1="2" x2="11" y2="13"/><polygon points="22 2 15 22 11 13 2 9 22 2"/></svg><span id="submitLbl">Kumpulkan Tugas Sekarang</span></button>
        <div class="alert" id="alertBox"></div>
      </form>
    </div>

    <div class="card">
      <div class="card-hdr">
        <div>
          <div class="card-title">Daftar Siswa Sudah Mengumpulkan</div>
          <div class="card-desc">Pastikan nama Anda tercantum di bawah setelah mengunggah.</div>
        </div>
        <span class="badge badge-ok" id="countBadge">0 terkumpul</span>
      </div>
      <div class="list-tools">
        <input type="hidden" id="filterKelas" value="">
        <div class="cdd" id="cddFilter">
          <button type="button" class="cdd-btn" id="cddFilterBtn" style="height:36px;font-size:12.5px"><span id="cddFilterLbl">Semua Kelas</span><svg class="cdd-chev" width="15" height="15" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.2"><polyline points="6 9 12 15 18 9"/></svg></button>
          <div class="cdd-menu" id="cddFilterMenu"></div>
        </div>
      </div>
      <div class="list" id="subList"><div class="empty">Memuat daftar pengumpulan...</div></div>
      <div class="privacy-box">
        <strong>Keamanan Privasi InksLab:</strong> Demi mencegah plagiarisme, siswa hanya dapat melihat daftar nama yang sudah mengumpulkan. Isi maupun tautan unduhan file tugas sepenuhnya disembunyikan dan hanya bisa diakses oleh Guru di PC Admin.
      </div>
    </div>
  </section>

  <section id="secMateri" class="card" style="display:none">
    <div class="card-hdr">
      <div>
        <div class="card-title">Materi & Bahan Praktikum dari Guru</div>
        <div class="card-desc">Unduh file modul, soal, atau bahan praktik langsung lewat jaringan lokal tanpa internet.</div>
      </div>
      <button class="btn-icon" type="button" onclick="loadMaterials()"><svg width="15" height="15" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.2"><polyline points="23 4 23 10 17 10"/><path d="M20.49 15a9 9 0 1 1-2.12-9.36L23 10"/></svg><span>Segarkan</span></button>
    </div>
    <div id="matList"><div class="empty">Memuat daftar materi...</div></div>
  </section>
</div>

<dialog class="ink-modal" id="confirmModal" closedby="any" aria-labelledby="cmTitle">
  <div class="m-hdr">
    <div class="m-ico"><svg width="20" height="20" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.3"><path d="M21 15v4a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2v-4"/><polyline points="17 8 12 3 7 8"/><line x1="12" y1="3" x2="12" y2="15"/></svg></div>
    <div><h1 class="m-title" id="cmTitle">Konfirmasi Pengumpulan Tugas</h1></div>
  </div>
  <p class="m-desc">Pastikan data nama, kelas, dan file tugas sudah benar sebelum dikirim ke PC Guru.</p>
  <div class="m-info" id="cmInfo"></div>
  <form method="dialog" class="m-actions">
    <button class="m-btn m-btn-sec" value="cancel" autofocus><svg width="15" height="15" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.2"><line x1="18" y1="6" x2="6" y2="18"/><line x1="6" y1="6" x2="18" y2="18"/></svg><span>Periksa Lagi</span></button>
    <button class="m-btn m-btn-pri" value="confirm"><svg width="15" height="15" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.2"><polyline points="20 6 9 17 4 12"/></svg><span>Ya, Kirim Sekarang</span></button>
  </form>
</dialog>

<script>
const fi = document.getElementById('fileInput');
const dz = document.getElementById('dropZone');
const fc = document.getElementById('fileChip');
const fk = document.getElementById('filterKelas');
const alertBox = document.getElementById('alertBox');
let allSubs = [];
let selectedFile = null;

if (!('closedBy' in HTMLDialogElement.prototype)) {
  const outside = (e, dlg) => {
    const r = dlg.getBoundingClientRect();
    return e.clientX < r.left || e.clientX > r.right || e.clientY < r.top || e.clientY > r.bottom;
  };
  for (const dlg of document.querySelectorAll('dialog[closedby="any"]')) {
    let pressedOutside = false;
    dlg.addEventListener('pointerdown', e => { pressedOutside = outside(e, dlg); });
    dlg.addEventListener('pointerup', e => { if (pressedOutside && outside(e, dlg)) dlg.close(); });
  }
}

function esc(s){return String(s||'').replace(/[&<>"']/g,m=>({'&':'&amp;','<':'&lt;','>':'&gt;','"':'&quot;',"'":'&#39;'}[m]));}
function fmtSize(b){if(b>=1048576)return(b/1048576).toFixed(2)+' MB';return Math.max(1,Math.round(b/1024))+' KB';}

if(localStorage.getItem('inkslab_theme')==='dark')document.body.classList.add('dark');
document.getElementById('themeToggle').onclick=()=>{
  document.body.classList.toggle('dark');
  localStorage.setItem('inkslab_theme',document.body.classList.contains('dark')?'dark':'light');
};

document.getElementById('tabTugas').onclick=()=>{
  document.getElementById('tabTugas').classList.add('active');
  document.getElementById('tabMateri').classList.remove('active');
  document.getElementById('secTugas').style.display='grid';
  document.getElementById('secMateri').style.display='none';
};
document.getElementById('tabMateri').onclick=()=>{
  document.getElementById('tabMateri').classList.add('active');
  document.getElementById('tabTugas').classList.remove('active');
  document.getElementById('secTugas').style.display='none';
  document.getElementById('secMateri').style.display='block';
  loadMaterials();
};

function updateFileUI(){
  const f = selectedFile || (fi.files && fi.files.length ? fi.files[0] : null);
  if(f){
    selectedFile = f;
    document.getElementById('fcName').textContent=f.name;
    document.getElementById('fcMeta').textContent=fmtSize(f.size)+' · Siap diunggah';
    fc.classList.add('show');
  }else{selectedFile=null;fc.classList.remove('show');}
}
fi.addEventListener('change',()=>{selectedFile=(fi.files&&fi.files.length)?fi.files[0]:null;updateFileUI();});
document.getElementById('fcRm').onclick=()=>{fi.value='';selectedFile=null;updateFileUI();};
['dragenter','dragover'].forEach(ev=>dz.addEventListener(ev,e=>{e.preventDefault();dz.classList.add('drag');}));
['dragleave','drop'].forEach(ev=>dz.addEventListener(ev,e=>{e.preventDefault();dz.classList.remove('drag');}));
dz.addEventListener('drop',e=>{if(e.dataTransfer&&e.dataTransfer.files&&e.dataTransfer.files.length){selectedFile=e.dataTransfer.files[0];try{fi.files=e.dataTransfer.files;}catch{}updateFileUI();}});

function bindCustomDropdown(wrapId, btnId, menuId, lblId, inputId, onChange){
  const wrap=document.getElementById(wrapId),btn=document.getElementById(btnId),menu=document.getElementById(menuId),lbl=document.getElementById(lblId),inp=document.getElementById(inputId);
  btn.onclick=e=>{e.stopPropagation();document.querySelectorAll('.cdd.open').forEach(x=>{if(x!==wrap)x.classList.remove('open');});wrap.classList.toggle('open');};
  return (opts, keepVal)=>{
    const cur=keepVal!==undefined?keepVal:inp.value;
    const valid=opts.some(o=>o.val===cur)?cur:(opts[0]?opts[0].val:'');
    inp.value=valid;
    const activeOpt=opts.find(o=>o.val===valid)||opts[0];
    lbl.textContent=activeOpt?activeOpt.lbl:'Pilih...';
    menu.innerHTML=opts.map(o=>`<button type="button" class="cdd-opt${o.val===valid?' active':''}" data-v="${esc(o.val)}"><span>${esc(o.lbl)}</span>${o.val===valid?'<span>✓</span>':''}</button>`).join('');
    menu.querySelectorAll('.cdd-opt').forEach(b=>b.onclick=()=>{
      inp.value=b.dataset.v;
      lbl.textContent=b.firstChild.textContent;
      menu.querySelectorAll('.cdd-opt').forEach(x=>x.classList.toggle('active',x===b));
      wrap.classList.remove('open');
      if(onChange)onChange(inp.value);
    });
  };
}
document.addEventListener('click',()=>document.querySelectorAll('.cdd.open').forEach(x=>x.classList.remove('open')));
document.addEventListener('keydown',e=>{if(e.key==='Escape')document.querySelectorAll('.cdd.open').forEach(x=>x.classList.remove('open'));});
const setKelasOpts=bindCustomDropdown('cddKelas','cddKelasBtn','cddKelasMenu','cddKelasLbl','kelas',null);
const setFilterOpts=bindCustomDropdown('cddFilter','cddFilterBtn','cddFilterMenu','cddFilterLbl','filterKelas',()=>renderList());

async function loadInfo(){
  try{
    const r=await fetch('/api/info');const d=await r.json();
    const title=d.assignment||d.title||d.lab||'Portal Tugas';
    document.getElementById('portalTitle').textContent='InksLab · '+title;
    document.getElementById('formTitle').textContent='Unggah: '+title;
    document.getElementById('portalAddr').textContent='Lokal: http://'+d.domain+':'+d.port+' · IP: http://'+d.ip+':'+d.port;
    const exts=Array.isArray(d.allowed_exts)?d.allowed_exts:String(d.allowed_exts||'').split(/[,;\s]+/).map(s=>s.trim()).filter(Boolean);
    document.getElementById('dzSub').textContent='Maks '+(d.max_mb||50)+' MB · '+(exts.length?exts.join(', '):'Semua tipe file');
    const st=document.getElementById('statusPill');
    if(!d.accepting){st.textContent='Upload Ditutup';st.className='badge badge-err';document.getElementById('submitBtn').disabled=true;}
    else{st.textContent='Mode Privasi Aktif';st.className='badge badge-ok';document.getElementById('submitBtn').disabled=false;}
    const rawCls=(d.classes&&d.classes.length)?d.classes:['Umum'];
    const clsList=rawCls.map(c=>({val:c,lbl:c}));
    setKelasOpts(clsList);
    setFilterOpts([{val:'',lbl:'Semua Kelas'},...clsList]);
    allSubs=d.submissions||[];
    renderList();
  }catch(e){}
}

function renderList(){
  const f=fk.value;
  const rows=f?allSubs.filter(s=>s.kelas===f):allSubs;
  document.getElementById('countBadge').textContent=rows.length+' terkumpul';
  const box=document.getElementById('subList');
  if(!rows.length){box.innerHTML='<div class="empty">Belum ada siswa yang mengumpulkan pada kelas ini.</div>';return;}
  box.innerHTML=rows.slice().reverse().map(s=>`
    <div class="row">
      <div><div class="row-name">${esc(s.nama)}</div><div class="row-sub">${esc(s.kelas)}${s.catatan?' · '+esc(s.catatan):''}</div></div>
      <div class="row-right"><span class="pill-ok">Terkumpul</span><span class="row-time">${esc(s.waktu)}</span></div>
    </div>
  `).join('');
}
fk.addEventListener('change',renderList);

async function loadMaterials(){
  const box=document.getElementById('matList');
  try{
    const r=await fetch('/api/materials');const d=await r.json();
    const list=d.materials||[];
    if(!list.length){box.innerHTML='<div class="empty">Belum ada materi yang dibagikan oleh Guru.</div>';return;}
    box.innerHTML=list.map(m=>`
      <div class="mat-card">
        <div><div class="row-name">${esc(m.name)}</div><div class="row-sub">${fmtSize(m.size)}</div></div>
        <a class="btn-dl" href="/materials/${encodeURIComponent(m.name)}" download><svg width="14" height="14" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.2"><path d="M21 15v4a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2v-4"/><polyline points="7 10 12 15 17 10"/><line x1="12" y1="15" x2="12" y2="3"/></svg><span>Unduh File</span></a>
      </div>
    `).join('');
  }catch(e){box.innerHTML='<div class="empty">Gagal memuat daftar materi.</div>';}
}

function performUpload(namaVal, kelasVal, catatanVal, fileObj){
  const btn=document.getElementById('submitBtn'),lbl=document.getElementById('submitLbl'),pw=document.getElementById('progWrap'),pf=document.getElementById('progFill');
  btn.disabled=true;lbl.textContent='Mengunggah...';pw.style.display='block';pf.style.width='8%';
  alertBox.className='alert';alertBox.textContent='';
  const fd=new FormData();
  fd.append('nama',namaVal);
  fd.append('kelas',kelasVal);
  fd.append('catatan',catatanVal);
  fd.append('file',fileObj,fileObj.name);
  const xhr=new XMLHttpRequest();
  xhr.open('POST','/api/upload',true);
  xhr.upload.onprogress=ev=>{if(ev.lengthComputable)pf.style.width=Math.round(ev.loaded*100/ev.total)+'%';};
  xhr.onload=()=>{
    btn.disabled=false;lbl.textContent='Kumpulkan Tugas Sekarang';
    setTimeout(()=>{pw.style.display='none';pf.style.width='0%';},500);
    try{
      const res=JSON.parse(xhr.responseText);
      if(res.ok){alertBox.className='alert ok';alertBox.textContent=res.message;fi.value='';selectedFile=null;updateFileUI();document.getElementById('catatan').value='';loadInfo();}
      else{alertBox.className='alert err';alertBox.textContent=res.message||'Gagal mengunggah.';}
    }catch{alertBox.className='alert err';alertBox.textContent='Terjadi kesalahan pada server.';}
  };
  xhr.onerror=()=>{btn.disabled=false;lbl.textContent='Kumpulkan Tugas Sekarang';alertBox.className='alert err';alertBox.textContent='Koneksi ke server InksLab terputus.';};
  xhr.send(fd);
}

const confirmModal = document.getElementById('confirmModal');
let pendingUpload = null;
confirmModal.addEventListener('close', () => {
  const rv = confirmModal.returnValue;
  confirmModal.returnValue = '';
  if (rv === 'confirm' && pendingUpload) {
    const p = pendingUpload;
    pendingUpload = null;
    performUpload(p.nama, p.kelas, p.catatan, p.file);
  } else {
    pendingUpload = null;
  }
});

document.getElementById('uploadForm').addEventListener('submit',e=>{
  e.preventDefault();
  const namaVal=document.getElementById('nama').value.trim();
  const kelasVal=document.getElementById('kelas').value.trim();
  const catatanVal=document.getElementById('catatan').value.trim();
  const fileObj=selectedFile||(fi.files&&fi.files.length?fi.files[0]:null);
  if(!namaVal){alertBox.className='alert err';alertBox.textContent='Harap isi Nama Lengkap Siswa terlebih dahulu.';return;}
  if(!kelasVal){alertBox.className='alert err';alertBox.textContent='Harap pilih Kelas terlebih dahulu.';return;}
  if(!fileObj){alertBox.className='alert err';alertBox.textContent='Harap pilih atau tarik file tugas yang akan diunggah.';return;}
  if(fileObj.size===0){alertBox.className='alert err';alertBox.textContent='File yang dipilih kosong (0 byte).';return;}
  pendingUpload={nama:namaVal,kelas:kelasVal,catatan:catatanVal,file:fileObj};
  document.getElementById('cmInfo').innerHTML=`<div><strong>Nama:</strong> ${esc(namaVal)}</div><div><strong>Kelas:</strong> ${esc(kelasVal)}</div><div><strong>File:</strong> ${esc(fileObj.name)} (${fmtSize(fileObj.size)})</div>`;
  confirmModal.showModal();
});

loadInfo();
setInterval(loadInfo,8000);
</script>
</body>
</html>
"##;
const INSTALL_HTML: &str = r##"<!DOCTYPE html>
<html lang="id">
<head>
<meta charset="utf-8">
<meta name="viewport" content="width=device-width,initial-scale=1">
<title>InksLab • Instalasi Cepat Agent</title>
<style>
  :root {
    --bg:#F4F4F5; --card:#FFFFFF; --field:#F3F5FB; --text:#09090B;
    --slate:#63708F; --primary:#111113; --primary-h:#3D66E5;
    --ok-bg:#DCFCE7; --ok-fg:#16A34A; --r-card:12px; --r-ctrl:8px;
  }
  body.dark {
    --bg:#0E1422; --card:#161E31; --field:#1E273D; --text:#EEF3FF;
    --slate:#A4B2CD; --ok-bg:#163D34; --ok-fg:#34D3AE;
  }
  *{box-sizing:border-box;margin:0;padding:0;}
  body{
    font-family:'Plus Jakarta Sans','Segoe UI',system-ui,sans-serif;
    background:var(--bg);color:var(--text);min-height:100vh;
    display:flex;align-items:center;justify-content:center;padding:24px;
  }
  .box{
    width:100%;max-width:540px;background:var(--card);border-radius:var(--r-card);
    padding:30px 28px;box-shadow:0 8px 28px rgba(32,41,74,.07);border:none;
  }
  .brand{display:flex;align-items:center;gap:14px;margin-bottom:18px;}
  .brand h1{font-size:19px;font-weight:700;letter-spacing:-.2px;}
  .brand p{font-size:12.5px;color:var(--slate);margin-top:2px;}
  .pill{
    display:inline-flex;align-items:center;gap:7px;background:var(--ok-bg);color:var(--ok-fg);
    padding:7px 12px;border-radius:var(--r-ctrl);font-size:12px;font-weight:600;margin-bottom:18px;
  }
  .btn-main{
    display:flex;align-items:center;justify-content:center;gap:9px;width:100%;height:48px;
    background:var(--primary);color:#fff;text-decoration:none;border-radius:var(--r-ctrl);
    font-size:14px;font-weight:600;transition:.16s;border:none;cursor:pointer;
  }
  .btn-main:hover{background:var(--primary-h);}
  .steps{
    margin-top:18px;background:var(--field);border-radius:var(--r-ctrl);
    padding:14px 16px;font-size:12.5px;color:var(--slate);line-height:1.65;
  }
  .steps strong{color:var(--text);}
  .ps-box{margin-top:18px;}
  .ps-lbl{font-size:12px;font-weight:600;color:var(--slate);margin-bottom:6px;display:block;}
  .ps-row{display:flex;gap:8px;}
  .ps-in{
    flex:1;height:40px;padding:0 12px;border-radius:var(--r-ctrl);border:none;
    background:var(--field);color:var(--text);font-family:Consolas,monospace;font-size:12px;
  }
  .btn-cp{
    height:40px;padding:0 14px;border-radius:var(--r-ctrl);border:none;cursor:pointer;
    background:var(--field);color:var(--primary);font-weight:600;font-size:12.5px;
  }
  .btn-cp:hover{background:var(--primary);color:#fff;}
  .foot{margin-top:18px;text-align:center;font-size:12px;color:var(--slate);}
  .foot a{color:var(--primary);text-decoration:none;font-weight:600;}
button,.btn,.tab{transition:all .22s cubic-bezier(.22,1,.36,1)!important}button:active,.btn:active,.tab:active{transform:scale(.97)!important}body,.card,.panel{transition:background-color .28s ease,color .28s ease,border-color .28s ease!important}</style>
</head>
<body>
<div class="box">
  <div class="brand">
    <svg width="42" height="42" viewBox="0 0 40 40" fill="none">
      <rect width="40" height="40" rx="10" fill="#111113"/>
      <path d="M11 28V12L29 28V12" stroke="#FFFFFF" stroke-width="4.5" stroke-linecap="round" stroke-linejoin="round"/>
    </svg>
    <div>
      <h1>Instalasi Cepat InksLab Agent</h1>
      <p>Ruang Lab: {{LAB_NAME}} • Tanpa flashdisk &amp; tanpa pengaturan manual</p>
    </div>
  </div>
  <div class="pill">
    <svg width="14" height="14" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.4"><polyline points="20 6 9 17 4 12"/></svg>
    Konfigurasi IP Server &amp; Kunci Keamanan sudah tertanam otomatis
  </div>
  <a class="btn-main" id="dlBtn" href="/download/installer">
    <svg width="17" height="17" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.2"><path d="M21 15v4a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2v-4"/><polyline points="7 10 12 15 17 10"/><line x1="12" y1="15" x2="12" y2="3"/></svg>
    Unduh &amp; Pasang InksLab Agent
  </a>
  <div class="steps">
    <strong>Cara Pasang (2 Langkah):</strong><br>
    1. File <strong>InksLab-Client-Setup.exe</strong> otomatis mulai terunduh.<br>
    2. Klik file hasil unduhan 1x — Agent langsung terpasang otomatis di latar belakang, aktif saat startup Windows, dan langsung muncul <strong>Online</strong> di PC Admin!
  </div>
  <div class="ps-box">
    <label class="ps-lbl">Atau Instalasi Otomatis 0-Klik (Tekan Win + R lalu tempel perintah ini):</label>
    <div class="ps-row">
      <input class="ps-in" id="psCmd" readonly value='{{PS_CMD}}'>
      <button class="btn-cp" type="button" id="cpBtn" style="display:inline-flex;align-items:center;gap:6px"><svg width="14" height="14" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.2"><rect x="9" y="9" width="13" height="13" rx="2"/><path d="M5 15H4a2 2 0 0 1-2-2V4a2 2 0 0 1 2-2h9a2 2 0 0 1 2 2v1"/></svg><span id="cpLbl">Salin</span></button>
    </div>
  </div>
  <div class="foot">Butuh unggah tugas atau unduh materi? <a href="/">Buka Portal Tugas</a></div>
</div>
<script>
try { if (localStorage.getItem('inkslab-portal-theme') === 'dark') document.body.classList.add('dark'); } catch {}
document.getElementById('cpBtn').addEventListener('click', () => {
  const inp = document.getElementById('psCmd');
  inp.select();
  try { navigator.clipboard.writeText(inp.value); } catch { document.execCommand('copy'); }
  document.getElementById('cpLbl').textContent = 'Tersalin';
  setTimeout(() => document.getElementById('cpLbl').textContent = 'Salin', 1800);
});
setTimeout(() => { window.location.href = '/download/installer'; }, 900);
</script>
</body>
</html>
"##;

const PWA_MANIFEST: &str = r##"{
  "name": "InksLab Mobile Admin",
  "short_name": "InksLab",
  "start_url": "/admin",
  "scope": "/",
  "display": "standalone",
  "background_color": "#F4F4F5",
  "theme_color": "#111113",
  "icons": [
    {
      "src": "data:image/svg+xml,%3Csvg xmlns='http://www.w3.org/2000/svg' viewBox='0 0 192 192'%3E%3Crect width='192' height='192' rx='36' fill='%23537DF8'/%3E%3Cpath d='M52 136V56L140 136V56' stroke='%23FFFFFF' stroke-width='20' stroke-linecap='round' stroke-linejoin='round' fill='none'/%3E%3C/svg%3E",
      "sizes": "192x192",
      "type": "image/svg+xml"
    }
  ]
}"##;

const PWA_SW_JS: &str = r##"self.addEventListener('install', e => self.skipWaiting());
self.addEventListener('activate', e => e.waitUntil(self.clients.claim()));
self.addEventListener('fetch', e => {
  if (e.request.method !== 'GET') return;
  e.respondWith(fetch(e.request).catch(() => caches.match(e.request)));
});
"##;

const ADMIN_PWA_HTML: &str = r##"<!DOCTYPE html>
<html lang="id">
<head>
<meta charset="utf-8">
<meta name="viewport" content="width=device-width,initial-scale=1,maximum-scale=1">
<meta name="theme-color" content="#111113">
<meta name="apple-mobile-web-app-capable" content="yes">
<link rel="manifest" href="/manifest.webmanifest">
<title>InksLab Mobile Admin</title>
<style>
  :root{
    --bg:#F4F4F5; --card:#FFFFFF; --field:#F1F4FA; --text:#09090B; --muted:#63708F;
    --primary:#111113; --primary-h:#3B65E6; --pale:#F0F0F2;
    --ok-bg:#DCFCE7; --ok-fg:#16A34A; --warn-bg:#FEF3C7; --warn-fg:#D97706;
    --err-bg:#FEE2E2; --err-fg:#E0485A; --r-card:10px; --r-ctrl:8px;
  }
  body.dark{
    --bg:#0E1422; --card:#161E31; --field:#1E2840; --text:#EEF3FF; --muted:#9AA9C8;
    --pale:#233558; --ok-bg:#153B32; --ok-fg:#34D3AE; --warn-bg:#3E2E1D; --warn-fg:#FBAD4C;
    --err-bg:#421F2A; --err-fg:#F87A8A;
  }
  *{box-sizing:border-box;margin:0;padding:0;-webkit-tap-highlight-color:transparent;}
  input,button,textarea{appearance:none;-webkit-appearance:none;outline:none;font-family:inherit;}
  input:focus-visible,button:focus-visible{box-shadow:0 0 0 2px rgba(83,125,248,.35);}
  body{font-family:'Plus Jakarta Sans','Segoe UI',system-ui,sans-serif;background:var(--bg);color:var(--text);min-height:100vh;padding:14px 14px 36px;}
  .wrap{max-width:780px;margin:0 auto;}
  .topbar{display:flex;align-items:center;justify-content:space-between;gap:10px;background:var(--card);border-radius:var(--r-card);padding:12px 16px;margin-bottom:14px;}
  .brand{display:flex;align-items:center;gap:10px;}
  .brand h1{font-size:16px;font-weight:700;}
  .brand p{font-size:11.5px;color:var(--muted);}
  .tools{display:flex;align-items:center;gap:8px;}
  .icon-btn{width:36px;height:36px;border:none;border-radius:var(--r-ctrl);background:var(--field);color:var(--text);display:inline-grid;place-items:center;cursor:pointer;}
  .icon-btn:hover{background:var(--pale);color:var(--primary);}
  .card{background:var(--card);border-radius:var(--r-card);padding:18px;margin-bottom:14px;}
  .card h2{font-size:15px;font-weight:700;margin-bottom:4px;display:flex;align-items:center;gap:8px;}
  .sub{font-size:12px;color:var(--muted);margin-bottom:14px;}
  .kpis{display:grid;grid-template-columns:repeat(4,1fr);gap:10px;margin-bottom:14px;}
  @media(max-width:540px){.kpis{grid-template-columns:repeat(2,1fr);}}
  .kpi{background:var(--card);border-radius:var(--r-card);padding:14px;}
  .kpi span{font-size:11.5px;color:var(--muted);display:block;margin-bottom:4px;}
  .kpi strong{font-size:22px;font-weight:700;}
  .tabs{display:grid;grid-template-columns:repeat(3,1fr);gap:8px;margin-bottom:14px;}
  .tab{height:38px;border:none;border-radius:var(--r-ctrl);background:var(--card);color:var(--muted);font-weight:600;font-size:12.5px;cursor:pointer;display:flex;align-items:center;justify-content:center;gap:6px;}
  .tab.active{background:var(--primary);color:#fff;}
  .in{width:100%;height:42px;padding:0 13px;border:none;border-radius:var(--r-ctrl);background:var(--field);color:var(--text);font-family:inherit;font-size:13.5px;margin-bottom:10px;}
  .btn{height:40px;padding:0 14px;border:none;border-radius:var(--r-ctrl);font-family:inherit;font-size:12.5px;font-weight:600;cursor:pointer;display:inline-flex;align-items:center;justify-content:center;gap:6px;}
  .btn-p{background:var(--primary);color:#fff;width:100%;}
  .btn-p:hover{background:var(--primary-h);}
  .btn-s{background:var(--field);color:var(--text);}
  .btn-ok{background:var(--ok-bg);color:var(--ok-fg);}
  .btn-d{background:var(--err-bg);color:var(--err-fg);}
  .act-grid{display:grid;grid-template-columns:repeat(2,1fr);gap:8px;}
  .pc-row{display:flex;align-items:center;justify-content:space-between;gap:10px;background:var(--field);border-radius:var(--r-ctrl);padding:11px 13px;margin-bottom:8px;}
  .pc-info strong{font-size:13.5px;display:block;}
  .pc-info span{font-size:11.5px;color:var(--muted);}
  .badge{padding:4px 9px;border-radius:6px;font-size:11px;font-weight:600;}
  .b-on{background:var(--ok-bg);color:var(--ok-fg);}
  .b-off{background:var(--err-bg);color:var(--err-fg);}
  .b-warn{background:var(--warn-bg);color:var(--warn-fg);}
  .cselect{position:relative;margin-bottom:10px;}
  .cselect-btn{width:100%;height:42px;padding:0 13px;border:none;border-radius:var(--r-ctrl);background:var(--field);color:var(--text);font-family:inherit;font-size:13px;display:flex;align-items:center;justify-content:space-between;cursor:pointer;}
  .cselect-menu{position:absolute;left:0;right:0;top:calc(100% + 6px);z-index:30;background:var(--card);border-radius:var(--r-ctrl);padding:6px;box-shadow:0 10px 26px rgba(0,0,0,.18);display:none;max-height:210px;overflow-y:auto;}
  .cselect.open .cselect-menu{display:block;}
  .cselect-opt{padding:9px 11px;border-radius:6px;font-size:13px;cursor:pointer;}
  .cselect-opt:hover,.cselect-opt.active{background:var(--pale);color:var(--primary);font-weight:600;}
  .toast{position:fixed;bottom:18px;left:50%;transform:translateX(-50%);background:var(--text);color:var(--card);padding:10px 16px;border-radius:var(--r-ctrl);font-size:12.5px;font-weight:600;display:none;z-index:50;}
  .err-msg{background:var(--err-bg);color:var(--err-fg);padding:10px 12px;border-radius:var(--r-ctrl);font-size:12.5px;margin-bottom:10px;display:none;}
button,.btn,.tab{transition:all .22s cubic-bezier(.22,1,.36,1)!important}button:active,.btn:active,.tab:active{transform:scale(.97)!important}body,.card,.panel{transition:background-color .28s ease,color .28s ease,border-color .28s ease!important}</style>
</head>
<body>
<div class="wrap">
  <div class="topbar">
    <div class="brand">
      <svg width="36" height="36" viewBox="0 0 40 40" fill="none"><rect width="40" height="40" rx="8" fill="#111113"/><path d="M11 28V12L29 28V12" stroke="#FFFFFF" stroke-width="4.5" stroke-linecap="round" stroke-linejoin="round"/></svg>
      <div>
        <h1 id="hdrLab">InksLab Mobile Admin</h1>
        <p id="hdrSub">Real-time 2d • Terproteksi CSRF &amp; Sesi Aman</p>
      </div>
    </div>
    <div class="tools">
      <button class="icon-btn" id="themeBtn" title="Ganti Tema"><svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2"><path d="M21 12.79A9 9 0 1 1 11.21 3 7 7 0 0 0 21 12.79z"/></svg></button>
      <button class="icon-btn" id="logoutBtn" title="Keluar" style="display:none"><svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2"><path d="M9 21H5a2 2 0 0 1-2-2V5a2 2 0 0 1 2-2h4"/><polyline points="16 17 21 12 16 7"/><line x1="21" y1="12" x2="9" y2="12"/></svg></button>
    </div>
  </div>

  <div class="card" id="loginCard">
    <h2><svg width="18" height="18" viewBox="0 0 24 24" fill="none" stroke="#111113" stroke-width="2.2"><rect x="3" y="11" width="18" height="11" rx="2"/><path d="M7 11V7a5 5 0 0 1 10 0v4"/></svg> Masuk Admin InksLab</h2>
    <div class="sub">Masukkan Password Admin yang sama dengan aplikasi desktop. Dilindungi anti brute-force (maks 5x gagal) &amp; sesi terenkripsi.</div>
    <div class="err-msg" id="loginErr"></div>
    <form id="loginForm">
      <input class="in" type="password" id="pwInput" placeholder="Password Admin" required autocomplete="current-password">
      <button class="btn btn-p" type="submit"><svg width="15" height="15" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.2"><path d="M15 3h4a2 2 0 0 1 2 2v14a2 2 0 0 1-2 2h-4"/><polyline points="10 17 15 12 10 7"/><line x1="15" y1="12" x2="3" y2="12"/></svg><span>Masuk Aman</span></button>
    </form>
  </div>

  <div id="appWrap" style="display:none">
    <div class="kpis">
      <div class="kpi"><span>Total PC</span><strong id="kTotal">0</strong></div>
      <div class="kpi"><span>Online</span><strong id="kOn" style="color:var(--ok-fg)">0</strong></div>
      <div class="kpi"><span>Offline</span><strong id="kOff" style="color:var(--muted)">0</strong></div>
      <div class="kpi"><span>Peringatan</span><strong id="kWarn" style="color:var(--warn-fg)">0</strong></div>
    </div>

    <div class="tabs">
      <button class="tab active" data-t="pcs"><svg width="14" height="14" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.2"><rect x="2" y="3" width="20" height="14" rx="2"/><line x1="8" y1="21" x2="16" y2="21"/><line x1="12" y1="17" x2="12" y2="21"/></svg><span>Perangkat</span></button>
      <button class="tab" data-t="ctrl"><svg width="14" height="14" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.2"><polygon points="13 2 3 14 12 14 11 22 21 10 12 10 13 2"/></svg><span>Kendali Cepat</span></button>
      <button class="tab" data-t="act"><svg width="14" height="14" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.2"><circle cx="12" cy="12" r="10"/><polyline points="12 6 12 12 16 14"/></svg><span>Riwayat Klien</span></button>
    </div>

    <div id="tabPcs" class="card">
      <h2>Daftar Komputer Real-Time</h2>
      <div class="sub">Diperbarui otomatis setiap 2 detik</div>
      <div id="pcList"></div>
    </div>

    <div id="tabCtrl" class="card" style="display:none">
      <h2>Kendali Perangkat &amp; Kelas</h2>
      <div class="sub">Pilih target PC (atau seluruh PC Online) lalu jalankan aksi instan.</div>
      <div class="cselect" id="targetDrop">
        <button type="button" class="cselect-btn" id="targetBtn"><span>Semua PC Online</span><svg width="14" height="14" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.2"><polyline points="6 9 12 15 18 9"/></svg></button>
        <div class="cselect-menu" id="targetMenu"></div>
      </div>
      <div class="act-grid" style="margin-bottom:12px">
        <button class="btn btn-s" onclick="sendCmd('LOCK','')"><svg width="14" height="14" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.2"><rect x="3" y="11" width="18" height="11" rx="2"/><path d="M7 11V7a5 5 0 0 1 10 0v4"/></svg><span>Kunci Layar</span></button>
        <button class="btn btn-ok" onclick="sendCmd('UNLOCK','')"><svg width="14" height="14" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.2"><rect x="3" y="11" width="18" height="11" rx="2"/><path d="M7 11V7a5 5 0 0 1 9.9-1"/></svg><span>Buka Layar</span></button>
        <button class="btn btn-s" onclick="sendCmd('RESTART','')"><svg width="14" height="14" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.2"><polyline points="23 4 23 10 17 10"/><path d="M20.49 15a9 9 0 1 1-2.12-9.36L23 10"/></svg><span>Restart PC</span></button>
        <button class="btn btn-d" onclick="sendCmd('SHUTDOWN','')"><svg width="14" height="14" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.2"><path d="M18.36 6.64a9 9 0 1 1-12.73 0"/><line x1="12" y1="2" x2="12" y2="12"/></svg><span>Matikan PC</span></button>
        <button class="btn btn-s" onclick="sendCmd('SLEEP','')"><svg width="14" height="14" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.2"><path d="M21 12.79A9 9 0 1 1 11.21 3 7 7 0 0 0 21 12.79z"/></svg><span>Tidurkan (Sleep)</span></button>
        <button class="btn btn-s" onclick="sendCmd('UPDATE','')"><svg width="14" height="14" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.2"><path d="M21 15v4a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2v-4"/><polyline points="7 10 12 15 17 10"/><line x1="12" y1="15" x2="12" y2="3"/></svg><span>Update Agent</span></button>
      </div>
      <input class="in" id="msgIn" placeholder="Tulis pesan siaran / URL / nama aplikasi (.exe)...">
      <div class="act-grid">
        <button class="btn btn-p" onclick="sendInput('MSG')"><svg width="14" height="14" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.2"><line x1="22" y1="2" x2="11" y2="13"/><polygon points="22 2 15 22 11 13 2 9 22 2"/></svg><span>Kirim Pesan</span></button>
        <button class="btn btn-s" onclick="sendInput('URL')"><svg width="14" height="14" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.2"><circle cx="12" cy="12" r="10"/><line x1="2" y1="12" x2="22" y2="12"/><path d="M12 2a15.3 15.3 0 0 1 4 10 15.3 15.3 0 0 1-4 10 15.3 15.3 0 0 1-4-10 15.3 15.3 0 0 1 4-10z"/></svg><span>Buka URL</span></button>
        <button class="btn btn-d" onclick="sendInput('KILLAPP')"><svg width="14" height="14" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.2"><circle cx="12" cy="12" r="10"/><line x1="15" y1="9" x2="9" y2="15"/><line x1="9" y1="9" x2="15" y2="15"/></svg><span>Tutup Aplikasi</span></button>
        <button class="btn btn-ok" onclick="sendInput('RUNAPP')"><svg width="14" height="14" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.2"><polygon points="5 3 19 12 5 21 5 3"/></svg><span>Jalankan Aplikasi</span></button>
      </div>
    </div>

    <div id="tabAct" class="card" style="display:none">
      <h2>Riwayat Aplikasi &amp; Website Klien</h2>
      <div class="sub">Aktivitas jendela &amp; tab browser terbaru dari seluruh PC siswa</div>
      <div id="actList"></div>
    </div>
  </div>
</div>
<div class="toast" id="toast"></div>
<script>
if ('serviceWorker' in navigator) { navigator.serviceWorker.register('/sw.js').catch(()=>{}); }
try { if (localStorage.getItem('lnx-adm-dark')==='1') document.body.classList.add('dark'); } catch {}
document.getElementById('themeBtn').onclick = () => {
  const d = document.body.classList.toggle('dark');
  try { localStorage.setItem('lnx-adm-dark', d?'1':'0'); } catch {}
};
let csrfTok = '', selectedTarget = 'ALL', pollTimer = null;
function esc(s){ return String(s).replace(/[&<>"']/g,m=>({'&':'&amp;','<':'&lt;','>':'&gt;','"':'&quot;',"'":'&#39;'}[m])); }
function toast(m){ const t=document.getElementById('toast'); t.textContent=m; t.style.display='block'; setTimeout(()=>t.style.display='none',2200); }
document.querySelectorAll('.tab').forEach(b=>b.onclick=()=>{
  document.querySelectorAll('.tab').forEach(x=>x.classList.remove('active'));
  b.classList.add('active');
  ['Pcs','Ctrl','Act'].forEach(k=>document.getElementById('tab'+k).style.display='none');
  const map={pcs:'Pcs',ctrl:'Ctrl',act:'Act'};
  document.getElementById('tab'+map[b.dataset.t]).style.display='block';
});
const td = document.getElementById('targetDrop');
document.getElementById('targetBtn').onclick = e => { e.stopPropagation(); td.classList.toggle('open'); };
document.addEventListener('click', () => td.classList.remove('open'));
function renderTargetOpts(pcs){
  const opts = [{v:'ALL',l:'Semua PC Online'}].concat(pcs.filter(p=>p.online).map(p=>({v:p.pc,l:p.pc+' ('+p.ip+')'})));
  const menu = document.getElementById('targetMenu');
  menu.innerHTML = opts.map(o=>`<div class="cselect-opt${o.v===selectedTarget?' active':''}" data-v="${esc(o.v)}">${esc(o.l)}</div>`).join('');
  menu.querySelectorAll('.cselect-opt').forEach(el=>el.onclick=()=>{
    selectedTarget = el.dataset.v;
    document.getElementById('targetBtn').querySelector('span').textContent = el.textContent;
    td.classList.remove('open');
  });
}
async function fetchState(){
  try{
    const r = await fetch('/api/admin/state');
    if (r.status === 401){ showLogin(); return; }
    const d = await r.json();
    if (!d.ok){ showLogin(); return; }
    csrfTok = d.csrf || csrfTok;
    document.getElementById('loginCard').style.display='none';
    document.getElementById('appWrap').style.display='block';
    document.getElementById('logoutBtn').style.display='inline-grid';
    document.getElementById('hdrLab').textContent = 'InksLab • ' + (d.lab || 'Admin');
    document.getElementById('kTotal').textContent = d.total;
    document.getElementById('kOn').textContent = d.online;
    document.getElementById('kOff').textContent = d.offline;
    document.getElementById('kWarn').textContent = d.warnings;
    renderTargetOpts(d.pcs || []);
    const pl = document.getElementById('pcList');
    pl.innerHTML = (d.pcs && d.pcs.length) ? d.pcs.map(p=>`
      <div class="pc-row">
        <div class="pc-info">
          <strong>${esc(p.pc)}</strong>
          <span>${esc(p.ip)} • User: ${esc(p.user||'-')} • CPU ${esc(p.cpu)}% • RAM ${esc(p.ram)}%</span>
        </div>
        <span class="badge ${p.online?(p.warn?'b-warn':'b-on'):'b-off'}">${p.online?(p.warn?'Periksa':'Online'):'Offline'}</span>
      </div>`).join('') : '<div class="sub">Belum ada PC klien yang terhubung.</div>';
    const al = document.getElementById('actList');
    al.innerHTML = (d.activities && d.activities.length) ? d.activities.map(a=>`
      <div class="pc-row">
        <div class="pc-info">
          <strong>${esc(a.pc)} • ${esc(a.app)}</strong>
          <span>${esc(a.title)} (${esc(a.waktu)} WIB)</span>
        </div>
        <span class="badge ${a.flagged?'b-off':'b-on'}">${a.flagged?'Peringatan':'Normal'}</span>
      </div>`).join('') : '<div class="sub">Belum ada riwayat aktivitas klien.</div>';
  }catch{}
}
function showLogin(){
  if (pollTimer){ clearInterval(pollTimer); pollTimer=null; }
  document.getElementById('loginCard').style.display='block';
  document.getElementById('appWrap').style.display='none';
  document.getElementById('logoutBtn').style.display='none';
}
document.getElementById('loginForm').onsubmit = async e => {
  e.preventDefault();
  const err = document.getElementById('loginErr'); err.style.display='none';
  const r = await fetch('/api/admin/login', {
    method:'POST', headers:{'Content-Type':'application/json'},
    body: JSON.stringify({password: document.getElementById('pwInput').value})
  });
  const d = await r.json();
  if (d.ok){
    csrfTok = d.csrf; document.getElementById('pwInput').value='';
    await fetchState();
    if (!pollTimer) pollTimer = setInterval(fetchState, 2000);
  } else {
    err.textContent = d.message || 'Gagal masuk.'; err.style.display='block';
  }
};
document.getElementById('logoutBtn').onclick = async () => {
  await fetch('/api/admin/logout', {method:'POST'});
  showLogin(); toast('Keluar dari sesi Admin.');
};
async function sendCmd(action, payload){
  const r = await fetch('/api/admin/cmd', {
    method:'POST',
    headers:{'Content-Type':'application/json','X-InksLab-CSRF':csrfTok},
    body: JSON.stringify({target:selectedTarget, action, payload})
  });
  const d = await r.json();
  toast(d.message || (d.ok ? 'Perintah dikirim.' : 'Gagal mengirim perintah.'));
}
function sendInput(action){
  const v = document.getElementById('msgIn').value.trim();
  if (!v){ toast('Isi teks pesan/URL/nama aplikasi terlebih dahulu.'); return; }
  sendCmd(action, v);
}
fetchState().then(()=>{ if (document.getElementById('appWrap').style.display==='block') pollTimer=setInterval(fetchState, 2000); });
</script>
</body>
</html>
"##;
