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
    let _ = stream.set_read_timeout(Some(Duration::from_secs(15)));
    let _ = stream.set_write_timeout(Some(Duration::from_secs(15)));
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
  <div class="brand"><span class="dot"></span> InksLab · Siaran Layar Guru HD (1280×720)</div>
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
  while(i<u.length&&p<tot){
    const c=u[i++];
    if(c&0x80){
      const n=(c&0x7f)+1;
      if(i+1>=u.length)break;
      const v=u[i]|(u[i+1]<<8);i+=2;
      const r=((v>>11)&31)*255/31|0,g=((v>>5)&63)*255/63|0,b=(v&31)*255/31|0;
      for(let k=0;k<n&&p<tot;k++,p++){const o=p*4;d[o]=r;d[o+1]=g;d[o+2]=b;d[o+3]=255;}
    }else{
      const n=(c&0x7f)+1;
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
<title>InksLab • Portal Pengumpulan Tugas Lokal</title>
<style>
  :root {
    --primary: #111113;
    --primary-hover: #3B63E0;
    --text: #1E2746;
    --slate: #647192;
    --muted: #93A0BD;
    --pale: #F0F0F2;
    --field-bg: #F2F5FB;
    --bg: #F4F4F5;
    --surface: #FFFFFF;
    --ok-bg: #DCFCE7;
    --ok-fg: #16A34A;
    --err-bg: #FEE2E2;
    --err-fg: #E5485B;
    --shadow: 0 4px 20px rgba(24, 39, 75, 0.045);
    --r-card: 12px;
    --r-ctrl: 8px;
  }
  body.dark {
    --text: #EEF3FF;
    --slate: #A4B2CD;
    --muted: #7C8BAA;
    --pale: #243659;
    --field-bg: #1F2A44;
    --bg: #0D1323;
    --surface: #171F33;
    --ok-bg: #163D34;
    --ok-fg: #34D3AE;
    --err-bg: #3D1F28;
    --err-fg: #F87A8A;
    --shadow: 0 4px 24px rgba(0, 0, 0, 0.28);
  }
  * { box-sizing: border-box; margin: 0; padding: 0; }
  input, button, textarea { appearance: none; -webkit-appearance: none; outline: none; font-family: inherit; }
  input:focus-visible, button:focus-visible { box-shadow: 0 0 0 2px rgba(83,125,248,.35); }
  body {
    font-family: 'Plus Jakarta Sans', 'Segoe UI', system-ui, -apple-system, sans-serif;
    background: var(--bg);
    color: var(--text);
    min-height: 100vh;
    padding: 24px 18px 44px;
    transition: background .18s, color .18s;
  }
  .wrap { max-width: 1060px; margin: 0 auto; }
  .header {
    background: var(--surface);
    border: none;
    border-radius: var(--r-card);
    padding: 16px 22px;
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 16px;
    box-shadow: var(--shadow);
    margin-bottom: 18px;
    flex-wrap: wrap;
  }
  .brand { display: flex; align-items: center; gap: 13px; }
  .logo-svg { width: 40px; height: 40px; flex: none; }
  .brand h1 { font-size: 18px; font-weight: 700; letter-spacing: -0.3px; }
  .brand p { font-size: 12.5px; color: var(--slate); margin-top: 2px; }
  .hdr-right { display: flex; align-items: center; gap: 10px; flex-wrap: wrap; }
  .badge-priv {
    background: var(--ok-bg); color: var(--ok-fg);
    padding: 8px 14px; border-radius: var(--r-ctrl); font-size: 12px; font-weight: 600;
    display: inline-flex; align-items: center; gap: 7px; border: none;
  }
  .btn-theme {
    width: 36px; height: 36px; border: none; border-radius: var(--r-ctrl);
    background: var(--field-bg); color: var(--slate); cursor: pointer;
    display: inline-grid; place-items: center; transition: .15s;
  }
  .btn-theme:hover { background: var(--pale); color: var(--primary); }
  .grid {
    display: grid;
    grid-template-columns: 1.05fr 1.15fr;
    gap: 18px;
    align-items: start;
  }
  @media (max-width: 820px) { .grid { grid-template-columns: 1fr; } }
  .card {
    background: var(--surface);
    border: none;
    border-radius: var(--r-card);
    padding: 24px;
    box-shadow: var(--shadow);
  }
  .card-title {
    font-size: 16px; font-weight: 700; margin-bottom: 4px;
    display: flex; align-items: center; gap: 9px;
  }
  .card-sub { font-size: 12.5px; color: var(--slate); margin-bottom: 20px; }
  .field { margin-bottom: 15px; }
  .field label {
    display: block; font-size: 12px; font-weight: 600; color: var(--slate); margin-bottom: 6px;
  }
  .input {
    width: 100%; height: 42px; padding: 0 14px;
    border-radius: var(--r-ctrl); border: none;
  }
  .cselect { position: relative; width: 100%; }
  .cselect-btn {
    width: 100%; height: 42px; padding: 0 14px; border-radius: var(--r-ctrl); border: none;
    background: var(--field-bg); color: var(--text); font-family: inherit; font-size: 13.5px;
    display: flex; align-items: center; justify-content: space-between; cursor: pointer; text-align: left;
  }
  .cselect-btn:hover { background: var(--pale); }
  .cselect-menu {
    position: absolute; left: 0; right: 0; top: calc(100% + 6px); z-index: 40;
    background: var(--surface); border-radius: var(--r-ctrl); padding: 6px;
    box-shadow: 0 10px 28px rgba(15,23,42,.18); display: none; max-height: 220px; overflow-y: auto;
  }
  .cselect.open .cselect-menu { display: block; }
  .cselect-opt {
    padding: 9px 12px; border-radius: 6px; font-size: 13px; color: var(--text);
    cursor: pointer; transition: .12s;
  }
  .cselect-opt:hover, .cselect-opt.active { background: var(--pale); color: var(--primary); font-weight: 600; }
  .filter-bar .cselect { width: auto; min-width: 180px; }
  .filter-bar .cselect-btn { height: 38px; font-size: 12.5px; }
    background: var(--field-bg); color: var(--text);
    font-family: inherit; font-size: 13.5px; outline: none; transition: .16s;
  }
  .input:focus, .select:focus {
    background: var(--pale);
    box-shadow: 0 0 0 2px var(--primary);
  }
  .dropzone {
    border: none;
    background: var(--field-bg);
    border-radius: var(--r-ctrl);
    padding: 24px 16px;
    text-align: center;
    cursor: pointer;
    transition: .16s;
  }
  .dropzone:hover, .dropzone.drag {
    background: var(--pale);
    box-shadow: inset 0 0 0 2px var(--primary);
  }
  .dz-ico {
    width: 38px; height: 38px; margin: 0 auto 8px;
    border-radius: var(--r-ctrl); background: var(--surface); color: var(--primary);
    display: grid; place-items: center; box-shadow: var(--shadow);
  }
  .dropzone strong { display: block; font-size: 13.5px; color: var(--text); margin-bottom: 3px; }
  .dropzone span { font-size: 12px; color: var(--slate); }
  .file-chosen {
    margin-top: 10px; display: inline-block; padding: 5px 12px;
    border-radius: var(--r-ctrl); background: var(--surface); border: none;
    color: var(--primary); font-size: 12px; font-weight: 600; box-shadow: var(--shadow);
  }
  .btn-primary {
    width: 100%; height: 44px; border: none; border-radius: var(--r-ctrl);
    background: var(--primary); color: #fff; font-family: inherit;
    font-size: 13.5px; font-weight: 600; cursor: pointer; margin-top: 8px;
    transition: .16s; display: inline-flex; align-items: center; justify-content: center; gap: 8px;
  }
  .btn-primary:hover { background: var(--primary-hover); }
  .btn-primary:disabled { opacity: .6; cursor: not-allowed; }
  .prog-wrap { margin-top: 12px; display: none; }
  .prog-track {
    height: 8px; border-radius: 4px; background: var(--field-bg); overflow: hidden;
  }
  .prog-fill {
    height: 100%; width: 0%; background: var(--primary); border-radius: 4px; transition: width .12s;
  }
  .alert {
    margin-top: 14px; padding: 11px 14px; border-radius: var(--r-ctrl);
    font-size: 13px; font-weight: 500; display: none; border: none;
  }
  .alert.ok { background: var(--ok-bg); color: var(--ok-fg); display: block; }
  .alert.err { background: var(--err-bg); color: var(--err-fg); display: block; }
  .filter-bar {
    display: flex; gap: 10px; align-items: center; justify-content: space-between;
    margin-bottom: 14px; flex-wrap: wrap;
  }
  .filter-bar .select { width: auto; min-width: 175px; height: 38px; font-size: 12.5px; }
  .pill-count {
    background: var(--pale); color: var(--primary);
    padding: 7px 13px; border-radius: var(--r-ctrl); font-size: 12px; font-weight: 600;
  }
  .list { max-height: 455px; overflow-y: auto; display: flex; flex-direction: column; gap: 8px; }
  .row-item {
    display: flex; align-items: center; justify-content: space-between; gap: 10px;
    background: var(--field-bg); border: none;
    border-radius: var(--r-ctrl); padding: 11px 14px;
  }
  .row-left strong { display: block; font-size: 13.5px; color: var(--text); }
  .row-left span { font-size: 11.5px; color: var(--slate); }
  .row-right { text-align: right; flex-shrink: 0; }
  .pill-ok {
    display: inline-block; background: var(--ok-bg); color: var(--ok-fg);
    padding: 4px 10px; border-radius: 6px; font-size: 11px; font-weight: 600;
  }
  .row-time { display: block; font-size: 11px; color: var(--muted); margin-top: 3px; }
  .empty { text-align: center; padding: 40px 14px; color: var(--muted); font-size: 13px; }
  .privacy-note {
    margin-top: 14px; background: var(--field-bg); border-radius: var(--r-ctrl);
    padding: 12px 14px; font-size: 12px; color: var(--slate); line-height: 1.55;
    border: none;
  }
  .mat-card { margin-top: 20px; }
  .mat-grid { display: grid; grid-template-columns: repeat(auto-fill, minmax(260px, 1fr)); gap: 10px; }
  .mat-item {
    display: flex; align-items: center; justify-content: space-between; gap: 12px;
    background: var(--field-bg); border-radius: var(--r-ctrl); padding: 12px 14px; border: none;
  }
  .mat-meta { min-width: 0; }
  .mat-meta strong {
    display: block; font-size: 13px; color: var(--text);
    white-space: nowrap; overflow: hidden; text-overflow: ellipsis;
  }
  .mat-meta span { font-size: 11.5px; color: var(--slate); }
  .btn-dl {
    flex-shrink: 0; display: inline-flex; align-items: center; gap: 6px;
    padding: 8px 13px; border-radius: var(--r-ctrl); background: var(--primary);
    color: #fff; text-decoration: none; font-size: 12px; font-weight: 600;
    transition: .16s; border: none;
  }
  .btn-dl:hover { background: var(--primary-hover); }
button,.btn,.tab{transition:all .22s cubic-bezier(.22,1,.36,1)!important}button:active,.btn:active,.tab:active{transform:scale(.97)!important}body,.card,.panel{transition:background-color .28s ease,color .28s ease,border-color .28s ease!important}</style>
</head>
<body>
<div class="wrap">
  <div class="header">
    <div class="brand">
      <svg class="logo-svg" viewBox="0 0 40 40" fill="none">
        <rect width="40" height="40" rx="10" fill="#111113"/>
        <path d="M11 28V12L29 28V12" stroke="#FFFFFF" stroke-width="4.5" stroke-linecap="round" stroke-linejoin="round"/>
      </svg>
      <div>
        <h1 id="labTitle">InksLab • Portal Pengumpulan Tugas</h1>
        <p id="netSubtitle">Jaringan Lokal Sekolah — Cepat, Ringan &amp; Tanpa Internet</p>
      </div>
    </div>
    <div class="hdr-right">
      <div class="badge-priv" id="statusBadge">
        <svg width="14" height="14" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.2"><rect x="3" y="11" width="18" height="11" rx="2"/><path d="M7 11V7a5 5 0 0 1 10 0v4"/></svg>
        Mode Privasi Aktif
      </div>
      <button type="button" class="btn-theme" id="themeToggle" title="Ganti Mode Gelap / Terang">
        <svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2"><path d="M21 12.79A9 9 0 1 1 11.21 3 7 7 0 0 0 21 12.79z"/></svg>
      </button>
    </div>
  </div>

  <div class="grid">
    <div class="card">
      <div class="card-title" id="assignmentTitle">
        <svg width="18" height="18" viewBox="0 0 24 24" fill="none" stroke="#111113" stroke-width="2.2"><path d="M21 15v4a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2v-4"/><polyline points="17 8 12 3 7 8"/><line x1="12" y1="3" x2="12" y2="15"/></svg>
        Unggah Tugas Anda
      </div>
      <div class="card-sub" id="assignmentSub">File otomatis dipisahkan ke folder kelas masing-masing di komputer Guru.</div>
      <div class="alert err" id="closedBanner" style="display:none;margin-top:0;margin-bottom:14px;">
        Pengumpulan tugas sedang ditutup oleh Guru. Anda tidak dapat mengunggah file saat ini.
      </div>
      <form id="uploadForm">
        <div class="field">
          <label for="nama">Nama Lengkap Siswa *</label>
          <input class="input" id="nama" name="nama" required maxlength="60" placeholder="Contoh: Budi Santoso">
        </div>
        <div class="field">
          <label for="kelas">Pilih Kelas *</label>
          <input type="hidden" id="kelas" name="kelas" required>
          <div class="cselect" id="kelasDrop">
            <button type="button" class="cselect-btn" id="kelasBtn"><span>Pilih Kelas</span><svg width="14" height="14" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.2"><polyline points="6 9 12 15 18 9"/></svg></button>
            <div class="cselect-menu" id="kelasMenu"></div>
          </div>
        </div>
        <div class="field">
          <label for="catatan">Judul Tugas / Keterangan (Opsional)</label>
          <input class="input" id="catatan" name="catatan" maxlength="80" placeholder="Contoh: Praktikum Bab 3 - Desain Web">
        </div>
        <div class="field">
          <label id="fileConstraintLabel">File Tugas (maks 50 MB) *</label>
          <div class="dropzone" id="dropzone">
            <div class="dz-ico">
              <svg width="18" height="18" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.2"><path d="M21 15v4a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2v-4"/><polyline points="17 8 12 3 7 8"/><line x1="12" y1="3" x2="12" y2="15"/></svg>
            </div>
            <strong>Klik untuk memilih file atau tarik file ke sini</strong>
            <span>File Anda hanya dapat dibuka oleh Guru / Admin Laboratorium</span>
            <div id="fileLabel"></div>
            <input type="file" id="fileInput" name="file" required style="display:none">
          </div>
        </div>
        <button class="btn-primary" id="submitBtn" type="submit">
          <svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.2"><path d="M22 2 11 13"/><polygon points="22 2 15 22 11 13 2 9 22 2"/></svg>
          Kumpulkan Tugas Sekarang
        </button>
        <div class="prog-wrap" id="progWrap">
          <div class="prog-track"><div class="prog-fill" id="progFill"></div></div>
        </div>
        <div class="alert" id="alertBox"></div>
      </form>
    </div>

    <div class="card">
      <div class="card-title">
        <svg width="18" height="18" viewBox="0 0 24 24" fill="none" stroke="#111113" stroke-width="2.2"><path d="M16 21v-2a4 4 0 0 0-4-4H6a4 4 0 0 0-4 4v2"/><circle cx="9" cy="7" r="4"/><polyline points="16 11 18 13 22 9"/></svg>
        Daftar Siswa Sudah Mengumpulkan
      </div>
      <div class="card-sub">Pastikan nama Anda tercantum di bawah ini setelah mengunggah tugas.</div>
      <div class="filter-bar">
        <input type="hidden" id="filterKelas" value="">
        <div class="cselect" id="filterDrop">
          <button type="button" class="cselect-btn" id="filterBtn"><span>Semua Kelas</span><svg width="14" height="14" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.2"><polyline points="6 9 12 15 18 9"/></svg></button>
          <div class="cselect-menu" id="filterMenu"></div>
        </div>
        <span class="pill-count" id="totalBadge">0 terkumpul</span>
      </div>
      <div class="list" id="subList"><div class="empty">Memuat daftar pengumpul...</div></div>
      <div class="privacy-note">
        <strong>Keamanan Privasi:</strong> Demi mencegah plagiarisme, siswa hanya dapat melihat daftar nama yang sudah mengumpulkan. Isi maupun tautan unduhan file tugas sepenuhnya disembunyikan dan hanya bisa diakses oleh Guru di PC Admin.
      </div>
    </div>
  </div>

  <div class="card mat-card" id="materialsCard" style="display:none;">
    <div class="card-title">
      <svg width="18" height="18" viewBox="0 0 24 24" fill="none" stroke="#111113" stroke-width="2.2"><path d="M21 15v4a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2v-4"/><polyline points="7 10 12 15 17 10"/><line x1="12" y1="15" x2="12" y2="3"/></svg>
      Materi &amp; File dari Guru
    </div>
    <div class="card-sub">Unduh modul, soal, atau bahan praktikum yang dibagikan oleh Guru/Admin Lab.</div>
    <div class="mat-grid" id="materialsList"></div>
  </div>
</div>

<script>
try { if (localStorage.getItem('inkslab-portal-theme') === 'dark') document.body.classList.add('dark'); } catch {}
document.getElementById('themeToggle').addEventListener('click', () => {
  const d = document.body.classList.toggle('dark');
  try { localStorage.setItem('inkslab-portal-theme', d ? 'dark' : 'light'); } catch {}
});
let allSubs = [];
const dz = document.getElementById('dropzone');
const fi = document.getElementById('fileInput');
const fl = document.getElementById('fileLabel');
const fk = document.getElementById('filterKelas');
const ks = document.getElementById('kelas');
const alertBox = document.getElementById('alertBox');

dz.addEventListener('click', () => fi.click());
dz.addEventListener('dragover', e => { e.preventDefault(); dz.classList.add('drag'); });
dz.addEventListener('dragleave', () => dz.classList.remove('drag'));
dz.addEventListener('drop', e => {
  e.preventDefault(); dz.classList.remove('drag');
  if (e.dataTransfer.files.length) { fi.files = e.dataTransfer.files; showFile(); }
});
fi.addEventListener('change', showFile);

function fmtBytes(b) {
  if (b < 1024) return b + ' B';
  if (b < 1048576) return (b/1024).toFixed(1) + ' KB';
  return (b/1048576).toFixed(1) + ' MB';
}
function showFile() {
  if (fi.files && fi.files[0]) {
    const f = fi.files[0];
    fl.innerHTML = `<span class="file-chosen"><svg width="14" height="14" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.2" style="vertical-align:-2px;margin-right:5px"><path d="M14 2H6a2 2 0 0 0-2 2v16a2 2 0 0 0 2 2h12a2 2 0 0 0 2-2V8z"/><polyline points="14 2 14 8 20 8"/></svg>${escapeHtml(f.name)} (${fmtBytes(f.size)})</span>`;
  } else { fl.innerHTML = ''; }
}
function setupCSelect(dropId, btnId, menuId, inputEl, onChange) {
  const drop = document.getElementById(dropId);
  const btn = document.getElementById(btnId);
  btn.addEventListener('click', e => {
    e.stopPropagation();
    document.querySelectorAll('.cselect.open').forEach(x => { if (x !== drop) x.classList.remove('open'); });
    drop.classList.toggle('open');
  });
  return (opts, val) => {
    const menu = document.getElementById(menuId);
    const chosen = opts.some(o => o.v === val) ? val : (opts[0] ? opts[0].v : '');
    inputEl.value = chosen;
    const lbl = (opts.find(o => o.v === chosen) || { l: 'Pilih' }).l;
    btn.querySelector('span').textContent = lbl;
    menu.innerHTML = opts.map(o => `<div class="cselect-opt${o.v === chosen ? ' active' : ''}" data-v="${escapeHtml(o.v)}">${escapeHtml(o.l)}</div>`).join('');
    menu.querySelectorAll('.cselect-opt').forEach(el => {
      el.addEventListener('click', () => {
        inputEl.value = el.dataset.v;
        btn.querySelector('span').textContent = el.textContent;
        drop.classList.remove('open');
        if (onChange) onChange();
      });
    });
  };
}
document.addEventListener('click', () => document.querySelectorAll('.cselect.open').forEach(x => x.classList.remove('open')));
const setKelasOpts = setupCSelect('kelasDrop', 'kelasBtn', 'kelasMenu', ks, null);
const setFilterOpts = setupCSelect('filterDrop', 'filterBtn', 'filterMenu', fk, renderList);
function escapeHtml(s) {
  return String(s).replace(/[&<>"']/g, m => ({'&':'&amp;','<':'&lt;','>':'&gt;','"':'&quot;',"'":'&#39;'}[m]));
}

let portalShowList = true;

async function loadInfo() {
  try {
    const r = await fetch('/api/info');
    const d = await r.json();
    document.getElementById('labTitle').textContent = `InksLab • Portal Tugas (${d.lab})`;
    document.getElementById('netSubtitle').textContent = `Akses Lokal: http://${d.domain}:${d.port}  •  IP: http://${d.ip}:${d.port}`;
    document.getElementById('assignmentTitle').textContent = d.assignment ? `Unggah: ${d.assignment}` : 'Unggah Tugas Anda';
    const extsInfo = d.allowed_exts ? `Tipe: ${d.allowed_exts.toUpperCase()}` : 'Semua tipe file';
    document.getElementById('fileConstraintLabel').textContent = `File Tugas (${extsInfo} • Maks ${d.max_mb || 50} MB) *`;
    const sb = document.getElementById('statusBadge');
    const cb = document.getElementById('closedBanner');
    const sbtn = document.getElementById('submitBtn');
    const icoLock = '<svg width="14" height="14" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.2"><rect x="3" y="11" width="18" height="11" rx="2"/><path d="M7 11V7a5 5 0 0 1 10 0v4"/></svg>';
    const icoStop = '<svg width="14" height="14" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.2"><circle cx="12" cy="12" r="10"/><line x1="4.93" y1="4.93" x2="19.07" y2="19.07"/></svg>';
    if (d.accepting === false) {
      sb.innerHTML = icoStop + ' Pengumpulan Ditutup Guru';
      sb.style.background = '#FFEBEC';
      sb.style.color = '#D63B3B';
      cb.style.display = 'block';
      sbtn.disabled = true;
      sbtn.textContent = 'Pengumpulan Ditutup';
    } else {
      sb.innerHTML = icoLock + ' Mode Privasi Aktif (File Teman Terlindungi)';
      sb.style.background = '';
      sb.style.color = '';
      cb.style.display = 'none';
      if (sbtn.textContent === 'Pengumpulan Ditutup') {
        sbtn.disabled = false;
        sbtn.textContent = 'Kumpulkan Tugas Sekarang';
      }
    }
    portalShowList = d.show_list !== false;
    const prevK = ks.value;
    const prevF = fk.value;
    setKelasOpts(d.classes.map(c => ({ v: c, l: c })), prevK);
    setFilterOpts([{ v: '', l: 'Semua Kelas' }].concat(d.classes.map(c => ({ v: c, l: c }))), prevF);
    allSubs = d.submissions || [];
    renderList();
  } catch (e) {}
  try {
    const mr = await fetch('/api/materials');
    const mats = await mr.json();
    const mc = document.getElementById('materialsCard');
    const ml = document.getElementById('materialsList');
    if (Array.isArray(mats) && mats.length > 0) {
      mc.style.display = 'block';
      ml.innerHTML = mats.map(m => `
        <div class="mat-item">
          <div class="mat-meta">
            <strong title="${escapeHtml(m.name)}">${escapeHtml(m.name)}</strong>
            <span>${fmtBytes(m.size)}</span>
          </div>
          <a class="btn-dl" href="/materials/${encodeURIComponent(m.name)}" download>Unduh</a>
        </div>
      `).join('');
    } else {
      mc.style.display = 'none';
    }
  } catch (e) {}
}

function renderList() {
  const box = document.getElementById('subList');
  if (!portalShowList) {
    document.getElementById('totalBadge').textContent = 'Mode Rahasia';
    box.innerHTML = '<div class="empty"><strong>Mode Rahasia Penuh Aktif.</strong><br>Daftar nama pengumpul disembunyikan oleh Guru. Tugas Anda tetap tercatat aman di komputer Admin.</div>';
    return;
  }
  const chosen = fk.value;
  const rows = chosen ? allSubs.filter(s => s.kelas === chosen) : allSubs;
  document.getElementById('totalBadge').textContent = `${rows.length} terkumpul`;
  if (!rows.length) {
    box.innerHTML = '<div class="empty">Belum ada siswa yang mengumpulkan pada kelas ini.</div>';
    return;
  }
  box.innerHTML = rows.map((s, idx) => `
    <div class="row-item">
      <div class="row-left">
        <strong>${rows.length - idx}. ${escapeHtml(s.nama)}</strong>
        <span>Kelas ${escapeHtml(s.kelas)} • ${escapeHtml(s.ext)} (${fmtBytes(s.size)})${s.catatan && s.catatan !== '-' ? ' • ' + escapeHtml(s.catatan) : ''}</span>
      </div>
      <div class="row-right">
        <span class="pill-ok">Terkumpul</span>
        <span class="row-time">${escapeHtml(s.waktu)}</span>
      </div>
    </div>
  `).join('');
}

fk.addEventListener('change', renderList);

document.getElementById('uploadForm').addEventListener('submit', e => {
  e.preventDefault();
  if (!fi.files.length) return;
  const btn = document.getElementById('submitBtn');
  const pw = document.getElementById('progWrap');
  const pf = document.getElementById('progFill');
  btn.disabled = true; btn.textContent = 'Mengunggah...';
  pw.style.display = 'block'; pf.style.width = '5%';
  alertBox.className = 'alert'; alertBox.textContent = '';

  const fd = new FormData(e.target);
  const xhr = new XMLHttpRequest();
  xhr.open('POST', '/api/upload', true);
  xhr.upload.onprogress = ev => {
    if (ev.lengthComputable) pf.style.width = Math.round(ev.loaded * 100 / ev.total) + '%';
  };
  xhr.onload = () => {
    btn.disabled = false; btn.textContent = 'Kumpulkan Tugas Sekarang';
    setTimeout(() => { pw.style.display = 'none'; pf.style.width = '0%'; }, 600);
    try {
      const res = JSON.parse(xhr.responseText);
      if (res.ok) {
        alertBox.className = 'alert ok';
        alertBox.textContent = res.message;
        fi.value = ''; fl.innerHTML = '';
        document.getElementById('catatan').value = '';
        loadInfo();
      } else {
        alertBox.className = 'alert err';
        alertBox.textContent = res.message || 'Gagal mengunggah.';
      }
    } catch {
      alertBox.className = 'alert err';
      alertBox.textContent = 'Terjadi kesalahan pada server.';
    }
  };
  xhr.onerror = () => {
    btn.disabled = false; btn.textContent = 'Kumpulkan Tugas Sekarang';
    alertBox.className = 'alert err';
    alertBox.textContent = 'Koneksi ke server InksLab terputus.';
  };
  xhr.send(fd);
});

loadInfo();
setInterval(loadInfo, 8000);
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
      <button class="btn-cp" type="button" id="cpBtn">Salin</button>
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
  document.getElementById('cpBtn').textContent = 'Tersalin';
  setTimeout(() => document.getElementById('cpBtn').textContent = 'Salin', 1800);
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
      <button class="btn btn-p" type="submit">Masuk Aman</button>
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
      <button class="tab active" data-t="pcs">Perangkat</button>
      <button class="tab" data-t="ctrl">Kendali Cepat</button>
      <button class="tab" data-t="act">Riwayat Klien</button>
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
        <button class="btn btn-s" onclick="sendCmd('LOCK','')">Kunci Layar</button>
        <button class="btn btn-ok" onclick="sendCmd('UNLOCK','')">Buka Layar</button>
        <button class="btn btn-s" onclick="sendCmd('RESTART','')">Restart PC</button>
        <button class="btn btn-d" onclick="sendCmd('SHUTDOWN','')">Matikan PC</button>
        <button class="btn btn-s" onclick="sendCmd('SLEEP','')">Tidurkan (Sleep)</button>
        <button class="btn btn-s" onclick="sendCmd('UPDATE','')">Update Agent (OTA)</button>
      </div>
      <input class="in" id="msgIn" placeholder="Tulis pesan siaran / URL / nama aplikasi (.exe)...">
      <div class="act-grid">
        <button class="btn btn-p" onclick="sendInput('MSG')">Kirim Pesan</button>
        <button class="btn btn-s" onclick="sendInput('URL')">Buka URL</button>
        <button class="btn btn-d" onclick="sendInput('KILLAPP')">Tutup Aplikasi</button>
        <button class="btn btn-ok" onclick="sendInput('RUNAPP')">Jalankan Aplikasi</button>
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
