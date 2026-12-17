use crate::common::*;
use std::{
    collections::HashMap,
    fs,
    io::{BufRead, BufReader, Read, Write},
    net::{TcpListener, TcpStream, UdpSocket},
    path::{Path, PathBuf},
    sync::{
        atomic::{AtomicU64, Ordering},
        Arc, Mutex,
    },
    thread,
    time::Duration,
};

#[derive(Clone, Debug, Default)]
pub struct UserAccount {
    pub username: String,
    pub role: String,         // "SUPERADMIN" | "TEKNISI" | "GURU"
    pub assigned_lab: String, // kosong untuk SUPERADMIN/TEKNISI; nama Lab untuk GURU
    pub salt: String,
    pub pw_hash: String,
}

/// Mengurai input jumlah lab (mis. "7" -> ["Lab 1", ..., "Lab 7"])
/// atau daftar nama lab dipisah koma/garis (mis. "Lab TKJ 1, Lab RPL 1").
pub fn parse_labs_spec(raw: &str) -> Vec<String> {
    let t = raw.trim();
    if let Ok(n) = t.parse::<usize>() {
        let cnt = n.clamp(1, 30);
        return (1..=cnt).map(|i| format!("Lab {i}")).collect();
    }
    let mut out = Vec::new();
    for part in t.split([',', '|', ';']) {
        let p = part.trim();
        if !p.is_empty() && !out.iter().any(|x: &String| x.eq_ignore_ascii_case(p)) {
            out.push(p.to_string());
        }
    }
    if out.is_empty() {
        vec!["Lab 1".to_string()]
    } else {
        out
    }
}

#[derive(Clone, Debug, Default)]
pub struct AdminConfig {
    pub lab_name: String,
    pub secret_key: String,
    pub password_salt: String,
    pub password_hash: String,
    pub master_host_hint: String,
    pub shared_folder: String,
    pub portal_domain: String,
    pub portal_port: u16,
    pub portal_dir: String,
    pub portal_classes: String,
    pub portal_accepting: bool,
    pub portal_assignment: String,
    pub portal_max_mb: u32,
    pub portal_allowed_exts: String,
    pub portal_show_list: bool,
    pub portal_allow_resubmit: bool,
    pub lab_list: Vec<String>,
    pub users: Vec<UserAccount>,
    pub blocked_domains: String,
}

const ADMIN_CFG_OBF_KEY: &[u8] = b"LabNexa-v2-AdminConfig-LocalSeal-2026";

impl AdminConfig {
    pub fn config_path() -> PathBuf {
        let base = std::env::var_os("LOCALAPPDATA")
            .or_else(|| std::env::var_os("APPDATA"))
            .map(PathBuf::from)
            .unwrap_or_else(std::env::temp_dir);
        let dir = base.join("InksLab");
        let _ = fs::create_dir_all(&dir);
        let new_path = dir.join("admin.cfg");
        if !new_path.exists() {
            let legacy = base.join("LabNexa").join("admin.cfg");
            if legacy.exists() {
                let _ = fs::copy(&legacy, &new_path);
            }
        }
        new_path
    }

    pub fn load() -> Option<Self> {
        let raw = fs::read(Self::config_path()).ok()?;
        let dec = xor_stream(ADMIN_CFG_OBF_KEY, &raw);
        let txt = String::from_utf8(dec).ok()?;
        let lines: Vec<&str> = txt.split('\n').collect();
        if lines.len() < 6 || lines[1].trim().is_empty() {
            return None;
        }
        let default_portal_dir = std::env::var_os("USERPROFILE")
            .map(|p| {
                PathBuf::from(p)
                    .join("Documents")
                    .join("InksLab-Tugas")
                    .to_string_lossy()
                    .to_string()
            })
            .unwrap_or_else(|| r"C:\InksLab-Tugas".into());
        Some(Self {
            lab_name: lines[0].trim().to_string(),
            secret_key: lines[1].trim().to_string(),
            password_salt: lines[2].trim().to_string(),
            password_hash: lines[3].trim().to_string(),
            master_host_hint: lines[4].trim().to_string(),
            shared_folder: lines[5].trim().to_string(),
            portal_domain: lines
                .get(6)
                .map(|s| s.trim())
                .filter(|s| !s.is_empty())
                .map(|s| {
                    if s.eq_ignore_ascii_case("nexlab.com") {
                        "inkslab.com"
                    } else {
                        s
                    }
                })
                .unwrap_or("inkslab.com")
                .to_string(),
            portal_port: lines
                .get(7)
                .and_then(|s| s.trim().parse::<u16>().ok())
                .filter(|&p| p > 0)
                .unwrap_or(8080),
            portal_dir: lines
                .get(8)
                .map(|s| s.trim())
                .filter(|s| !s.is_empty())
                .unwrap_or(&default_portal_dir)
                .replace("LabNexa-Tugas", "InksLab-Tugas"),
            portal_classes: lines
                .get(9)
                .map(|s| s.trim())
                .filter(|s| !s.is_empty())
                .unwrap_or("X-RPL-1, X-RPL-2, XI-TKJ-1, XII-MM-1")
                .to_string(),
            portal_accepting: lines.get(10).map(|s| s.trim() != "0").unwrap_or(true),
            portal_assignment: lines
                .get(11)
                .map(|s| s.trim())
                .filter(|s| !s.is_empty())
                .unwrap_or("Tugas Praktikum")
                .to_string(),
            portal_max_mb: lines
                .get(12)
                .and_then(|s| s.trim().parse::<u32>().ok())
                .filter(|m| (1..=500).contains(m))
                .unwrap_or(50),
            portal_allowed_exts: lines
                .get(13)
                .map(|s| s.trim().to_string())
                .unwrap_or_default(),
            portal_show_list: lines.get(14).map(|s| s.trim() != "0").unwrap_or(true),
            portal_allow_resubmit: lines.get(15).map(|s| s.trim() != "0").unwrap_or(true),
            lab_list: {
                let raw_l = lines.get(16).map(|s| s.trim()).unwrap_or("");
                if !raw_l.is_empty() {
                    parse_labs_spec(raw_l)
                } else if !lines[0].trim().is_empty() {
                    parse_labs_spec(lines[0].trim())
                } else {
                    vec!["Lab 1".to_string()]
                }
            },
            users: {
                let mut ulist = Vec::new();
                if let Some(raw_u) = lines.get(17) {
                    for entry in raw_u.trim().split(';') {
                        let p: Vec<&str> = entry.split('|').collect();
                        if p.len() >= 5 && !p[0].trim().is_empty() {
                            ulist.push(UserAccount {
                                username: p[0].trim().to_string(),
                                role: p[1].trim().to_ascii_uppercase(),
                                assigned_lab: p[2].trim().to_string(),
                                salt: p[3].trim().to_string(),
                                pw_hash: p[4].trim().to_string(),
                            });
                        }
                    }
                }
                ulist
            },
            blocked_domains: lines
                .get(18)
                .map(|s| s.trim().to_string())
                .filter(|s| !s.is_empty())
                .unwrap_or_else(|| "youtube.com, tiktok.com, instagram.com, chatgpt.com".to_string()),
        })
    }

    pub fn authenticate(&self, username: &str, password: &str) -> Option<(String, String, String)> {
        let u = username.trim().to_ascii_lowercase();
        // Superadmin (username kosong, "admin", atau "superadmin")
        if (u.is_empty() || u == "admin" || u == "superadmin") && self.verify_password(password) {
            return Some((
                "Superadmin".to_string(),
                "SUPERADMIN".to_string(),
                String::new(),
            ));
        }
        // Cek akun Teknisi Lab / Guru Lab
        for acc in &self.users {
            if acc.username.eq_ignore_ascii_case(username.trim())
                && hash_password(&acc.salt, password) == acc.pw_hash
            {
                return Some((
                    acc.username.clone(),
                    acc.role.clone(),
                    acc.assigned_lab.clone(),
                ));
            }
        }
        None
    }

    pub fn labs_serialized(&self) -> String {
        if self.lab_list.is_empty() {
            if self.lab_name.trim().is_empty() {
                "Lab 1".to_string()
            } else {
                self.lab_name.trim().to_string()
            }
        } else {
            self.lab_list.join("|")
        }
    }

    pub fn save(&self) -> std::io::Result<()> {
        let labs_line = self.labs_serialized();
        let users_line: String = self
            .users
            .iter()
            .map(|u| {
                format!(
                    "{}|{}|{}|{}|{}",
                    u.username.replace(['|', ';', '\r', '\n'], ""),
                    u.role.replace(['|', ';', '\r', '\n'], ""),
                    u.assigned_lab.replace(['|', ';', '\r', '\n'], ""),
                    u.salt,
                    u.pw_hash
                )
            })
            .collect::<Vec<_>>()
            .join(";");
        let plain = format!(
            "{}\n{}\n{}\n{}\n{}\n{}\n{}\n{}\n{}\n{}\n{}\n{}\n{}\n{}\n{}\n{}\n{}\n{}\n{}",
            self.lab_name.replace(['\r', '\n'], " ").trim(),
            self.secret_key.replace(['\r', '\n'], " ").trim(),
            self.password_salt.replace(['\r', '\n'], " ").trim(),
            self.password_hash.replace(['\r', '\n'], " ").trim(),
            self.master_host_hint.replace(['\r', '\n'], " ").trim(),
            self.shared_folder.replace(['\r', '\n'], " ").trim(),
            self.portal_domain.replace(['\r', '\n'], " ").trim(),
            if self.portal_port == 0 {
                8080
            } else {
                self.portal_port
            },
            self.portal_dir.replace(['\r', '\n'], " ").trim(),
            self.portal_classes.replace(['\r', '\n'], " ").trim(),
            if self.portal_accepting { "1" } else { "0" },
            self.portal_assignment.replace(['\r', '\n'], " ").trim(),
            if self.portal_max_mb == 0 {
                50
            } else {
                self.portal_max_mb
            },
            self.portal_allowed_exts.replace(['\r', '\n'], " ").trim(),
            if self.portal_show_list { "1" } else { "0" },
            if self.portal_allow_resubmit { "1" } else { "0" },
            labs_line,
            users_line,
            self.blocked_domains.replace(['\r', '\n'], " ").trim(),
        );
        let enc = xor_stream(ADMIN_CFG_OBF_KEY, plain.as_bytes());
        fs::write(Self::config_path(), enc)
    }

    pub fn verify_password(&self, candidate: &str) -> bool {
        let h = hash_password(&self.password_salt, candidate);
        constant_time_eq(h.as_bytes(), self.password_hash.as_bytes())
    }
}

#[derive(Clone, Debug)]
pub struct PendingCmd {
    pub id: String,
    pub action: String,
    pub payload: String,
    pub created_at: u64,
}

#[derive(Clone, Debug)]
pub struct ScreenFrame {
    pub width: u32,
    pub height: u32,
    pub bgr: Vec<u8>,
    pub timestamp: u64,
}

#[derive(Clone, Debug)]
pub struct ClientActivity {
    pub timestamp: u64,
    pub pc: String,
    pub lab: String,
    pub app: String,
    pub title: String,
    pub flagged: bool,
}

pub fn is_flagged_activity(app: &str, title: &str) -> bool {
    let app_l = app.to_ascii_lowercase();
    let title_l = title.to_ascii_lowercase();
    // Jangan pernah menandai aplikasi InksLab, portal lokal, atau sistem sendiri sebagai pelanggaran
    if app_l.contains("inkslab")
        || title_l.contains("inkslab")
        || title_l.contains("localhost")
        || title_l.contains("127.0.0.1")
        || title_l.contains(":8080")
        || title_l.contains("portal tugas")
        || title_l.contains("siaran layar")
    {
        return false;
    }
    let is_browser = ["chrome", "msedge", "firefox", "opera", "brave", "vivaldi"]
        .iter()
        .any(|b| app_l.contains(b));
    let is_game_exe = [
        "roblox",
        "valorant",
        "steam",
        "minecraft",
        "epicgames",
        "genshin",
        "dota",
        "cs2",
    ]
    .iter()
    .any(|g| app_l.contains(g));
    if is_game_exe {
        return true;
    }
    if !is_browser {
        return false;
    }
    const WEB_KEYWORDS: &[&str] = &[
        "youtube",
        "tiktok",
        "instagram",
        "facebook",
        "netflix",
        "roblox",
        "poki",
        "crazygames",
        "friv",
        "twitch",
        "discord",
        "judi online",
        "slot gacor",
    ];
    WEB_KEYWORDS.iter().any(|k| title_l.contains(k))
}

pub struct LanHub {
    pub secret_key: String,
    /// Map PC_NAME_UPPER -> (tsv_line, peer_ip, received_unix)
    pub live_reports: HashMap<String, (String, String, u64)>,
    /// Antrean perintah terotentikasi per PC_NAME_UPPER
    pub cmd_queues: HashMap<String, Vec<PendingCmd>>,
    /// Cuplikan layar live per PC_NAME_UPPER (untuk Monitoring & Remote Viewer)
    pub live_screens: HashMap<String, ScreenFrame>,
    /// Binary terbaru InksLab-Agent.exe (tanpa footer) untuk Auto-Update OTA ke semua klien
    pub latest_agent_bytes: Option<Vec<u8>>,
    pub latest_agent_sha256: String,
    /// File materi yang dibagikan Admin (file_id -> (safe_name, full_path))
    pub shared_files: HashMap<String, (String, PathBuf)>,
    /// Riwayat aplikasi & tab browser yang dibuka oleh PC klien (maks 500 terbaru)
    pub activities: Vec<ClientActivity>,
    pub tcp_listening: bool,
    pub udp_listening: bool,
}

static CMD_SEQ: AtomicU64 = AtomicU64::new(1);

impl LanHub {
    pub fn new(secret_key: String) -> Arc<Mutex<Self>> {
        Arc::new(Mutex::new(Self {
            secret_key,
            live_reports: HashMap::new(),
            cmd_queues: HashMap::new(),
            live_screens: HashMap::new(),
            latest_agent_bytes: None,
            latest_agent_sha256: String::new(),
            shared_files: HashMap::new(),
            activities: Vec::new(),
            tcp_listening: false,
            udp_listening: false,
        }))
    }

    pub fn list_activities(hub: &Arc<Mutex<Self>>) -> Vec<ClientActivity> {
        hub.lock()
            .ok()
            .map(|g| g.activities.clone())
            .unwrap_or_default()
    }

    pub fn clear_activities(hub: &Arc<Mutex<Self>>) {
        if let Ok(mut g) = hub.lock() {
            g.activities.clear();
        }
    }

    pub fn register_shared_file(
        hub: &Arc<Mutex<Self>>,
        safe_name: String,
        path: PathBuf,
    ) -> String {
        let seq = CMD_SEQ.fetch_add(1, Ordering::Relaxed);
        let id = format!("F{}-{seq}", now());
        if let Ok(mut g) = hub.lock() {
            if g.shared_files.len() > 64 {
                g.shared_files.clear();
            }
            g.shared_files.insert(id.clone(), (safe_name, path));
        }
        id
    }

    pub fn load_agent_template(hub: &Arc<Mutex<Self>>, exe_path: &Path) -> Option<String> {
        let (bytes, sha) = base_binary_sha256(exe_path)?;
        if let Ok(mut g) = hub.lock() {
            g.latest_agent_bytes = Some(bytes);
            g.latest_agent_sha256 = sha.clone();
        }
        Some(sha)
    }

    pub fn get_screen(hub: &Arc<Mutex<Self>>, pc_name: &str) -> Option<ScreenFrame> {
        hub.lock()
            .ok()
            .and_then(|g| g.live_screens.get(&pc_name.to_ascii_uppercase()).cloned())
    }

    pub fn enqueue_command(hub: &Arc<Mutex<Self>>, pc_name: &str, action: &str, payload: &str) {
        let seq = CMD_SEQ.fetch_add(1, Ordering::Relaxed);
        let id = format!("{}-{seq}", now());
        let cmd = PendingCmd {
            id,
            action: action.to_string(),
            payload: payload.replace(['\r', '\n'], "\\n"),
            created_at: now(),
        };
        if let Ok(mut guard) = hub.lock() {
            let key = pc_name.to_ascii_uppercase();
            let q = guard.cmd_queues.entry(key).or_default();
            if action == "SCREEN" {
                q.retain(|c| c.action != "SCREEN");
            } else if action == "INPUT" && payload.starts_with("MM:") {
                q.retain(|c| !(c.action == "INPUT" && c.payload.starts_with("MM:")));
            }
            q.push(cmd);
            if q.len() > 64 {
                q.remove(0);
            }
        }
    }

    pub fn has_live_lan_client(hub: &Arc<Mutex<Self>>, pc_name: &str) -> bool {
        if let Ok(guard) = hub.lock() {
            if let Some((_, _, recv_ts)) = guard.live_reports.get(&pc_name.to_ascii_uppercase()) {
                return now().saturating_sub(*recv_ts) <= 65;
            }
        }
        false
    }

    pub fn snapshot_reports(hub: &Arc<Mutex<Self>>) -> Vec<(String, String, u64)> {
        if let Ok(guard) = hub.lock() {
            guard.live_reports.values().cloned().collect()
        } else {
            Vec::new()
        }
    }
}

fn handle_tcp_client(stream: TcpStream, hub: Arc<Mutex<LanHub>>) {
    let _ = stream.set_read_timeout(Some(Duration::from_millis(5000)));
    let _ = stream.set_write_timeout(Some(Duration::from_millis(3000)));
    let peer_ip = stream
        .peer_addr()
        .map(|a| a.ip().to_string())
        .unwrap_or_default();

    let mut line = String::new();
    let mut reader = BufReader::new(stream);
    if reader.read_line(&mut line).unwrap_or(0) == 0 {
        return;
    }

    let trimmed = line.trim_end_matches(['\r', '\n']);

    // Format Riwayat Aktivitas Aplikasi / Tab Browser: ACT|<ts>|<hmac>|<pc>|<app>|<title>
    if trimmed.starts_with("ACT|") {
        let ap: Vec<&str> = trimmed.splitn(6, '|').collect();
        if ap.len() != 6 {
            return;
        }
        let a_ts = ap[1].parse::<u64>().unwrap_or(0);
        let a_sig = ap[2];
        let pc_raw = ap[3].trim();
        let app_raw = ap[4].trim();
        let title_raw = ap[5].trim();
        if !valid(pc_raw) || title_raw.is_empty() {
            return;
        }
        let mut stream = reader.into_inner();
        if let Ok(mut guard) = hub.lock() {
            let msg = format!("ACT|{a_ts}|{pc_raw}|{app_raw}|{title_raw}");
            if verify_text(&guard.secret_key, &msg, a_sig) {
                let is_dup = guard
                    .activities
                    .iter()
                    .rev()
                    .find(|a| a.pc.eq_ignore_ascii_case(pc_raw))
                    .map(|last| {
                        last.app.eq_ignore_ascii_case(app_raw)
                            && last.title == title_raw
                            && now().saturating_sub(last.timestamp) < 180
                    })
                    .unwrap_or(false);
                if !is_dup {
                    let flagged = is_flagged_activity(app_raw, title_raw);
                    let lab_name = guard
                        .live_reports
                        .get(&pc_raw.to_ascii_uppercase())
                        .and_then(|(tsv, _, _)| tsv.split('\t').nth(1))
                        .map(|s| s.trim())
                        .filter(|s| !s.is_empty())
                        .unwrap_or("Umum")
                        .to_string();
                    guard.activities.push(ClientActivity {
                        timestamp: now(),
                        pc: pc_raw.to_string(),
                        lab: lab_name,
                        app: if app_raw.is_empty() {
                            "Aplikasi".to_string()
                        } else {
                            app_raw.to_string()
                        },
                        title: title_raw.to_string(),
                        flagged,
                    });
                    if guard.activities.len() > 500 {
                        let extra = guard.activities.len() - 500;
                        guard.activities.drain(0..extra);
                    }
                }
                let _ = stream.write_all(b"OK\n");
            }
        }
        return;
    }

    // Format Polling Perintah Cepat (Kendali Langsung / Remote Viewer): POLL|<ts>|<hmac>|<pc>
    if trimmed.starts_with("POLL|") {
        let pp: Vec<&str> = trimmed.splitn(4, '|').collect();
        if pp.len() != 4 {
            return;
        }
        let p_ts = pp[1].parse::<u64>().unwrap_or(0);
        let p_sig = pp[2];
        let pc_raw = pp[3].trim();
        if !valid(pc_raw) {
            return;
        }
        let pc_key = pc_raw.to_ascii_uppercase();
        let (secret_key, pending_cmds) = {
            let Ok(mut guard) = hub.lock() else {
                return;
            };
            if !verify_text(&guard.secret_key, &format!("POLL|{p_ts}|{pc_raw}"), p_sig) {
                return;
            }
            let cur = now();
            let cmds = guard.cmd_queues.remove(&pc_key).unwrap_or_default();
            let fresh: Vec<PendingCmd> = cmds
                .into_iter()
                .filter(|c| cur.saturating_sub(c.created_at) <= 120)
                .collect();
            (guard.secret_key.clone(), fresh)
        };
        let mut stream = reader.into_inner();
        if pending_cmds.is_empty() {
            let _ = stream.write_all(b"OK\n");
        } else {
            for c in pending_cmds {
                let ts = now();
                let body = format!("CMD|{}|{ts}|{}|{}", c.id, c.action, c.payload);
                let sig = sign_text(&secret_key, &body);
                let wire = format!("CMD|{}|{ts}|{sig}|{}|{}\n", c.id, c.action, c.payload);
                let _ = stream.write_all(wire.as_bytes());
            }
            let _ = stream.write_all(b"END\n");
        }
        let _ = stream.flush();
        return;
    }

    // Format Cuplikan Layar HD Terkompresi (RLE565): SCREENRLE|<ts>|<hmac>|<pc>|<w>|<h>|<len>\n<rle_bytes>
    if trimmed.starts_with("SCREENRLE|") {
        let sp: Vec<&str> = trimmed.splitn(7, '|').collect();
        if sp.len() != 7 {
            return;
        }
        let s_ts = sp[1].parse::<u64>().unwrap_or(0);
        let s_sig = sp[2];
        let pc_raw = sp[3].trim();
        let w = sp[4].parse::<u32>().unwrap_or(0);
        let h = sp[5].parse::<u32>().unwrap_or(0);
        let rlen = sp[6].parse::<usize>().unwrap_or(0);
        if !valid(pc_raw) || w == 0 || h == 0 || w > 1280 || h > 720 || rlen == 0 || rlen > 3 * 1024 * 1024 {
            return;
        }
        let sig_ok = hub
            .lock()
            .ok()
            .map(|g| {
                verify_text(
                    &g.secret_key,
                    &format!("SCREENRLE|{s_ts}|{pc_raw}|{w}|{h}|{rlen}"),
                    s_sig,
                )
            })
            .unwrap_or(false);
        if !sig_ok {
            return;
        }
        let mut rle = vec![0u8; rlen];
        if reader.read_exact(&mut rle).is_err() {
            return;
        }
        if let Some((dw, dh, bgr)) = decode_rle565_to_bgr(&rle) {
            if let Ok(mut guard) = hub.lock() {
                guard.live_screens.insert(
                    pc_raw.to_ascii_uppercase(),
                    ScreenFrame {
                        width: dw,
                        height: dh,
                        bgr,
                        timestamp: now(),
                    },
                );
            }
        }
        let mut stream = reader.into_inner();
        let _ = stream.write_all(b"OK\n");
        let _ = stream.flush();
        return;
    }

    // Format Cuplikan Layar Biner Cepat dari Agent: SCREENBIN|<ts>|<hmac>|<pc>|<w>|<h>|<len>\n<raw_bgr>
    if trimmed.starts_with("SCREENBIN|") {
        let sp: Vec<&str> = trimmed.splitn(7, '|').collect();
        if sp.len() != 7 {
            return;
        }
        let s_ts = sp[1].parse::<u64>().unwrap_or(0);
        let s_sig = sp[2];
        let pc_raw = sp[3].trim();
        let w = sp[4].parse::<u32>().unwrap_or(0);
        let h = sp[5].parse::<u32>().unwrap_or(0);
        let blen = sp[6].parse::<usize>().unwrap_or(0);
        let expected_len = (w as usize) * (h as usize) * 3;
        if !valid(pc_raw) || w == 0 || h == 0 || w > 960 || h > 540 || blen != expected_len {
            return;
        }
        let sig_ok = hub
            .lock()
            .ok()
            .map(|g| {
                verify_text(
                    &g.secret_key,
                    &format!("SCREENBIN|{s_ts}|{pc_raw}|{w}|{h}|{blen}"),
                    s_sig,
                )
            })
            .unwrap_or(false);
        if !sig_ok {
            return;
        }
        let mut bgr = vec![0u8; blen];
        if reader.read_exact(&mut bgr).is_err() {
            return;
        }
        if let Ok(mut guard) = hub.lock() {
            guard.live_screens.insert(
                pc_raw.to_ascii_uppercase(),
                ScreenFrame {
                    width: w,
                    height: h,
                    bgr,
                    timestamp: now(),
                },
            );
        }
        let mut stream = reader.into_inner();
        let _ = stream.write_all(b"OK\n");
        let _ = stream.flush();
        return;
    }

    let mut stream = reader.into_inner();

    // Format Unduh File Materi dari Master: GET_FILE|<ts>|<hmac>|<file_id>
    if trimmed.starts_with("GET_FILE|") {
        let fp: Vec<&str> = trimmed.splitn(4, '|').collect();
        if fp.len() != 4 {
            return;
        }
        let f_ts = fp[1].parse::<u64>().unwrap_or(0);
        let f_sig = fp[2];
        let file_id = fp[3].trim();
        let entry = {
            let Ok(guard) = hub.lock() else {
                return;
            };
            if !verify_text(
                &guard.secret_key,
                &format!("GET_FILE|{f_ts}|{file_id}"),
                f_sig,
            ) {
                return;
            }
            guard.shared_files.get(file_id).cloned()
        };
        if let Some((safe_name, fpath)) = entry {
            if let Ok(bytes) = fs::read(&fpath) {
                if bytes.len() <= 100 * 1024 * 1024 {
                    let _ = stream.set_write_timeout(Some(Duration::from_secs(30)));
                    let hdr = format!("FILE|{safe_name}|{}\n", bytes.len());
                    if stream.write_all(hdr.as_bytes()).is_ok() {
                        let _ = stream.write_all(&bytes);
                        let _ = stream.flush();
                    }
                    return;
                }
            }
        }
        let _ = stream.write_all(b"NOT_FOUND\n");
        return;
    }

    // Format Cek Auto-Update OTA dari Agent: CHECK_UPDATE|<ts>|<hmac>|<client_sha256>
    if trimmed.starts_with("CHECK_UPDATE|") {
        let up: Vec<&str> = trimmed.splitn(4, '|').collect();
        if up.len() != 4 {
            return;
        }
        let u_ts = up[1].parse::<u64>().unwrap_or(0);
        let u_sig = up[2];
        let client_sha = up[3].trim();
        let payload = {
            let Ok(guard) = hub.lock() else {
                return;
            };
            if !verify_text(
                &guard.secret_key,
                &format!("CHECK_UPDATE|{u_ts}|{client_sha}"),
                u_sig,
            ) {
                return;
            }
            if let Some(ref bytes) = guard.latest_agent_bytes {
                if !guard.latest_agent_sha256.is_empty()
                    && !guard.latest_agent_sha256.eq_ignore_ascii_case(client_sha)
                {
                    Some((guard.latest_agent_sha256.clone(), bytes.clone()))
                } else {
                    None
                }
            } else {
                None
            }
        };
        if let Some((sha, bytes)) = payload {
            let _ = stream.set_write_timeout(Some(Duration::from_secs(15)));
            let hdr = format!("UPDATE|{sha}|{}\n", bytes.len());
            if stream.write_all(hdr.as_bytes()).is_ok() {
                let _ = stream.write_all(&bytes);
                let _ = stream.flush();
            }
        } else {
            let _ = stream.write_all(b"UP_TO_DATE\n");
        }
        return;
    }

    // Format Cuplikan Layar dari Agent: SCREEN|<ts>|<hmac>|<pc>|<w>|<h>|<hex_bgr>
    if trimmed.starts_with("SCREEN|") {
        let sp: Vec<&str> = trimmed.splitn(7, '|').collect();
        if sp.len() != 7 {
            return;
        }
        let s_ts = sp[1].parse::<u64>().unwrap_or(0);
        let s_sig = sp[2];
        let pc_raw = sp[3].trim();
        let w = sp[4].parse::<u32>().unwrap_or(0);
        let h = sp[5].parse::<u32>().unwrap_or(0);
        let hex = sp[6];
        if !valid(pc_raw) || w == 0 || h == 0 || w > 480 || h > 270 {
            return;
        }
        let expected_len = (w as usize) * (h as usize) * 3;
        if hex.len() != expected_len * 2 {
            return;
        }
        let mut bgr = Vec::with_capacity(expected_len);
        let hb = hex.as_bytes();
        let mut ok_hex = true;
        for chunk in hb.as_chunks::<2>().0 {
            let hi = (chunk[0] as char).to_digit(16);
            let lo = (chunk[1] as char).to_digit(16);
            if let (Some(a), Some(b)) = (hi, lo) {
                bgr.push(((a << 4) | b) as u8);
            } else {
                ok_hex = false;
                break;
            }
        }
        if !ok_hex {
            return;
        }
        if let Ok(mut guard) = hub.lock() {
            if verify_text(
                &guard.secret_key,
                &format!("SCREEN|{s_ts}|{pc_raw}|{w}|{h}"),
                s_sig,
            ) {
                guard.live_screens.insert(
                    pc_raw.to_ascii_uppercase(),
                    ScreenFrame {
                        width: w,
                        height: h,
                        bgr,
                        timestamp: now(),
                    },
                );
                let _ = stream.write_all(b"OK\n");
            }
        }
        return;
    }

    // Format dari Agent: REPORT|<ts>|<hmac>|<24_kolom_tsv>
    let parts: Vec<&str> = trimmed.splitn(4, '|').collect();
    if parts.len() != 4 || parts[0] != "REPORT" {
        return;
    }
    let r_ts = parts[1].parse::<u64>().unwrap_or(0);
    let r_sig = parts[2];
    let tsv = parts[3];

    let first_col = tsv.split('\t').next().unwrap_or("").trim();
    if !valid(first_col) {
        return;
    }
    let pc_key = first_col.to_ascii_uppercase();

    let (secret_key, pending_cmds) = {
        let Ok(mut guard) = hub.lock() else {
            return;
        };
        if !verify_text(&guard.secret_key, &format!("REPORT|{r_ts}|{tsv}"), r_sig) {
            return;
        }
        guard
            .live_reports
            .insert(pc_key.clone(), (tsv.to_string(), peer_ip, now()));

        // Ambil antrean perintah untuk PC ini (buang yang sudah kedaluwarsa > 120 detik)
        let cur = now();
        let cmds = guard.cmd_queues.remove(&pc_key).unwrap_or_default();
        let fresh: Vec<PendingCmd> = cmds
            .into_iter()
            .filter(|c| cur.saturating_sub(c.created_at) <= 120)
            .collect();
        (guard.secret_key.clone(), fresh)
    };

    if pending_cmds.is_empty() {
        let _ = stream.write_all(b"OK\n");
    } else {
        for c in pending_cmds {
            let ts = now();
            let body = format!("CMD|{}|{ts}|{}|{}", c.id, c.action, c.payload);
            let sig = sign_text(&secret_key, &body);
            let wire = format!("CMD|{}|{ts}|{sig}|{}|{}\n", c.id, c.action, c.payload);
            let _ = stream.write_all(wire.as_bytes());
        }
        let _ = stream.write_all(b"END\n");
    }
}

pub fn start_lan_services(hub: Arc<Mutex<LanHub>>) {
    // 1. UDP Auto-Discovery Responder (Port 47821)
    let hub_udp = Arc::clone(&hub);
    thread::spawn(move || {
        let Ok(sock) = UdpSocket::bind(("0.0.0.0", DISCOVERY_PORT)) else {
            return;
        };
        if let Ok(mut g) = hub_udp.lock() {
            g.udp_listening = true;
        }
        let mut buf = [0u8; 512];
        loop {
            let Ok((n, src)) = sock.recv_from(&mut buf) else {
                continue;
            };
            let msg = String::from_utf8_lossy(&buf[..n]);
            let parts: Vec<&str> = msg.trim().split('|').collect();
            if parts.len() == 3 && parts[0] == "LNX_DISCOVER" {
                let ts = parts[1].parse::<u64>().unwrap_or(0);
                let secret = hub_udp
                    .lock()
                    .map(|g| g.secret_key.clone())
                    .unwrap_or_default();
                if !secret.is_empty() && verify_text(&secret, &format!("DISCOVER|{ts}"), parts[2]) {
                    let r_ts = now();
                    let r_sig = sign_text(&secret, &format!("MASTER|{CONTROL_PORT}|{r_ts}"));
                    let reply = format!("LNX_MASTER|{CONTROL_PORT}|{r_ts}|{r_sig}");
                    let _ = sock.send_to(reply.as_bytes(), src);
                }
            }
        }
    });

    // 2. TCP Authenticated Report & Command Server (Port 47822)
    let hub_tcp = Arc::clone(&hub);
    thread::spawn(move || {
        let Ok(listener) = TcpListener::bind(("0.0.0.0", CONTROL_PORT)) else {
            return;
        };
        if let Ok(mut g) = hub_tcp.lock() {
            g.tcp_listening = true;
        }
        for stream in listener.incoming().flatten() {
            let h = Arc::clone(&hub_tcp);
            thread::spawn(move || handle_tcp_client(stream, h));
        }
    });
}

/// Mencari berkas template `InksLab-Agent.exe` di sebelah `InksLab.exe` atau direktori kerja saat ini.
pub fn locate_agent_template() -> Option<PathBuf> {
    if let Ok(exe) = std::env::current_exe() {
        if let Some(dir) = exe.parent() {
            let cand = dir.join("InksLab-Agent.exe");
            if cand.is_file() {
                return Some(cand);
            }
        }
    }
    let cwd_cand = Path::new("InksLab-Agent.exe");
    if cwd_cand.is_file() {
        return Some(cwd_cand.to_path_buf());
    }
    None
}
