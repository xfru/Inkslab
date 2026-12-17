# InksLab Technical Architecture

This document describes the current production architecture of **InksLab v2.0 PRO** (zero-dependency native Rust for Windows 10/11 x64) and its planned modular evolution toward the full **School Enterprise** specification (`update/MASTER_PROMPT.md`).

---

## 1. Current Production Architecture (v2.0 PRO)

InksLab v2.0 PRO compiles into two self-contained native Windows x64 executables with zero external crate dependencies (`std` + Win32 FFI only):

```text
+-------------------------------------------------------------------+
|  InksLab.exe (Master Console — Admin / Teacher PC)                |
|  - Custom Win32 Owner-Drawn UI (Poppins, DPI-aware, double-buf)   |
|  - Admin Auth (4096-round HMAC-SHA256) & 128-bit Lab Secret Key   |
|  - UDP Auto-Discovery Responder (:47821)                          |
|  - TCP Authenticated Telemetry & Command Server (:47822)          |
|  - Local Assignment Submission HTTP/1.1 Portal (:8080 / dynamic)  |
|  - Self-Contained Client Installer Builder (LNXCFG2 footer)       |
|  - Legacy Hybrid SMB .nexa Folder Reader & Power Audit Logger     |
+-------------------------------------------------------------------+
            ^  UDP :47821 (Discovery) / TCP :47822 (HMAC-SHA256)
            |  HTTP :8080 (Student Assignment Upload Portal)
            v
+-------------------------------------------------------------------+
|  InksLab-Agent.exe / InksLab-Client-Setup-<Lab>.exe (Student PC)  |
|  - Silent background process (#![windows_subsystem = "windows"])  |
|  - Self-installer (copies to ProgramData/LocalAppData + Run key)  |
|  - Multi-IP & Multi-NIC Discovery + 127.0.0.1 local fallback      |
|  - 24-Parameter Hardware/OS/Network Telemetry Collector           |
|  - Verified Command Executor: MSG, LOCK, UNLOCK, URL, HOSTS,      |
|    SLEEP, LOGOFF, SHUTDOWN, RESTART, ABORT                        |
+-------------------------------------------------------------------+
```

### Source Modules (`native/`)
- `native/common.rs`: Pure-Rust SHA-256, HMAC-SHA256, password hashing, 128-bit Lab Key generator, SHA-256-CTR stream obfuscation, `ClientBundleConfig` (`LNXCFG2\0` binary footer) serializer/reader, Admin transfer key (`LNXKEY2-...`), Wake-on-LAN magic packet builder, WIB timestamp formatting.
- `native/lan_server.rs`: `AdminConfig` persistence (`%LOCALAPPDATA%\InksLab\admin.cfg`), `LanHub` live report cache & authenticated command queue, UDP `:47821` responder, TCP `:47822` handler.
- `native/file_portal.rs`: Zero-dependency HTTP/1.1 assignment portal (`GET /`, `GET /api/info`, `POST /api/upload`, strict `403 Forbidden` for all other routes), live port rebinding, multi-IPv4 adapter detection (`GetAdaptersInfo`), and Windows Firewall `netsh` rule management.
- `native/agent.rs`: Self-installer with live connection probe, Windows Registry/RawInput/IPHelper hardware telemetry, fullscreen `InksLabLockOverlay` (`LOCK`/`UNLOCK` with emergency hotkey `Ctrl+Shift+Alt+U`), and power/classroom command execution.
- `native/master.rs`: Custom Win32 UI (`InksLabNative`, `InksLabSplash`, `InksLabTable`, `InksLabDropdownPopup`, `InksLabModal`, `InksLabPortalModal`), hybrid LAN + SMB aggregator, ICMP ping, formula-safe CSV exporter, and power audit logger.
- `native/build.rs`: Pure-Rust x86_64 COFF resource compiler embedding 32-bit icons (`48x48`, `16x16`), `VS_VERSION_INFO`, and Common Controls v6 + PerMonitorV2 DPI manifest.

---

## 2. Wire Protocols & Security Model

1. **UDP Discovery (`:47821`)**:
   - Probe: `LNX_DISCOVER|<unix_ts>|<hmac128>`
   - Reply: `LNX_MASTER|<tcp_port>|<unix_ts>|<hmac128>`
   - Replay window: ±120 seconds.
2. **TCP Telemetry & Command Channel (`:47822`)**:
   - Request: `REPORT|<unix_ts>|<hmac128>|<24_tab_separated_fields>\n`
   - Response: `OK\n` or one or more `CMD|<cmd_id>|<unix_ts>|<hmac128>|<ACTION>|<PAYLOAD>\n` terminated by `END\n`.
   - Command deduplication via in-memory `seen_cmd_ids` set on the agent; commands expire after 120 seconds.
3. **Client Bundle Format (`LNXCFG2\0`)**:
   - Appended to `InksLab-Agent.exe`: `[SHA256-CTR payload (N bytes)][u32 LE length N][8-byte magic "LNXCFG2\0"]`.
4. **Assignment Portal Isolation (`:8080`)**:
   - Only `/`, `/api/info`, and `/api/upload` are served. Student files are written to `<storage_dir>/<sanitized_class>/<timestamp>_<sanitized_student>_<sanitized_filename>` and never exposed over HTTP.

---

## 3. Enterprise Evolution Path (Target Workspace)

Per `update/MASTER_PROMPT.md`, future major versions may gradually extract modules into a multi-crate Cargo workspace while preserving backward compatibility:
- `apps/{master, server, agent, session, updater}` — separating Windows Service (`agent`) from desktop session UI (`session`) and introducing a dedicated `server` daemon with SQLite WAL.
- `crates/{common, protocol, database, authentication, authorization, diagnostics, classroom, software-center, scheduler, audit}`.
- `extensions/{edge, chrome}` — Manifest V3 browser extensions for classroom web-activity analytics.
- `installer/` — WiX MSI packages for Group Policy (GPO) deployment.
