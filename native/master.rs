#![windows_subsystem = "windows"]
mod common;
mod file_portal;
mod lan_server;

use common::*;
use file_portal::*;
use lan_server::*;
use std::{
    cell::RefCell,
    collections::HashMap,
    fs,
    io::Write,
    net::{IpAddr, SocketAddr, TcpStream, UdpSocket},
    path::PathBuf,
    sync::{Arc, Mutex},
    time::{Duration, Instant},
};

type H = isize;

// ============================================================================
// STYLE GUIDE DESIGN TOKENS (BGR COLORREF: 0x00BB_GGRR)
// InksLab by Inkscod — Monochrome Black & White + Vivid Green/Yellow/Red Alerts
// ============================================================================
const COL_PRIMARY: u32 = 0x0013_1111; // #111113 (Obsidian Black)
const COL_PRIMARY_HOVER: u32 = 0x002A_2727; // #27272A
const COL_SECONDARY: u32 = 0x0027_2727; // #272727
const COL_SECONDARY_DARK: u32 = 0x0018_1818; // #181818
const COL_CHARCOAL: u32 = 0x000B_0909; // #09090B
const COL_SLATE: u32 = 0x005B_5252; // #52525B
const COL_MUTED: u32 = 0x007A_7171; // #71717A
const COL_LIGHT_BLUE: u32 = 0x00E7_E4E4; // #E4E4E7
const COL_SOFT_TINT: u32 = 0x00F2_F0F0; // #F0F0F2
const COL_PAGE_BG: u32 = 0x00F5_F4F4; // #F4F4F5
const COL_WHITE: u32 = 0x00FF_FFFF; // #FFFFFF
const COL_CARD_BORDER: u32 = 0x00E7_E4E4; // #E4E4E7

const COL_ONLINE_BG: u32 = 0x00E7_FCDC; // #DCFCE7 (Green soft)
const COL_ONLINE_FG: u32 = 0x004A_A316; // #16A34A (Green vivid)
const COL_WARN_FG: u32 = 0x0006_77D9; // #D97706 (Yellow/Amber vivid)
const COL_CRIT_BG: u32 = 0x00E2_E2FE; // #FEE2E2 (Red soft)
const COL_CRIT_FG: u32 = 0x0026_26DC; // #DC2626 (Red vivid)

#[derive(Copy, Clone)]
struct ThemeColors {
    dark: bool,
    bg: u32,
    surface: u32,
    surface_alt: u32,
    text: u32,
    muted: u32,
    line: u32,
    shadow: u32,
    blue: u32,
    blue_hover: u32,
    brand_accent: u32,
    pale: u32,
    green: u32,
    green_bg: u32,
    orange: u32,
    orange_bg: u32,
    red: u32,
    red_bg: u32,
    gray_bg: u32,
}

fn theme_colors(dark: bool) -> ThemeColors {
    if dark {
        ThemeColors {
            dark: true,
            bg: 0x000B_0909,           // #09090B
            surface: 0x0017_1414,      // #141417
            surface_alt: 0x0022_1E1E,  // #1E1E22
            text: 0x00FA_FAFA,         // #FAFAFA
            muted: 0x00AA_A1A1,        // #A1A1AA
            line: 0x002A_2727,         // #27272A
            shadow: 0x0000_0000,       // #000000
            blue: 0x003F_3F3F,         // #3F3F3F (Monochrome primary btn)
            blue_hover: 0x0052_5252,   // #525252
            brand_accent: 0x00FF_FFFF, // #FFFFFF
            pale: 0x0027_2727,         // #272727
            green: 0x005E_C522,        // #22C55E (Green vivid)
            green_bg: 0x0022_3314,     // #143322
            orange: 0x0015_CCFA,       // #FACC15 (Yellow vivid)
            orange_bg: 0x000D_2E3B,    // #3B2E0D
            red: 0x0044_44EF,          // #EF4444 (Red vivid)
            red_bg: 0x0018_153F,       // #3F1518
            gray_bg: 0x002A_2727,      // #27272A
        }
    } else {
        ThemeColors {
            dark: false,
            bg: 0x00F5_F4F4,           // #F4F4F5
            surface: 0x00FF_FFFF,      // #FFFFFF
            surface_alt: 0x00FA_FAFA,  // #FAFAFA
            text: 0x000B_0909,         // #09090B
            muted: 0x005B_5252,        // #52525B
            line: 0x00E7_E4E4,         // #E4E4E7
            shadow: 0x00E7_E4E4,       // #E4E4E7
            blue: 0x0013_1111,         // #111113 (Obsidian Black)
            blue_hover: 0x002A_2727,   // #27272A
            brand_accent: 0x001B_1818, // #18181B
            pale: 0x00F2_F0F0,         // #F0F0F2
            green: 0x004A_A316,        // #16A34A (Green vivid)
            green_bg: 0x00E7_FCDC,     // #DCFCE7
            orange: 0x0006_77D9,       // #D97706 (Yellow/Amber vivid)
            orange_bg: 0x00C7_F3FE,    // #FEF3C7
            red: 0x0026_26DC,          // #DC2626 (Red vivid)
            red_bg: 0x00E2_E2FE,       // #FEE2E2
            gray_bg: 0x00F5_F4F4,      // #F4F4F5
        }
    }
}

fn lerp_u8(a: u8, b: u8, t: f32) -> u8 {
    (a as f32 + (b as f32 - a as f32) * t)
        .round()
        .clamp(0.0, 255.0) as u8
}

fn lerp_color(a: u32, b: u32, t: f32) -> u32 {
    let tc = t.clamp(0.0, 1.0);
    if tc <= 0.001 {
        return a;
    }
    if tc >= 0.999 {
        return b;
    }
    let r = lerp_u8((a & 0xFF) as u8, (b & 0xFF) as u8, tc) as u32;
    let g = lerp_u8(((a >> 8) & 0xFF) as u8, ((b >> 8) & 0xFF) as u8, tc) as u32;
    let bl = lerp_u8(((a >> 16) & 0xFF) as u8, ((b >> 16) & 0xFF) as u8, tc) as u32;
    (bl << 16) | (g << 8) | r
}

fn theme_colors_blend(t: f32) -> ThemeColors {
    let tc = t.clamp(0.0, 1.0);
    let l = theme_colors(false);
    let d = theme_colors(true);
    if tc <= 0.001 {
        return l;
    }
    if tc >= 0.999 {
        return d;
    }
    ThemeColors {
        dark: tc >= 0.5,
        bg: lerp_color(l.bg, d.bg, tc),
        surface: lerp_color(l.surface, d.surface, tc),
        surface_alt: lerp_color(l.surface_alt, d.surface_alt, tc),
        text: lerp_color(l.text, d.text, tc),
        muted: lerp_color(l.muted, d.muted, tc),
        line: lerp_color(l.line, d.line, tc),
        shadow: lerp_color(l.shadow, d.shadow, tc),
        blue: lerp_color(l.blue, d.blue, tc),
        blue_hover: lerp_color(l.blue_hover, d.blue_hover, tc),
        brand_accent: lerp_color(l.brand_accent, d.brand_accent, tc),
        pale: lerp_color(l.pale, d.pale, tc),
        green: lerp_color(l.green, d.green, tc),
        green_bg: lerp_color(l.green_bg, d.green_bg, tc),
        orange: lerp_color(l.orange, d.orange, tc),
        orange_bg: lerp_color(l.orange_bg, d.orange_bg, tc),
        red: lerp_color(l.red, d.red, tc),
        red_bg: lerp_color(l.red_bg, d.red_bg, tc),
        gray_bg: lerp_color(l.gray_bg, d.gray_bg, tc),
    }
}

fn current_theme() -> ThemeColors {
    STATE.with(|st| theme_colors_blend(st.borrow().theme_anim))
}

fn trigger_anim(w: H) {
    if w != 0 {
        unsafe {
            SetTimer(w, 3, 16, 0);
        }
    }
}

#[repr(C)]
struct Class {
    style: u32,
    proc: unsafe extern "system" fn(H, u32, usize, H) -> H,
    extra: i32,
    window: i32,
    instance: H,
    icon: H,
    cursor: H,
    brush: H,
    menu: usize,
    name: *const u16,
}

#[repr(C)]
#[derive(Copy, Clone, Default)]
struct Rect {
    left: i32,
    top: i32,
    right: i32,
    bottom: i32,
}

#[repr(C)]
#[derive(Copy, Clone)]
struct Point {
    x: i32,
    y: i32,
}

#[repr(C)]
struct PaintStruct {
    hdc: H,
    erase: i32,
    rc_paint: Rect,
    restore: i32,
    inc_update: i32,
    rgb_reserved: [u8; 32],
}

#[repr(C)]
struct MinMaxInfo {
    reserved_x: i32,
    reserved_y: i32,
    max_size_x: i32,
    max_size_y: i32,
    max_pos_x: i32,
    max_pos_y: i32,
    min_track_x: i32,
    min_track_y: i32,
    max_track_x: i32,
    max_track_y: i32,
}

#[repr(C)]
struct DrawItemStruct {
    ctl_type: u32,
    ctl_id: u32,
    item_id: u32,
    item_action: u32,
    item_state: u32,
    hwnd_item: H,
    hdc: H,
    rc_item: Rect,
    item_data: usize,
}

#[repr(C)]
struct BrowseInfoW {
    hwnd_owner: H,
    pidl_root: usize,
    display_name: *mut u16,
    title: *const u16,
    flags: u32,
    fn_cb: usize,
    lparam: isize,
    image: i32,
}

#[repr(C)]
struct Luid {
    low_part: u32,
    high_part: i32,
}

#[repr(C)]
struct TokenPrivileges {
    privilege_count: u32,
    luid: Luid,
    attributes: u32,
}

#[repr(C)]
struct IpOptionInformation {
    ttl: u8,
    tos: u8,
    flags: u8,
    options_size: u8,
    options_data: usize,
}

#[repr(C)]
struct IcmpEchoReply64 {
    address: u32,
    status: u32,
    round_trip_time: u32,
    data_size: u16,
    reserved: u16,
    data: usize,
    options: IpOptionInformation,
}

#[link(name = "user32")]
extern "system" {
    fn RegisterClassW(c: &Class) -> u16;
    fn CreateWindowExW(
        ex: u32,
        c: *const u16,
        s: *const u16,
        style: u32,
        x: i32,
        y: i32,
        w: i32,
        h: i32,
        parent: H,
        id: H,
        instance: H,
        param: usize,
    ) -> H;
    fn DestroyWindow(w: H) -> i32;
    fn ShowWindow(w: H, cmd_show: i32) -> i32;
    fn UpdateWindow(w: H) -> i32;
    fn SetForegroundWindow(w: H) -> i32;
    fn SetWindowRgn(w: H, hrgn: H, redraw: i32) -> i32;
    fn GetSystemMetrics(index: i32) -> i32;
    fn GetWindowRect(w: H, rect: *mut Rect) -> i32;
    fn IsWindow(w: H) -> i32;
    fn IsWindowVisible(w: H) -> i32;
    fn IsIconic(w: H) -> i32;
    fn EnumWindows(cb: unsafe extern "system" fn(H, H) -> i32, lparam: H) -> i32;
    fn PrintWindow(w: H, hdc: H, flags: u32) -> i32;
    fn GetWindowLongW(w: H, index: i32) -> i32;
    fn SetWindowLongW(w: H, index: i32, new_long: i32) -> i32;
    fn SetWindowPos(w: H, after: H, x: i32, y: i32, cx: i32, cy: i32, flags: u32) -> i32;
    fn BeginPaint(w: H, ps: *mut PaintStruct) -> H;
    fn EndPaint(w: H, ps: *const PaintStruct) -> i32;
    fn FillRect(hdc: H, rc: *const Rect, brush: H) -> i32;
    fn DrawTextW(hdc: H, text: *const u16, count: i32, rc: *mut Rect, format: u32) -> i32;
    fn SetCursor(cursor: H) -> H;
    fn GetCursorPos(pt: *mut Point) -> i32;
    fn WindowFromPoint(pt: Point) -> H;
    fn GetFocus() -> H;
    fn SetFocus(w: H) -> H;
    fn GetKeyState(vkey: i32) -> i16;
    fn GetMessageW(msg: *mut u64, w: H, a: u32, b: u32) -> i32;
    fn PeekMessageW(msg: *mut u64, w: H, a: u32, b: u32, remove: u32) -> i32;
    fn DispatchMessageW(msg: *const u64) -> H;
    fn TranslateMessage(msg: *const u64) -> i32;
    fn IsDialogMessageW(dlg: H, msg: *mut u64) -> i32;
    fn DefWindowProcW(w: H, m: u32, a: usize, b: H) -> H;
    fn SendMessageW(w: H, m: u32, a: usize, b: H) -> H;
    fn PostMessageW(w: H, m: u32, a: usize, b: H) -> i32;
    fn SetWindowTextW(w: H, s: *const u16) -> i32;
    fn GetWindowTextW(w: H, s: *mut u16, n: i32) -> i32;
    fn MessageBoxW(w: H, msg: *const u16, title: *const u16, style: u32) -> i32;
    fn GetDlgItem(w: H, id: i32) -> H;
    fn GetDlgCtrlID(w: H) -> i32;
    fn EnableWindow(w: H, enable: i32) -> i32;
    fn MoveWindow(w: H, x: i32, y: i32, width: i32, height: i32, repaint: i32) -> i32;
    fn GetClientRect(w: H, rect: *mut Rect) -> i32;
    fn InvalidateRect(w: H, rect: usize, erase: i32) -> i32;
    fn RedrawWindow(w: H, rect: usize, rgn: H, flags: u32) -> i32;
    fn SetTimer(w: H, id: usize, ms: u32, proc: usize) -> usize;
    fn KillTimer(w: H, id: usize) -> i32;
    fn PostQuitMessage(code: i32);
    fn LoadCursorW(module: H, id: usize) -> H;
    fn LoadIconW(module: H, id: usize) -> H;
    fn SetProcessDPIAware() -> i32;
    fn GetDC(w: H) -> H;
    fn ReleaseDC(w: H, dc: H) -> i32;
    fn OpenClipboard(w: H) -> i32;
    fn EmptyClipboard() -> i32;
    fn SetClipboardData(format: u32, mem: H) -> H;
    fn CloseClipboard() -> i32;
    fn CreatePopupMenu() -> H;
    fn AppendMenuW(menu: H, flags: u32, id: usize, item: *const u16) -> i32;
    fn TrackPopupMenu(
        menu: H,
        flags: u32,
        x: i32,
        y: i32,
        reserved: i32,
        hwnd: H,
        rect: usize,
    ) -> i32;
    fn DestroyMenu(menu: H) -> i32;
}

#[link(name = "kernel32")]
extern "system" {
    fn GetModuleHandleW(s: usize) -> H;
    fn GetCurrentProcess() -> H;
    fn CloseHandle(h: H) -> i32;
    fn MulDiv(number: i32, numerator: i32, denominator: i32) -> i32;
    fn GetTickCount64() -> u64;
    fn Sleep(ms: u32);
    fn GlobalAlloc(flags: u32, bytes: usize) -> H;
    fn GlobalLock(mem: H) -> *mut u8;
    fn GlobalUnlock(mem: H) -> i32;
}

#[repr(C)]
struct BitmapInfoHeader {
    bi_size: u32,
    bi_width: i32,
    bi_height: i32,
    bi_planes: u16,
    bi_bit_count: u16,
    bi_compression: u32,
    bi_size_image: u32,
    bi_x_pels_per_meter: i32,
    bi_y_pels_per_meter: i32,
    bi_clr_used: u32,
    bi_clr_important: u32,
}

#[repr(C)]
struct OpenFileNameW {
    l_struct_size: u32,
    hwnd_owner: H,
    h_instance: H,
    lpstr_filter: *const u16,
    lpstr_custom_filter: *mut u16,
    n_max_cust_filter: u32,
    n_filter_index: u32,
    lpstr_file: *mut u16,
    n_max_file: u32,
    lpstr_file_title: *mut u16,
    n_max_file_title: u32,
    lpstr_initial_dir: *const u16,
    lpstr_title: *const u16,
    flags: u32,
    n_file_offset: u16,
    n_file_extension: u16,
    lpstr_def_ext: *const u16,
    l_cust_data: isize,
    lpfn_hook: usize,
    lp_template_name: *const u16,
    pv_reserved: usize,
    dw_reserved: u32,
    flags_ex: u32,
}

#[link(name = "comdlg32")]
extern "system" {
    fn GetOpenFileNameW(ofn: *mut OpenFileNameW) -> i32;
}

#[link(name = "gdi32")]
extern "system" {
    fn CreateSolidBrush(rgb: u32) -> H;
    fn CreatePen(style: i32, width: i32, color: u32) -> H;
    fn CreateRoundRectRgn(x1: i32, y1: i32, x2: i32, y2: i32, w: i32, h: i32) -> H;
    fn SelectObject(hdc: H, obj: H) -> H;
    fn DeleteObject(obj: H) -> i32;
    fn CreateCompatibleDC(hdc: H) -> H;
    fn DeleteDC(hdc: H) -> i32;
    fn CreateCompatibleBitmap(hdc: H, cx: i32, cy: i32) -> H;
    fn SetStretchBltMode(hdc: H, mode: i32) -> i32;
    fn StretchDIBits(
        hdc: H,
        xd: i32,
        yd: i32,
        wd: i32,
        hd: i32,
        xs: i32,
        ys: i32,
        ws: i32,
        hs: i32,
        bits: *const u8,
        bmi: *const BitmapInfoHeader,
        usage: u32,
        rop: u32,
    ) -> i32;
    fn GetPixel(hdc: H, x: i32, y: i32) -> u32;
    fn StretchBlt(
        hdc_dest: H,
        xd: i32,
        yd: i32,
        wd: i32,
        hd: i32,
        hdc_src: H,
        xs: i32,
        ys: i32,
        ws: i32,
        hs: i32,
        rop: u32,
    ) -> i32;
    fn GetDIBits(
        hdc: H,
        hbm: H,
        start: u32,
        lines: u32,
        bits: *mut u8,
        bmi: *mut BitmapInfoHeader,
        usage: u32,
    ) -> i32;
    fn BitBlt(
        hdc_dest: H,
        x: i32,
        y: i32,
        cx: i32,
        cy: i32,
        hdc_src: H,
        x1: i32,
        y1: i32,
        rop: u32,
    ) -> i32;
    fn RoundRect(
        hdc: H,
        left: i32,
        top: i32,
        right: i32,
        bottom: i32,
        width: i32,
        height: i32,
    ) -> i32;
    fn Ellipse(hdc: H, left: i32, top: i32, right: i32, bottom: i32) -> i32;
    fn Pie(
        hdc: H,
        left: i32,
        top: i32,
        right: i32,
        bottom: i32,
        xr1: i32,
        yr1: i32,
        xr2: i32,
        yr2: i32,
    ) -> i32;
    fn Polygon(hdc: H, pts: *const Point, count: i32) -> i32;
    fn MoveToEx(hdc: H, x: i32, y: i32, pt: usize) -> i32;
    fn LineTo(hdc: H, x: i32, y: i32) -> i32;
    fn CreateFontW(
        height: i32,
        width: i32,
        escapement: i32,
        orientation: i32,
        weight: i32,
        italic: u32,
        underline: u32,
        strikeout: u32,
        charset: u32,
        out_precision: u32,
        clip_precision: u32,
        quality: u32,
        pitch_and_family: u32,
        face: *const u16,
    ) -> H;
    fn GetTextFaceW(hdc: H, count: i32, name: *mut u16) -> i32;
    fn SetBkMode(hdc: H, mode: i32) -> i32;
    fn SetBkColor(hdc: H, color: u32) -> u32;
    fn SetTextColor(hdc: H, color: u32) -> u32;
    fn GetDeviceCaps(hdc: H, index: i32) -> i32;
    fn GetStockObject(id: i32) -> H;
}

#[link(name = "shell32")]
extern "system" {
    fn SHBrowseForFolderW(bi: *mut BrowseInfoW) -> usize;
    fn SHGetPathFromIDListW(pidl: usize, path: *mut u16) -> i32;
    fn ShellExecuteW(
        hwnd: H,
        op: *const u16,
        file: *const u16,
        params: usize,
        dir: usize,
        show: i32,
    ) -> H;
}

#[link(name = "ole32")]
extern "system" {
    fn CoInitializeEx(reserved: usize, coinit: u32) -> i32;
    fn CoTaskMemFree(pv: usize);
}

#[link(name = "advapi32")]
extern "system" {
    fn OpenProcessToken(p: H, access: u32, t: *mut H) -> i32;
    fn LookupPrivilegeValueW(system: usize, name: *const u16, luid: *mut Luid) -> i32;
    fn AdjustTokenPrivileges(
        t: H,
        disable: i32,
        privs: *const TokenPrivileges,
        len: u32,
        old: usize,
        ret: usize,
    ) -> i32;
    fn InitiateSystemShutdownExW(
        name: *mut u16,
        msg: *mut u16,
        timeout: u32,
        force: i32,
        reboot: i32,
        reason: u32,
    ) -> i32;
    fn AbortSystemShutdownW(name: *mut u16) -> i32;
}

#[link(name = "iphlpapi")]
extern "system" {
    fn IcmpCreateFile() -> H;
    fn IcmpCloseHandle(handle: H) -> i32;
    fn IcmpSendEcho(
        handle: H,
        dest_ip: u32,
        req_data: *const u8,
        req_size: u16,
        req_opts: usize,
        reply_buf: *mut u8,
        reply_size: u32,
        timeout: u32,
    ) -> u32;
}

// ============================================================================
// CONTROL IDs (100% KUSTOM, SEMUA >= 101)
// ============================================================================
const ID_FOLDER_EDIT: i32 = 101;
const ID_SEARCH_EDIT: i32 = 102;
const ID_TABLE_CANVAS: i32 = 103;
const ID_LAB_DROP_BTN: i32 = 104;

const ID_BROWSE_BTN: i32 = 109;
const ID_REFRESH_BTN: i32 = 110;
const ID_WAKE_BTN: i32 = 111;
const ID_RESTART_BTN: i32 = 112;
const ID_SHUTDOWN_BTN: i32 = 113;
const ID_ABORT_BTN: i32 = 114;
const ID_WAKE_ALL_BTN: i32 = 115;
const ID_SHUT_ALL_BTN: i32 = 116;
const ID_EXPORT_BTN: i32 = 117;
const ID_OPENLOG_BTN: i32 = 118;
const ID_INSTALLER_BTN: i32 = 119;
const ID_AUTOSYNC_BTN: i32 = 120;
const ID_PORTAL_BTN: i32 = 128;

// Inspector & Lab Control Quick Tools
const ID_PING_BTN: i32 = 121;
const ID_COPY_IP_BTN: i32 = 122;
const ID_COPY_SPEC_BTN: i32 = 123;
const ID_CLEAN_STALE_BTN: i32 = 124;
const ID_MSG_BTN: i32 = 125;
const ID_LOCK_BTN: i32 = 126;
const ID_URL_BTN: i32 = 127;
const ID_UNLOCK_BTN: i32 = 129;
const ID_CLASS_MODE_BTN: i32 = 134;

// Segmented Filter Pill Buttons
const ID_TAB_ALL: i32 = 130;
const ID_TAB_ONLINE: i32 = 131;
const ID_TAB_OFFLINE: i32 = 132;
const ID_TAB_ISSUE: i32 = 133;

// Context Menu Extras
const ID_CTX_RDP: i32 = 140;
const ID_CTX_EXPLORER: i32 = 141;
const ID_CTX_COPY_MAC: i32 = 142;
const ID_CTX_SLEEP: i32 = 143;
const ID_CTX_LOGOFF: i32 = 144;

// Topbar Navigation & Page Quick Controls
const ID_NAV_DASH: i32 = 150;
const ID_NAV_DEVICES: i32 = 151;
const ID_NAV_CONTROL: i32 = 152;
const ID_NAV_PORTAL: i32 = 153;
const ID_NAV_SYSTEM: i32 = 154;
const ID_THEME_BTN: i32 = 155;
const ID_DASH_ALL_PC_BTN: i32 = 156;
const ID_PORTAL_BROWSER_BTN: i32 = 157;
const ID_PORTAL_COPY_BTN: i32 = 158;
const ID_PORTAL_PUSH_BTN: i32 = 159;
const ID_PORTAL_FOLDER_BTN: i32 = 160;
const ID_SYS_FIREWALL_BTN: i32 = 161;
const ID_SYS_COPYKEY_BTN: i32 = 162;
const ID_SYS_SLEEP_BTN: i32 = 163;
const ID_SYS_LOGOFF_BTN: i32 = 164;

// Reference Topbar 6-Category Nav, Tools & Quick Actions
const ID_CAT_LAB: i32 = 165;
const ID_CAT_KELOLA: i32 = 166;
const ID_CAT_DIAG: i32 = 167;
const ID_CAT_AKTIV: i32 = 168;
const ID_CAT_SISTEM: i32 = 169;
const ID_TOP_SEARCH_BTN: i32 = 170;
const ID_TOP_BELL_BTN: i32 = 171;
const ID_TOP_AVATAR_BTN: i32 = 172;
const ID_QUICK_ACT_BTN: i32 = 173;
const ID_DASH_ALERT_ALL_BTN: i32 = 174;
const ID_DASH_HEALTH_BTN: i32 = 175;
const ID_MONITOR_GRID: i32 = 176;
const ID_NAV_MONITOR: i32 = 177;
const ID_MON_SNAP_ALL_BTN: i32 = 178;
const ID_REMOTE_BTN: i32 = 179;
const ID_SYS_OTA_BTN: i32 = 180;
const ID_DASH_PERIOD_BTN: i32 = 181;
const ID_SEND_FILE_BTN: i32 = 182;
const ID_DASH_SC_FILE: i32 = 183;
const ID_DASH_SC_INSTALL: i32 = 184;
const ID_DASH_SC_MON: i32 = 185;
const ID_DASH_SC_LOCK: i32 = 186;
const ID_DASH_SC_UNLOCK: i32 = 187;
const ID_DASH_SC_MSG: i32 = 188;
const ID_DASH_SC_PORTAL: i32 = 189;
const ID_NAV_HISTORY: i32 = 190;
const ID_HIST_FLAG_BTN: i32 = 191;
const ID_HIST_EXPORT_BTN: i32 = 192;
const ID_HIST_CLEAR_BTN: i32 = 193;
const ID_HIST_CANVAS: i32 = 194;
const ID_DASH_SC_HIST: i32 = 195;
const ID_MENU_APP_CTRL: i32 = 196;
const ID_MENU_SCHEDULE: i32 = 197;
const ID_MENU_HW_HIST: i32 = 198;
const ID_NAV_HIST_WEB: i32 = 199;
const ID_NAV_HIST_APP: i32 = 200;
const ID_MENU_AUDIT: i32 = 201;
const ID_MENU_USERS: i32 = 202;
const ID_MENU_ABOUT: i32 = 203;
const ID_LAYOUT_TOGGLE_BTN: i32 = 204;
const ID_FULLSCREEN_BTN: i32 = 205;
const ID_MENU_MOBILE_PWA: i32 = 206;
const ID_SIDEBAR_CANVAS: i32 = 207;
const ID_MENU_GUIDE: i32 = 208;
const ID_BROADCAST_BTN: i32 = 209;
const ID_WEB_BLOCK_BTN: i32 = 210;
const ID_MON_MAP_BTN: i32 = 211;
const ID_LAB_VIEW_GRID: i32 = 212;
const ID_LAB_VIEW_TABLE: i32 = 213;
const ID_LAB_VIEW_MAP: i32 = 214;
const ID_LAB_LOCK_ALL: i32 = 215;
const ID_LAB_UNLOCK_ALL: i32 = 216;
const ID_PORTAL_SUB_TUGAS: i32 = 217;
const ID_PORTAL_SUB_MATERI: i32 = 218;
const ID_INL_PORTAL_DOM: i32 = 219;
const ID_INL_PORTAL_CLS: i32 = 220;
const ID_INL_PORTAL_DIR: i32 = 221;
const ID_INL_PORTAL_SAVE: i32 = 222;
const ID_SET_SUB_INSTALL: i32 = 223;
const ID_SET_SUB_BLOCK: i32 = 224;
const ID_SET_SUB_SCHED: i32 = 225;
const ID_SET_SUB_SYS: i32 = 226;
const ID_SET_COPY_INSTALL: i32 = 227;
const ID_INL_BLOCK_EDIT: i32 = 228;
const ID_INL_BLOCK_ON: i32 = 229;
const ID_INL_BLOCK_OFF: i32 = 230;
const ID_LAB_BACK_ALL: i32 = 231;
const ID_SET_MANAGE_LABS: i32 = 232;
const ID_RENAME_LAB_BTN: i32 = 233;
const ID_BCAST_SRC_BASE: i32 = 900;

// Remote Screen Viewer Modal Control IDs
const ID_RM_RDP: i32 = 480;
const ID_RM_SNAP: i32 = 481;
const ID_RM_MSG: i32 = 482;
const ID_RM_LOCK: i32 = 483;
const ID_RM_UNLOCK: i32 = 484;
const ID_RM_RESTART: i32 = 485;
const ID_RM_SHUT: i32 = 486;
const ID_RM_CLOSE: i32 = 487;
const ID_RM_DIRECT: i32 = 488;
const ID_RM_SAVE_SHOT: i32 = 489;

// Modal Control IDs
const ID_HIST_LAB_BTN: i32 = 241;
const ID_DASH_TOP_BTN: i32 = 242;
const ID_SET_COPY_PS: i32 = 243;
const ID_BLK_PRESET_SOC: i32 = 244;
const ID_BLK_PRESET_GAME: i32 = 245;
const ID_BLK_PRESET_AI: i32 = 246;
const ID_SET_CHANGE_PW: i32 = 247;
const ID_MODAL_ED1: i32 = 301;
const ID_MODAL_ED2: i32 = 302;
const ID_MODAL_ED3: i32 = 303;
const ID_MODAL_OK: i32 = 310;
const ID_MODAL_ALT: i32 = 311;
const ID_MODAL_CANCEL: i32 = 312;

// Portal Settings Dedicated Modal Control IDs
const ID_PM_ED_TITLE: i32 = 401;
const ID_PM_ED_DOMAIN: i32 = 402;
const ID_PM_ED_PORT: i32 = 403;
const ID_PM_ED_CLASSES: i32 = 404;
const ID_PM_ED_DIR: i32 = 405;
const ID_PM_ED_EXTS: i32 = 406;

const ID_PM_BTN_BROWSER: i32 = 410;
const ID_PM_BTN_COPY: i32 = 411;
const ID_PM_BTN_PUSH_ALL: i32 = 412;
const ID_PM_BTN_RESET: i32 = 413;
const ID_PM_BTN_BROWSE: i32 = 414;
const ID_PM_BTN_FIREWALL: i32 = 419;

const ID_PM_SZ_10: i32 = 415;
const ID_PM_SZ_25: i32 = 416;
const ID_PM_SZ_50: i32 = 417;
const ID_PM_SZ_100: i32 = 418;

const ID_PM_EXT_ALL: i32 = 420;
const ID_PM_EXT_DOC: i32 = 421;
const ID_PM_EXT_ZIP: i32 = 422;
const ID_PM_EXT_IMG: i32 = 423;

const ID_PM_TOG_ACCEPT: i32 = 425;
const ID_PM_TOG_LIST: i32 = 426;
const ID_PM_TOG_RESUBMIT: i32 = 427;

const ID_PM_BTN_FOLDER: i32 = 430;
const ID_PM_BTN_CLOSE: i32 = 431;
const ID_PM_BTN_SAVE: i32 = 432;

// Class Mode & Session Timer Modal Control IDs
const ID_CM_MODE_NORMAL: i32 = 450;
const ID_CM_MODE_PRESENT: i32 = 451;
const ID_CM_MODE_LAB: i32 = 452;
const ID_CM_MODE_EXAM: i32 = 453;

const ID_CM_TIM_0: i32 = 455;
const ID_CM_TIM_15: i32 = 456;
const ID_CM_TIM_30: i32 = 457;
const ID_CM_TIM_45: i32 = 458;
const ID_CM_TIM_60: i32 = 459;

const ID_CM_BTN_RESET: i32 = 462;
const ID_CM_BTN_CLOSE: i32 = 463;
const ID_CM_BTN_APPLY: i32 = 464;

// Win32 Messages & Constants
const WM_DESTROY: u32 = 0x0002;
const WM_SIZE: u32 = 0x0005;
const WM_ACTIVATE: u32 = 0x0006;
const WM_PAINT: u32 = 0x000F;
const WM_ERASEBKGND: u32 = 0x0014;
const WM_SETCURSOR: u32 = 0x0020;
const WM_GETMINMAXINFO: u32 = 0x0024;
const WM_DRAWITEM: u32 = 0x002B;
const WM_SETFONT: u32 = 0x0030;
const WM_KEYDOWN: u32 = 0x0100;
const WM_COMMAND: u32 = 0x0111;
const WM_TIMER: u32 = 0x0113;
const WM_CTLCOLOREDIT: u32 = 0x0133;
const WM_CTLCOLORSTATIC: u32 = 0x0138;
const WM_MOUSEMOVE: u32 = 0x0200;
const WM_LBUTTONDOWN: u32 = 0x0201;
const WM_LBUTTONUP: u32 = 0x0202;
const WM_RBUTTONDOWN: u32 = 0x0204;
const WM_LBUTTONDBLCLK: u32 = 0x0203;
const WM_RBUTTONUP: u32 = 0x0205;
const WM_MOUSEWHEEL: u32 = 0x020A;

const WS_POPUP: u32 = 0x8000_0000;
const WS_OVERLAPPEDWINDOW: u32 = 0x00CF_0000;
const WS_CLIPCHILDREN: u32 = 0x0200_0000;
const WS_VISIBLE: u32 = 0x1000_0000;
const WS_CHILD: u32 = 0x4000_0000;
const WS_TABSTOP: u32 = 0x0001_0000;

const WS_EX_TOPMOST: u32 = 0x0000_0008;
const WS_EX_TOOLWINDOW: u32 = 0x0000_0080;

const CS_DBLCLKS: u32 = 0x0008;
const CS_DROPSHADOW: u32 = 0x0002_0000;
const SRCCOPY: u32 = 0x00CC_0020;

const ES_AUTOHSCROLL: u32 = 0x0080;
const ES_PASSWORD: u32 = 0x0020;
const EN_CHANGE: usize = 0x0300;
const EM_SETCUEBANNER: u32 = 0x1501;

const BS_OWNERDRAW: u32 = 0x000B;
const ODS_SELECTED: u32 = 0x0001;
const ODS_DISABLED: u32 = 0x0004;

const DT_LEFT: u32 = 0x0000;
const DT_WORDBREAK: u32 = 0x0010;
const DT_CENTER: u32 = 0x0001;
const DT_RIGHT: u32 = 0x0002;
const DT_VCENTER: u32 = 0x0004;
const DT_SINGLELINE: u32 = 0x0820; // + DT_NOPREFIX
const DT_END_ELLIPSIS: u32 = 0x8000;

#[derive(Clone, Default)]
struct PcRecord {
    pc: String,
    lab: String,
    stamp: u64,
    ip: String,
    mac: String,
    ram_total_gb: f64,
    ram_total_str: String,
    disk_free_pct: u32,
    disk_free_pct_ok: bool,
    disk_free_gb: String,
    disk_total_gb: String,
    kb: String,
    mouse: String,
    cpu: String,
    bios: String,
    build: String,
    uptime_min: u64,
    user: String,
    cpu_load: u32,
    ram_load: u32,
    has_live_load: bool,
    gpu: String,
    os_name: String,
    board: String,
    net_desc: String,
    gateway: String,
    resolution: String,
    is_online: bool,
    has_issue: bool,
    issue_summary: String,
    source_tag: String, // "LAN" atau "SMB"
    file_path: Option<PathBuf>,
}

#[derive(Copy, Clone, Default)]
#[allow(dead_code)]
struct LayoutMetrics {
    topbar: Rect,
    page_hdr: Rect,
    kpi_cards: [Rect; 4],
    dash_chart_card: Rect,
    dash_top_card: Rect,
    dash_health_card: Rect,
    dash_left_card: Rect,
    dash_alert_card: Rect,
    toolbar_card: Rect,
    folder_pill: Rect,
    search_pill: Rect,
    segment_pill: Rect,
    table_card: Rect,
    detail_card: Rect,
    lab_inspector_card: Rect,
    ctrl_class_card: Rect,
    ctrl_power_card: Rect,
    portal_status_card: Rect,
    portal_list_card: Rect,
    sys_sec_card: Rect,
    sys_smb_card: Rect,
    sys_app_card: Rect,
}

struct SplashState {
    progress: i32,
    pulse_tick: u32,
    stage: String,
    font_kicker: H,
    font_brand: H,
    font_sub: H,
    font_status: H,
    font_badge: H,
}

struct DropdownState {
    hwnd: H,
    owner: H,
    trigger_id: i32,
    items: Vec<String>,
    actions: Vec<i32>, // empty = lab picker; non-empty = command IDs (or negative -100.. to switch page)
    selected_idx: usize,
    hover_idx: Option<usize>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum ModalKind {
    None,
    SetupAdmin,
    LoginAdmin,
    InstallerBuilder,
    PortalManager,
    SendMessage,
    OpenUrl,
}

struct ModalState {
    kind: ModalKind,
    hwnd: H,
    done: bool,
    result: i32, // 1 = OK, 2 = ALT, 0 = Cancel
    title: String,
    subtitle: String,
    lbl1: String,
    lbl2: String,
    lbl3: String,
    val1: String,
    val2: String,
    val3: String,
    error_msg: String,
    hovered_btn: i32,
}

struct PortalModalState {
    hwnd: H,
    owner: H,
    done: bool,
    saved: bool,
    hovered_btn: i32,
    accepting: bool,
    show_list: bool,
    allow_resubmit: bool,
    max_mb: u32,
    feedback_note: String,
    feedback_is_ok: bool,
}

struct ClassModalState {
    hwnd: H,
    done: bool,
    hovered_btn: i32,
    draft_mode: u8, // 0=Normal, 1=Presentasi, 2=Praktikum, 3=Ujian
    draft_mins: u32,
    feedback: String,
}

struct RemoteModalState {
    hwnd: H,
    done: bool,
    hovered_btn: i32,
    target_pc: String,
    direct_control: bool,
    scr_rc: Rect,
    last_move_ms: u64,
}

struct UiState {
    main_hwnd: H,
    instance: H,
    admin_cfg: AdminConfig,
    lan_hub: Option<Arc<Mutex<LanHub>>>,
    portal_hub: Option<Arc<Mutex<PortalHub>>>,
    rows: Vec<PcRecord>,
    selected_idx: Option<usize>,
    hover_row: Option<usize>,
    scroll_offset: usize,
    labs: Vec<String>,
    selected_lab: String,
    total_pcs: usize,
    online_pcs: usize,
    offline_pcs: usize,
    warning_pcs: usize,
    avg_cpu_load: u32,
    avg_ram_load: u32,
    avg_disk_free: u32,
    stale_pcs: usize,
    filter_mode: i32,
    sort_col: usize,
    sort_asc: bool,
    auto_sync: bool,
    sync_countdown: u32,
    last_sync_stamp: u64,
    last_ping_note: String,
    hovered_btn: i32,
    status_note: String,
    dpi: i32,
    font_name: String,
    bg_brush: H,
    white_brush: H,
    soft_tint_brush: H,
    bg_brush_dark: H,
    surface_brush_dark: H,
    pale_brush_dark: H,
    dark_mode: bool,
    active_page: u8, // 0=Dashboard, 1=Perangkat, 2=Kendali, 3=Portal, 4=Sistem
    font_regular: H,
    font_medium: H,
    font_bold: H,
    font_h1: H,
    font_h2: H,
    font_kpi_num: H,
    font_micro: H,
    cursor_hand: H,
    cursor_arrow: H,
    suppress_events: bool,
    metrics: LayoutMetrics,
    splash: SplashState,
    dropdown: DropdownState,
    modal: ModalState,
    portal_modal: PortalModalState,
    class_modal: ClassModalState,
    remote_modal: RemoteModalState,
    monitor_scroll: usize,
    monitor_hover: Option<usize>,
    active_class_mode: u8,
    session_secs_left: u32,
    session_warned_5m: bool,
    dash_period: u8, // 0 = Hari ini, 1 = 7 hari terakhir
    activity_history: Vec<(String, usize)>,
    hist_filter_mode: u8, // 0 = Semua, 1 = Website/Browser, 2 = Aplikasi, 3 = Peringatan
    hist_scroll: usize,
    hist_lab_filter: String, // "" = Semua Lab (dikelompokkan per lab)
    sched_time: String,   // "HH:MM" WIB (kosong = nonaktif)
    sched_action: String, // "SHUTDOWN" | "RESTART" | "LOCK"
    sched_last_day: u64,
    hw_prev_state: std::collections::HashMap<String, (String, String, String, bool)>,
    hw_changes: Vec<String>,
    audit_logs: Vec<String>,
    nav_sidebar: bool,
    sb_expanded: [bool; 5],
    sb_scroll: i32,
    sb_hover_idx: Option<usize>,
    is_fullscreen: bool,
    saved_rect: Rect,
    saved_style: i32,
    seating_map_mode: bool,
    seating_pos: std::collections::HashMap<String, (i32, i32)>,
    map_drag: Option<(String, i32, i32, i32, i32, bool)>,
    broadcast_stop: Option<Arc<std::sync::atomic::AtomicBool>>,
    broadcast_sources: Vec<(String, H)>,
    blocked_domains: String,
    lab_view_mode: u8,   // 0 = Grid Layar, 1 = Tabel, 2 = Denah Lab
    portal_subtab: u8,   // 0 = Portal Tugas, 1 = Kirim Materi
    settings_subtab: u8, // 0 = Pasang Klien, 1 = Blokir Situs, 2 = Jadwal & Daya, 3 = Sistem & Mobile
    theme_anim: f32,     // 0.0 = Light -> 1.0 = Dark smooth crossfade
    page_anim: f32,      // 0.0 -> 1.0 smooth page/tab transition
    btn_anim: HashMap<i32, f32>,
    btn_click_id: i32,
    btn_click_anim: f32,
    current_user: String,
    current_role: String, // "SUPERADMIN" | "TEKNISI" | "GURU"
    locked_lab: String,
    lab_cards_rects: Vec<(String, Rect)>,
}

thread_local! {
    static STATE: RefCell<UiState> = RefCell::new(UiState {
        main_hwnd: 0,
        instance: 0,
        admin_cfg: AdminConfig::default(),
        lan_hub: None,
        portal_hub: None,
        rows: Vec::new(),
        selected_idx: None,
        hover_row: None,
        scroll_offset: 0,
        labs: Vec::new(),
        selected_lab: String::new(),
        total_pcs: 0,
        online_pcs: 0,
        offline_pcs: 0,
        warning_pcs: 0,
        avg_cpu_load: 0,
        avg_ram_load: 0,
        avg_disk_free: 0,
        stale_pcs: 0,
        filter_mode: 0,
        sort_col: 0,
        sort_asc: true,
        auto_sync: true,
        sync_countdown: 2,
        last_sync_stamp: 0,
        last_ping_note: String::new(),
        hovered_btn: 0,
        status_note: String::new(),
        dpi: 96,
        font_name: String::new(),
        bg_brush: 0,
        white_brush: 0,
        soft_tint_brush: 0,
        bg_brush_dark: 0,
        surface_brush_dark: 0,
        pale_brush_dark: 0,
        dark_mode: false,
        active_page: 0,
        font_regular: 0,
        font_medium: 0,
        font_bold: 0,
        font_h1: 0,
        font_h2: 0,
        font_kpi_num: 0,
        font_micro: 0,
        cursor_hand: 0,
        cursor_arrow: 0,
        suppress_events: false,
        metrics: LayoutMetrics::default(),
        splash: SplashState {
            progress: 0,
            pulse_tick: 0,
            stage: String::new(),
            font_kicker: 0,
            font_brand: 0,
            font_sub: 0,
            font_status: 0,
            font_badge: 0,
        },
        dropdown: DropdownState {
            hwnd: 0,
            owner: 0,
            trigger_id: 0,
            items: Vec::new(),
            actions: Vec::new(),
            selected_idx: 0,
            hover_idx: None,
        },
        modal: ModalState {
            kind: ModalKind::None,
            hwnd: 0,
            done: false,
            result: 0,
            title: String::new(),
            subtitle: String::new(),
            lbl1: String::new(),
            lbl2: String::new(),
            lbl3: String::new(),
            val1: String::new(),
            val2: String::new(),
            val3: String::new(),
            error_msg: String::new(),
            hovered_btn: 0,
        },
        portal_modal: PortalModalState {
            hwnd: 0,
            owner: 0,
            done: false,
            saved: false,
            hovered_btn: 0,
            accepting: true,
            show_list: true,
            allow_resubmit: true,
            max_mb: 50,
            feedback_note: String::new(),
            feedback_is_ok: true,
        },
        class_modal: ClassModalState {
            hwnd: 0,
            done: false,
            hovered_btn: 0,
            draft_mode: 0,
            draft_mins: 0,
            feedback: String::new(),
        },
        remote_modal: RemoteModalState {
            hwnd: 0,
            done: false,
            hovered_btn: 0,
            target_pc: String::new(),
            direct_control: false,
            scr_rc: Rect::default(),
            last_move_ms: 0,
        },
        monitor_scroll: 0,
        monitor_hover: None,
        active_class_mode: 0,
        session_secs_left: 0,
        session_warned_5m: false,
        dash_period: 0,
        activity_history: Vec::new(),
        hist_filter_mode: 0,
        hist_scroll: 0,
        hist_lab_filter: String::new(),
        sched_time: String::new(),
        sched_action: "SHUTDOWN".to_string(),
        sched_last_day: 0,
        hw_prev_state: std::collections::HashMap::new(),
        hw_changes: Vec::new(),
        audit_logs: Vec::new(),
        nav_sidebar: true,
        sb_expanded: [true, true, false, false, false],
        sb_scroll: 0,
        sb_hover_idx: None,
        is_fullscreen: false,
        saved_rect: Rect {
            left: 80,
            top: 60,
            right: 1360,
            bottom: 840,
        },
        saved_style: 0,
        seating_map_mode: false,
        seating_pos: std::collections::HashMap::new(),
        map_drag: None,
        broadcast_stop: None,
        broadcast_sources: Vec::new(),
        blocked_domains: "youtube.com, tiktok.com, instagram.com, facebook.com, chatgpt.com, poki.com, crazygames.com, roblox.com".to_string(),
        lab_view_mode: 0,
        portal_subtab: 0,
        settings_subtab: 0,
        theme_anim: 0.0,
        page_anim: 1.0,
        btn_anim: HashMap::new(),
        btn_click_id: 0,
        btn_click_anim: 0.0,
        current_user: "Superadmin".to_string(),
        current_role: "SUPERADMIN".to_string(),
        locked_lab: String::new(),
        lab_cards_rects: Vec::new(),
    });
}

static GLOBAL_DPI: std::sync::atomic::AtomicI32 = std::sync::atomic::AtomicI32::new(96);

fn scale(px: i32) -> i32 {
    let dpi = GLOBAL_DPI.load(std::sync::atomic::Ordering::Relaxed);
    (px * dpi + 48) / 96
}

fn local(file: &str) -> PathBuf {
    let base = std::env::var_os("LOCALAPPDATA")
        .or_else(|| std::env::var_os("APPDATA"))
        .map(PathBuf::from)
        .unwrap_or_else(std::env::temp_dir);
    base.join(file)
}

fn set_text(w: H, id: i32, s: &str) {
    unsafe {
        let ctrl = GetDlgItem(w, id);
        if ctrl != 0 {
            SetWindowTextW(ctrl, wide(s).as_ptr());
            InvalidateRect(ctrl, 0, 1);
        }
    }
}

fn get_text(w: H, id: i32) -> String {
    let mut s = [0u16; 1024];
    unsafe {
        GetWindowTextW(GetDlgItem(w, id), s.as_mut_ptr(), s.len() as i32);
    }
    text(&s).trim().trim_matches('"').trim().to_string()
}

const ID_ALERT_BTN1: i32 = 491;
const ID_ALERT_BTN2: i32 = 492;
const ID_ALERT_BTN3: i32 = 493;

struct AlertModalState {
    hwnd: H,
    title: String,
    body: String,
    kind: u8, // 0 = info, 1 = warn/err, 2 = question
    result: i32,
    done: bool,
    ret1: i32,
    ret2: i32,
    ret3: i32,
}

thread_local! {
    static ALERT_MODAL: RefCell<AlertModalState> = const { RefCell::new(AlertModalState {
        hwnd: 0,
        title: String::new(),
        body: String::new(),
        kind: 0,
        result: 0,
        done: true,
        ret1: 1,
        ret2: 0,
        ret3: 0,
    }) };
}

static ALERT_CLS_REG: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

unsafe extern "system" fn alert_modal_proc(w: H, m: u32, a: usize, b: H) -> H {
    match m {
        WM_ERASEBKGND => 1,
        0x0084 => {
            let py = ((b >> 16) & 0xFFFF) as i16 as i32;
            let mut wrc = Rect::default();
            GetWindowRect(w, &mut wrc);
            if py - wrc.top < scale(54) {
                return 2; // HTCAPTION (draggable)
            }
            DefWindowProcW(w, m, a, b)
        }
        WM_DRAWITEM => {
            let dis = &*(b as *const DrawItemStruct);
            let id = dis.ctl_id as i32;
            let rc = dis.rc_item;
            let bw = (rc.right - rc.left).max(1);
            let bh = (rc.bottom - rc.top).max(1);
            let t = current_theme();
            let (f_med, f_reg) = STATE.with(|st| {
                let s = st.borrow();
                (s.font_medium, s.font_regular)
            });
            let mem_dc = CreateCompatibleDC(dis.hdc);
            let mem_bmp = CreateCompatibleBitmap(dis.hdc, bw, bh);
            let old_bmp = SelectObject(mem_dc, mem_bmp);
            let bg_br = CreateSolidBrush(t.surface);
            FillRect(
                mem_dc,
                &Rect {
                    left: 0,
                    top: 0,
                    right: bw,
                    bottom: bh,
                },
                bg_br,
            );
            DeleteObject(bg_br);

            let (fill, fg, fnt) = if id == ID_ALERT_BTN1 {
                (t.blue, COL_WHITE, f_med)
            } else {
                (t.pale, t.text, f_reg)
            };
            draw_rounded_box(
                mem_dc,
                Rect {
                    left: 1,
                    top: 1,
                    right: bw - 1,
                    bottom: bh - 1,
                },
                scale(8),
                fill,
                None,
            );
            let mut buf = [0u16; 64];
            GetWindowTextW(dis.hwnd_item, buf.as_mut_ptr(), buf.len() as i32);
            SetBkMode(mem_dc, 1);
            SetTextColor(mem_dc, fg);
            SelectObject(mem_dc, fnt);
            let mut trc = Rect {
                left: 0,
                top: 0,
                right: bw,
                bottom: bh,
            };
            DrawTextW(
                mem_dc,
                buf.as_ptr(),
                -1,
                &mut trc,
                DT_CENTER | DT_VCENTER | DT_SINGLELINE,
            );
            BitBlt(dis.hdc, rc.left, rc.top, bw, bh, mem_dc, 0, 0, SRCCOPY);
            SelectObject(mem_dc, old_bmp);
            DeleteObject(mem_bmp);
            DeleteDC(mem_dc);
            1
        }
        WM_COMMAND => {
            let cid = (a & 0xFFFF) as i32;
            ALERT_MODAL.with(|am| {
                let mut s = am.borrow_mut();
                if cid == ID_ALERT_BTN1 {
                    s.result = s.ret1;
                    s.done = true;
                } else if cid == ID_ALERT_BTN2 {
                    s.result = s.ret2;
                    s.done = true;
                } else if cid == ID_ALERT_BTN3 {
                    s.result = s.ret3;
                    s.done = true;
                }
            });
            0
        }
        0x0010 => {
            ALERT_MODAL.with(|am| {
                let mut s = am.borrow_mut();
                s.result = if s.ret3 != 0 {
                    s.ret3
                } else if s.ret2 != 0 {
                    s.ret2
                } else {
                    s.ret1
                };
                s.done = true;
            });
            0
        }
        WM_PAINT => {
            let mut ps = std::mem::zeroed::<PaintStruct>();
            let hdc = BeginPaint(w, &mut ps);
            let mut rc = Rect::default();
            GetClientRect(w, &mut rc);
            let cw = (rc.right - rc.left).max(1);
            let ch = (rc.bottom - rc.top).max(1);

            let t = current_theme();
            let (f_h2, f_reg) = STATE.with(|st| {
                let s = st.borrow();
                (s.font_h2, s.font_regular)
            });
            let (title, body, kind) = ALERT_MODAL.with(|am| {
                let s = am.borrow();
                (s.title.clone(), s.body.clone(), s.kind)
            });

            let mem_dc = CreateCompatibleDC(hdc);
            let mem_bmp = CreateCompatibleBitmap(hdc, cw, ch);
            let old_bmp = SelectObject(mem_dc, mem_bmp);
            SetBkMode(mem_dc, 1);

            draw_rounded_box(mem_dc, rc, scale(10), t.surface, None);

            // Header badge icon + Title
            let pad = scale(22);
            let badge_sz = scale(32);
            let (bbg, bfg, ico) = match kind {
                1 => (t.orange_bg, t.orange, UiIcon::Shield),
                2 => (t.pale, t.blue, UiIcon::Sliders),
                _ => (t.pale, t.blue, UiIcon::Shield),
            };
            let brc = Rect {
                left: pad,
                top: scale(18),
                right: pad + badge_sz,
                bottom: scale(18) + badge_sz,
            };
            draw_rounded_box(mem_dc, brc, scale(8), bbg, None);
            draw_ui_icon(
                mem_dc,
                ico,
                (brc.left + brc.right) / 2,
                (brc.top + brc.bottom) / 2,
                bfg,
            );

            SelectObject(mem_dc, f_h2);
            SetTextColor(mem_dc, t.text);
            let mut tr = Rect {
                left: brc.right + scale(12),
                top: scale(18),
                right: cw - pad,
                bottom: scale(18) + badge_sz,
            };
            DrawTextW(
                mem_dc,
                wide(&title).as_ptr(),
                -1,
                &mut tr,
                DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS,
            );

            // Body text
            SelectObject(mem_dc, f_reg);
            SetTextColor(mem_dc, t.muted);
            let mut br = Rect {
                left: pad,
                top: scale(62),
                right: cw - pad,
                bottom: ch - scale(66),
            };
            DrawTextW(mem_dc, wide(&body).as_ptr(), -1, &mut br, DT_LEFT | 0x0010);

            BitBlt(hdc, 0, 0, cw, ch, mem_dc, 0, 0, SRCCOPY);
            SelectObject(mem_dc, old_bmp);
            DeleteObject(mem_bmp);
            DeleteDC(mem_dc);
            EndPaint(w, &ps);
            0
        }
        _ => DefWindowProcW(w, m, a, b),
    }
}

#[allow(clippy::too_many_arguments)]
fn dialog_actions(w: H, title: &str, s: &str, kind: u8, lbl1: &str, lbl2: &str, lbl3: &str) -> i32 {
    let (inst, f_med, f_reg) = STATE.with(|st| {
        let st = st.borrow();
        (st.instance, st.font_medium, st.font_regular)
    });
    if inst == 0 || f_reg == 0 {
        return unsafe { MessageBoxW(w, wide(s).as_ptr(), wide(title).as_ptr(), 0x40) };
    }

    let ret1 = 1;
    let ret2 = if !lbl2.is_empty() { 2 } else { 0 };
    let ret3 = if !lbl3.is_empty() { 3 } else { 0 };

    ALERT_MODAL.with(|am| {
        let mut st = am.borrow_mut();
        st.title = title.to_string();
        st.body = s.to_string();
        st.kind = kind;
        st.result = if ret3 != 0 {
            ret3
        } else if ret2 != 0 {
            ret2
        } else {
            ret1
        };
        st.done = false;
        st.ret1 = ret1;
        st.ret2 = ret2;
        st.ret3 = ret3;
    });

    unsafe {
        let cls = wide("InksLabAlertModal");
        if !ALERT_CLS_REG.swap(true, std::sync::atomic::Ordering::SeqCst) {
            RegisterClassW(&Class {
                style: CS_DROPSHADOW,
                proc: alert_modal_proc,
                extra: 0,
                window: 0,
                instance: inst,
                icon: 0,
                cursor: LoadCursorW(0, 32512),
                brush: GetStockObject(0),
                menu: 0,
                name: cls.as_ptr(),
            });
        }

        let est_lines: i32 = s
            .lines()
            .map(|l| ((l.chars().count() as i32) / 60).max(0) + 1)
            .sum::<i32>()
            .clamp(2, 18);
        let mw = scale(560);
        let mh = (scale(138) + est_lines * scale(20)).clamp(scale(190), scale(520));
        let mx = ((GetSystemMetrics(0) - mw) / 2).max(0);
        let my = ((GetSystemMetrics(1) - mh) / 2).max(0);

        if w != 0 {
            EnableWindow(w, 0);
        }
        let dlg = CreateWindowExW(
            WS_EX_TOPMOST,
            cls.as_ptr(),
            wide(title).as_ptr(),
            WS_POPUP | WS_CLIPCHILDREN,
            mx,
            my,
            mw,
            mh,
            w,
            0,
            inst,
            0,
        );
        if dlg == 0 {
            if w != 0 {
                EnableWindow(w, 1);
            }
            return 0;
        }
        let rgn = CreateRoundRectRgn(0, 0, mw + 1, mh + 1, scale(10), scale(10));
        if rgn != 0 {
            SetWindowRgn(dlg, rgn, 1);
        }
        ALERT_MODAL.with(|am| am.borrow_mut().hwnd = dlg);

        let bh = scale(36);
        let by = mh - scale(54);
        let btn_w = |lbl: &str| -> i32 {
            (lbl.chars().count() as i32 * scale(7) + scale(34)).clamp(scale(92), scale(178))
        };
        let mut bx = mw - scale(22);
        let mk_btn = |id: i32, lbl: &str, x: i32, bw: i32| {
            let b = CreateWindowExW(
                0,
                wide("BUTTON").as_ptr(),
                wide(lbl).as_ptr(),
                WS_CHILD | WS_VISIBLE | WS_TABSTOP | BS_OWNERDRAW,
                x,
                by,
                bw,
                bh,
                dlg,
                id as H,
                inst,
                0,
            );
            SendMessageW(b, WM_SETFONT, f_med as usize, 1);
        };
        let w1 = btn_w(lbl1);
        bx -= w1;
        mk_btn(ID_ALERT_BTN1, lbl1, bx, w1);
        if !lbl2.is_empty() {
            let w2 = btn_w(lbl2);
            bx -= w2 + scale(8);
            mk_btn(ID_ALERT_BTN2, lbl2, bx, w2);
        }
        if !lbl3.is_empty() {
            let w3 = btn_w(lbl3);
            bx -= w3 + scale(8);
            mk_btn(ID_ALERT_BTN3, lbl3, bx, w3);
        }

        ShowWindow(dlg, 5);
        UpdateWindow(dlg);
        SetForegroundWindow(dlg);

        let mut msg = [0u64; 8];
        while !ALERT_MODAL.with(|am| am.borrow().done) {
            if GetMessageW(msg.as_mut_ptr(), 0, 0, 0) <= 0 {
                break;
            }
            let m_code = (msg[1] & 0xFFFF_FFFF) as u32;
            let wp = msg[2] as usize;
            if m_code == WM_KEYDOWN {
                if wp == 0x0D {
                    SendMessageW(dlg, WM_COMMAND, ID_ALERT_BTN1 as usize, 0);
                    continue;
                }
                if wp == 0x1B {
                    SendMessageW(dlg, 0x0010, 0, 0);
                    continue;
                }
            }
            TranslateMessage(msg.as_ptr());
            DispatchMessageW(msg.as_ptr());
        }

        DestroyWindow(dlg);
        if w != 0 {
            EnableWindow(w, 1);
            SetForegroundWindow(w);
        }
    }

    ALERT_MODAL.with(|am| am.borrow().result)
}

fn dialog(w: H, s: &str, flags: u32) -> i32 {
    let btn_mode = flags & 0x0F;
    let icon_bits = flags & 0xF0;
    let (title, kind) = match icon_bits {
        0x10 | 0x30 => ("Perhatian • InksLab", 1u8),
        0x20 => ("Konfirmasi • InksLab", 2u8),
        _ => ("Informasi • InksLab", 0u8),
    };
    match btn_mode {
        3 => match dialog_actions(w, title, s, kind, "Ya", "Tidak", "Batal") {
            1 => 6,
            2 => 7,
            _ => 2,
        },
        4 => match dialog_actions(w, title, s, kind, "Ya", "Tidak", "") {
            1 => 6,
            _ => 7,
        },
        _ => {
            let _ = dialog_actions(w, title, s, kind, "OK", "", "");
            1
        }
    }
}

fn copy_to_clipboard(w: H, content: &str) -> bool {
    let utf16 = wide(content);
    let byte_len = utf16.len() * 2;
    unsafe {
        if OpenClipboard(w) == 0 {
            return false;
        }
        EmptyClipboard();
        let hmem = GlobalAlloc(0x0002, byte_len);
        if hmem == 0 {
            CloseClipboard();
            return false;
        }
        let ptr = GlobalLock(hmem) as *mut u16;
        if ptr.is_null() {
            CloseClipboard();
            return false;
        }
        std::ptr::copy_nonoverlapping(utf16.as_ptr(), ptr, utf16.len());
        GlobalUnlock(hmem);
        let ok = SetClipboardData(13, hmem) != 0;
        CloseClipboard();
        ok
    }
}

// ============================================================================
// HELPER GDI MODERN
// ============================================================================

unsafe fn draw_rounded_box(hdc: H, rc: Rect, radius: i32, fill_col: u32, border_col: Option<u32>) {
    if rc.right <= rc.left || rc.bottom <= rc.top {
        return;
    }
    let br = CreateSolidBrush(fill_col);
    let (pen, custom_pen) = if let Some(bc) = border_col {
        (CreatePen(0, 1, bc), true)
    } else {
        (GetStockObject(8), false)
    };
    let old_br = SelectObject(hdc, br);
    let old_pen = SelectObject(hdc, pen);
    RoundRect(hdc, rc.left, rc.top, rc.right, rc.bottom, radius, radius);
    SelectObject(hdc, old_br);
    SelectObject(hdc, old_pen);
    DeleteObject(br);
    if custom_pen {
        DeleteObject(pen);
    }
}

unsafe fn draw_elevated_card(hdc: H, rc: Rect, radius: i32, fill_col: u32) {
    if rc.right <= rc.left || rc.bottom <= rc.top {
        return;
    }
    let t = current_theme();
    let sh = Rect {
        left: rc.left,
        top: rc.top + scale(2),
        right: rc.right,
        bottom: rc.bottom + scale(2),
    };
    draw_rounded_box(hdc, sh, radius, t.shadow, None);
    draw_rounded_box(hdc, rc, radius, fill_col, None);
}

fn smooth_curve_points(ctrl: &[Point], subdiv: usize) -> Vec<Point> {
    if ctrl.len() < 2 {
        return ctrl.to_vec();
    }
    let mut out = Vec::with_capacity((ctrl.len() - 1) * subdiv + 1);
    for i in 0..ctrl.len() - 1 {
        let p0 = ctrl[i];
        let p3 = ctrl[i + 1];
        let mid_x = (p0.x + p3.x) as f64 * 0.5;
        let x0 = p0.x as f64;
        let y0 = p0.y as f64;
        let x3 = p3.x as f64;
        let y3 = p3.y as f64;
        for s in 0..subdiv {
            let t = s as f64 / subdiv as f64;
            let u = 1.0 - t;
            // Cubic Bezier with horizontal tangents (exact match to SVG C(mid_x,y0 mid_x,y3 x3,y3))
            let bx =
                u * u * u * x0 + 3.0 * u * u * t * mid_x + 3.0 * u * t * t * mid_x + t * t * t * x3;
            let by = u * u * u * y0 + 3.0 * u * u * t * y0 + 3.0 * u * t * t * y3 + t * t * t * y3;
            out.push(Point {
                x: bx.round() as i32,
                y: by.round() as i32,
            });
        }
    }
    if let Some(&last) = ctrl.last() {
        out.push(last);
    }
    out
}

unsafe fn draw_sparkline(hdc: H, rc: Rect, points: &[i32], color: u32, fill_col: u32) {
    if points.len() < 2 || rc.right <= rc.left || rc.bottom <= rc.top {
        return;
    }
    let w = rc.right - rc.left;
    let h = rc.bottom - rc.top;
    let step_x = w as f64 / (points.len() - 1) as f64;
    let mut ctrl: Vec<Point> = Vec::with_capacity(points.len());
    for (i, &val) in points.iter().enumerate() {
        let px = rc.left + (i as f64 * step_x) as i32;
        let clamped = val.clamp(0, 100);
        let py = rc.bottom - (h * clamped / 100);
        ctrl.push(Point { x: px, y: py });
    }
    let smooth = smooth_curve_points(&ctrl, 10);
    let mut poly = smooth.clone();
    poly.push(Point {
        x: rc.right,
        y: rc.bottom,
    });
    poly.push(Point {
        x: rc.left,
        y: rc.bottom,
    });

    let no_pen = GetStockObject(8);
    let fill_br = CreateSolidBrush(fill_col);
    let old_p = SelectObject(hdc, no_pen);
    let old_b = SelectObject(hdc, fill_br);
    Polygon(hdc, poly.as_ptr(), poly.len() as i32);
    SelectObject(hdc, old_b);
    DeleteObject(fill_br);

    let pen = CreatePen(0, scale(2).max(2), color);
    SelectObject(hdc, pen);
    for (i, pt) in smooth.iter().enumerate() {
        if i == 0 {
            MoveToEx(hdc, pt.x, pt.y, 0);
        } else {
            LineTo(hdc, pt.x, pt.y);
        }
    }
    SelectObject(hdc, old_p);
    DeleteObject(pen);
}

unsafe fn draw_icon_monitor(hdc: H, cx: i32, cy: i32, col: u32) {
    let pen = CreatePen(0, scale(2).max(1), col);
    let hollow = GetStockObject(5);
    let op = SelectObject(hdc, pen);
    let ob = SelectObject(hdc, hollow);
    let rw = scale(9);
    let rh = scale(6);
    RoundRect(
        hdc,
        cx - rw,
        cy - rh - scale(2),
        cx + rw,
        cy + rh - scale(2),
        scale(4),
        scale(4),
    );
    MoveToEx(hdc, cx, cy + rh - scale(2), 0);
    LineTo(hdc, cx, cy + rh + scale(2));
    MoveToEx(hdc, cx - scale(4), cy + rh + scale(2), 0);
    LineTo(hdc, cx + scale(4), cy + rh + scale(2));
    SelectObject(hdc, op);
    SelectObject(hdc, ob);
    DeleteObject(pen);
}

unsafe fn draw_icon_wifi(hdc: H, cx: i32, cy: i32, col: u32, off: bool) {
    let pen = CreatePen(0, scale(2).max(1), col);
    let op = SelectObject(hdc, pen);
    // 3 ascending signal chevrons/bars
    let by = cy + scale(6);
    MoveToEx(hdc, cx - scale(7), cy - scale(2), 0);
    LineTo(hdc, cx, cy - scale(6));
    LineTo(hdc, cx + scale(7), cy - scale(2));
    MoveToEx(hdc, cx - scale(4), cy + scale(2), 0);
    LineTo(hdc, cx, cy - scale(1));
    LineTo(hdc, cx + scale(4), cy + scale(2));
    let br = CreateSolidBrush(col);
    let ob = SelectObject(hdc, br);
    Ellipse(
        hdc,
        cx - scale(2),
        by - scale(2),
        cx + scale(2),
        by + scale(2),
    );
    SelectObject(hdc, ob);
    DeleteObject(br);
    if off {
        MoveToEx(hdc, cx - scale(7), cy - scale(7), 0);
        LineTo(hdc, cx + scale(7), cy + scale(7));
    }
    SelectObject(hdc, op);
    DeleteObject(pen);
}

unsafe fn draw_icon_alert(hdc: H, cx: i32, cy: i32, col: u32) {
    let pen = CreatePen(0, scale(2).max(1), col);
    let op = SelectObject(hdc, pen);
    let top_y = cy - scale(7);
    let bot_y = cy + scale(6);
    let hw = scale(8);
    MoveToEx(hdc, cx, top_y, 0);
    LineTo(hdc, cx + hw, bot_y);
    LineTo(hdc, cx - hw, bot_y);
    LineTo(hdc, cx, top_y);
    MoveToEx(hdc, cx, cy - scale(2), 0);
    LineTo(hdc, cx, cy + scale(2));
    let br = CreateSolidBrush(col);
    let ob = SelectObject(hdc, br);
    Ellipse(hdc, cx - 1, cy + scale(3), cx + 2, cy + scale(5));
    SelectObject(hdc, ob);
    DeleteObject(br);
    SelectObject(hdc, op);
    DeleteObject(pen);
}

unsafe fn draw_icon_sun_moon(hdc: H, cx: i32, cy: i32, col: u32, is_dark: bool) {
    let pen = CreatePen(0, scale(2).max(1), col);
    let hollow = GetStockObject(5);
    let op = SelectObject(hdc, pen);
    let ob = SelectObject(hdc, hollow);
    if is_dark {
        // Sun icon (click to switch to Light mode)
        let r = scale(4);
        Ellipse(hdc, cx - r, cy - r, cx + r, cy + r);
        let d1 = scale(6);
        let d2 = scale(8);
        for (dx, dy) in [(0, -1), (0, 1), (-1, 0), (1, 0)] {
            MoveToEx(hdc, cx + dx * d1, cy + dy * d1, 0);
            LineTo(hdc, cx + dx * d2, cy + dy * d2);
        }
    } else {
        // Crescent Moon icon (click to switch to Dark mode)
        let r = scale(6);
        Ellipse(hdc, cx - r, cy - r, cx + r, cy + r);
        let t = current_theme();
        let mask_br = CreateSolidBrush(t.surface);
        let no_pen = GetStockObject(8);
        SelectObject(hdc, no_pen);
        SelectObject(hdc, mask_br);
        Ellipse(
            hdc,
            cx - r + scale(4),
            cy - r - scale(2),
            cx + r + scale(4),
            cy + r - scale(2),
        );
        DeleteObject(mask_br);
    }
    SelectObject(hdc, op);
    SelectObject(hdc, ob);
    DeleteObject(pen);
}

unsafe fn draw_icon_bell(hdc: H, cx: i32, cy: i32, col: u32, has_alert: bool) {
    let pen = CreatePen(0, scale(2).max(1), col);
    let hollow = GetStockObject(5);
    let op = SelectObject(hdc, pen);
    let ob = SelectObject(hdc, hollow);
    RoundRect(
        hdc,
        cx - scale(5),
        cy - scale(6),
        cx + scale(5),
        cy + scale(4),
        scale(8),
        scale(8),
    );
    MoveToEx(hdc, cx - scale(7), cy + scale(4), 0);
    LineTo(hdc, cx + scale(7), cy + scale(4));
    MoveToEx(hdc, cx - scale(2), cy + scale(7), 0);
    LineTo(hdc, cx + scale(2), cy + scale(7));
    SelectObject(hdc, op);
    SelectObject(hdc, ob);
    DeleteObject(pen);
    if has_alert {
        let dot_br = CreateSolidBrush(0x0076_69FB); // #FB6976
        let no_pen = GetStockObject(8);
        let op2 = SelectObject(hdc, no_pen);
        let ob2 = SelectObject(hdc, dot_br);
        Ellipse(
            hdc,
            cx + scale(3),
            cy - scale(8),
            cx + scale(9),
            cy - scale(2),
        );
        SelectObject(hdc, op2);
        SelectObject(hdc, ob2);
        DeleteObject(dot_br);
    }
}

#[allow(dead_code)]
#[derive(Copy, Clone)]
enum UiIcon {
    Dashboard,
    Monitor,
    Sliders,
    HeartPulse,
    Activity,
    Settings,
    Lock,
    Unlock,
    Power,
    Refresh,
    Send,
    Globe,
    Download,
    Grid,
    Folder,
    Shield,
    Zap,
    Clock,
    Sidebar,
    Fullscreen,
}

unsafe fn draw_ui_icon(hdc: H, kind: UiIcon, cx: i32, cy: i32, col: u32) {
    let pen = CreatePen(0, scale(2).max(1), col);
    let hollow = GetStockObject(5);
    let op = SelectObject(hdc, pen);
    let ob = SelectObject(hdc, hollow);
    match kind {
        UiIcon::Dashboard => {
            let s = scale(5);
            RoundRect(hdc, cx - s - 1, cy - s - 1, cx - 1, cy - 1, 2, 2);
            RoundRect(hdc, cx + 1, cy - s - 1, cx + s + 1, cy - 1, 2, 2);
            RoundRect(hdc, cx - s - 1, cy + 1, cx - 1, cy + s + 1, 2, 2);
            RoundRect(hdc, cx + 1, cy + 1, cx + s + 1, cy + s + 1, 2, 2);
        }
        UiIcon::Monitor => {
            let rw = scale(6);
            let rh = scale(4);
            RoundRect(hdc, cx - rw, cy - rh - 1, cx + rw, cy + rh - 1, 3, 3);
            MoveToEx(hdc, cx, cy + rh - 1, 0);
            LineTo(hdc, cx, cy + rh + scale(2));
            MoveToEx(hdc, cx - scale(3), cy + rh + scale(2), 0);
            LineTo(hdc, cx + scale(3), cy + rh + scale(2));
        }
        UiIcon::Sliders => {
            for dy in [-scale(4), 0, scale(4)] {
                MoveToEx(hdc, cx - scale(6), cy + dy, 0);
                LineTo(hdc, cx + scale(6), cy + dy);
            }
            let br = CreateSolidBrush(col);
            SelectObject(hdc, br);
            Ellipse(hdc, cx - scale(4), cy - scale(6), cx, cy - scale(2));
            Ellipse(
                hdc,
                cx + scale(1),
                cy - scale(2),
                cx + scale(5),
                cy + scale(2),
            );
            Ellipse(
                hdc,
                cx - scale(3),
                cy + scale(2),
                cx + scale(1),
                cy + scale(6),
            );
            DeleteObject(br);
        }
        UiIcon::HeartPulse | UiIcon::Activity => {
            MoveToEx(hdc, cx - scale(7), cy, 0);
            LineTo(hdc, cx - scale(3), cy);
            LineTo(hdc, cx - scale(1), cy - scale(5));
            LineTo(hdc, cx + scale(2), cy + scale(5));
            LineTo(hdc, cx + scale(4), cy);
            LineTo(hdc, cx + scale(7), cy);
        }
        UiIcon::Settings => {
            let r1 = scale(3);
            let r2 = scale(6);
            Ellipse(hdc, cx - r1, cy - r1, cx + r1, cy + r1);
            for (dx, dy) in [
                (0, -1),
                (0, 1),
                (-1, 0),
                (1, 0),
                (1, 1),
                (-1, -1),
                (1, -1),
                (-1, 1),
            ] {
                MoveToEx(hdc, cx + dx * (r1 + 1), cy + dy * (r1 + 1), 0);
                LineTo(hdc, cx + dx * r2, cy + dy * r2);
            }
        }
        UiIcon::Lock => {
            RoundRect(
                hdc,
                cx - scale(5),
                cy - scale(1),
                cx + scale(5),
                cy + scale(6),
                3,
                3,
            );
            RoundRect(
                hdc,
                cx - scale(3),
                cy - scale(6),
                cx + scale(3),
                cy + scale(1),
                5,
                5,
            );
        }
        UiIcon::Unlock => {
            RoundRect(
                hdc,
                cx - scale(5),
                cy - scale(1),
                cx + scale(5),
                cy + scale(6),
                3,
                3,
            );
            MoveToEx(hdc, cx - scale(3), cy - scale(1), 0);
            LineTo(hdc, cx - scale(3), cy - scale(5));
            LineTo(hdc, cx + scale(3), cy - scale(5));
        }
        UiIcon::Power => {
            let r = scale(5);
            Ellipse(hdc, cx - r, cy - r + 1, cx + r, cy + r + 1);
            MoveToEx(hdc, cx, cy - scale(7), 0);
            LineTo(hdc, cx, cy);
        }
        UiIcon::Refresh => {
            let r = scale(5);
            Ellipse(hdc, cx - r, cy - r, cx + r, cy + r);
            MoveToEx(hdc, cx + r - 2, cy - r, 0);
            LineTo(hdc, cx + r + 2, cy - r + 3);
        }
        UiIcon::Send => {
            MoveToEx(hdc, cx - scale(6), cy, 0);
            LineTo(hdc, cx + scale(6), cy - scale(5));
            LineTo(hdc, cx + scale(2), cy + scale(6));
            LineTo(hdc, cx - scale(1), cy + scale(1));
            LineTo(hdc, cx - scale(6), cy);
        }
        UiIcon::Globe => {
            let r = scale(6);
            Ellipse(hdc, cx - r, cy - r, cx + r, cy + r);
            MoveToEx(hdc, cx - r, cy, 0);
            LineTo(hdc, cx + r, cy);
            Ellipse(hdc, cx - scale(3), cy - r, cx + scale(3), cy + r);
        }
        UiIcon::Download => {
            MoveToEx(hdc, cx, cy - scale(6), 0);
            LineTo(hdc, cx, cy + scale(3));
            MoveToEx(hdc, cx - scale(3), cy, 0);
            LineTo(hdc, cx, cy + scale(3));
            LineTo(hdc, cx + scale(3), cy);
            MoveToEx(hdc, cx - scale(5), cy + scale(6), 0);
            LineTo(hdc, cx + scale(5), cy + scale(6));
        }
        UiIcon::Grid => {
            let s = scale(5);
            RoundRect(hdc, cx - s - 1, cy - s - 1, cx - 1, cy - 1, 2, 2);
            RoundRect(hdc, cx + 1, cy - s - 1, cx + s + 1, cy - 1, 2, 2);
            RoundRect(hdc, cx - s - 1, cy + 1, cx - 1, cy + s + 1, 2, 2);
            RoundRect(hdc, cx + 1, cy + 1, cx + s + 1, cy + s + 1, 2, 2);
        }
        UiIcon::Folder => {
            RoundRect(
                hdc,
                cx - scale(6),
                cy - scale(4),
                cx + scale(6),
                cy + scale(5),
                3,
                3,
            );
            MoveToEx(hdc, cx - scale(6), cy - scale(1), 0);
            LineTo(hdc, cx + scale(6), cy - scale(1));
        }
        UiIcon::Shield => {
            MoveToEx(hdc, cx, cy - scale(6), 0);
            LineTo(hdc, cx + scale(5), cy - scale(3));
            LineTo(hdc, cx + scale(4), cy + scale(3));
            LineTo(hdc, cx, cy + scale(6));
            LineTo(hdc, cx - scale(4), cy + scale(3));
            LineTo(hdc, cx - scale(5), cy - scale(3));
            LineTo(hdc, cx, cy - scale(6));
        }
        UiIcon::Zap => {
            MoveToEx(hdc, cx + scale(1), cy - scale(6), 0);
            LineTo(hdc, cx - scale(4), cy + scale(1));
            LineTo(hdc, cx + scale(1), cy + scale(1));
            LineTo(hdc, cx - scale(1), cy + scale(6));
        }
        UiIcon::Clock => {
            let r = scale(6);
            Ellipse(hdc, cx - r, cy - r, cx + r, cy + r);
            MoveToEx(hdc, cx, cy - scale(3), 0);
            LineTo(hdc, cx, cy);
            LineTo(hdc, cx + scale(3), cy + scale(2));
        }
        UiIcon::Sidebar => {
            let r = scale(6);
            RoundRect(hdc, cx - r, cy - r, cx + r, cy + r, scale(2), scale(2));
            MoveToEx(hdc, cx - scale(2), cy - r, 0);
            LineTo(hdc, cx - scale(2), cy + r);
        }
        UiIcon::Fullscreen => {
            let r = scale(5);
            let k = scale(3);
            MoveToEx(hdc, cx - r, cy - r + k, 0);
            LineTo(hdc, cx - r, cy - r);
            LineTo(hdc, cx - r + k, cy - r);
            MoveToEx(hdc, cx + r - k, cy - r, 0);
            LineTo(hdc, cx + r, cy - r);
            LineTo(hdc, cx + r, cy - r + k);
            MoveToEx(hdc, cx - r, cy + r - k, 0);
            LineTo(hdc, cx - r, cy + r);
            LineTo(hdc, cx - r + k, cy + r);
            MoveToEx(hdc, cx + r - k, cy + r, 0);
            LineTo(hdc, cx + r, cy + r);
            LineTo(hdc, cx + r, cy + r - k);
        }
    }
    SelectObject(hdc, op);
    SelectObject(hdc, ob);
    DeleteObject(pen);
}

fn button_icon(id: i32) -> Option<UiIcon> {
    match id {
        ID_NAV_DASH => Some(UiIcon::Dashboard),
        ID_CAT_LAB | ID_REMOTE_BTN | ID_RM_RDP | ID_RM_DIRECT | ID_BROADCAST_BTN
        | ID_MENU_HW_HIST => Some(UiIcon::Monitor),
        ID_CAT_KELOLA | ID_MENU_APP_CTRL => Some(UiIcon::Sliders),
        ID_CAT_DIAG => Some(UiIcon::Grid),
        ID_CAT_AKTIV | ID_NAV_HISTORY | ID_DASH_SC_HIST => Some(UiIcon::Activity),
        ID_CAT_SISTEM => Some(UiIcon::Settings),
        ID_QUICK_ACT_BTN => Some(UiIcon::Zap),
        ID_INSTALLER_BTN | ID_EXPORT_BTN | ID_DASH_SC_INSTALL | ID_HIST_EXPORT_BTN
        | ID_RM_SAVE_SHOT => Some(UiIcon::Download),
        ID_REFRESH_BTN | ID_RESTART_BTN | ID_RM_SNAP | ID_RM_RESTART | ID_MON_SNAP_ALL_BTN
        | ID_SYS_OTA_BTN | ID_AUTOSYNC_BTN => Some(UiIcon::Refresh),
        ID_LOCK_BTN | ID_RM_LOCK | ID_DASH_SC_LOCK | ID_LAB_LOCK_ALL => Some(UiIcon::Lock),
        ID_UNLOCK_BTN | ID_RM_UNLOCK | ID_DASH_SC_UNLOCK | ID_LAB_UNLOCK_ALL => {
            Some(UiIcon::Unlock)
        }
        ID_WAKE_BTN | ID_SHUTDOWN_BTN | ID_WAKE_ALL_BTN | ID_SHUT_ALL_BTN | ID_RM_SHUT => {
            Some(UiIcon::Power)
        }
        ID_MSG_BTN | ID_RM_MSG | ID_SEND_FILE_BTN | ID_DASH_SC_FILE | ID_DASH_SC_MSG => {
            Some(UiIcon::Send)
        }
        ID_URL_BTN
        | ID_PORTAL_BTN
        | ID_PORTAL_BROWSER_BTN
        | ID_PORTAL_PUSH_BTN
        | ID_DASH_SC_PORTAL
        | ID_NAV_PORTAL
        | ID_MENU_MOBILE_PWA
        | ID_MENU_GUIDE => Some(UiIcon::Globe),
        ID_CLASS_MODE_BTN | ID_MENU_SCHEDULE => Some(UiIcon::Clock),
        ID_PORTAL_FOLDER_BTN | ID_BROWSE_BTN | ID_OPENLOG_BTN | ID_MENU_AUDIT => {
            Some(UiIcon::Folder)
        }
        ID_SYS_FIREWALL_BTN | ID_SYS_COPYKEY_BTN | ID_MENU_USERS | ID_MENU_ABOUT
        | ID_WEB_BLOCK_BTN | ID_INL_BLOCK_ON | ID_INL_BLOCK_OFF | ID_SET_SUB_BLOCK => {
            Some(UiIcon::Shield)
        }
        ID_NAV_MONITOR | ID_DASH_SC_MON | ID_MON_MAP_BTN | ID_LAB_VIEW_GRID | ID_LAB_VIEW_MAP => {
            Some(UiIcon::Grid)
        }
        ID_LAB_VIEW_TABLE | ID_PORTAL_SUB_TUGAS => Some(UiIcon::Monitor),
        ID_PORTAL_SUB_MATERI => Some(UiIcon::Send),
        ID_SET_SUB_INSTALL | ID_SET_COPY_INSTALL | ID_INL_PORTAL_SAVE | ID_SET_COPY_PS => {
            Some(UiIcon::Download)
        }
        ID_SET_SUB_SCHED => Some(UiIcon::Clock),
        ID_SET_SUB_SYS | ID_SET_CHANGE_PW => Some(UiIcon::Settings),
        ID_BLK_PRESET_SOC | ID_BLK_PRESET_GAME | ID_BLK_PRESET_AI => Some(UiIcon::Shield),
        _ => None,
    }
}

#[allow(clippy::too_many_arguments)]
unsafe fn draw_screen_preview(
    hdc: H,
    rc: Rect,
    frame: Option<&ScreenFrame>,
    is_online: bool,
    caption: &str,
    sub_caption: &str,
    f_med: H,
    f_micro: H,
) {
    let w = rc.right - rc.left;
    let h = rc.bottom - rc.top;
    if w <= 0 || h <= 0 {
        return;
    }
    if let Some(f) = frame {
        if !f.bgr.is_empty() && f.width > 0 && f.height > 0 {
            let bg_br = CreateSolidBrush(0x0013_1111);
            FillRect(hdc, &rc, bg_br);
            DeleteObject(bg_br);
            let fw = f.width as i64;
            let fh = f.height as i64;
            let (dw, dh) = if fw * (h as i64) >= fh * (w as i64) {
                let dw = w;
                let dh = ((fh * (w as i64)) / fw.max(1)).max(1) as i32;
                (dw, dh)
            } else {
                let dh = h;
                let dw = ((fw * (h as i64)) / fh.max(1)).max(1) as i32;
                (dw, dh)
            };
            let dx = rc.left + (w - dw) / 2;
            let dy = rc.top + (h - dh) / 2;
            let bih = BitmapInfoHeader {
                bi_size: std::mem::size_of::<BitmapInfoHeader>() as u32,
                bi_width: f.width as i32,
                bi_height: -(f.height as i32),
                bi_planes: 1,
                bi_bit_count: 24,
                bi_compression: 0,
                bi_size_image: 0,
                bi_x_pels_per_meter: 0,
                bi_y_pels_per_meter: 0,
                bi_clr_used: 0,
                bi_clr_important: 0,
            };
            SetStretchBltMode(hdc, 4);
            StretchDIBits(
                hdc,
                dx,
                dy,
                dw,
                dh,
                0,
                0,
                f.width as i32,
                f.height as i32,
                f.bgr.as_ptr(),
                &bih,
                0,
                SRCCOPY,
            );
            return;
        }
    }

    // Fallback matches .screen in InksLab-Desktop.html:
    // Online = vibrant blue gradient (#94cbff -> #536fe8 -> #3442a7); Offline = #a3acc2
    if is_online {
        let bands = 12;
        for i in 0..bands {
            let t_f = i as f32 / (bands - 1) as f32;
            let v = (39.0 + (11.0 - 39.0) * t_f) as u32;
            let bgr_col = ((v + 2) << 16) | (v << 8) | v;
            let by1 = rc.top + (h * i) / bands;
            let by2 = rc.top + (h * (i + 1)) / bands + 1;
            let br = CreateSolidBrush(bgr_col);
            FillRect(
                hdc,
                &Rect {
                    left: rc.left,
                    top: by1,
                    right: rc.right,
                    bottom: by2.min(rc.bottom),
                },
                br,
            );
            DeleteObject(br);
        }
    } else {
        let off_br = CreateSolidBrush(0x003F_3F3F); // #3F3F3F neutral offline
        FillRect(hdc, &rc, off_br);
        DeleteObject(off_br);
    }

    let cx = (rc.left + rc.right) / 2;
    let cy = (rc.top + rc.bottom) / 2 - scale(10);
    draw_icon_monitor(hdc, cx, cy, COL_WHITE);
    SetBkMode(hdc, 1);
    SetTextColor(hdc, COL_WHITE);
    SelectObject(hdc, f_med);
    let mut r1 = Rect {
        left: rc.left + scale(8),
        top: cy + scale(12),
        right: rc.right - scale(8),
        bottom: cy + scale(30),
    };
    DrawTextW(
        hdc,
        wide(caption).as_ptr(),
        -1,
        &mut r1,
        DT_CENTER | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS,
    );
    if !sub_caption.is_empty() {
        SelectObject(hdc, f_micro);
        let mut r2 = Rect {
            left: rc.left + scale(8),
            top: cy + scale(30),
            right: rc.right - scale(8),
            bottom: cy + scale(46),
        };
        DrawTextW(
            hdc,
            wide(sub_caption).as_ptr(),
            -1,
            &mut r2,
            DT_CENTER | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS,
        );
    }
}

unsafe fn draw_area_chart(hdc: H, rc: Rect, samples: &[(String, usize)], max_y: usize, f_micro: H) {
    if rc.right <= rc.left + scale(60) || rc.bottom <= rc.top + scale(50) {
        return;
    }
    let t = current_theme();
    let plot_l = rc.left + scale(34);
    let plot_r = rc.right - scale(14);
    let plot_t = rc.top + scale(8);
    let plot_b = rc.bottom - scale(24);
    let plot_w = (plot_r - plot_l).max(20);
    let plot_h = (plot_b - plot_t).max(20);
    let max_val = max_y.max(4);

    // 1. Horizontal dashed gridlines & Y-axis labels (0..max_val in 4 steps)
    let dash_pen = CreatePen(2, 1, t.line);
    let old_p = SelectObject(hdc, dash_pen);
    SelectObject(hdc, f_micro);
    SetTextColor(hdc, t.muted);
    for step in 0..=4 {
        let gy = plot_t + (plot_h * step) / 4;
        MoveToEx(hdc, plot_l, gy, 0);
        LineTo(hdc, plot_r, gy);
        let val = max_val - (max_val * step as usize) / 4;
        let mut yrc = Rect {
            left: rc.left,
            top: gy - scale(8),
            right: plot_l - scale(6),
            bottom: gy + scale(8),
        };
        DrawTextW(
            hdc,
            wide(&val.to_string()).as_ptr(),
            -1,
            &mut yrc,
            DT_RIGHT | DT_VCENTER | DT_SINGLELINE,
        );
    }
    SelectObject(hdc, old_p);
    DeleteObject(dash_pen);

    if samples.len() < 2 {
        return;
    }

    let n = samples.len();
    let step_x = plot_w as f64 / (n - 1) as f64;
    let mut ctrl_pts: Vec<Point> = Vec::with_capacity(n);
    for (i, (_, v)) in samples.iter().enumerate() {
        let px = plot_l + (i as f64 * step_x) as i32;
        let ratio = (*v as f64 / max_val as f64).clamp(0.0, 1.0);
        let py = plot_b - (plot_h as f64 * ratio) as i32;
        ctrl_pts.push(Point { x: px, y: py });
    }
    let smooth = smooth_curve_points(&ctrl_pts, 12);
    let mut poly = smooth.clone();
    poly.push(Point {
        x: plot_r,
        y: plot_b,
    });
    poly.push(Point {
        x: plot_l,
        y: plot_b,
    });

    // 2. Soft tinted area fill under smooth Bezier curve
    let no_pen = GetStockObject(8);
    let area_br = CreateSolidBrush(t.pale);
    let op1 = SelectObject(hdc, no_pen);
    let ob1 = SelectObject(hdc, area_br);
    Polygon(hdc, poly.as_ptr(), poly.len() as i32);
    SelectObject(hdc, ob1);
    DeleteObject(area_br);

    // 3. Crisp blue smooth curve stroke
    let line_pen = CreatePen(0, scale(2).max(2), t.blue);
    SelectObject(hdc, line_pen);
    for (i, pt) in smooth.iter().enumerate() {
        if i == 0 {
            MoveToEx(hdc, pt.x, pt.y, 0);
        } else {
            LineTo(hdc, pt.x, pt.y);
        }
    }

    // 4. White-center blue-bordered nodes + X-axis labels
    let node_br = CreateSolidBrush(t.surface);
    let ob2 = SelectObject(hdc, node_br);
    let nr = scale(4).max(3);
    SelectObject(hdc, f_micro);
    SetTextColor(hdc, t.muted);
    for (i, (lbl, _)) in samples.iter().enumerate() {
        let pt = ctrl_pts[i];
        Ellipse(hdc, pt.x - nr, pt.y - nr, pt.x + nr, pt.y + nr);
        let mut xrc = Rect {
            left: pt.x - scale(26),
            top: plot_b + scale(5),
            right: pt.x + scale(26),
            bottom: rc.bottom,
        };
        DrawTextW(
            hdc,
            wide(lbl).as_ptr(),
            -1,
            &mut xrc,
            DT_CENTER | DT_VCENTER | DT_SINGLELINE,
        );
    }
    SelectObject(hdc, ob2);
    SelectObject(hdc, op1);
    DeleteObject(node_br);
    DeleteObject(line_pen);
}

#[allow(clippy::too_many_arguments)]
unsafe fn draw_donut_chart(
    hdc: H,
    cx: i32,
    cy: i32,
    outer_r: i32,
    inner_r: i32,
    healthy: usize,
    warn: usize,
    offline: usize,
    hole_col: u32,
) {
    let t = current_theme();
    let total = (healthy + warn + offline).max(1) as f64;
    let left = cx - outer_r;
    let top = cy - outer_r;
    let right = cx + outer_r;
    let bottom = cy + outer_r;
    let no_pen = GetStockObject(8);
    let old_pen = SelectObject(hdc, no_pen);

    // Base ring track (offline / empty color)
    let track_col = t.line;
    let track_br = CreateSolidBrush(track_col);
    let old_br = SelectObject(hdc, track_br);
    Ellipse(hdc, left, top, right, bottom);
    DeleteObject(track_br);

    if healthy + warn > 0 {
        // GDI Pie draws counter-clockwise from (xr1, yr1) to (xr2, yr2).
        // We compute angles starting at top (-90 deg) going clockwise by swapping start/end.
        let mut cursor_deg = -90.0_f64;
        let slices = [
            (healthy as f64 / total * 360.0, t.blue),
            (warn as f64 / total * 360.0, t.orange),
        ];
        for (sweep, col) in slices {
            if sweep <= 0.5 {
                continue;
            }
            let br = CreateSolidBrush(col);
            SelectObject(hdc, br);
            if sweep >= 359.5 {
                Ellipse(hdc, left, top, right, bottom);
            } else {
                let start_rad = cursor_deg.to_radians();
                let end_rad = (cursor_deg + sweep).to_radians();
                let r_ext = (outer_r + 40) as f64;
                // Counter-clockwise from end to start = clockwise from start to end
                let xr1 = cx + (end_rad.cos() * r_ext) as i32;
                let yr1 = cy + (end_rad.sin() * r_ext) as i32;
                let xr2 = cx + (start_rad.cos() * r_ext) as i32;
                let yr2 = cy + (start_rad.sin() * r_ext) as i32;
                Pie(hdc, left, top, right, bottom, xr1, yr1, xr2, yr2);
            }
            DeleteObject(br);
            cursor_deg += sweep;
        }
    }

    // Inner hole
    let hole_br = CreateSolidBrush(hole_col);
    SelectObject(hdc, hole_br);
    Ellipse(hdc, cx - inner_r, cy - inner_r, cx + inner_r, cy + inner_r);
    SelectObject(hdc, old_br);
    SelectObject(hdc, old_pen);
    DeleteObject(hole_br);
}

unsafe fn draw_gauge_bar(hdc: H, rc: Rect, pct: u32, fill_col: u32, track_col: u32) {
    let h = (rc.bottom - rc.top).max(scale(6));
    let w = (rc.right - rc.left).max(scale(10));
    draw_rounded_box(hdc, rc, scale(4), track_col, None);
    let clamped = pct.min(100) as i32;
    if clamped > 0 {
        let fw = ((w * clamped) / 100).max(h);
        draw_rounded_box(
            hdc,
            Rect {
                left: rc.left,
                top: rc.top,
                right: (rc.left + fw).min(rc.right),
                bottom: rc.bottom,
            },
            h,
            fill_col,
            None,
        );
    }
}

unsafe fn draw_brand_emblem(hdc: H, x: i32, y: i32, sz: i32, pulse_bright: bool) {
    let t = current_theme();
    draw_rounded_box(
        hdc,
        Rect {
            left: x,
            top: y,
            right: x + sz,
            bottom: y + sz,
        },
        (sz * 24 / 100).max(scale(6)),
        t.blue,
        None,
    );

    // Clean white geometric "IL" monogram matching InksLab logo
    let stroke = (sz * 11 / 100).max(2);
    let pen = CreatePen(0, stroke, COL_WHITE);
    let old_pen = SelectObject(hdc, pen);
    let ix = x + sz * 31 / 100;
    let lx = x + sz * 50 / 100;
    let rx = x + sz * 70 / 100;
    let ty = y + sz * 29 / 100;
    let by = y + sz * 71 / 100;
    // "I"
    MoveToEx(hdc, ix, ty, 0);
    LineTo(hdc, ix, by);
    // "L"
    MoveToEx(hdc, lx, ty, 0);
    LineTo(hdc, lx, by);
    LineTo(hdc, rx, by);
    SelectObject(hdc, old_pen);
    DeleteObject(pen);

    // Live emerald-green status dot in top-right corner
    if pulse_bright {
        let no_pen = GetStockObject(8);
        let dot_br = CreateSolidBrush(t.green);
        let op = SelectObject(hdc, no_pen);
        let ob = SelectObject(hdc, dot_br);
        let dr = (sz * 8 / 100).max(2);
        let dx = x + sz * 73 / 100;
        let dy = y + sz * 28 / 100;
        Ellipse(hdc, dx - dr, dy - dr, dx + dr, dy + dr);
        SelectObject(hdc, ob);
        SelectObject(hdc, op);
        DeleteObject(dot_br);
    }
}

unsafe fn draw_search_magnifier(hdc: H, cx: i32, cy: i32, r: i32, color: u32) {
    let pen = CreatePen(0, scale(2).max(1), color);
    let hollow = GetStockObject(5);
    let old_p = SelectObject(hdc, pen);
    let old_b = SelectObject(hdc, hollow);
    Ellipse(hdc, cx - r, cy - r, cx + r, cy + r);
    let off = (r * 7) / 10;
    MoveToEx(hdc, cx + off, cy + off, 0);
    LineTo(hdc, cx + r + scale(4), cy + r + scale(4));
    SelectObject(hdc, old_p);
    SelectObject(hdc, old_b);
    DeleteObject(pen);
}

#[allow(dead_code)]
unsafe fn draw_folder_glyph(hdc: H, x: i32, y: i32, w: i32, h: i32, color: u32) {
    draw_rounded_box(
        hdc,
        Rect {
            left: x,
            top: y,
            right: x + w * 46 / 100,
            bottom: y + h * 45 / 100,
        },
        scale(3),
        color,
        None,
    );
    draw_rounded_box(
        hdc,
        Rect {
            left: x,
            top: y + h * 24 / 100,
            right: x + w,
            bottom: y + h,
        },
        scale(4),
        color,
        None,
    );
}

unsafe fn draw_chevron_down(hdc: H, cx: i32, cy: i32, sz: i32, color: u32) {
    let pen = CreatePen(0, scale(2).max(1), color);
    let old_p = SelectObject(hdc, pen);
    MoveToEx(hdc, cx - sz, cy - sz / 2, 0);
    LineTo(hdc, cx, cy + sz / 2);
    LineTo(hdc, cx + sz, cy - sz / 2);
    SelectObject(hdc, old_p);
    DeleteObject(pen);
}

// ============================================================================
// 100% CUSTOM OWNER-DRAWN PILL BUTTONS & CUSTOM DROPDOWN TRIGGER
// ============================================================================

#[allow(dead_code)]
#[derive(Copy, Clone)]
enum BtnVariant {
    PrimaryPill,
    SecondaryPill,
    SoftTintPill,
    SuccessSoftPill,
    WarningSoftPill,
    OutlinePill,
    DangerOutlinePill,
    DropdownPill,
    SegmentTab(i32),
    NavTab(u8),
    CatMenu(u8), // 1=Lab, 2=Kelola, 3=Diagnostik, 4=Aktivitas, 5=Sistem
    ToolIcon,
    AvatarCircle,
    GhostLink,
}

fn button_variant(id: i32) -> BtnVariant {
    match id {
        ID_REFRESH_BTN | ID_WAKE_BTN | ID_INSTALLER_BTN | ID_MODAL_OK | ID_PORTAL_BTN
        | ID_QUICK_ACT_BTN | ID_SEND_FILE_BTN | ID_DASH_SC_FILE | ID_INL_PORTAL_SAVE => {
            BtnVariant::PrimaryPill
        }
        ID_MODAL_ALT | ID_PORTAL_PUSH_BTN => BtnVariant::SecondaryPill,
        ID_UNLOCK_BTN
        | ID_PORTAL_BROWSER_BTN
        | ID_DASH_SC_UNLOCK
        | ID_LAB_UNLOCK_ALL
        | ID_INL_BLOCK_OFF
        | ID_WAKE_ALL_BTN => BtnVariant::SuccessSoftPill,
        ID_LOCK_BTN | ID_LAB_LOCK_ALL | ID_WEB_BLOCK_BTN | ID_RESTART_BTN | ID_SYS_SLEEP_BTN
        | ID_SYS_LOGOFF_BTN | ID_RM_LOCK => BtnVariant::WarningSoftPill,
        ID_BROWSE_BTN | ID_AUTOSYNC_BTN | ID_PING_BTN | ID_COPY_IP_BTN | ID_COPY_SPEC_BTN
        | ID_MSG_BTN | ID_URL_BTN | ID_CLASS_MODE_BTN | ID_PORTAL_COPY_BTN
        | ID_PORTAL_FOLDER_BTN | ID_SYS_FIREWALL_BTN | ID_SYS_COPYKEY_BTN | ID_SYS_OTA_BTN
        | ID_DASH_SC_INSTALL | ID_DASH_SC_MON | ID_DASH_SC_LOCK | ID_DASH_SC_MSG
        | ID_DASH_SC_PORTAL | ID_DASH_SC_HIST | ID_HIST_FLAG_BTN | ID_HIST_EXPORT_BTN
        | ID_MENU_APP_CTRL | ID_MENU_SCHEDULE | ID_MENU_HW_HIST | ID_MENU_AUDIT | ID_MENU_USERS
        | ID_MENU_ABOUT | ID_MENU_GUIDE | ID_MENU_MOBILE_PWA | ID_MON_MAP_BTN
        | ID_SET_COPY_INSTALL | ID_SET_COPY_PS | ID_LAB_BACK_ALL | ID_SET_MANAGE_LABS
        | ID_RENAME_LAB_BTN | ID_BLK_PRESET_SOC | ID_BLK_PRESET_GAME | ID_BLK_PRESET_AI
        | ID_SET_CHANGE_PW => {
            BtnVariant::SoftTintPill
        }
        ID_ABORT_BTN | ID_SHUT_ALL_BTN | ID_SHUTDOWN_BTN | ID_HIST_CLEAR_BTN | ID_INL_BLOCK_ON => {
            BtnVariant::DangerOutlinePill
        }
        ID_LAB_DROP_BTN | ID_DASH_PERIOD_BTN | ID_HIST_LAB_BTN => BtnVariant::DropdownPill,
        ID_TAB_ALL => BtnVariant::SegmentTab(0),
        ID_TAB_ONLINE => BtnVariant::SegmentTab(1),
        ID_TAB_OFFLINE => BtnVariant::SegmentTab(2),
        ID_TAB_ISSUE => BtnVariant::SegmentTab(3),
        ID_LAB_VIEW_GRID => BtnVariant::SegmentTab(10),
        ID_LAB_VIEW_TABLE => BtnVariant::SegmentTab(11),
        ID_LAB_VIEW_MAP => BtnVariant::SegmentTab(12),
        ID_PORTAL_SUB_TUGAS => BtnVariant::SegmentTab(20),
        ID_PORTAL_SUB_MATERI => BtnVariant::SegmentTab(21),
        ID_SET_SUB_INSTALL => BtnVariant::SegmentTab(30),
        ID_SET_SUB_BLOCK => BtnVariant::SegmentTab(31),
        ID_SET_SUB_SCHED => BtnVariant::SegmentTab(32),
        ID_SET_SUB_SYS => BtnVariant::SegmentTab(33),
        ID_NAV_DASH => BtnVariant::NavTab(0),
        ID_NAV_PORTAL => BtnVariant::NavTab(3),
        ID_NAV_MONITOR => BtnVariant::SoftTintPill,
        ID_MON_SNAP_ALL_BTN | ID_REMOTE_BTN | ID_RM_DIRECT | ID_BROADCAST_BTN => {
            BtnVariant::PrimaryPill
        }
        ID_RM_RDP | ID_RM_SNAP | ID_RM_MSG | ID_RM_SAVE_SHOT => BtnVariant::SoftTintPill,
        ID_RM_UNLOCK => BtnVariant::SuccessSoftPill,
        ID_RM_RESTART | ID_RM_SHUT => BtnVariant::DangerOutlinePill,
        ID_RM_CLOSE => BtnVariant::OutlinePill,
        ID_CAT_LAB => BtnVariant::NavTab(1),
        ID_CAT_DIAG => BtnVariant::NavTab(5),
        ID_CAT_KELOLA => BtnVariant::NavTab(2),
        ID_CAT_AKTIV => BtnVariant::NavTab(6),
        ID_CAT_SISTEM => BtnVariant::NavTab(4),
        ID_TOP_SEARCH_BTN | ID_THEME_BTN | ID_TOP_BELL_BTN | ID_DASH_HEALTH_BTN
        | ID_FULLSCREEN_BTN => BtnVariant::ToolIcon,
        ID_LAYOUT_TOGGLE_BTN => BtnVariant::SoftTintPill,
        ID_TOP_AVATAR_BTN => BtnVariant::AvatarCircle,
        ID_DASH_ALL_PC_BTN | ID_DASH_ALERT_ALL_BTN | ID_DASH_TOP_BTN => BtnVariant::GhostLink,
        _ => BtnVariant::OutlinePill,
    }
}

unsafe fn draw_pill_button(dis: &DrawItemStruct, modal_hover: i32) {
    let hdc = dis.hdc;
    let rc = dis.rc_item;
    let id = dis.ctl_id as i32;
    let w = rc.right - rc.left;
    let h = rc.bottom - rc.top;
    if w <= 0 || h <= 0 {
        return;
    }

    let mem_dc = CreateCompatibleDC(hdc);
    let mem_bmp = CreateCompatibleBitmap(hdc, w, h);
    let old_bmp = SelectObject(mem_dc, mem_bmp);

    let (
        main_hover,
        active_filter,
        active_page,
        auto_sync_on,
        dark_mode,
        warn_cnt,
        f_med,
        f_reg,
        f_micro,
    ) = STATE.with(|st| {
        let s = st.borrow();
        (
            s.hovered_btn,
            s.filter_mode,
            s.active_page,
            s.auto_sync,
            s.dark_mode,
            s.warning_pcs,
            s.font_medium,
            s.font_regular,
            s.font_micro,
        )
    });
    let _ = dark_mode;
    let t = current_theme();
    let (hover_t, click_t) = STATE.with(|st| {
        let s = st.borrow();
        let ht = s.btn_anim.get(&id).copied().unwrap_or(0.0);
        let ct = if s.btn_click_id == id {
            s.btn_click_anim
        } else {
            0.0
        };
        (ht, ct)
    });

    let hovered_id = if modal_hover != 0 {
        modal_hover
    } else {
        main_hover
    };
    let is_disabled = (dis.item_state & ODS_DISABLED) != 0;
    let is_pressed = (dis.item_state & ODS_SELECTED) != 0;
    let is_hovered = hovered_id == id && !is_disabled;
    let variant = button_variant(id);

    let parent_bg = match id {
        ID_LAB_DROP_BTN | ID_QUICK_ACT_BTN | ID_INSTALLER_BTN | ID_DASH_SC_FILE
        | ID_DASH_SC_INSTALL | ID_DASH_SC_MON | ID_DASH_SC_LOCK | ID_DASH_SC_UNLOCK
        | ID_DASH_SC_MSG | ID_DASH_SC_PORTAL | ID_DASH_SC_HIST => t.bg,
        _ => match variant {
            BtnVariant::SegmentTab(_) => t.pale,
            _ => t.surface,
        },
    };
    let parent_br = CreateSolidBrush(parent_bg);
    FillRect(
        mem_dc,
        &Rect {
            left: 0,
            top: 0,
            right: w,
            bottom: h,
        },
        parent_br,
    );
    DeleteObject(parent_br);

    // Special Avatar button (top-right "AD" with consistent 8px squared radius)
    if matches!(variant, BtnVariant::AvatarCircle) {
        let av_col = t.blue;
        let pad = 2;
        draw_rounded_box(
            mem_dc,
            Rect {
                left: pad,
                top: pad,
                right: w - pad,
                bottom: h - pad,
            },
            scale(8),
            av_col,
            None,
        );

        SetBkMode(mem_dc, 1);
        SetTextColor(mem_dc, COL_WHITE);
        SelectObject(mem_dc, f_micro);
        let mut trc = Rect {
            left: 0,
            top: 0,
            right: w,
            bottom: h,
        };
        DrawTextW(
            mem_dc,
            wide("AD").as_ptr(),
            -1,
            &mut trc,
            DT_CENTER | DT_VCENTER | DT_SINGLELINE,
        );
        BitBlt(hdc, rc.left, rc.top, w, h, mem_dc, 0, 0, SRCCOPY);
        SelectObject(mem_dc, old_bmp);
        DeleteObject(mem_bmp);
        DeleteDC(mem_dc);
        return;
    }

    // Special ToolIcon buttons (Search, Theme Sun/Moon, Bell, Health arrow)
    if matches!(variant, BtnVariant::ToolIcon) {
        if is_hovered {
            draw_rounded_box(
                mem_dc,
                Rect {
                    left: 1,
                    top: 1,
                    right: w - 1,
                    bottom: h - 1,
                },
                scale(8),
                t.pale,
                None,
            );
        }
        let icon_col = if is_hovered { t.brand_accent } else { t.muted };
        let cx = w / 2;
        let cy = h / 2;
        match id {
            ID_TOP_SEARCH_BTN => {
                draw_search_magnifier(mem_dc, cx - scale(1), cy - scale(1), scale(5), icon_col)
            }
            ID_THEME_BTN => draw_icon_sun_moon(mem_dc, cx, cy, icon_col, dark_mode),
            ID_TOP_BELL_BTN => draw_icon_bell(mem_dc, cx, cy, icon_col, warn_cnt > 0),
            ID_LAYOUT_TOGGLE_BTN => draw_ui_icon(mem_dc, UiIcon::Sidebar, cx, cy, icon_col),
            ID_FULLSCREEN_BTN => draw_ui_icon(mem_dc, UiIcon::Fullscreen, cx, cy, icon_col),
            ID_DASH_HEALTH_BTN => {
                let p = CreatePen(0, scale(2).max(1), icon_col);
                let op = SelectObject(mem_dc, p);
                let r = scale(4);
                MoveToEx(mem_dc, cx - r, cy + r, 0);
                LineTo(mem_dc, cx + r, cy - r);
                MoveToEx(mem_dc, cx - scale(1), cy - r, 0);
                LineTo(mem_dc, cx + r, cy - r);
                LineTo(mem_dc, cx + r, cy + scale(1));
                SelectObject(mem_dc, op);
                DeleteObject(p);
            }
            _ => {}
        }
        BitBlt(hdc, rc.left, rc.top, w, h, mem_dc, 0, 0, SRCCOPY);
        SelectObject(mem_dc, old_bmp);
        DeleteObject(mem_bmp);
        DeleteDC(mem_dc);
        return;
    }

    let soft_hov = if t.dark { 0x0038_3636 } else { 0x00E4_E2E2 };
    let (norm_fill, hov_fill, border_col, norm_txt, hov_txt, use_bold_font) =
        if id == ID_AUTOSYNC_BTN {
            if auto_sync_on {
                (t.green_bg, t.green, None, t.green, COL_WHITE, true)
            } else {
                (t.orange_bg, t.orange, None, t.orange, COL_WHITE, true)
            }
        } else {
            match variant {
                BtnVariant::NavTab(p_idx) => {
                    if active_page == p_idx {
                        (t.blue, t.blue_hover, None, COL_WHITE, COL_WHITE, true)
                    } else {
                        (t.surface, t.pale, None, t.muted, t.text, false)
                    }
                }
                BtnVariant::CatMenu(cat_idx) => {
                    let active = match cat_idx {
                        1 => active_page == 1 || active_page == 5,
                        2 => active_page == 2 || active_page == 3,
                        5 => active_page == 4,
                        _ => false,
                    };
                    if active {
                        (t.blue, t.blue_hover, None, COL_WHITE, COL_WHITE, true)
                    } else {
                        (t.surface, t.pale, None, t.muted, t.text, false)
                    }
                }
                BtnVariant::GhostLink => (t.surface, t.pale, None, t.text, t.text, true),
                BtnVariant::PrimaryPill => {
                    if is_disabled {
                        (t.pale, t.pale, None, t.muted, t.muted, false)
                    } else {
                        (t.blue, t.blue_hover, None, COL_WHITE, COL_WHITE, true)
                    }
                }
                BtnVariant::SecondaryPill => {
                    if is_disabled {
                        (t.pale, t.pale, None, t.muted, t.muted, false)
                    } else {
                        (
                            COL_SECONDARY,
                            COL_SECONDARY_DARK,
                            None,
                            COL_WHITE,
                            COL_WHITE,
                            true,
                        )
                    }
                }
                BtnVariant::SoftTintPill => {
                    if is_disabled {
                        (t.bg, t.bg, None, t.muted, t.muted, false)
                    } else {
                        (
                            t.pale,
                            soft_hov,
                            if hover_t > 0.2 { Some(t.line) } else { None },
                            t.text,
                            t.text,
                            true,
                        )
                    }
                }
                BtnVariant::SuccessSoftPill => {
                    if is_disabled {
                        (t.bg, t.bg, None, t.muted, t.muted, false)
                    } else {
                        (t.green_bg, t.green, None, t.green, COL_WHITE, true)
                    }
                }
                BtnVariant::WarningSoftPill => {
                    if is_disabled {
                        (t.bg, t.bg, None, t.muted, t.muted, false)
                    } else {
                        (t.orange_bg, t.orange, None, t.orange, COL_WHITE, true)
                    }
                }
                BtnVariant::DropdownPill => (
                    if id == ID_DASH_PERIOD_BTN {
                        t.surface_alt
                    } else {
                        t.surface
                    },
                    t.pale,
                    Some(t.line),
                    t.text,
                    t.text,
                    false,
                ),
                BtnVariant::OutlinePill => {
                    if is_disabled {
                        (t.bg, t.bg, None, t.muted, t.muted, false)
                    } else {
                        (t.surface_alt, soft_hov, Some(t.line), t.text, t.text, true)
                    }
                }
                BtnVariant::DangerOutlinePill => {
                    if is_disabled {
                        (t.bg, t.bg, None, t.muted, t.muted, false)
                    } else {
                        (t.red_bg, t.red, None, t.red, COL_WHITE, true)
                    }
                }
                BtnVariant::SegmentTab(tab_idx) => {
                    let active = STATE.with(|st| {
                        let s = st.borrow();
                        match tab_idx {
                            0..=3 => s.filter_mode == tab_idx,
                            10..=12 => s.lab_view_mode as i32 == tab_idx - 10,
                            20..=21 => s.portal_subtab as i32 == tab_idx - 20,
                            30..=33 => s.settings_subtab as i32 == tab_idx - 30,
                            _ => active_filter == tab_idx,
                        }
                    });
                    if active {
                        (t.blue, t.blue_hover, None, COL_WHITE, COL_WHITE, true)
                    } else {
                        (t.pale, soft_hov, None, t.muted, t.text, false)
                    }
                }
                BtnVariant::ToolIcon | BtnVariant::AvatarCircle => {
                    (t.surface, t.pale, None, t.muted, t.text, false)
                }
            }
        };

    let ease_h = if is_pressed {
        1.0
    } else {
        hover_t * (2.0 - hover_t)
    };
    let anim_fill = lerp_color(norm_fill, hov_fill, ease_h);
    let text_col = lerp_color(norm_txt, hov_txt, ease_h);
    let final_fill = if click_t > 0.05 && !is_disabled {
        lerp_color(anim_fill, t.brand_accent, click_t * 0.18)
    } else {
        anim_fill
    };
    let press_dy = if is_pressed || click_t > 0.35 { 1 } else { 0 };
    let pill_rc = Rect {
        left: 1,
        top: 1 + press_dy,
        right: w - 1,
        bottom: h - 1,
    };
    let radius = scale(8);
    draw_rounded_box(mem_dc, pill_rc, radius, final_fill, border_col);

    let mut buf = [0u16; 128];
    GetWindowTextW(dis.hwnd_item, buf.as_mut_ptr(), buf.len() as i32);
    let label = text(&buf);
    let w_label = wide(&label);

    SetBkMode(mem_dc, 1);
    SetTextColor(mem_dc, text_col);
    let chosen_font = if use_bold_font { f_med } else { f_reg };
    SelectObject(mem_dc, chosen_font);

    if matches!(variant, BtnVariant::DropdownPill) {
        let mut text_rc = Rect {
            left: scale(13),
            top: 0,
            right: w - scale(24),
            bottom: h,
        };
        DrawTextW(
            mem_dc,
            w_label.as_ptr(),
            -1,
            &mut text_rc,
            DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS,
        );
        draw_chevron_down(mem_dc, w - scale(14), h / 2, scale(3), t.muted);
    } else if matches!(variant, BtnVariant::CatMenu(_)) {
        if let Some(ico) = button_icon(id) {
            draw_ui_icon(mem_dc, ico, scale(15), h / 2, text_col);
        }
        let mut text_rc = Rect {
            left: scale(24),
            top: 0,
            right: w - scale(18),
            bottom: h,
        };
        DrawTextW(
            mem_dc,
            w_label.as_ptr(),
            -1,
            &mut text_rc,
            DT_CENTER | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS,
        );
        draw_chevron_down(mem_dc, w - scale(12), h / 2 + 1, scale(3), text_col);
    } else if let Some(ico) = button_icon(id) {
        let ico_x = scale(12);
        draw_ui_icon(mem_dc, ico, ico_x, h / 2 + press_dy, text_col);
        let mut text_rc = Rect {
            left: ico_x + scale(10),
            top: press_dy,
            right: w - scale(6),
            bottom: h,
        };
        DrawTextW(
            mem_dc,
            w_label.as_ptr(),
            -1,
            &mut text_rc,
            DT_CENTER | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS,
        );
    } else {
        let mut text_rc = Rect {
            left: scale(6),
            top: press_dy,
            right: w - scale(6),
            bottom: h,
        };
        DrawTextW(
            mem_dc,
            w_label.as_ptr(),
            -1,
            &mut text_rc,
            DT_CENTER | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS,
        );
    }

    BitBlt(hdc, rc.left, rc.top, w, h, mem_dc, 0, 0, SRCCOPY);
    SelectObject(mem_dc, old_bmp);
    DeleteObject(mem_bmp);
    DeleteDC(mem_dc);
}

// ============================================================================
// 100% CUSTOM ROUNDED DROPDOWN POPUP (PENGGANTI COMBOBOX DEFAULT WINDOWS)
// ============================================================================

fn open_flyout_menu(w: H, trigger_id: i32, entries: &[(&str, i32)], active_idx: usize) {
    unsafe {
        let (old, prev_trig) = STATE.with(|st| {
            let s = st.borrow();
            (s.dropdown.hwnd, s.dropdown.trigger_id)
        });
        if old != 0 {
            DestroyWindow(old);
            STATE.with(|st| {
                let mut s = st.borrow_mut();
                s.dropdown.hwnd = 0;
                s.dropdown.trigger_id = 0;
            });
            if prev_trig == trigger_id {
                return;
            }
        }

        let trigger = GetDlgItem(w, trigger_id);
        if trigger == 0 {
            return;
        }
        let mut trc = Rect::default();
        GetWindowRect(trigger, &mut trc);

        let items: Vec<String> = entries.iter().map(|(l, _)| (*l).to_string()).collect();
        let actions: Vec<i32> = entries.iter().map(|(_, a)| *a).collect();
        let (inst, hand_cur) = STATE.with(|st| {
            let s = st.borrow();
            (s.instance, s.cursor_hand)
        });

        let item_h = scale(36);
        let pad_y = scale(8);
        let pop_w = if trigger_id == ID_BROADCAST_BTN {
            scale(336)
        } else {
            (trc.right - trc.left).max(scale(224))
        };
        let pop_h = (items.len().min(9) as i32) * item_h + pad_y * 2;
        let scr_w = GetSystemMetrics(0);
        let mut pop_x = trc.left;
        if pop_x + pop_w > scr_w - scale(12) {
            pop_x = (trc.right - pop_w).max(scale(12));
        }

        STATE.with(|st| {
            let mut s = st.borrow_mut();
            s.dropdown.owner = w;
            s.dropdown.trigger_id = trigger_id;
            s.dropdown.items = items;
            s.dropdown.actions = actions;
            s.dropdown.selected_idx = active_idx;
            s.dropdown.hover_idx = None;
        });

        let cls = wide("InksLabDropdownPopup");
        let popup = CreateWindowExW(
            WS_EX_TOPMOST | WS_EX_TOOLWINDOW,
            cls.as_ptr(),
            wide("").as_ptr(),
            WS_POPUP,
            pop_x,
            trc.bottom + scale(4),
            pop_w,
            pop_h,
            w,
            0,
            inst,
            0,
        );
        if popup != 0 {
            let rgn = CreateRoundRectRgn(0, 0, pop_w + 1, pop_h + 1, scale(10), scale(10));
            if rgn != 0 {
                SetWindowRgn(popup, rgn, 1);
            }
            STATE.with(|st| st.borrow_mut().dropdown.hwnd = popup);
            SetCursor(hand_cur);
            ShowWindow(popup, 5);
            UpdateWindow(popup);
        }
    }
}

fn open_lab_dropdown(w: H) {
    unsafe {
        let (old, prev_trig) = STATE.with(|st| {
            let s = st.borrow();
            (s.dropdown.hwnd, s.dropdown.trigger_id)
        });
        if old != 0 {
            DestroyWindow(old);
            STATE.with(|st| {
                let mut s = st.borrow_mut();
                s.dropdown.hwnd = 0;
                s.dropdown.trigger_id = 0;
            });
            if prev_trig == ID_LAB_DROP_BTN {
                return;
            }
        }

        let trigger = GetDlgItem(w, ID_LAB_DROP_BTN);
        if trigger == 0 {
            return;
        }
        let mut trc = Rect::default();
        GetWindowRect(trigger, &mut trc);

        let mut items = vec!["Semua Lab".to_string()];
        let (labs, cur_lab, inst, hand_cur) = STATE.with(|st| {
            let s = st.borrow();
            (
                s.labs.clone(),
                s.selected_lab.clone(),
                s.instance,
                s.cursor_hand,
            )
        });
        items.extend(labs);

        let sel_idx = if cur_lab.is_empty() {
            0
        } else {
            items
                .iter()
                .position(|x| x.eq_ignore_ascii_case(&cur_lab))
                .unwrap_or(0)
        };

        let item_h = scale(36);
        let pad_y = scale(8);
        let pop_w = (trc.right - trc.left).max(scale(190));
        let pop_h = (items.len().min(8) as i32) * item_h + pad_y * 2;

        STATE.with(|st| {
            let mut s = st.borrow_mut();
            s.dropdown.owner = w;
            s.dropdown.trigger_id = ID_LAB_DROP_BTN;
            s.dropdown.items = items;
            s.dropdown.actions.clear();
            s.dropdown.selected_idx = sel_idx;
            s.dropdown.hover_idx = Some(sel_idx);
        });

        let cls = wide("InksLabDropdownPopup");
        let popup = CreateWindowExW(
            WS_EX_TOPMOST | WS_EX_TOOLWINDOW,
            cls.as_ptr(),
            wide("").as_ptr(),
            WS_POPUP,
            trc.left,
            trc.bottom + scale(4),
            pop_w,
            pop_h,
            w,
            0,
            inst,
            0,
        );
        if popup != 0 {
            let rgn = CreateRoundRectRgn(0, 0, pop_w + 1, pop_h + 1, scale(10), scale(10));
            if rgn != 0 {
                SetWindowRgn(popup, rgn, 1);
            }
            STATE.with(|st| st.borrow_mut().dropdown.hwnd = popup);
            SetCursor(hand_cur);
            ShowWindow(popup, 5);
            UpdateWindow(popup);
        }
    }
}

unsafe extern "system" fn dropdown_proc(w: H, m: u32, a: usize, b: H) -> H {
    match m {
        WM_ERASEBKGND => return 1,
        WM_PAINT => {
            let mut ps = PaintStruct {
                hdc: 0,
                erase: 0,
                rc_paint: Rect::default(),
                restore: 0,
                inc_update: 0,
                rgb_reserved: [0; 32],
            };
            let hdc = BeginPaint(w, &mut ps);
            if hdc != 0 {
                let mut rc = Rect::default();
                GetClientRect(w, &mut rc);
                let cw = rc.right - rc.left;
                let ch = rc.bottom - rc.top;
                let mem_dc = CreateCompatibleDC(hdc);
                let mem_bmp = CreateCompatibleBitmap(hdc, cw, ch);
                let old_bmp = SelectObject(mem_dc, mem_bmp);

                let t = current_theme();
                draw_rounded_box(mem_dc, rc, scale(10), t.surface, None);
                SetBkMode(mem_dc, 1);

                let (items, actions, sel_idx, hov_idx, f_reg, f_med) = STATE.with(|st| {
                    let s = st.borrow();
                    (
                        s.dropdown.items.clone(),
                        s.dropdown.actions.clone(),
                        s.dropdown.selected_idx,
                        s.dropdown.hover_idx,
                        s.font_regular,
                        s.font_medium,
                    )
                });
                let is_action_menu = !actions.is_empty();

                let item_h = scale(36);
                let pad_y = scale(8);
                for (i, label) in items.iter().enumerate() {
                    let top = pad_y + i as i32 * item_h;
                    let irc = Rect {
                        left: scale(8),
                        top: top + scale(2),
                        right: cw - scale(8),
                        bottom: top + item_h - scale(2),
                    };
                    let is_sel = i == sel_idx;
                    let is_hov = hov_idx == Some(i);
                    let fg = if is_sel {
                        draw_rounded_box(mem_dc, irc, scale(8), t.blue, None);
                        SelectObject(mem_dc, f_med);
                        COL_WHITE
                    } else if is_hov {
                        draw_rounded_box(mem_dc, irc, scale(8), t.pale, None);
                        SelectObject(mem_dc, f_med);
                        t.brand_accent
                    } else {
                        SelectObject(mem_dc, f_reg);
                        t.text
                    };
                    SetTextColor(mem_dc, fg);
                    let mut left_pad = scale(12);
                    if let Some(&act_id) = actions.get(i) {
                        let ico = button_icon(act_id).unwrap_or(UiIcon::Monitor);
                        draw_ui_icon(
                            mem_dc,
                            ico,
                            irc.left + scale(15),
                            (irc.top + irc.bottom) / 2,
                            fg,
                        );
                        left_pad = scale(30);
                    }
                    let mut trc = Rect {
                        left: irc.left + left_pad,
                        top: irc.top,
                        right: irc.right - scale(10),
                        bottom: irc.bottom,
                    };
                    let display = if is_sel && !is_action_menu {
                        format!("✓  {label}")
                    } else {
                        label.clone()
                    };
                    DrawTextW(
                        mem_dc,
                        wide(&display).as_ptr(),
                        -1,
                        &mut trc,
                        DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS,
                    );
                }

                BitBlt(hdc, 0, 0, cw, ch, mem_dc, 0, 0, SRCCOPY);
                SelectObject(mem_dc, old_bmp);
                DeleteObject(mem_bmp);
                DeleteDC(mem_dc);
                EndPaint(w, &ps);
            }
            return 0;
        }
        WM_MOUSEMOVE => {
            let y = ((b >> 16) & 0xFFFF) as i16 as i32;
            let pad_y = scale(8);
            let item_h = scale(36);
            let idx = if y >= pad_y {
                Some(((y - pad_y) / item_h) as usize)
            } else {
                None
            };
            let changed = STATE.with(|st| {
                let mut s = st.borrow_mut();
                let valid_idx = idx.filter(|&i| i < s.dropdown.items.len());
                if s.dropdown.hover_idx != valid_idx {
                    s.dropdown.hover_idx = valid_idx;
                    true
                } else {
                    false
                }
            });
            if changed {
                InvalidateRect(w, 0, 0);
            }
            return 0;
        }
        WM_LBUTTONDOWN => {
            let y = ((b >> 16) & 0xFFFF) as i16 as i32;
            let pad_y = scale(8);
            let item_h = scale(36);
            if y >= pad_y {
                let idx = ((y - pad_y) / item_h) as usize;
                let (owner, chosen, act_opt) = STATE.with(|st| {
                    let s = st.borrow();
                    (
                        s.dropdown.owner,
                        s.dropdown.items.get(idx).cloned(),
                        s.dropdown.actions.get(idx).copied(),
                    )
                });
                STATE.with(|st| {
                    let mut s = st.borrow_mut();
                    s.dropdown.hwnd = 0;
                    s.dropdown.trigger_id = 0;
                });
                DestroyWindow(w);
                if let Some(act_id) = act_opt {
                    command(owner, act_id, 0);
                    return 0;
                } else if let Some(lab_label) = chosen {
                    STATE.with(|st| {
                        let mut s = st.borrow_mut();
                        if idx == 0 {
                            s.selected_lab.clear();
                        } else {
                            s.selected_lab = lab_label.clone();
                        }
                    });
                    set_text(owner, ID_LAB_DROP_BTN, &lab_label);
                    refresh(owner, false);
                    return 0;
                }
            }
            STATE.with(|st| {
                let mut s = st.borrow_mut();
                s.dropdown.hwnd = 0;
                s.dropdown.trigger_id = 0;
            });
            DestroyWindow(w);
            return 0;
        }
        WM_ACTIVATE => {
            if (a & 0xFFFF) == 0 {
                // WA_INACTIVE -> tutup popup otomatis saat klik di luar
                STATE.with(|st| st.borrow_mut().dropdown.hwnd = 0);
                DestroyWindow(w);
                return 0;
            }
        }
        _ => return DefWindowProcW(w, m, a, b),
    }
    0
}

// ============================================================================
// 100% CUSTOM OWNER-DRAWN TABLE CANVAS (PENGGANTI SYSLISTVIEW32 DEFAULT OS)
// ============================================================================

const TABLE_COLS: [(&str, i32, u32); 11] = [
    ("Komputer", 122, DT_LEFT),
    ("Ruang Lab", 104, DT_LEFT),
    ("Pengguna", 88, DT_LEFT),
    ("Status", 118, DT_LEFT),
    ("Alamat IP", 112, DT_LEFT),
    ("CPU", 56, DT_RIGHT),
    ("RAM", 96, DT_RIGHT),
    ("Disk C", 94, DT_RIGHT),
    ("Periferal", 104, DT_LEFT),
    ("OS / Via", 114, DT_LEFT),
    ("Uptime", 82, DT_LEFT),
];

fn compute_col_rects(table_w: i32) -> Vec<(i32, i32)> {
    let base_sum: i32 = TABLE_COLS.iter().map(|c| scale(c.1)).sum();
    let avail = (table_w - scale(12)).max(scale(400));
    let mut out = Vec::with_capacity(TABLE_COLS.len());
    let mut x = 0;
    for (i, &(_, w_px, _)) in TABLE_COLS.iter().enumerate() {
        let sw = scale(w_px);
        let cw = if i == TABLE_COLS.len() - 1 {
            (avail - x).max(scale(60))
        } else {
            (sw * avail) / base_sum.max(1)
        };
        out.push((x, cw));
        x += cw;
    }
    out
}

fn paint_custom_table(w: H) {
    unsafe {
        let mut ps = PaintStruct {
            hdc: 0,
            erase: 0,
            rc_paint: Rect::default(),
            restore: 0,
            inc_update: 0,
            rgb_reserved: [0; 32],
        };
        let hdc = BeginPaint(w, &mut ps);
        if hdc == 0 {
            return;
        }
        let mut rc = Rect::default();
        GetClientRect(w, &mut rc);
        let cw = rc.right - rc.left;
        let ch = rc.bottom - rc.top;
        if cw <= 0 || ch <= 0 {
            EndPaint(w, &ps);
            return;
        }

        let mem_dc = CreateCompatibleDC(hdc);
        let mem_bmp = CreateCompatibleBitmap(hdc, cw, ch);
        let old_bmp = SelectObject(mem_dc, mem_bmp);

        let t = current_theme();
        let surf_br = CreateSolidBrush(t.surface);
        FillRect(mem_dc, &rc, surf_br);
        DeleteObject(surf_br);

        let (
            active_page,
            rows,
            sel_idx,
            hov_row,
            scroll_off,
            sort_col,
            sort_asc,
            f_reg,
            f_med,
            f_micro,
        ) = STATE.with(|st| {
            let s = st.borrow();
            (
                s.active_page,
                s.rows.clone(),
                s.selected_idx,
                s.hover_row,
                s.scroll_offset,
                s.sort_col,
                s.sort_asc,
                s.font_regular,
                s.font_medium,
                s.font_micro,
            )
        });

        let header_h = scale(34);
        let row_h = scale(38);
        SetBkMode(mem_dc, 1);

        // 1. Header Bar Modern (borderless squared strip)
        draw_rounded_box(
            mem_dc,
            Rect {
                left: 0,
                top: 0,
                right: cw,
                bottom: header_h,
            },
            scale(8),
            t.surface_alt,
            None,
        );

        // Pada Dashboard (Page 0), tampilkan 5 kolom lapang persis referensi:
        // Komputer | Lab | Status | CPU | RAM
        if active_page == 0 {
            let d_cols: [(&str, i32, i32); 5] = [
                ("Komputer", 0, cw * 26 / 100),
                ("Lab", cw * 26 / 100, cw * 18 / 100),
                ("Status", cw * 44 / 100, cw * 22 / 100),
                ("CPU", cw * 66 / 100, cw * 16 / 100),
                ("RAM", cw * 82 / 100, cw - cw * 82 / 100),
            ];
            SelectObject(mem_dc, f_micro);
            SetTextColor(mem_dc, t.muted);
            for (title, cx, col_w) in d_cols {
                let mut hrc = Rect {
                    left: cx + scale(10),
                    top: 0,
                    right: cx + col_w - scale(8),
                    bottom: header_h,
                };
                DrawTextW(
                    mem_dc,
                    wide(title).as_ptr(),
                    -1,
                    &mut hrc,
                    DT_LEFT | DT_VCENTER | DT_SINGLELINE,
                );
            }

            let body_top = header_h + scale(4);
            let visible_rows = ((ch - body_top) / row_h).max(1) as usize;
            if rows.is_empty() {
                SelectObject(mem_dc, f_reg);
                SetTextColor(mem_dc, t.muted);
                let mut erc = Rect {
                    left: scale(20),
                    top: body_top + scale(20),
                    right: cw - scale(20),
                    bottom: ch - scale(20),
                };
                DrawTextW(
                    mem_dc,
                    wide("Belum ada komputer terhubung. Klik 'Aksi cepat' untuk memasang Agent di PC siswa.")
                        .as_ptr(),
                    -1,
                    &mut erc,
                    DT_CENTER | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS,
                );
            } else {
                let end_idx = (scroll_off + visible_rows + 1).min(rows.len());
                for (vis_i, row_idx) in (scroll_off..end_idx).enumerate() {
                    let r = &rows[row_idx];
                    let y = body_top + vis_i as i32 * row_h;
                    if y >= ch {
                        break;
                    }
                    let r_rc = Rect {
                        left: 0,
                        top: y + 1,
                        right: cw - scale(6),
                        bottom: y + row_h - 1,
                    };
                    if sel_idx == Some(row_idx) {
                        draw_rounded_box(mem_dc, r_rc, scale(8), t.pale, None);
                    } else if hov_row == Some(row_idx) || !row_idx.is_multiple_of(2) {
                        draw_rounded_box(mem_dc, r_rc, scale(8), t.surface_alt, None);
                    }

                    // Col 0: Monitor icon + PC name
                    let (_, x0, w0) = d_cols[0];
                    draw_ui_icon(
                        mem_dc,
                        UiIcon::Monitor,
                        x0 + scale(18),
                        y + row_h / 2,
                        if r.is_online { t.text } else { t.muted },
                    );
                    SelectObject(mem_dc, f_med);
                    SetTextColor(mem_dc, t.text);
                    let mut r0 = Rect {
                        left: x0 + scale(32),
                        top: y,
                        right: x0 + w0 - scale(8),
                        bottom: y + row_h,
                    };
                    DrawTextW(
                        mem_dc,
                        wide(&r.pc).as_ptr(),
                        -1,
                        &mut r0,
                        DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS,
                    );

                    // Col 1: Lab
                    let (_, x1, w1) = d_cols[1];
                    SelectObject(mem_dc, f_reg);
                    SetTextColor(mem_dc, t.muted);
                    let mut r1 = Rect {
                        left: x1 + scale(10),
                        top: y,
                        right: x1 + w1 - scale(8),
                        bottom: y + row_h,
                    };
                    DrawTextW(
                        mem_dc,
                        wide(&r.lab).as_ptr(),
                        -1,
                        &mut r1,
                        DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS,
                    );

                    // Col 2: Status badge
                    let (_, x2, w2) = d_cols[2];
                    let (pbg, pfg, ptxt) = if r.is_online {
                        (t.green_bg, t.green, "● Online")
                    } else {
                        (t.gray_bg, t.muted, "● Offline")
                    };
                    let prc = Rect {
                        left: x2 + scale(8),
                        top: y + scale(7),
                        right: (x2 + scale(92)).min(x2 + w2 - scale(6)),
                        bottom: y + row_h - scale(7),
                    };
                    draw_rounded_box(mem_dc, prc, scale(8), pbg, None);
                    SelectObject(mem_dc, f_micro);
                    SetTextColor(mem_dc, pfg);
                    let mut trc = prc;
                    DrawTextW(
                        mem_dc,
                        wide(ptxt).as_ptr(),
                        -1,
                        &mut trc,
                        DT_CENTER | DT_VCENTER | DT_SINGLELINE,
                    );

                    // Col 3: CPU
                    let (_, x3, w3) = d_cols[3];
                    let cpu_s = if r.is_online && r.has_live_load {
                        format!("{}%", r.cpu_load)
                    } else {
                        "—".into()
                    };
                    SelectObject(mem_dc, f_reg);
                    SetTextColor(mem_dc, t.text);
                    let mut r3 = Rect {
                        left: x3 + scale(10),
                        top: y,
                        right: x3 + w3 - scale(8),
                        bottom: y + row_h,
                    };
                    DrawTextW(
                        mem_dc,
                        wide(&cpu_s).as_ptr(),
                        -1,
                        &mut r3,
                        DT_LEFT | DT_VCENTER | DT_SINGLELINE,
                    );

                    // Col 4: RAM
                    let (_, x4, w4) = d_cols[4];
                    let ram_s = format!("{} GB", r.ram_total_str);
                    SelectObject(mem_dc, f_reg);
                    SetTextColor(mem_dc, t.text);
                    let mut r4 = Rect {
                        left: x4 + scale(10),
                        top: y,
                        right: x4 + w4 - scale(8),
                        bottom: y + row_h,
                    };
                    DrawTextW(
                        mem_dc,
                        wide(&ram_s).as_ptr(),
                        -1,
                        &mut r4,
                        DT_LEFT | DT_VCENTER | DT_SINGLELINE,
                    );
                }
            }

            BitBlt(hdc, 0, 0, cw, ch, mem_dc, 0, 0, SRCCOPY);
            SelectObject(mem_dc, old_bmp);
            DeleteObject(mem_bmp);
            DeleteDC(mem_dc);
            EndPaint(w, &ps);
            return;
        }

        let col_rects = compute_col_rects(cw);

        for (i, &(title, _, align)) in TABLE_COLS.iter().enumerate() {
            let (cx, col_w) = col_rects[i];
            let is_sorted = i == sort_col;
            SelectObject(mem_dc, if is_sorted { f_med } else { f_micro });
            SetTextColor(mem_dc, if is_sorted { t.brand_accent } else { t.muted });
            let lbl = if is_sorted {
                format!("{title} {}", if sort_asc { "↑" } else { "↓" })
            } else {
                title.to_string()
            };
            let mut hrc = Rect {
                left: cx + scale(8),
                top: 0,
                right: cx + col_w - scale(8),
                bottom: header_h,
            };
            DrawTextW(
                mem_dc,
                wide(&lbl).as_ptr(),
                -1,
                &mut hrc,
                align | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS,
            );
        }

        // 2. Baris Data Kustom dengan Pill Badges & Modern Selection Indicator
        let body_top = header_h + scale(4);
        let visible_rows = ((ch - body_top) / row_h).max(1) as usize;

        if rows.is_empty() {
            SelectObject(mem_dc, f_reg);
            SetTextColor(mem_dc, t.muted);
            let mut erc = Rect {
                left: scale(20),
                top: body_top + scale(20),
                right: cw - scale(20),
                bottom: ch - scale(20),
            };
            DrawTextW(
                mem_dc,
                wide("Belum ada komputer terhubung. Klik 'Buat Installer' di kanan atas untuk memasang Agent di PC siswa.")
                    .as_ptr(),
                -1,
                &mut erc,
                DT_CENTER | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS,
            );
        } else {
            let end_idx = (scroll_off + visible_rows + 1).min(rows.len());
            let line_pen = CreatePen(0, 1, t.line);
            let old_pen = SelectObject(mem_dc, line_pen);

            for (vis_i, row_idx) in (scroll_off..end_idx).enumerate() {
                let r = &rows[row_idx];
                let y = body_top + vis_i as i32 * row_h;
                if y >= ch {
                    break;
                }
                let r_rc = Rect {
                    left: 0,
                    top: y + 1,
                    right: cw - scale(10),
                    bottom: y + row_h - 1,
                };
                let is_sel = sel_idx == Some(row_idx);
                let is_hov = hov_row == Some(row_idx);

                if is_sel {
                    draw_rounded_box(mem_dc, r_rc, scale(8), t.pale, None);
                    draw_rounded_box(
                        mem_dc,
                        Rect {
                            left: scale(2),
                            top: y + scale(6),
                            right: scale(5),
                            bottom: y + row_h - scale(6),
                        },
                        scale(3),
                        t.blue,
                        None,
                    );
                } else if is_hov || !row_idx.is_multiple_of(2) {
                    draw_rounded_box(mem_dc, r_rc, scale(8), t.surface_alt, None);
                }

                // Render tiap kolom
                for (ci, &(cx, col_w)) in col_rects.iter().enumerate() {
                    let mut crc = Rect {
                        left: cx + scale(8),
                        top: y,
                        right: cx + col_w - scale(8),
                        bottom: y + row_h,
                    };
                    if ci == 0 {
                        crc.left += scale(4);
                    }

                    match ci {
                        0 => {
                            draw_ui_icon(
                                mem_dc,
                                UiIcon::Monitor,
                                crc.left + scale(6),
                                y + row_h / 2,
                                if r.is_online { t.brand_accent } else { t.muted },
                            );
                            crc.left += scale(18);
                            SelectObject(mem_dc, f_med);
                            SetTextColor(mem_dc, t.text);
                            DrawTextW(
                                mem_dc,
                                wide(&r.pc).as_ptr(),
                                -1,
                                &mut crc,
                                DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS,
                            );
                        }
                        1 => {
                            SelectObject(mem_dc, f_reg);
                            SetTextColor(mem_dc, t.muted);
                            DrawTextW(
                                mem_dc,
                                wide(&r.lab).as_ptr(),
                                -1,
                                &mut crc,
                                DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS,
                            );
                        }
                        2 => {
                            SelectObject(mem_dc, f_reg);
                            SetTextColor(
                                mem_dc,
                                if r.is_online && r.user != "-" {
                                    t.brand_accent
                                } else {
                                    t.muted
                                },
                            );
                            DrawTextW(
                                mem_dc,
                                wide(&r.user).as_ptr(),
                                -1,
                                &mut crc,
                                DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS,
                            );
                        }
                        3 => {
                            let (pbg, pfg, ptxt) = match (r.is_online, r.has_issue) {
                                (true, false) => (t.green_bg, t.green, "● Online"),
                                (true, true) => (t.orange_bg, t.orange, "▲ Periksa"),
                                (false, false) => (t.gray_bg, t.muted, "● Offline"),
                                (false, true) => (t.orange_bg, t.orange, "▲ Offline (!)"),
                            };
                            let prc = Rect {
                                left: cx + scale(6),
                                top: y + scale(6),
                                right: (cx + col_w - scale(8)).min(cx + scale(108)),
                                bottom: y + row_h - scale(6),
                            };
                            draw_rounded_box(mem_dc, prc, scale(6), pbg, None);
                            SelectObject(mem_dc, f_micro);
                            SetTextColor(mem_dc, pfg);
                            let mut trc = prc;
                            DrawTextW(
                                mem_dc,
                                wide(ptxt).as_ptr(),
                                -1,
                                &mut trc,
                                DT_CENTER | DT_VCENTER | DT_SINGLELINE,
                            );
                        }
                        4 => {
                            SelectObject(mem_dc, f_reg);
                            SetTextColor(mem_dc, t.text);
                            DrawTextW(
                                mem_dc,
                                wide(&r.ip).as_ptr(),
                                -1,
                                &mut crc,
                                DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS,
                            );
                        }
                        5 => {
                            let txt = if r.has_live_load {
                                format!("{}%", r.cpu_load)
                            } else {
                                "-".into()
                            };
                            let high = r.has_live_load && r.cpu_load >= 85;
                            SelectObject(mem_dc, if high { f_med } else { f_reg });
                            SetTextColor(mem_dc, if high { t.orange } else { t.text });
                            DrawTextW(
                                mem_dc,
                                wide(&txt).as_ptr(),
                                -1,
                                &mut crc,
                                DT_RIGHT | DT_VCENTER | DT_SINGLELINE,
                            );
                        }
                        6 => {
                            let txt = if r.has_live_load {
                                format!("{}% ({}G)", r.ram_load, r.ram_total_str)
                            } else {
                                format!("{} GB", r.ram_total_str)
                            };
                            let high = r.has_live_load && r.ram_load >= 88;
                            SelectObject(mem_dc, if high { f_med } else { f_reg });
                            SetTextColor(mem_dc, if high { t.orange } else { t.text });
                            DrawTextW(
                                mem_dc,
                                wide(&txt).as_ptr(),
                                -1,
                                &mut crc,
                                DT_RIGHT | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS,
                            );
                        }
                        7 => {
                            let txt = if r.disk_free_pct_ok && r.disk_free_gb != "?" {
                                format!("{}% ({}G)", r.disk_free_pct, r.disk_free_gb)
                            } else if r.disk_free_pct_ok {
                                format!("{}%", r.disk_free_pct)
                            } else {
                                "?".into()
                            };
                            let crit = !r.disk_free_pct_ok || r.disk_free_pct < 10;
                            if crit {
                                let prc = Rect {
                                    left: cx + scale(6),
                                    top: y + scale(7),
                                    right: cx + col_w - scale(6),
                                    bottom: y + row_h - scale(7),
                                };
                                draw_rounded_box(mem_dc, prc, scale(10), t.red_bg, None);
                                SelectObject(mem_dc, f_micro);
                                SetTextColor(mem_dc, t.red);
                                let mut trc = prc;
                                DrawTextW(
                                    mem_dc,
                                    wide(&txt).as_ptr(),
                                    -1,
                                    &mut trc,
                                    DT_CENTER | DT_VCENTER | DT_SINGLELINE,
                                );
                            } else {
                                SelectObject(mem_dc, f_reg);
                                SetTextColor(
                                    mem_dc,
                                    if r.disk_free_pct < 20 {
                                        t.orange
                                    } else {
                                        t.text
                                    },
                                );
                                DrawTextW(
                                    mem_dc,
                                    wide(&txt).as_ptr(),
                                    -1,
                                    &mut crc,
                                    DT_RIGHT | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS,
                                );
                            }
                        }
                        8 => {
                            let bad = r.kb != "OK" || r.mouse != "OK";
                            let txt = format!("KB:{} MS:{}", r.kb, r.mouse);
                            if bad {
                                let prc = Rect {
                                    left: cx + scale(4),
                                    top: y + scale(7),
                                    right: cx + col_w - scale(4),
                                    bottom: y + row_h - scale(7),
                                };
                                draw_rounded_box(mem_dc, prc, scale(10), t.orange_bg, None);
                                SelectObject(mem_dc, f_micro);
                                SetTextColor(mem_dc, t.orange);
                                let mut trc = prc;
                                DrawTextW(
                                    mem_dc,
                                    wide(&txt).as_ptr(),
                                    -1,
                                    &mut trc,
                                    DT_CENTER | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS,
                                );
                            } else {
                                SelectObject(mem_dc, f_micro);
                                SetTextColor(mem_dc, t.green);
                                DrawTextW(
                                    mem_dc,
                                    wide("KB:OK  MS:OK").as_ptr(),
                                    -1,
                                    &mut crc,
                                    DT_LEFT | DT_VCENTER | DT_SINGLELINE,
                                );
                            }
                        }
                        9 => {
                            let os_tag = if r.os_name.contains("Windows 11") {
                                "Win 11"
                            } else if r.os_name.contains("Windows 10") {
                                "Win 10"
                            } else {
                                "Windows"
                            };
                            let txt = format!("{os_tag} • {}", r.source_tag);
                            SelectObject(mem_dc, f_micro);
                            SetTextColor(
                                mem_dc,
                                if r.source_tag == "LAN" {
                                    t.brand_accent
                                } else {
                                    t.muted
                                },
                            );
                            DrawTextW(
                                mem_dc,
                                wide(&txt).as_ptr(),
                                -1,
                                &mut crc,
                                DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS,
                            );
                        }
                        10 => {
                            SelectObject(mem_dc, f_reg);
                            SetTextColor(mem_dc, t.muted);
                            DrawTextW(
                                mem_dc,
                                wide(&format_uptime(r.uptime_min)).as_ptr(),
                                -1,
                                &mut crc,
                                DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS,
                            );
                        }
                        _ => {}
                    }
                }
            }
            SelectObject(mem_dc, old_pen);
            DeleteObject(line_pen);

            // 3. Scrollbar Minimalis Modern
            if rows.len() > visible_rows {
                let track_h = (ch - body_top - scale(8)).max(scale(30));
                let thumb_h = ((track_h * visible_rows as i32) / rows.len() as i32).max(scale(26));
                let max_scroll = rows.len().saturating_sub(visible_rows).max(1);
                let thumb_y = body_top
                    + ((track_h - thumb_h) * scroll_off.min(max_scroll) as i32) / max_scroll as i32;
                draw_rounded_box(
                    mem_dc,
                    Rect {
                        left: cw - scale(7),
                        top: body_top,
                        right: cw - scale(2),
                        bottom: ch - scale(4),
                    },
                    scale(4),
                    t.pale,
                    None,
                );
                draw_rounded_box(
                    mem_dc,
                    Rect {
                        left: cw - scale(7),
                        top: thumb_y,
                        right: cw - scale(2),
                        bottom: thumb_y + thumb_h,
                    },
                    scale(4),
                    t.muted,
                    None,
                );
            }
        }

        BitBlt(hdc, 0, 0, cw, ch, mem_dc, 0, 0, SRCCOPY);
        SelectObject(mem_dc, old_bmp);
        DeleteObject(mem_bmp);
        DeleteDC(mem_dc);
        EndPaint(w, &ps);
    }
}

unsafe extern "system" fn table_proc(w: H, m: u32, a: usize, b: H) -> H {
    match m {
        WM_ERASEBKGND => return 1,
        WM_PAINT => {
            paint_custom_table(w);
            return 0;
        }
        WM_MOUSEMOVE => {
            let y = ((b >> 16) & 0xFFFF) as i16 as i32;
            let header_h = scale(34);
            let row_h = scale(36);
            let body_top = header_h + scale(4);
            let changed = STATE.with(|st| {
                let mut s = st.borrow_mut();
                let next = if y >= body_top {
                    let idx = s.scroll_offset + ((y - body_top) / row_h) as usize;
                    if idx < s.rows.len() {
                        Some(idx)
                    } else {
                        None
                    }
                } else {
                    None
                };
                if s.hover_row != next {
                    s.hover_row = next;
                    true
                } else {
                    false
                }
            });
            if y < header_h {
                SetCursor(STATE.with(|st| st.borrow().cursor_hand));
            }
            if changed {
                InvalidateRect(w, 0, 0);
            }
            return 0;
        }
        WM_LBUTTONDOWN => {
            SetFocus(w);
            let x = (b & 0xFFFF) as i16 as i32;
            let y = ((b >> 16) & 0xFFFF) as i16 as i32;
            let header_h = scale(34);
            let row_h = scale(36);
            let body_top = header_h + scale(4);

            let parent = STATE.with(|st| st.borrow().main_hwnd);
            if y < header_h {
                // Klik Header Kolom -> Urutkan (Click-to-Sort)
                let mut rc = Rect::default();
                GetClientRect(w, &mut rc);
                let col_rects = compute_col_rects(rc.right - rc.left);
                for (ci, &(cx, cw)) in col_rects.iter().enumerate() {
                    if x >= cx && x < cx + cw {
                        STATE.with(|st| {
                            let mut s = st.borrow_mut();
                            if s.sort_col == ci {
                                s.sort_asc = !s.sort_asc;
                            } else {
                                s.sort_col = ci;
                                s.sort_asc = !matches!(ci, 3 | 5 | 6 | 10);
                            }
                        });
                        refresh(parent, false);
                        break;
                    }
                }
            } else if y >= body_top {
                let idx =
                    STATE.with(|st| st.borrow().scroll_offset) + ((y - body_top) / row_h) as usize;
                let updated = STATE.with(|st| {
                    let mut s = st.borrow_mut();
                    if idx < s.rows.len() {
                        s.selected_idx = Some(idx);
                        true
                    } else {
                        false
                    }
                });
                if updated {
                    InvalidateRect(w, 0, 0);
                    update_buttons(parent);
                    let det_rc = STATE.with(|st| st.borrow().metrics.detail_card);
                    InvalidateRect(parent, &det_rc as *const _ as usize, 0);
                }
            }
            return 0;
        }
        WM_LBUTTONDBLCLK => {
            let parent = STATE.with(|st| st.borrow().main_hwnd);
            if let Some(r) = selected_record() {
                dialog(parent, &format_full_spec_report(&r), 0x40);
            }
            return 0;
        }
        WM_RBUTTONUP => {
            let y = ((b >> 16) & 0xFFFF) as i16 as i32;
            let header_h = scale(34);
            let row_h = scale(36);
            let body_top = header_h + scale(4);
            let parent = STATE.with(|st| st.borrow().main_hwnd);
            if y >= body_top {
                let idx =
                    STATE.with(|st| st.borrow().scroll_offset) + ((y - body_top) / row_h) as usize;
                STATE.with(|st| {
                    let mut s = st.borrow_mut();
                    if idx < s.rows.len() {
                        s.selected_idx = Some(idx);
                    }
                });
                InvalidateRect(w, 0, 0);
                update_buttons(parent);
                show_context_menu(parent);
            }
            return 0;
        }
        WM_MOUSEWHEEL => {
            let delta = ((a >> 16) & 0xFFFF) as i16;
            let mut rc = Rect::default();
            GetClientRect(w, &mut rc);
            let body_h = (rc.bottom - rc.top - scale(38)).max(scale(36));
            let vis = (body_h / scale(36)).max(1) as usize;
            STATE.with(|st| {
                let mut s = st.borrow_mut();
                let max_off = s.rows.len().saturating_sub(vis);
                if delta > 0 {
                    s.scroll_offset = s.scroll_offset.saturating_sub(2);
                } else {
                    s.scroll_offset = (s.scroll_offset + 2).min(max_off);
                }
            });
            InvalidateRect(w, 0, 0);
            return 0;
        }
        WM_KEYDOWN => {
            let parent = STATE.with(|st| st.borrow().main_hwnd);
            let mut rc = Rect::default();
            GetClientRect(w, &mut rc);
            let vis = ((rc.bottom - rc.top - scale(38)).max(scale(36)) / scale(36)).max(1) as usize;
            let changed = STATE.with(|st| {
                let mut s = st.borrow_mut();
                if s.rows.is_empty() {
                    return false;
                }
                let cur = s.selected_idx.unwrap_or(0);
                let next = match a {
                    0x26 => cur.saturating_sub(1),           // VK_UP
                    0x28 => (cur + 1).min(s.rows.len() - 1), // VK_DOWN
                    _ => return false,
                };
                s.selected_idx = Some(next);
                if next < s.scroll_offset {
                    s.scroll_offset = next;
                } else if next >= s.scroll_offset + vis {
                    s.scroll_offset = next + 1 - vis;
                }
                true
            });
            if changed {
                InvalidateRect(w, 0, 0);
                update_buttons(parent);
                let det_rc = STATE.with(|st| st.borrow().metrics.detail_card);
                InvalidateRect(parent, &det_rc as *const _ as usize, 0);
                return 0;
            }
        }
        _ => return DefWindowProcW(w, m, a, b),
    }
    0
}

// ============================================================================
// MONITORING KLIEN (GRID LAYAR LIVE .pc/.screen) & REMOTE SCREEN VIEWER MODAL
// ============================================================================

fn seating_map_path() -> PathBuf {
    let dir = local("InksLab");
    let _ = fs::create_dir_all(&dir);
    dir.join("seating_map.tsv")
}

fn load_seating_map() -> std::collections::HashMap<String, (i32, i32)> {
    let mut map = std::collections::HashMap::new();
    if let Ok(raw) = fs::read_to_string(seating_map_path()) {
        for line in raw.lines() {
            let p: Vec<&str> = line.split('\t').collect();
            if p.len() >= 3 {
                if let (Ok(x), Ok(y)) = (p[1].trim().parse::<i32>(), p[2].trim().parse::<i32>()) {
                    map.insert(p[0].trim().to_ascii_uppercase(), (x, y));
                }
            }
        }
    }
    map
}

fn save_seating_map(map: &std::collections::HashMap<String, (i32, i32)>) {
    let mut out = String::new();
    for (pc, (x, y)) in map {
        out.push_str(&format!("{pc}\t{x}\t{y}\r\n"));
    }
    let _ = fs::write(seating_map_path(), out);
}

struct EnumShareCtx {
    self_hwnd: H,
    out: Vec<(String, H)>,
}

unsafe extern "system" fn enum_share_windows_cb(hwnd: H, lparam: H) -> i32 {
    let ctx = &mut *(lparam as *mut EnumShareCtx);
    if hwnd == 0 || hwnd == ctx.self_hwnd || IsWindowVisible(hwnd) == 0 || IsIconic(hwnd) != 0 {
        return 1;
    }
    let mut rc = Rect::default();
    if GetWindowRect(hwnd, &mut rc) == 0 || (rc.right - rc.left) < 160 || (rc.bottom - rc.top) < 100
    {
        return 1;
    }
    let mut buf = [0u16; 160];
    let n = GetWindowTextW(hwnd, buf.as_mut_ptr(), buf.len() as i32);
    if n <= 0 {
        return 1;
    }
    let title = String::from_utf16_lossy(&buf[..n as usize])
        .trim()
        .to_string();
    if title.is_empty()
        || title == "Program Manager"
        || title == "Windows Input Experience"
        || title.starts_with("InksLab")
    {
        return 1;
    }
    let short: String = if title.chars().count() > 38 {
        format!("{}...", title.chars().take(36).collect::<String>())
    } else {
        title
    };
    ctx.out.push((format!("Jendela · {short}"), hwnd));
    if ctx.out.len() >= 9 {
        0
    } else {
        1
    }
}

fn enumerate_share_sources(self_hwnd: H) -> Vec<(String, H)> {
    let mut ctx = EnumShareCtx {
        self_hwnd,
        out: vec![("Layar Penuh (Semua Desktop)".to_string(), 0)],
    };
    unsafe {
        EnumWindows(enum_share_windows_cb, (&mut ctx as *mut EnumShareCtx) as H);
    }
    ctx.out
}

fn capture_guru_source_hd_bgr(target_hwnd: H, out_w: u16, out_h: u16) -> Option<Vec<u8>> {
    unsafe {
        let scr_dc = GetDC(0);
        if scr_dc == 0 {
            return None;
        }
        let mem_dc = CreateCompatibleDC(scr_dc);
        if mem_dc == 0 {
            ReleaseDC(0, scr_dc);
            return None;
        }
        let bmp = CreateCompatibleBitmap(scr_dc, out_w as i32, out_h as i32);
        if bmp == 0 {
            DeleteDC(mem_dc);
            ReleaseDC(0, scr_dc);
            return None;
        }
        let old = SelectObject(mem_dc, bmp);
        let bg_br = CreateSolidBrush(0x0013_1111);
        FillRect(
            mem_dc,
            &Rect {
                left: 0,
                top: 0,
                right: out_w as i32,
                bottom: out_h as i32,
            },
            bg_br,
        );
        DeleteObject(bg_br);
        SetStretchBltMode(mem_dc, 4); // HALFTONE HD

        let mut ok = 0;
        if target_hwnd != 0 && IsWindow(target_hwnd) != 0 && IsIconic(target_hwnd) == 0 {
            let mut wrc = Rect::default();
            if GetWindowRect(target_hwnd, &mut wrc) != 0 {
                let ww = (wrc.right - wrc.left).max(1);
                let wh = (wrc.bottom - wrc.top).max(1);
                let win_dc = CreateCompatibleDC(scr_dc);
                let win_bmp = CreateCompatibleBitmap(scr_dc, ww, wh);
                if win_dc != 0 && win_bmp != 0 {
                    let old_w = SelectObject(win_dc, win_bmp);
                    // PW_RENDERFULLCONTENT (2) captures Chrome/Edge/VSCode/Office DWM windows cleanly
                    let mut pw_ok = PrintWindow(target_hwnd, win_dc, 2);
                    if pw_ok == 0 {
                        pw_ok = PrintWindow(target_hwnd, win_dc, 0);
                    }
                    // Verify PrintWindow did not produce a blank black frame; if so, capture region from desktop DC
                    if pw_ok != 0 {
                        let sample_px = GetPixel(win_dc, ww / 2, wh / 2);
                        let sample_tl = GetPixel(win_dc, (ww / 4).max(1), (wh / 4).max(1));
                        if sample_px == 0 && sample_tl == 0 {
                            pw_ok =
                                BitBlt(win_dc, 0, 0, ww, wh, scr_dc, wrc.left, wrc.top, SRCCOPY);
                        }
                    } else {
                        pw_ok = BitBlt(win_dc, 0, 0, ww, wh, scr_dc, wrc.left, wrc.top, SRCCOPY);
                    }
                    if pw_ok != 0 {
                        // Preserve aspect ratio centered inside 1280x720 HD
                        let (dw, dh) =
                            if (ww as i64) * (out_h as i64) >= (wh as i64) * (out_w as i64) {
                                let dw = out_w as i32;
                                let dh = ((wh as i64 * out_w as i64) / ww as i64).max(1) as i32;
                                (dw, dh)
                            } else {
                                let dh = out_h as i32;
                                let dw = ((ww as i64 * out_h as i64) / wh as i64).max(1) as i32;
                                (dw, dh)
                            };
                        let dx = (out_w as i32 - dw) / 2;
                        let dy = (out_h as i32 - dh) / 2;
                        ok = StretchBlt(mem_dc, dx, dy, dw, dh, win_dc, 0, 0, ww, wh, SRCCOPY);
                    }
                    SelectObject(win_dc, old_w);
                }
                if win_bmp != 0 {
                    DeleteObject(win_bmp);
                }
                if win_dc != 0 {
                    DeleteDC(win_dc);
                }
            }
        }

        // Full screen (or fallback if chosen window was closed/minimized)
        if ok == 0 {
            let sw = GetSystemMetrics(0);
            let sh = GetSystemMetrics(1);
            if sw > 0 && sh > 0 {
                ok = StretchBlt(
                    mem_dc,
                    0,
                    0,
                    out_w as i32,
                    out_h as i32,
                    scr_dc,
                    0,
                    0,
                    sw,
                    sh,
                    SRCCOPY,
                );
            }
        }

        SelectObject(mem_dc, old);
        let mut buf = vec![0u8; (out_w as usize) * (out_h as usize) * 3];
        let mut bmi = BitmapInfoHeader {
            bi_size: std::mem::size_of::<BitmapInfoHeader>() as u32,
            bi_width: out_w as i32,
            bi_height: -(out_h as i32),
            bi_planes: 1,
            bi_bit_count: 24,
            bi_compression: 0,
            bi_size_image: buf.len() as u32,
            bi_x_pels_per_meter: 0,
            bi_y_pels_per_meter: 0,
            bi_clr_used: 0,
            bi_clr_important: 0,
        };
        let got = if ok != 0 {
            GetDIBits(scr_dc, bmp, 0, out_h as u32, buf.as_mut_ptr(), &mut bmi, 0)
        } else {
            0
        };
        DeleteObject(bmp);
        DeleteDC(mem_dc);
        ReleaseDC(0, scr_dc);
        if got != 0 {
            Some(buf)
        } else {
            None
        }
    }
}

fn toggle_screen_broadcast(w: H) {
    let existing = STATE.with(|st| st.borrow_mut().broadcast_stop.take());
    if let Some(stop_flag) = existing {
        stop_flag.store(true, std::sync::atomic::Ordering::SeqCst);
        let (lh_opt, ph_opt, online_pcs) = STATE.with(|st| {
            let s = st.borrow();
            (
                s.lan_hub.clone(),
                s.portal_hub.clone(),
                s.rows
                    .iter()
                    .filter(|r| r.is_online)
                    .map(|r| r.pc.clone())
                    .collect::<Vec<_>>(),
            )
        });
        if let Some(ref ph) = ph_opt {
            set_broadcast_frame(ph, false, None);
        }
        if let Some(ref lh) = lh_opt {
            for pc in &online_pcs {
                LanHub::enqueue_command(lh, pc, "BCAST_OFF", "");
            }
        }
        set_text(w, ID_BROADCAST_BTN, "Siaran HD");
        record_audit_log("Menghentikan Siaran Layar HD Guru");
        dialog(
            w,
            "Siaran Layar HD telah dihentikan di seluruh PC siswa.",
            0x40,
        );
        return;
    }

    // Open Share Screen Source Picker (Layar Penuh atau Jendela/Tab tertentu)
    let sources = enumerate_share_sources(w);
    let labels: Vec<String> = sources.iter().map(|(l, _)| l.clone()).collect();
    STATE.with(|st| st.borrow_mut().broadcast_sources = sources);
    let entries: Vec<(&str, i32)> = labels
        .iter()
        .enumerate()
        .map(|(i, s)| (s.as_str(), ID_BCAST_SRC_BASE + i as i32))
        .collect();
    open_flyout_menu(w, ID_BROADCAST_BTN, &entries, 0);
}

fn start_screen_broadcast(w: H, target_hwnd: H, source_label: &str) {
    let (lh_opt, ph_opt, online_pcs) = STATE.with(|st| {
        let s = st.borrow();
        (
            s.lan_hub.clone(),
            s.portal_hub.clone(),
            s.rows
                .iter()
                .filter(|r| r.is_online)
                .map(|r| r.pc.clone())
                .collect::<Vec<_>>(),
        )
    });
    let Some(ph) = ph_opt else {
        return;
    };
    let (ip, port) = ph
        .lock()
        .ok()
        .map(|g| (g.local_ip.clone(), g.active_port))
        .unwrap_or_else(|| ("127.0.0.1".to_string(), 8080));

    // Include ALL local IPv4s so clients on any NIC/subnet can pull HD frames reliably
    let mut ips = detect_all_local_ipv4();
    if !ip.is_empty() && !ips.iter().any(|x| x == &ip) {
        ips.insert(0, ip.clone());
    }
    if ips.is_empty() {
        ips.push("127.0.0.1".to_string());
    }
    let host_payload = format!("{}|{}", ips.join(","), port);

    let stop_flag = Arc::new(std::sync::atomic::AtomicBool::new(false));
    STATE.with(|st| st.borrow_mut().broadcast_stop = Some(Arc::clone(&stop_flag)));

    // Full HD 1920x1080 native sharp resolution (clamped to screen resolution up to 1920x1080)
    let (cap_w, cap_h) = unsafe {
        let sw = GetSystemMetrics(0).clamp(1280, 1920) as u16;
        let sh = GetSystemMetrics(1).clamp(720, 1080) as u16;
        (sw, sh)
    };

    if let Some(bgr) = capture_guru_source_hd_bgr(target_hwnd, cap_w, cap_h) {
        let enc = encode_bgr_to_rle565(cap_w, cap_h, &bgr);
        set_broadcast_frame(&ph, true, Some(enc));
    } else {
        set_broadcast_frame(&ph, true, None);
    }

    let ph_bg = Arc::clone(&ph);
    let stop_bg = Arc::clone(&stop_flag);
    std::thread::spawn(move || {
        while !stop_bg.load(std::sync::atomic::Ordering::Relaxed) {
            if let Some(bgr) = capture_guru_source_hd_bgr(target_hwnd, cap_w, cap_h) {
                let enc = encode_bgr_to_rle565(cap_w, cap_h, &bgr);
                set_broadcast_frame(&ph_bg, true, Some(enc));
            }
            std::thread::sleep(std::time::Duration::from_millis(180));
        }
        set_broadcast_frame(&ph_bg, false, None);
    });

    if let Some(ref lh) = lh_opt {
        for pc in &online_pcs {
            LanHub::enqueue_command(lh, pc, "BCAST_ON", &host_payload);
        }
    }
    set_text(w, ID_BROADCAST_BTN, "Hentikan Siaran");
    record_audit_log(&format!(
        "Memulai Siaran HD ({source_label}) ke {} PC Online",
        online_pcs.len()
    ));
    let choice = dialog_actions(
        w,
        "Siaran Layar HD Aktif",
        &format!(
            "Sumber Siaran : {source_label}\n\
             Resolusi HD   : {cap_w}×{cap_h} Full HD (~5 FPS LAN)\n\
             PC Online     : {} komputer menerima otomatis\n\
             Pratinjau Web : http://{ip}:{port}/live\n\n\
             Klik 'Hentikan Siaran' di toolbar Ruang Lab kapan saja untuk berhenti.",
            online_pcs.len()
        ),
        0,
        "Oke",
        "Buka Pratinjau",
        "",
    );
    if choice == 2 {
        let url = format!("http://{ip}:{port}/live");
        unsafe {
            ShellExecuteW(0, wide("open").as_ptr(), wide(&url).as_ptr(), 0, 0, 5);
        }
    }
}

#[allow(dead_code)]
fn open_web_blocker_modal(w: H) {
    let cur = STATE.with(|st| st.borrow().blocked_domains.clone());
    let (res, doms, _, _) = show_custom_modal(
        w,
        ModalKind::SendMessage,
        "Blokir Situs & Mode Ujian Ketat",
        "Blokir akses situs hiburan/AI di seluruh PC Online lewat hosts Windows (pisahkan dengan koma).",
        &[(
            "Daftar Domain yang Diblokir",
            &cur,
            "youtube.com, tiktok.com, instagram.com, chatgpt.com",
            false,
        )],
        "Aktifkan Blokir",
        Some("Buka Semua Situs"),
        "Batal",
        "",
    );
    if res != 1 && res != 2 {
        return;
    }
    let (lh_opt, online_pcs) = STATE.with(|st| {
        let s = st.borrow();
        (
            s.lan_hub.clone(),
            s.rows
                .iter()
                .filter(|r| r.is_online)
                .map(|r| r.pc.clone())
                .collect::<Vec<_>>(),
        )
    });
    let Some(lh) = lh_opt else {
        return;
    };
    if online_pcs.is_empty() {
        dialog(w, "Belum ada PC klien yang Online.", 0x30);
        return;
    }
    if res == 1 {
        let clean = doms.trim().to_string();
        STATE.with(|st| st.borrow_mut().blocked_domains = clean.clone());
        for pc in &online_pcs {
            LanHub::enqueue_command(&lh, pc, "BLOCKWEB", &clean);
        }
        record_audit_log(&format!(
            "Mengaktifkan Blokir Situs ({clean}) pada {} PC Online",
            online_pcs.len()
        ));
        dialog(
            w,
            &format!(
                "Blokir situs dikirim ke {} PC Online!\n(Memerlukan Agent berjalan dengan hak Administrator untuk mengubah hosts Windows.)",
                online_pcs.len()
            ),
            0x40,
        );
    } else {
        for pc in &online_pcs {
            LanHub::enqueue_command(&lh, pc, "UNBLOCKWEB", "");
        }
        record_audit_log(&format!(
            "Membuka kembali seluruh blokir situs pada {} PC Online",
            online_pcs.len()
        ));
        dialog(
            w,
            &format!(
                "Perintah buka kembali semua situs telah dikirim ke {} PC Online.",
                online_pcs.len()
            ),
            0x40,
        );
    }
}

fn save_client_screenshot_evidence(w: H, pc_name: &str) {
    let frame_opt = STATE
        .with(|st| st.borrow().lan_hub.clone())
        .and_then(|lh| LanHub::get_screen(&lh, pc_name));
    let Some(frame) = frame_opt else {
        dialog(
            w,
            "Belum ada tangkapan layar yang diterima dari PC ini. Klik 'Segarkan' terlebih dahulu.",
            0x30,
        );
        return;
    };
    let out_dir = std::env::var_os("USERPROFILE")
        .map(|p| PathBuf::from(p).join("Documents").join("InksLab-Bukti"))
        .unwrap_or_else(|| local("InksLab-Bukti"));
    let _ = fs::create_dir_all(&out_dir);
    let safe_pc: String = pc_name
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '-' {
                c
            } else {
                '_'
            }
        })
        .collect();
    let out_path = out_dir.join(format!("Bukti-{safe_pc}-{}.bmp", now()));
    match write_bmp_24(&out_path, frame.width, frame.height, &frame.bgr) {
        Ok(()) => {
            record_audit_log(&format!(
                "Menyimpan bukti screenshot {pc_name} ke {}",
                out_path.display()
            ));
            if dialog_actions(
                w,
                "Bukti Tangkapan Layar Tersimpan",
                &format!(
                    "Screenshot layar {pc_name} berhasil disimpan:\n{}",
                    out_path.display()
                ),
                0,
                "Buka Folder Bukti",
                "Tutup",
                "",
            ) == 1
            {
                unsafe {
                    ShellExecuteW(
                        w,
                        wide("open").as_ptr(),
                        wide(&out_dir.to_string_lossy()).as_ptr(),
                        0,
                        0,
                        1,
                    );
                }
            }
        }
        Err(e) => {
            dialog(w, &format!("Gagal menyimpan bukti screenshot:\n{e}"), 0x30);
        }
    }
}

fn monitor_desk_rect(
    idx: usize,
    pc: &str,
    cw: i32,
    map_mode: bool,
    scroll_row: usize,
    smap: &std::collections::HashMap<String, (i32, i32)>,
) -> Rect {
    if map_mode {
        let dw = scale(188);
        let dh = scale(146);
        let key = pc.to_ascii_uppercase();
        if let Some(&(mx, my)) = smap.get(&key) {
            return Rect {
                left: mx,
                top: my,
                right: mx + dw,
                bottom: my + dh,
            };
        }
        let gap = scale(16);
        let cols = ((cw - gap) / (dw + gap)).max(2) as usize;
        let col = idx % cols;
        let row = idx / cols;
        let x = gap + col as i32 * (dw + gap);
        let y = scale(52) + row as i32 * (dh + gap);
        return Rect {
            left: x,
            top: y,
            right: x + dw,
            bottom: y + dh,
        };
    }
    let gap = scale(14);
    let cols = (cw / scale(235)).clamp(2, 5) as usize;
    let card_w = (cw - gap * (cols as i32 + 1)) / cols as i32;
    let card_h = scale(186);
    let rel = idx.saturating_sub(scroll_row * cols);
    let col = rel % cols;
    let row = rel / cols;
    let x = gap + col as i32 * (card_w + gap);
    let y = gap + row as i32 * (card_h + gap);
    Rect {
        left: x,
        top: y,
        right: x + card_w,
        bottom: y + card_h,
    }
}

fn paint_monitor_grid(w: H) {
    unsafe {
        let mut ps = PaintStruct {
            hdc: 0,
            erase: 0,
            rc_paint: Rect::default(),
            restore: 0,
            inc_update: 0,
            rgb_reserved: [0; 32],
        };
        let hdc = BeginPaint(w, &mut ps);
        if hdc == 0 {
            return;
        }
        let mut rc = Rect::default();
        GetClientRect(w, &mut rc);
        let cw = rc.right - rc.left;
        let ch = rc.bottom - rc.top;
        if cw <= 0 || ch <= 0 {
            EndPaint(w, &ps);
            return;
        }

        let mem_dc = CreateCompatibleDC(hdc);
        let mem_bmp = CreateCompatibleBitmap(hdc, cw, ch);
        let old_bmp = SelectObject(mem_dc, mem_bmp);

        let t = current_theme();
        let bg_br = CreateSolidBrush(t.surface);
        FillRect(mem_dc, &rc, bg_br);
        DeleteObject(bg_br);

        let (rows, scroll_row, hov_idx, lh_opt, f_med, f_reg, f_micro) = STATE.with(|st| {
            let s = st.borrow();
            (
                s.rows.clone(),
                s.monitor_scroll,
                s.monitor_hover,
                s.lan_hub.clone(),
                s.font_medium,
                s.font_regular,
                s.font_micro,
            )
        });

        SetBkMode(mem_dc, 1);
        if rows.is_empty() {
            SelectObject(mem_dc, f_reg);
            SetTextColor(mem_dc, t.muted);
            let mut erc = Rect {
                left: scale(24),
                top: scale(40),
                right: cw - scale(24),
                bottom: ch - scale(40),
            };
            DrawTextW(
                mem_dc,
                wide("Belum ada komputer klien terhubung. Klik 'Buat Installer' di kanan atas untuk memasang Agent di PC siswa, lalu layar PC akan tampil di sini.")
                    .as_ptr(),
                -1,
                &mut erc,
                DT_CENTER | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS,
            );
        } else {
            let (map_mode, smap) = STATE.with(|st| {
                let s = st.borrow();
                (s.seating_map_mode, s.seating_pos.clone())
            });
            if map_mode {
                let guru_rc = Rect {
                    left: (cw - scale(280)) / 2,
                    top: scale(8),
                    right: (cw + scale(280)) / 2,
                    bottom: scale(38),
                };
                draw_rounded_box(mem_dc, guru_rc, scale(8), t.pale, None);
                SelectObject(mem_dc, f_med);
                SetTextColor(mem_dc, t.blue);
                let mut gtr = guru_rc;
                DrawTextW(
                    mem_dc,
                    wide("MEJA GURU · Seret kartu PC untuk atur denah").as_ptr(),
                    -1,
                    &mut gtr,
                    DT_CENTER | DT_VCENTER | DT_SINGLELINE,
                );
            }
            let cols = (cw / scale(235)).clamp(2, 5) as usize;
            let start_idx = if map_mode { 0 } else { scroll_row * cols };

            for (i, r) in rows.iter().enumerate().skip(start_idx) {
                let crc = monitor_desk_rect(i, &r.pc, cw, map_mode, scroll_row, &smap);
                if !map_mode && crc.top >= ch {
                    break;
                }
                let is_hov = hov_idx == Some(i);
                draw_rounded_box(
                    mem_dc,
                    crc,
                    scale(10),
                    if is_hov { t.pale } else { t.surface_alt },
                    None,
                );

                let scr_h = if map_mode { scale(82) } else { scale(112) };
                let scr_rc = Rect {
                    left: crc.left + scale(10),
                    top: crc.top + scale(10),
                    right: crc.right - scale(10),
                    bottom: crc.top + scale(10) + scr_h,
                };
                let frame = lh_opt.as_ref().and_then(|lh| LanHub::get_screen(lh, &r.pc));
                let cap = if r.is_online {
                    if r.user != "-" {
                        r.user.clone()
                    } else {
                        "Online".into()
                    }
                } else {
                    "Offline".into()
                };
                let sub = if r.is_online {
                    format!("CPU {}% · RAM {}%", r.cpu_load, r.ram_load)
                } else {
                    r.lab.clone()
                };
                draw_screen_preview(
                    mem_dc,
                    scr_rc,
                    frame.as_ref(),
                    r.is_online,
                    &cap,
                    &sub,
                    f_med,
                    f_micro,
                );

                // Bottom row: PC Name + Lab on left, Online/Offline badge on right
                SelectObject(mem_dc, f_med);
                SetTextColor(mem_dc, t.text);
                let mut r_pc = Rect {
                    left: crc.left + scale(12),
                    top: scr_rc.bottom + scale(8),
                    right: crc.right - scale(76),
                    bottom: scr_rc.bottom + scale(28),
                };
                DrawTextW(
                    mem_dc,
                    wide(&r.pc).as_ptr(),
                    -1,
                    &mut r_pc,
                    DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS,
                );

                SelectObject(mem_dc, f_micro);
                SetTextColor(mem_dc, t.muted);
                let mut r_sub = Rect {
                    left: crc.left + scale(12),
                    top: scr_rc.bottom + scale(28),
                    right: crc.right - scale(76),
                    bottom: crc.bottom - scale(6),
                };
                DrawTextW(
                    mem_dc,
                    wide(&format!("{} · {}", r.lab, r.ip)).as_ptr(),
                    -1,
                    &mut r_sub,
                    DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS,
                );

                let (pbg, pfg, ptxt) = if r.is_online {
                    (t.green_bg, t.green, "Online")
                } else {
                    (t.gray_bg, t.muted, "Offline")
                };
                let brc = Rect {
                    left: crc.right - scale(68),
                    top: scr_rc.bottom + scale(12),
                    right: crc.right - scale(10),
                    bottom: scr_rc.bottom + scale(34),
                };
                draw_rounded_box(mem_dc, brc, scale(8), pbg, None);
                SelectObject(mem_dc, f_micro);
                SetTextColor(mem_dc, pfg);
                let mut btr = brc;
                DrawTextW(
                    mem_dc,
                    wide(ptxt).as_ptr(),
                    -1,
                    &mut btr,
                    DT_CENTER | DT_VCENTER | DT_SINGLELINE,
                );
            }
        }

        BitBlt(hdc, 0, 0, cw, ch, mem_dc, 0, 0, SRCCOPY);
        SelectObject(mem_dc, old_bmp);
        DeleteObject(mem_bmp);
        DeleteDC(mem_dc);
        EndPaint(w, &ps);
    }
}

fn monitor_grid_hit(w: H, x: i32, y: i32) -> Option<usize> {
    let mut rc = Rect::default();
    unsafe {
        GetClientRect(w, &mut rc);
    }
    let cw = rc.right - rc.left;
    if cw <= 0 {
        return None;
    }
    let (scroll_row, map_mode, smap, pcs) = STATE.with(|st| {
        let s = st.borrow();
        (
            s.monitor_scroll,
            s.seating_map_mode,
            s.seating_pos.clone(),
            s.rows.iter().map(|r| r.pc.clone()).collect::<Vec<_>>(),
        )
    });
    let cols = (cw / scale(235)).clamp(2, 5) as usize;
    let start_idx = if map_mode { 0 } else { scroll_row * cols };
    for (idx, pc) in pcs.iter().enumerate().skip(start_idx).rev() {
        let crc = monitor_desk_rect(idx, pc, cw, map_mode, scroll_row, &smap);
        if x >= crc.left && x <= crc.right && y >= crc.top && y <= crc.bottom {
            return Some(idx);
        }
    }
    None
}

unsafe extern "system" fn monitor_grid_proc(w: H, m: u32, a: usize, b: H) -> H {
    match m {
        WM_ERASEBKGND => 1,
        WM_PAINT => {
            paint_monitor_grid(w);
            0
        }
        WM_MOUSEMOVE => {
            let x = (b & 0xFFFF) as i16 as i32;
            let y = ((b >> 16) & 0xFFFF) as i16 as i32;
            let dragging = STATE.with(|st| {
                let mut s = st.borrow_mut();
                if let Some((pc, ox, oy, sx, sy, ref mut moved)) = s.map_drag.clone() {
                    if (x - sx).abs() > 4 || (y - sy).abs() > 4 {
                        let nx = (x - ox).max(scale(8));
                        let ny = (y - oy).max(scale(46));
                        s.seating_pos.insert(pc.clone(), (nx, ny));
                        s.map_drag = Some((pc, ox, oy, sx, sy, true));
                        *moved = true;
                        return true;
                    }
                    return true;
                }
                false
            });
            if dragging {
                InvalidateRect(w, 0, 0);
                return 0;
            }
            let hit = monitor_grid_hit(w, x, y);
            let changed = STATE.with(|st| {
                let mut s = st.borrow_mut();
                if s.monitor_hover != hit {
                    s.monitor_hover = hit;
                    true
                } else {
                    false
                }
            });
            if hit.is_some() {
                SetCursor(STATE.with(|st| st.borrow().cursor_hand));
            }
            if changed {
                InvalidateRect(w, 0, 0);
            }
            0
        }
        WM_LBUTTONDOWN => {
            let x = (b & 0xFFFF) as i16 as i32;
            let y = ((b >> 16) & 0xFFFF) as i16 as i32;
            if let Some(idx) = monitor_grid_hit(w, x, y) {
                let mut rc = Rect::default();
                GetClientRect(w, &mut rc);
                let cw = (rc.right - rc.left).max(1);
                let (map_mode, parent, pc_opt, crc_opt) = STATE.with(|st| {
                    let mut s = st.borrow_mut();
                    s.selected_idx = Some(idx);
                    let pc = s.rows.get(idx).map(|r| r.pc.clone());
                    let crc = pc.as_ref().map(|p| {
                        monitor_desk_rect(
                            idx,
                            p,
                            cw,
                            s.seating_map_mode,
                            s.monitor_scroll,
                            &s.seating_pos,
                        )
                    });
                    (s.seating_map_mode, s.main_hwnd, pc, crc)
                });
                update_buttons(parent);
                if map_mode {
                    if let (Some(pc), Some(crc)) = (pc_opt, crc_opt) {
                        STATE.with(|st| {
                            st.borrow_mut().map_drag = Some((
                                pc.to_ascii_uppercase(),
                                x - crc.left,
                                y - crc.top,
                                x,
                                y,
                                false,
                            ));
                        });
                    }
                } else {
                    InvalidateRect(w, 0, 0);
                    InvalidateRect(parent, 0, 0);
                }
            }
            0
        }
        WM_LBUTTONDBLCLK => {
            let x = (b & 0xFFFF) as i16 as i32;
            let y = ((b >> 16) & 0xFFFF) as i16 as i32;
            if let Some(idx) = monitor_grid_hit(w, x, y) {
                let (parent, pc_opt) = STATE.with(|st| {
                    let mut s = st.borrow_mut();
                    s.selected_idx = Some(idx);
                    (s.main_hwnd, s.rows.get(idx).map(|r| r.pc.clone()))
                });
                update_buttons(parent);
                if let Some(pc) = pc_opt {
                    open_remote_viewer_modal(parent, &pc);
                }
            }
            0
        }
        WM_LBUTTONUP => {
            let drag_end = STATE.with(|st| st.borrow_mut().map_drag.take());
            if let Some((_pc, _, _, _, _, moved)) = drag_end {
                let parent = STATE.with(|st| st.borrow().main_hwnd);
                if moved {
                    let smap = STATE.with(|st| st.borrow().seating_pos.clone());
                    save_seating_map(&smap);
                }
                InvalidateRect(w, 0, 0);
                InvalidateRect(parent, 0, 0);
            }
            0
        }
        WM_MOUSEWHEEL => {
            let delta = ((a >> 16) & 0xFFFF) as i16;
            STATE.with(|st| {
                let mut s = st.borrow_mut();
                if delta > 0 {
                    s.monitor_scroll = s.monitor_scroll.saturating_sub(1);
                } else {
                    s.monitor_scroll = s.monitor_scroll.saturating_add(1);
                }
            });
            InvalidateRect(w, 0, 0);
            0
        }
        _ => DefWindowProcW(w, m, a, b),
    }
}

fn paint_remote_modal(w: H) {
    unsafe {
        let mut ps = PaintStruct {
            hdc: 0,
            erase: 0,
            rc_paint: Rect::default(),
            restore: 0,
            inc_update: 0,
            rgb_reserved: [0; 32],
        };
        let hdc = BeginPaint(w, &mut ps);
        if hdc == 0 {
            return;
        }
        let mut rc = Rect::default();
        GetClientRect(w, &mut rc);
        let cw = rc.right - rc.left;
        let ch = rc.bottom - rc.top;

        let mem_dc = CreateCompatibleDC(hdc);
        let mem_bmp = CreateCompatibleBitmap(hdc, cw, ch);
        let old_bmp = SelectObject(mem_dc, mem_bmp);

        let t = current_theme();
        draw_rounded_box(mem_dc, rc, scale(10), t.surface, None);

        let (pc_name, rec_opt, lh_opt, f_h1, f_med, f_reg, f_micro) = STATE.with(|st| {
            let s = st.borrow();
            let name = s.remote_modal.target_pc.clone();
            let rec = s
                .rows
                .iter()
                .find(|r| r.pc.eq_ignore_ascii_case(&name))
                .cloned();
            (
                name,
                rec,
                s.lan_hub.clone(),
                s.font_h1,
                s.font_medium,
                s.font_regular,
                s.font_micro,
            )
        });

        let pad = scale(22);
        SetBkMode(mem_dc, 1);
        draw_ui_icon(mem_dc, UiIcon::Monitor, pad + scale(12), scale(34), t.blue);

        SelectObject(mem_dc, f_h1);
        SetTextColor(mem_dc, t.text);
        let mut r_t = Rect {
            left: pad + scale(32),
            top: scale(16),
            right: cw - scale(140),
            bottom: scale(40),
        };
        DrawTextW(
            mem_dc,
            wide(&format!("Tampil Layar & Remote · {pc_name}")).as_ptr(),
            -1,
            &mut r_t,
            DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS,
        );

        let is_online = rec_opt.as_ref().map(|r| r.is_online).unwrap_or(false);
        let sub_txt = if let Some(ref r) = rec_opt {
            format!(
                "{} · {} · IP {} · CPU {}% · RAM {}%",
                r.lab, r.user, r.ip, r.cpu_load, r.ram_load
            )
        } else {
            "Komputer tidak ditemukan".into()
        };
        SelectObject(mem_dc, f_reg);
        SetTextColor(mem_dc, t.muted);
        let mut r_s = Rect {
            left: pad + scale(32),
            top: scale(40),
            right: cw - scale(140),
            bottom: scale(60),
        };
        DrawTextW(
            mem_dc,
            wide(&sub_txt).as_ptr(),
            -1,
            &mut r_s,
            DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS,
        );

        // Live Screen Area
        let scr_rc = Rect {
            left: pad,
            top: scale(72),
            right: cw - pad,
            bottom: ch - scale(76),
        };
        let frame = lh_opt
            .as_ref()
            .and_then(|lh| LanHub::get_screen(lh, &pc_name));
        let cap = if is_online {
            if frame.is_some() {
                "Layar Live Aktif".into()
            } else {
                format!("Meminta cuplikan layar dari {pc_name}...")
            }
        } else {
            "Komputer sedang Offline".into()
        };
        let sub_cap = if is_online {
            "Pastikan PC klien memakai Installer Agent terbaru (Buat Installer -> pasang ulang di klien)"
        } else {
            "Nyalakan komputer terlebih dahulu untuk melihat layar"
        };
        // Hitung rect gambar aktual (letterboxed sesuai rasio aspek frame) agar klik mouse 1:1 akurat
        let img_rc = if let Some(ref f) = frame {
            if f.width > 0 && f.height > 0 {
                let sw = (scr_rc.right - scr_rc.left).max(1);
                let sh = (scr_rc.bottom - scr_rc.top).max(1);
                let fw = f.width as i64;
                let fh = f.height as i64;
                let (dw, dh) = if fw * (sh as i64) >= fh * (sw as i64) {
                    (sw, ((fh * (sw as i64)) / fw.max(1)).max(1) as i32)
                } else {
                    (((fw * (sh as i64)) / fh.max(1)).max(1) as i32, sh)
                };
                let dx = scr_rc.left + (sw - dw) / 2;
                let dy = scr_rc.top + (sh - dh) / 2;
                Rect {
                    left: dx,
                    top: dy,
                    right: dx + dw,
                    bottom: dy + dh,
                }
            } else {
                scr_rc
            }
        } else {
            scr_rc
        };
        STATE.with(|st| st.borrow_mut().remote_modal.scr_rc = img_rc);
        let direct_on = STATE.with(|st| st.borrow().remote_modal.direct_control);
        draw_screen_preview(
            mem_dc,
            scr_rc,
            frame.as_ref(),
            is_online,
            &cap,
            sub_cap,
            f_med,
            f_micro,
        );
        // Subtle frame timestamp badge if live frame exists
        if let Some(ref f) = frame {
            let wib = format_timestamp_utc_offset(f.timestamp, 7 * 3600);
            let badge_s = format!(
                "LIVE {}x{} · {} WIB",
                f.width,
                f.height,
                wib.get(11..19).unwrap_or("-")
            );
            let brc = Rect {
                left: scr_rc.left + scale(12),
                top: scr_rc.top + scale(10),
                right: scr_rc.left + scale(200),
                bottom: scr_rc.top + scale(32),
            };
            draw_rounded_box(mem_dc, brc, scale(8), t.green_bg, None);
            SelectObject(mem_dc, f_micro);
            SetTextColor(mem_dc, t.green);
            let mut btr = brc;
            DrawTextW(
                mem_dc,
                wide(&badge_s).as_ptr(),
                -1,
                &mut btr,
                DT_CENTER | DT_VCENTER | DT_SINGLELINE,
            );
        }
        if direct_on {
            let drc = Rect {
                left: scr_rc.right - scale(292),
                top: scr_rc.top + scale(10),
                right: scr_rc.right - scale(12),
                bottom: scr_rc.top + scale(32),
            };
            draw_rounded_box(mem_dc, drc, scale(8), t.blue, None);
            SelectObject(mem_dc, f_micro);
            SetTextColor(mem_dc, COL_WHITE);
            let mut dtr = drc;
            DrawTextW(
                mem_dc,
                wide("KENDALI LANGSUNG AKTIF — Klik & ketik di layar").as_ptr(),
                -1,
                &mut dtr,
                DT_CENTER | DT_VCENTER | DT_SINGLELINE,
            );
        }

        BitBlt(hdc, 0, 0, cw, ch, mem_dc, 0, 0, SRCCOPY);
        SelectObject(mem_dc, old_bmp);
        DeleteObject(mem_bmp);
        DeleteDC(mem_dc);
        EndPaint(w, &ps);
    }
}

unsafe extern "system" fn remote_modal_proc(w: H, m: u32, a: usize, b: H) -> H {
    match m {
        WM_ERASEBKGND => return 1,
        WM_PAINT => {
            paint_remote_modal(w);
            return 0;
        }
        WM_DRAWITEM => {
            if b != 0 {
                let dis = &*(b as *const DrawItemStruct);
                if dis.ctl_type == 4 {
                    let hov = STATE.with(|st| st.borrow().remote_modal.hovered_btn);
                    draw_pill_button(dis, hov);
                    return 1;
                }
            }
        }
        WM_SETCURSOR => {
            let child = a as H;
            let cid = if child != 0 && child != w {
                GetDlgCtrlID(child)
            } else {
                0
            };
            let is_btn = (ID_RM_RDP..=ID_RM_SAVE_SHOT).contains(&cid);
            let prev = STATE.with(|st| st.borrow().remote_modal.hovered_btn);
            let next = if is_btn { cid } else { 0 };
            if prev != next {
                STATE.with(|st| st.borrow_mut().remote_modal.hovered_btn = next);
                if prev != 0 {
                    InvalidateRect(GetDlgItem(w, prev), 0, 0);
                }
                if next != 0 {
                    InvalidateRect(GetDlgItem(w, next), 0, 0);
                }
            }
            if next != 0 {
                SetCursor(STATE.with(|st| st.borrow().cursor_hand));
                return 1;
            }
            return DefWindowProcW(w, m, a, b);
        }
        WM_TIMER => {
            if a == 77 {
                let (lh_opt, pc, tick_keepalive) = STATE.with(|st| {
                    let mut s = st.borrow_mut();
                    let now_ms = std::time::SystemTime::now()
                        .duration_since(std::time::UNIX_EPOCH)
                        .map(|d| d.as_millis() as u64)
                        .unwrap_or(0);
                    let send_cmd = now_ms.saturating_sub(s.remote_modal.last_move_ms) >= 4000
                        || s.remote_modal.last_move_ms == 0;
                    if send_cmd {
                        s.remote_modal.last_move_ms = now_ms;
                    }
                    (
                        s.lan_hub.clone(),
                        s.remote_modal.target_pc.clone(),
                        send_cmd,
                    )
                });
                if tick_keepalive {
                    if let Some(lh) = lh_opt {
                        LanHub::enqueue_command(&lh, &pc, "SCREEN", "HD");
                    }
                }
                InvalidateRect(w, 0, 0);
            }
            return 0;
        }
        WM_COMMAND => {
            let id = (a & 0xFFFF) as i32;
            let (parent, lh_opt, pc) = STATE.with(|st| {
                let s = st.borrow();
                (
                    s.main_hwnd,
                    s.lan_hub.clone(),
                    s.remote_modal.target_pc.clone(),
                )
            });
            match id {
                ID_RM_CLOSE | 2 => {
                    STATE.with(|st| st.borrow_mut().remote_modal.done = true);
                }
                ID_RM_DIRECT => {
                    let on = STATE.with(|st| {
                        let mut s = st.borrow_mut();
                        s.remote_modal.direct_control = !s.remote_modal.direct_control;
                        s.remote_modal.direct_control
                    });
                    let btn = GetDlgItem(w, ID_RM_DIRECT);
                    if btn != 0 {
                        SetWindowTextW(
                            btn,
                            wide(if on {
                                "Kendali: AKTIF"
                            } else {
                                "Kendali Langsung"
                            })
                            .as_ptr(),
                        );
                        InvalidateRect(btn, 0, 0);
                    }
                    KillTimer(w, 77);
                    SetTimer(w, 77, if on { 160 } else { 800 }, 0);
                    if on {
                        if let Some(ref lh) = lh_opt {
                            LanHub::enqueue_command(lh, &pc, "SCREEN", "HD");
                        }
                        SetFocus(w);
                    }
                    InvalidateRect(w, 0, 0);
                }
                ID_RM_RDP => {
                    command(parent, ID_CTX_RDP, 0);
                }
                ID_RM_SNAP => {
                    if let Some(lh) = lh_opt {
                        LanHub::enqueue_command(&lh, &pc, "SCREEN", "HD");
                    }
                    InvalidateRect(w, 0, 0);
                }
                ID_RM_SAVE_SHOT => {
                    save_client_screenshot_evidence(w, &pc);
                }
                ID_RM_MSG => command(parent, ID_MSG_BTN, 0),
                ID_RM_LOCK => command(parent, ID_LOCK_BTN, 0),
                ID_RM_UNLOCK => command(parent, ID_UNLOCK_BTN, 0),
                ID_RM_RESTART => command(parent, ID_RESTART_BTN, 0),
                ID_RM_SHUT => command(parent, ID_SHUTDOWN_BTN, 0),
                _ => {}
            }
            return 0;
        }
        WM_LBUTTONDOWN | WM_LBUTTONUP | WM_RBUTTONDOWN | WM_RBUTTONUP | WM_MOUSEMOVE => {
            let x = (b & 0xFFFF) as i16 as i32;
            let y = ((b >> 16) & 0xFFFF) as i16 as i32;
            let (on, src, lh_opt, pc, last_ms) = STATE.with(|st| {
                let s = st.borrow();
                (
                    s.remote_modal.direct_control,
                    s.remote_modal.scr_rc,
                    s.lan_hub.clone(),
                    s.remote_modal.target_pc.clone(),
                    s.remote_modal.last_move_ms,
                )
            });
            if on && x >= src.left && x <= src.right && y >= src.top && y <= src.bottom {
                let sw = (src.right - src.left).max(1);
                let sh = (src.bottom - src.top).max(1);
                let nx = (((x - src.left) as i64 * 65535) / sw as i64).clamp(0, 65535);
                let ny = (((y - src.top) as i64 * 65535) / sh as i64).clamp(0, 65535);
                let kind = match m {
                    WM_LBUTTONDOWN => {
                        SetFocus(w);
                        Some("MLD")
                    }
                    WM_LBUTTONUP => Some("MLU"),
                    WM_RBUTTONDOWN => {
                        SetFocus(w);
                        Some("MRD")
                    }
                    WM_RBUTTONUP => Some("MRU"),
                    WM_MOUSEMOVE => {
                        let ms_now = std::time::SystemTime::now()
                            .duration_since(std::time::UNIX_EPOCH)
                            .map(|d| d.as_millis() as u64)
                            .unwrap_or(0);
                        if ms_now.saturating_sub(last_ms) >= 55 {
                            STATE.with(|st| st.borrow_mut().remote_modal.last_move_ms = ms_now);
                            Some("MM")
                        } else {
                            None
                        }
                    }
                    _ => None,
                };
                if let (Some(k), Some(lh)) = (kind, lh_opt) {
                    LanHub::enqueue_command(&lh, &pc, "INPUT", &format!("{k}:{nx}:{ny}"));
                }
            }
            return 0;
        }
        WM_MOUSEWHEEL => {
            let (on, lh_opt, pc) = STATE.with(|st| {
                let s = st.borrow();
                (
                    s.remote_modal.direct_control,
                    s.lan_hub.clone(),
                    s.remote_modal.target_pc.clone(),
                )
            });
            if on {
                let delta = ((a >> 16) as u16) as i16 as i32;
                if let Some(lh) = lh_opt {
                    LanHub::enqueue_command(&lh, &pc, "INPUT", &format!("MW:{delta}:0"));
                }
            }
            return 0;
        }
        WM_KEYDOWN => {
            let (on, lh_opt, pc) = STATE.with(|st| {
                let s = st.borrow();
                (
                    s.remote_modal.direct_control,
                    s.lan_hub.clone(),
                    s.remote_modal.target_pc.clone(),
                )
            });
            if on {
                let vk = a as u16;
                let special = matches!(
                    vk,
                    0x08 | 0x09 | 0x0D | 0x1B | 0x21..=0x28 | 0x2E | 0x70..=0x7B
                );
                if special {
                    if let Some(lh) = lh_opt {
                        LanHub::enqueue_command(&lh, &pc, "INPUT", &format!("KD:{vk}:0"));
                        LanHub::enqueue_command(&lh, &pc, "INPUT", &format!("KU:{vk}:0"));
                    }
                }
            }
            return 0;
        }
        0x0102 => {
            // WM_CHAR: ketik karakter langsung ke PC siswa
            let (on, lh_opt, pc) = STATE.with(|st| {
                let s = st.borrow();
                (
                    s.remote_modal.direct_control,
                    s.lan_hub.clone(),
                    s.remote_modal.target_pc.clone(),
                )
            });
            if on && (1..=0xFFFF).contains(&a) {
                if let Some(lh) = lh_opt {
                    if a < 32 {
                        // Ctrl+A..Ctrl+Z -> kirim Ctrl + huruf
                        let vk = (a as u16) + 64;
                        LanHub::enqueue_command(&lh, &pc, "INPUT", "KD:17:0");
                        LanHub::enqueue_command(&lh, &pc, "INPUT", &format!("KD:{vk}:0"));
                        LanHub::enqueue_command(&lh, &pc, "INPUT", &format!("KU:{vk}:0"));
                        LanHub::enqueue_command(&lh, &pc, "INPUT", "KU:17:0");
                    } else {
                        LanHub::enqueue_command(&lh, &pc, "INPUT", &format!("KC:{a}:0"));
                    }
                }
            }
            return 0;
        }
        WM_DESTROY => {
            KillTimer(w, 77);
            STATE.with(|st| {
                let mut s = st.borrow_mut();
                s.remote_modal.done = true;
                s.remote_modal.hwnd = 0;
            });
            return 0;
        }
        _ => return DefWindowProcW(w, m, a, b),
    }
    0
}

fn open_remote_viewer_modal(owner: H, pc_name: &str) {
    let (inst, f_med, lh_opt) = STATE.with(|st| {
        let mut s = st.borrow_mut();
        s.remote_modal.target_pc = pc_name.to_string();
        s.remote_modal.done = false;
        s.remote_modal.hovered_btn = 0;
        s.remote_modal.direct_control = true;
        s.remote_modal.last_move_ms = 0;
        (s.instance, s.font_medium, s.lan_hub.clone())
    });
    if let Some(lh) = lh_opt {
        LanHub::enqueue_command(&lh, pc_name, "SCREEN", "HD");
    }

    unsafe {
        let mw = scale(1080);
        let mh = scale(650);
        let mx = (GetSystemMetrics(0) - mw) / 2;
        let my = (GetSystemMetrics(1) - mh) / 2;
        let cls = wide("InksLabRemoteModal");
        let hw = CreateWindowExW(
            WS_EX_TOPMOST,
            cls.as_ptr(),
            wide(&format!("Tampil Layar & Remote · {pc_name}")).as_ptr(),
            WS_POPUP | WS_CLIPCHILDREN,
            mx,
            my,
            mw,
            mh,
            owner,
            0,
            inst,
            0,
        );
        if hw == 0 {
            return;
        }
        let rgn = CreateRoundRectRgn(0, 0, mw + 1, mh + 1, scale(10), scale(10));
        if rgn != 0 {
            SetWindowRgn(hw, rgn, 1);
        }
        STATE.with(|st| st.borrow_mut().remote_modal.hwnd = hw);

        let add_btn = |id: i32, lbl: &str, x: i32, y: i32, bw: i32, bh: i32| {
            let b = CreateWindowExW(
                0,
                wide("BUTTON").as_ptr(),
                wide(lbl).as_ptr(),
                WS_CHILD | WS_VISIBLE | WS_TABSTOP | BS_OWNERDRAW,
                x,
                y,
                bw,
                bh,
                hw,
                id as H,
                inst,
                0,
            );
            SendMessageW(b, WM_SETFONT, f_med as usize, 1);
        };

        // Top-right close button
        add_btn(
            ID_RM_CLOSE,
            "Tutup",
            mw - scale(104),
            scale(20),
            scale(82),
            scale(34),
        );

        // Bottom control bar (generous widths so ZERO button text is truncated!)
        let by = mh - scale(56);
        let bh = scale(36);
        let gap = scale(6);
        let mut bx = scale(18);
        for (bid, blbl, bw) in [
            (ID_RM_DIRECT, "Kendali: AKTIF", scale(152)),
            (ID_RM_RDP, "Remote RDP", scale(126)),
            (ID_RM_SNAP, "Segarkan", scale(106)),
            (ID_RM_SAVE_SHOT, "Simpan Bukti", scale(126)),
            (ID_RM_MSG, "Pesan", scale(86)),
            (ID_RM_LOCK, "Kunci", scale(86)),
            (ID_RM_UNLOCK, "Buka Layar", scale(114)),
            (ID_RM_RESTART, "Restart", scale(96)),
            (ID_RM_SHUT, "Matikan", scale(96)),
        ] {
            add_btn(bid, blbl, bx, by, bw, bh);
            bx += bw + gap;
        }

        if owner != 0 {
            EnableWindow(owner, 0);
        }
        ShowWindow(hw, 5);
        UpdateWindow(hw);
        SetForegroundWindow(hw);
        SetFocus(hw);
        SetTimer(hw, 77, 160, 0);

        let mut msg = [0u64; 8];
        while !STATE.with(|st| st.borrow().remote_modal.done) {
            if GetMessageW(msg.as_mut_ptr(), 0, 0, 0) <= 0 {
                break;
            }
            let m_code = (msg[1] & 0xFFFF_FFFF) as u32;
            let direct_on = STATE.with(|st| st.borrow().remote_modal.direct_control);
            if direct_on && matches!(m_code, WM_KEYDOWN | 0x0101 | 0x0102) {
                if m_code == WM_KEYDOWN {
                    TranslateMessage(msg.as_ptr());
                }
                remote_modal_proc(hw, m_code, msg[2] as usize, msg[3] as isize);
                continue;
            }
            if IsDialogMessageW(hw, msg.as_mut_ptr()) == 0 {
                TranslateMessage(msg.as_ptr());
                DispatchMessageW(msg.as_ptr());
            }
        }
        KillTimer(hw, 77);
        if owner != 0 {
            EnableWindow(owner, 1);
            SetForegroundWindow(owner);
        }
        if hw != 0 {
            DestroyWindow(hw);
        }
        // Refresh monitor grid in case new screen frames arrived
        let mg = GetDlgItem(owner, ID_MONITOR_GRID);
        if mg != 0 {
            InvalidateRect(mg, 0, 0);
        }
    }
}

// ============================================================================
// 100% CUSTOM ROUNDED MODAL DIALOGS (LOGIN, SETUP, BUILDER INSTALLER, PESAN/URL)
// ============================================================================

fn paint_modal(w: H) {
    unsafe {
        let mut ps = PaintStruct {
            hdc: 0,
            erase: 0,
            rc_paint: Rect::default(),
            restore: 0,
            inc_update: 0,
            rgb_reserved: [0; 32],
        };
        let hdc = BeginPaint(w, &mut ps);
        if hdc == 0 {
            return;
        }
        let mut rc = Rect::default();
        GetClientRect(w, &mut rc);
        let cw = rc.right - rc.left;
        let ch = rc.bottom - rc.top;

        let mem_dc = CreateCompatibleDC(hdc);
        let mem_bmp = CreateCompatibleBitmap(hdc, cw, ch);
        let old_bmp = SelectObject(mem_dc, mem_bmp);

        draw_rounded_box(mem_dc, rc, scale(10), COL_WHITE, None);
        // Pita aksen lembut atas
        draw_rounded_box(
            mem_dc,
            Rect {
                left: scale(1),
                top: scale(1),
                right: cw - scale(1),
                bottom: scale(6),
            },
            scale(4),
            COL_PRIMARY,
            None,
        );

        let (title, sub, l1, l2, l3, err, kind, f_h1, f_reg, f_micro, secret_key) =
            STATE.with(|st| {
                let s = st.borrow();
                (
                    s.modal.title.clone(),
                    s.modal.subtitle.clone(),
                    s.modal.lbl1.clone(),
                    s.modal.lbl2.clone(),
                    s.modal.lbl3.clone(),
                    s.modal.error_msg.clone(),
                    s.modal.kind,
                    s.font_h1,
                    s.font_regular,
                    s.font_micro,
                    s.admin_cfg.secret_key.clone(),
                )
            });

        SetBkMode(mem_dc, 1);

        let pad = scale(26);
        draw_brand_emblem(mem_dc, pad, scale(22), scale(40), true);

        SelectObject(mem_dc, f_h1);
        SetTextColor(mem_dc, COL_CHARCOAL);
        let mut rt = Rect {
            left: pad + scale(54),
            top: scale(20),
            right: cw - pad,
            bottom: scale(45),
        };
        DrawTextW(
            mem_dc,
            wide(&title).as_ptr(),
            -1,
            &mut rt,
            DT_LEFT | DT_VCENTER | DT_SINGLELINE,
        );

        SelectObject(mem_dc, f_reg);
        SetTextColor(mem_dc, COL_SLATE);
        let mut rs = Rect {
            left: pad + scale(54),
            top: scale(44),
            right: cw - pad,
            bottom: scale(64),
        };
        DrawTextW(
            mem_dc,
            wide(&sub).as_ptr(),
            -1,
            &mut rs,
            DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS,
        );

        // Jika InstallerBuilder atau PortalManager, tampilkan badge informasi di atas form
        let mut y_cursor = scale(78);
        if kind == ModalKind::InstallerBuilder || kind == ModalKind::PortalManager {
            let banner_txt = if kind == ModalKind::InstallerBuilder {
                format!("Kunci Keamanan Lab Aktif:  {secret_key}   (HMAC-SHA256 Terenkripsi)")
            } else {
                STATE.with(|st| {
                    if let Some(ref ph) = st.borrow().portal_hub {
                        if let Ok(g) = ph.lock() {
                            return format!(
                                "Aktif: http://{}:{}  •  IP: http://{}:{}  •  {} Tugas Masuk",
                                g.config.domain,
                                g.active_port,
                                g.local_ip,
                                g.active_port,
                                g.submissions.len()
                            );
                        }
                    }
                    "Portal Tugas Lokal siap diaktifkan".into()
                })
            };
            let key_rc = Rect {
                left: pad,
                top: y_cursor,
                right: cw - pad,
                bottom: y_cursor + scale(32),
            };
            draw_rounded_box(mem_dc, key_rc, scale(8), COL_SOFT_TINT, None);
            SelectObject(mem_dc, f_micro);
            SetTextColor(mem_dc, COL_SECONDARY);
            let mut ktxt = key_rc;
            DrawTextW(
                mem_dc,
                wide(&banner_txt).as_ptr(),
                -1,
                &mut ktxt,
                DT_CENTER | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS,
            );
            y_cursor += scale(42);
        }

        // Gambar label & kapsul #F2F4FF untuk tiap field aktif
        for lbl in [&l1, &l2, &l3] {
            if lbl.is_empty() {
                continue;
            }
            SelectObject(mem_dc, f_micro);
            SetTextColor(mem_dc, COL_SLATE);
            let mut rl = Rect {
                left: pad + scale(4),
                top: y_cursor,
                right: cw - pad,
                bottom: y_cursor + scale(18),
            };
            DrawTextW(
                mem_dc,
                wide(lbl).as_ptr(),
                -1,
                &mut rl,
                DT_LEFT | DT_VCENTER | DT_SINGLELINE,
            );

            let pill_rc = Rect {
                left: pad,
                top: y_cursor + scale(20),
                right: cw - pad,
                bottom: y_cursor + scale(56),
            };
            draw_rounded_box(mem_dc, pill_rc, scale(8), COL_SOFT_TINT, None);
            y_cursor += scale(66);
        }

        if !err.is_empty() {
            SelectObject(mem_dc, f_micro);
            SetTextColor(mem_dc, COL_CRIT_FG);
            let mut re = Rect {
                left: pad + scale(4),
                top: y_cursor - scale(4),
                right: cw - pad,
                bottom: y_cursor + scale(18),
            };
            DrawTextW(
                mem_dc,
                wide(&err).as_ptr(),
                -1,
                &mut re,
                DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS,
            );
        }

        BitBlt(hdc, 0, 0, cw, ch, mem_dc, 0, 0, SRCCOPY);
        SelectObject(mem_dc, old_bmp);
        DeleteObject(mem_bmp);
        DeleteDC(mem_dc);
        EndPaint(w, &ps);
    }
}

unsafe extern "system" fn modal_proc(w: H, m: u32, a: usize, b: H) -> H {
    match m {
        WM_ERASEBKGND => return 1,
        WM_PAINT => {
            paint_modal(w);
            return 0;
        }
        WM_DRAWITEM => {
            if b != 0 {
                let dis = &*(b as *const DrawItemStruct);
                if dis.ctl_type == 4 {
                    let hov = STATE.with(|st| st.borrow().modal.hovered_btn);
                    draw_pill_button(dis, hov);
                    return 1;
                }
            }
        }
        WM_SETCURSOR => {
            let child = a as H;
            let cid = if child != 0 && child != w {
                GetDlgCtrlID(child)
            } else {
                0
            };
            let is_btn = matches!(cid, ID_MODAL_OK | ID_MODAL_ALT | ID_MODAL_CANCEL);
            let next = if is_btn { cid } else { 0 };
            let prev = STATE.with(|st| st.borrow().modal.hovered_btn);
            if prev != next {
                STATE.with(|st| st.borrow_mut().modal.hovered_btn = next);
                if prev != 0 {
                    InvalidateRect(GetDlgItem(w, prev), 0, 0);
                }
                if next != 0 {
                    InvalidateRect(GetDlgItem(w, next), 0, 0);
                }
            }
            if next != 0 {
                SetCursor(STATE.with(|st| st.borrow().cursor_hand));
                return 1;
            }
            return DefWindowProcW(w, m, a, b);
        }
        WM_CTLCOLOREDIT => {
            let hdc = a as H;
            SetBkMode(hdc, 2);
            SetBkColor(hdc, COL_SOFT_TINT);
            SetTextColor(hdc, COL_CHARCOAL);
            return STATE.with(|st| st.borrow().soft_tint_brush);
        }
        WM_COMMAND => {
            let id = (a & 0xFFFF) as i32;
            let code = (a >> 16) & 0xFFFF;
            if (id == ID_MODAL_OK || (id == 1 && code == 0))
                || id == ID_MODAL_ALT
                || id == ID_MODAL_CANCEL
                || (id == 2 && code == 0)
            {
                let v1 = get_text(w, ID_MODAL_ED1);
                let v2 = get_text(w, ID_MODAL_ED2);
                let v3 = get_text(w, ID_MODAL_ED3);
                let res_code = if id == ID_MODAL_OK || id == 1 {
                    1
                } else if id == ID_MODAL_ALT {
                    2
                } else {
                    0
                };
                STATE.with(|st| {
                    let mut s = st.borrow_mut();
                    s.modal.val1 = v1;
                    s.modal.val2 = v2;
                    s.modal.val3 = v3;
                    s.modal.result = res_code;
                    s.modal.done = true;
                });
                PostMessageW(w, 0, 0, 0);
                return 0;
            }
        }
        WM_DESTROY => {
            STATE.with(|st| {
                let mut s = st.borrow_mut();
                s.modal.done = true;
                s.modal.hwnd = 0;
            });
            return 0;
        }
        _ => return DefWindowProcW(w, m, a, b),
    }
    0
}

#[allow(clippy::too_many_arguments)]
fn show_custom_modal(
    owner: H,
    kind: ModalKind,
    title: &str,
    subtitle: &str,
    fields: &[(&str, &str, &str, bool)], // (label, default_val, placeholder, is_password)
    ok_label: &str,
    alt_label: Option<&str>,
    cancel_label: &str,
    error_msg: &str,
) -> (i32, String, String, String) {
    let field_count = fields.len().min(3);
    let extra_h = if kind == ModalKind::InstallerBuilder || kind == ModalKind::PortalManager {
        scale(42)
    } else {
        0
    };
    let mw = scale(520);
    let mh = scale(165) + extra_h + (field_count as i32) * scale(66);

    let (inst, f_reg, f_med) = STATE.with(|st| {
        let mut s = st.borrow_mut();
        s.modal.kind = kind;
        s.modal.done = false;
        s.modal.result = 0;
        s.modal.title = title.into();
        s.modal.subtitle = subtitle.into();
        s.modal.lbl1 = fields.first().map(|f| f.0.to_string()).unwrap_or_default();
        s.modal.lbl2 = fields.get(1).map(|f| f.0.to_string()).unwrap_or_default();
        s.modal.lbl3 = fields.get(2).map(|f| f.0.to_string()).unwrap_or_default();
        s.modal.val1.clear();
        s.modal.val2.clear();
        s.modal.val3.clear();
        s.modal.error_msg = error_msg.into();
        s.modal.hovered_btn = 0;
        (s.instance, s.font_regular, s.font_medium)
    });

    unsafe {
        if owner != 0 {
            EnableWindow(owner, 0);
        }
        let sw = GetSystemMetrics(0);
        let sh = GetSystemMetrics(1);
        let mx = (sw - mw) / 2;
        let my = (sh - mh) / 2;

        let dlg = CreateWindowExW(
            WS_EX_TOPMOST,
            wide("InksLabModal").as_ptr(),
            wide(title).as_ptr(),
            WS_POPUP,
            mx,
            my,
            mw,
            mh,
            owner,
            0,
            inst,
            0,
        );
        if dlg == 0 {
            if owner != 0 {
                EnableWindow(owner, 1);
            }
            return (0, String::new(), String::new(), String::new());
        }

        let rgn = CreateRoundRectRgn(0, 0, mw + 1, mh + 1, scale(10), scale(10));
        if rgn != 0 {
            SetWindowRgn(dlg, rgn, 1);
        }
        STATE.with(|st| st.borrow_mut().modal.hwnd = dlg);

        let pad = scale(26);
        let mut y_cur = scale(78) + extra_h;
        let ed_ids = [ID_MODAL_ED1, ID_MODAL_ED2, ID_MODAL_ED3];
        let mut first_ed = 0;

        for (i, &(_, def_val, placeholder, is_pwd)) in fields.iter().take(3).enumerate() {
            let mut st = WS_CHILD | WS_VISIBLE | WS_TABSTOP | ES_AUTOHSCROLL;
            if is_pwd {
                st |= ES_PASSWORD;
            }
            let ed = CreateWindowExW(
                0,
                wide("EDIT").as_ptr(),
                wide(def_val).as_ptr(),
                st,
                pad + scale(14),
                y_cur + scale(28),
                mw - pad * 2 - scale(28),
                scale(22),
                dlg,
                ed_ids[i] as H,
                inst,
                0,
            );
            SendMessageW(ed, WM_SETFONT, f_reg as usize, 1);
            SendMessageW(ed, EM_SETCUEBANNER, 1, wide(placeholder).as_ptr() as H);
            if first_ed == 0 {
                first_ed = ed;
            }
            y_cur += scale(66);
        }

        // Tombol bawah kapsul modern
        let btn_h = scale(38);
        let btn_y = mh - scale(22) - btn_h;
        let ok_w = scale(152);
        let cancel_w = scale(96);

        let btn_ok = CreateWindowExW(
            0,
            wide("BUTTON").as_ptr(),
            wide(ok_label).as_ptr(),
            WS_CHILD | WS_VISIBLE | WS_TABSTOP | BS_OWNERDRAW,
            mw - pad - ok_w,
            btn_y,
            ok_w,
            btn_h,
            dlg,
            ID_MODAL_OK as H,
            inst,
            0,
        );
        SendMessageW(btn_ok, WM_SETFONT, f_med as usize, 1);

        let btn_cancel = CreateWindowExW(
            0,
            wide("BUTTON").as_ptr(),
            wide(cancel_label).as_ptr(),
            WS_CHILD | WS_VISIBLE | WS_TABSTOP | BS_OWNERDRAW,
            mw - pad - ok_w - scale(8) - cancel_w,
            btn_y,
            cancel_w,
            btn_h,
            dlg,
            ID_MODAL_CANCEL as H,
            inst,
            0,
        );
        SendMessageW(btn_cancel, WM_SETFONT, f_med as usize, 1);

        if let Some(alt_lbl) = alt_label {
            let alt_w = scale(178);
            let btn_alt = CreateWindowExW(
                0,
                wide("BUTTON").as_ptr(),
                wide(alt_lbl).as_ptr(),
                WS_CHILD | WS_VISIBLE | WS_TABSTOP | BS_OWNERDRAW,
                pad,
                btn_y,
                alt_w,
                btn_h,
                dlg,
                ID_MODAL_ALT as H,
                inst,
                0,
            );
            SendMessageW(btn_alt, WM_SETFONT, f_med as usize, 1);
        }

        ShowWindow(dlg, 5);
        UpdateWindow(dlg);
        SetForegroundWindow(dlg);
        if first_ed != 0 {
            SetFocus(first_ed);
        }

        let mut msg = [0u64; 8];
        while !STATE.with(|st| st.borrow().modal.done) {
            if GetMessageW(msg.as_mut_ptr(), 0, 0, 0) <= 0 {
                break;
            }
            if IsDialogMessageW(dlg, msg.as_mut_ptr()) == 0 {
                TranslateMessage(msg.as_ptr());
                DispatchMessageW(msg.as_ptr());
            }
        }

        DestroyWindow(dlg);
        if owner != 0 {
            EnableWindow(owner, 1);
            SetForegroundWindow(owner);
        }
    }

    STATE.with(|st| {
        let s = st.borrow();
        (
            s.modal.result,
            s.modal.val1.clone(),
            s.modal.val2.clone(),
            s.modal.val3.clone(),
        )
    })
}

/// Alur Setup Pertama Kali atau Login Admin yang melindungi akses Dashboard.
fn authenticate_admin_flow() -> Option<(AdminConfig, String, String, String)> {
    if let Some(cfg) = AdminConfig::load() {
        let mut err = String::new();
        loop {
            let lab_cnt = cfg.lab_list.len().max(1);
            let (res, user_in, pwd, _) = show_custom_modal(
                0,
                ModalKind::LoginAdmin,
                "Masuk InksLab (Multi-Lab)",
                &format!(
                    "{} Lab Terdaftar  •  Masuk sebagai Superadmin, Teknisi Lab, atau Guru Lab",
                    lab_cnt
                ),
                &[
                    (
                        "Username (kosongkan untuk Superadmin, atau ketik akun Teknisi/Guru)",
                        "admin",
                        "admin / teknisi1 / guru_lab1...",
                        false,
                    ),
                    ("Password Akun", "", "Masukkan password...", true),
                ],
                "Masuk InksLab",
                None,
                "Keluar",
                &err,
            );
            if res != 1 {
                return None;
            }
            if let Some((uname, role, assigned_lab)) = cfg.authenticate(&user_in, &pwd) {
                return Some((cfg, uname, role, assigned_lab));
            }
            err = "Username atau password tidak cocok. Silakan coba kembali.".into();
        }
    } else {
        let mut err = String::new();
        loop {
            let (res, lab_or_code, pwd1, pwd2) = show_custom_modal(
                0,
                ModalKind::SetupAdmin,
                "Pengaturan Awal Superadmin InksLab",
                "Tentukan jumlah lab (mis. 7) atau daftar nama lab & buat password Superadmin",
                &[
                    (
                        "Jumlah Lab (mis. 7) atau Daftar Nama Lab dipisah koma (atau Kode LNXKEY2-...)",
                        "7",
                        "Contoh: 7  atau  Lab TKJ 1, Lab RPL 1, Lab MM 1...",
                        false,
                    ),
                    (
                        "Buat Password Superadmin (minimal 4 karakter)",
                        "",
                        "Password Superadmin...",
                        true,
                    ),
                    (
                        "Konfirmasi Password Superadmin",
                        "",
                        "Ulangi password Superadmin...",
                        true,
                    ),
                ],
                "Simpan & Mulai",
                None,
                "Keluar",
                &err,
            );
            if res != 1 {
                return None;
            }
            if lab_or_code.trim().is_empty() {
                err = "Jumlah atau nama laboratorium tidak boleh kosong.".into();
                continue;
            }
            if pwd1.len() < 4 {
                err = "Password Superadmin minimal 4 karakter.".into();
                continue;
            }
            if pwd1 != pwd2 {
                err = "Konfirmasi password tidak sama.".into();
                continue;
            }

            let salt = generate_lab_key();
            let pwd_hash = hash_password(&salt, &pwd1);

            let default_portal_dir = PortalConfig::default()
                .storage_dir
                .to_string_lossy()
                .to_string();
            let cfg = if let Some((imp_lab, imp_secret, imp_host, imp_folder)) =
                import_admin_transfer_code(&lab_or_code)
            {
                let labs = parse_labs_spec(&imp_lab);
                AdminConfig {
                    lab_name: labs.first().cloned().unwrap_or_else(|| "Lab 1".into()),
                    secret_key: imp_secret,
                    password_salt: salt,
                    password_hash: pwd_hash,
                    master_host_hint: imp_host,
                    shared_folder: imp_folder,
                    portal_domain: "inkslab.com".into(),
                    portal_port: 8080,
                    portal_dir: default_portal_dir,
                    portal_classes: "X-RPL-1, X-RPL-2, XI-TKJ-1, XII-MM-1".into(),
                    portal_accepting: true,
                    portal_assignment: "Tugas Praktikum".into(),
                    portal_max_mb: 50,
                    portal_allowed_exts: String::new(),
                    portal_show_list: true,
                    portal_allow_resubmit: true,
                    blocked_domains: String::new(),
                    lab_list: labs,
                    users: Vec::new(),
                }
            } else {
                let legacy_folder = fs::read_to_string(local("InksLab-folder.txt"))
                    .unwrap_or_default()
                    .trim()
                    .to_string();
                let labs = parse_labs_spec(&lab_or_code);
                AdminConfig {
                    lab_name: labs.first().cloned().unwrap_or_else(|| "Lab 1".into()),
                    secret_key: generate_lab_key(),
                    password_salt: salt,
                    password_hash: pwd_hash,
                    master_host_hint: String::new(),
                    shared_folder: legacy_folder,
                    portal_domain: "inkslab.com".into(),
                    portal_port: 8080,
                    portal_dir: default_portal_dir,
                    portal_classes: "X-RPL-1, X-RPL-2, XI-TKJ-1, XII-MM-1".into(),
                    portal_accepting: true,
                    portal_assignment: "Tugas Praktikum".into(),
                    portal_max_mb: 50,
                    portal_allowed_exts: String::new(),
                    portal_show_list: true,
                    portal_allow_resubmit: true,
                    blocked_domains: String::new(),
                    lab_list: labs,
                    users: Vec::new(),
                }
            };

            let _ = cfg.save();
            return Some((
                cfg,
                "Superadmin".to_string(),
                "SUPERADMIN".to_string(),
                String::new(),
            ));
        }
    }
}

fn open_installer_builder_modal(w: H) {
    let cfg_snap = STATE.with(|st| st.borrow().admin_cfg.clone());
    let cur_folder = get_text(w, ID_FOLDER_EDIT);
    let auto_ips = detect_all_local_ipv4().join(", ");
    let default_host_hint = if cfg_snap.master_host_hint.trim().is_empty() {
        auto_ips.clone()
    } else {
        cfg_snap.master_host_hint.clone()
    };
    let (res, lab_name, host_hint, folder_hint) = show_custom_modal(
        w,
        ModalKind::InstallerBuilder,
        "Pembuat Installer Client & Kunci Lab",
        "Buat 1 file Setup siap klik ganda di PC siswa (mendukung multi-IP & lintas subnet)",
        &[
            (
                "Nama Ruang Lab untuk Client ini",
                &cfg_snap.lab_name,
                "Contoh: Lab Komputer 1",
                false,
            ),
            (
                "IP / Hostname PC Admin (otomatis terisi — boleh multi-IP dipisah koma)",
                &default_host_hint,
                "Contoh: 192.168.1.10, 40.47.197.202",
                false,
            ),
            (
                "Folder Bersama SMB (Opsional — Mode Hybrid Cadangan)",
                if cur_folder.is_empty() {
                    &cfg_snap.shared_folder
                } else {
                    &cur_folder
                },
                r"Contoh: \\SERVER-LAB\Laporan (boleh kosong)",
                false,
            ),
        ],
        "Buat Setup .exe",
        Some("Salin Kode Kunci Admin"),
        "Tutup",
        "",
    );

    if res == 2 {
        // Salin Kode Transfer Admin agar guru/teknisi lain bisa login di PC berbeda
        let code = export_admin_transfer_code(
            &cfg_snap.lab_name,
            &cfg_snap.secret_key,
            &cfg_snap.master_host_hint,
            &cfg_snap.shared_folder,
        );
        if copy_to_clipboard(w, &code) {
            dialog(
                w,
                "Kode Kunci Admin (LNXKEY2-...) telah disalin ke Clipboard!\n\nTempel kode ini pada pengaturan awal di PC Guru/Teknisi lain agar bisa mengelola lab yang sama tanpa perlu menginstal ulang PC siswa.",
                0x40,
            );
        }
        return;
    }

    if res != 1 {
        return;
    }

    let Some(template_path) = locate_agent_template() else {
        dialog(
            w,
            "Template 'InksLab-Agent.exe' tidak ditemukan di folder yang sama dengan InksLab.exe.\nPastikan InksLab.exe dan InksLab-Agent.exe berada dalam satu folder.",
            0x10,
        );
        return;
    };

    let clean_lab = if lab_name.trim().is_empty() {
        cfg_snap.lab_name.clone()
    } else {
        lab_name.trim().to_string()
    };

    // Simpan preferensi hint terbaru ke admin.cfg
    STATE.with(|st| {
        let mut s = st.borrow_mut();
        s.admin_cfg.lab_name = clean_lab.clone();
        s.admin_cfg.master_host_hint = host_hint.trim().to_string();
        s.admin_cfg.shared_folder = folder_hint.trim().to_string();
        let _ = s.admin_cfg.save();
    });

    let safe_file_suffix: String = clean_lab
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() { c } else { '-' })
        .collect();
    let out_dir = std::env::current_exe()
        .ok()
        .and_then(|p| p.parent().map(|d| d.to_path_buf()))
        .unwrap_or_else(|| local("InksLab"));
    let out_file = out_dir.join(format!("InksLab-Client-Setup-{safe_file_suffix}.exe"));

    let bundle = ClientBundleConfig {
        lab_name: clean_lab.clone(),
        secret_key: cfg_snap.secret_key.clone(),
        master_host: host_hint.trim().to_string(),
        shared_folder: folder_hint.trim().to_string(),
        tcp_port: CONTROL_PORT,
    };

    match build_client_installer(&template_path, &out_file, &bundle) {
        Ok(()) => {
            let ans = dialog(
                w,
                &format!(
                    "Installer Client Mandiri berhasil dibuat!\n\n\
                     • Lokasi File : {}\n\
                     • Ruang Lab   : {clean_lab}\n\
                     • Keamanan    : Kunci Lab tersemat & HMAC-SHA256 aktif\n\n\
                     Cara pakai: Salin file tersebut ke flashdisk/server lalu klik ganda 1x di setiap PC siswa.\n\n\
                     Buka folder tempat file installer disimpan?",
                    out_file.display()
                ),
                0x44,
            );
            if ans == 6 {
                unsafe {
                    ShellExecuteW(
                        w,
                        wide("open").as_ptr(),
                        wide(&out_dir.to_string_lossy()).as_ptr(),
                        0,
                        0,
                        1,
                    );
                }
            }
        }
        Err(e) => {
            dialog(w, &format!("Gagal membuat installer client: {e}"), 0x10);
        }
    }
}

fn open_send_message_modal(w: H) {
    let sel_pc = selected_record().map(|r| r.pc);
    let sub = if let Some(ref pc) = sel_pc {
        format!("Kirim pop-up ke {pc} (tombol utama) atau ke seluruh PC Online di lab")
    } else {
        "Kirim pengumuman pop-up ke seluruh PC Online yang tampil di lab".into()
    };
    let (res, text_msg, _, _) = show_custom_modal(
        w,
        ModalKind::SendMessage,
        "Kirim Pengumuman ke Layar Siswa",
        &sub,
        &[(
            "Isi Pesan Pengumuman",
            "",
            "Contoh: Waktu praktikum tinggal 5 menit, harap segera simpan pekerjaan!",
            false,
        )],
        if sel_pc.is_some() {
            "Kirim ke PC Ini"
        } else {
            "Kirim ke Semua"
        },
        if sel_pc.is_some() {
            Some("Kirim ke Semua Lab")
        } else {
            None
        },
        "Batal",
        "",
    );
    if (res != 1 && res != 2) || text_msg.trim().is_empty() {
        return;
    }
    let hub = STATE.with(|st| st.borrow().lan_hub.clone());
    let Some(hub) = hub else {
        return;
    };

    if res == 1 {
        if let Some(pc) = sel_pc {
            LanHub::enqueue_command(&hub, &pc, "MSG", text_msg.trim());
            dialog(
                w,
                &format!(
                    "Pesan pengumuman dijadwalkan untuk tampil di layar {pc} (dalam <= 10 detik)."
                ),
                0x40,
            );
            return;
        }
    }
    let targets: Vec<String> = STATE.with(|st| {
        st.borrow()
            .rows
            .iter()
            .filter(|r| r.is_online)
            .map(|r| r.pc.clone())
            .collect()
    });
    for pc in &targets {
        LanHub::enqueue_command(&hub, pc, "MSG", text_msg.trim());
    }
    dialog(
        w,
        &format!(
            "Pesan pengumuman dijadwalkan untuk tampil di {} PC Online.",
            targets.len()
        ),
        0x40,
    );
}

fn open_launch_url_modal(w: H) {
    let sel_pc = selected_record().map(|r| r.pc);
    let (res, url_str, _, _) = show_custom_modal(
        w,
        ModalKind::OpenUrl,
        "Buka Website / Link Ujian Serentak",
        "Buka alamat web secara otomatis di browser default PC siswa",
        &[(
            "Alamat Website (wajib diawali https:// atau http://)",
            "https://",
            "Contoh: https://ujian.sekolah.sch.id",
            false,
        )],
        "Buka di Semua Lab",
        if sel_pc.is_some() {
            Some("Hanya di PC Terpilih")
        } else {
            None
        },
        "Batal",
        "",
    );
    if res != 1 && res != 2 {
        return;
    }
    let clean = url_str.trim();
    if !clean.starts_with("http://") && !clean.starts_with("https://") {
        dialog(w, "Alamat URL harus diawali http:// atau https://", 0x30);
        return;
    }
    let hub = STATE.with(|st| st.borrow().lan_hub.clone());
    let Some(hub) = hub else {
        return;
    };

    if res == 2 {
        if let Some(pc) = sel_pc {
            LanHub::enqueue_command(&hub, &pc, "URL", clean);
            dialog(
                w,
                &format!("Perintah buka URL '{clean}' dikirim ke {pc}."),
                0x40,
            );
        }
    } else {
        let targets: Vec<String> = STATE.with(|st| {
            st.borrow()
                .rows
                .iter()
                .filter(|r| r.is_online)
                .map(|r| r.pc.clone())
                .collect()
        });
        for pc in &targets {
            LanHub::enqueue_command(&hub, pc, "URL", clean);
        }
        dialog(
            w,
            &format!(
                "Perintah buka URL '{clean}' dikirim ke {} PC Online.",
                targets.len()
            ),
            0x40,
        );
    }
}

fn open_lock_screen_modal(w: H) {
    let sel = selected_record();
    let sub = if let Some(ref r) = sel {
        format!(
            "Kunci layar {} sementara (bisa dibuka kembali kapan saja lewat tombol 'Buka Layar')",
            r.pc
        )
    } else {
        "Kunci layar seluruh PC Online sementara (bisa dibuka kembali lewat tombol 'Buka Layar')"
            .into()
    };
    let (res, msg_in, _, _) = show_custom_modal(
        w,
        ModalKind::SendMessage,
        "Kunci Layar Siswa Sementara",
        &sub,
        &[(
            "Pesan yang Tampil di Layar Terkunci (Opsional)",
            "Harap perhatikan penjelasan Guru di depan kelas.",
            "Contoh: Harap perhatikan penjelasan Guru di depan kelas.",
            false,
        )],
        if sel.is_some() {
            "Kunci PC Ini"
        } else {
            "Kunci Semua Lab"
        },
        if sel.is_some() {
            Some("Kunci Semua Lab")
        } else {
            None
        },
        "Batal",
        "",
    );
    if res != 1 && res != 2 {
        return;
    }
    let payload = if msg_in.trim().is_empty() {
        "Harap perhatikan penjelasan Guru di depan kelas."
    } else {
        msg_in.trim()
    };
    let hub = STATE.with(|st| st.borrow().lan_hub.clone());
    let Some(hub) = hub else {
        return;
    };

    if res == 1 {
        if let Some(r) = sel {
            LanHub::enqueue_command(&hub, &r.pc, "LOCK", payload);
            write_power_log(&r.pc, &r.ip, &r.mac, "Kunci Layar", true, payload);
            dialog(
                w,
                &format!(
                    "Perintah Kunci Layar dikirim ke {}.\n\nUntuk membuka kembali, klik tombol 'Buka Layar' di Dashboard.\n(Darurat di PC siswa: Ctrl+Shift+Alt+U)",
                    r.pc
                ),
                0x40,
            );
            return;
        }
    }

    let targets: Vec<PcRecord> = STATE.with(|st| {
        st.borrow()
            .rows
            .iter()
            .filter(|r| r.is_online)
            .cloned()
            .collect()
    });
    for r in &targets {
        LanHub::enqueue_command(&hub, &r.pc, "LOCK", payload);
        write_power_log(&r.pc, &r.ip, &r.mac, "Kunci Layar (Semua)", true, payload);
    }
    dialog(
        w,
        &format!(
            "Perintah Kunci Layar dikirim ke {} PC Online.\n\nUntuk membuka kembali semuanya, klik tombol 'Buka Layar' di Dashboard.",
            targets.len()
        ),
        0x40,
    );
}

fn open_unlock_screen_flow(w: H) {
    let hub = STATE.with(|st| st.borrow().lan_hub.clone());
    let Some(hub) = hub else {
        return;
    };
    let sel = selected_record();

    let (res, _, _, _) = show_custom_modal(
        w,
        ModalKind::SendMessage,
        "Buka Kunci Layar Siswa (Unlock)",
        if let Some(ref r) = sel {
            format!(
                "Buka kunci layar {} atau seluruh PC Online di lab (terbuka otomatis dalam <= 3 detik)",
                r.pc
            )
        } else {
            "Buka kunci layar seluruh PC Online di lab secara serentak (<= 3 detik)".into()
        }
        .as_str(),
        &[],
        if sel.is_some() {
            "Buka PC Ini"
        } else {
            "Buka Semua Lab"
        },
        if sel.is_some() {
            Some("Buka Semua Lab")
        } else {
            None
        },
        "Batal",
        "",
    );

    if res != 1 && res != 2 {
        return;
    }

    if res == 1 {
        if let Some(r) = sel {
            LanHub::enqueue_command(&hub, &r.pc, "UNLOCK", "");
            write_power_log(&r.pc, &r.ip, &r.mac, "Buka Layar", true, "UNLOCK");
            dialog(
                w,
                &format!("Perintah Buka Layar (UNLOCK) dikirim ke {}. Layar akan terbuka otomatis dalam <= 3 detik.", r.pc),
                0x40,
            );
            return;
        }
    }

    let targets: Vec<PcRecord> = STATE.with(|st| {
        st.borrow()
            .rows
            .iter()
            .filter(|r| r.is_online)
            .cloned()
            .collect()
    });
    for r in &targets {
        LanHub::enqueue_command(&hub, &r.pc, "UNLOCK", "");
        write_power_log(&r.pc, &r.ip, &r.mac, "Buka Layar (Semua)", true, "UNLOCK");
    }
    dialog(
        w,
        &format!(
            "Perintah Buka Layar (UNLOCK) dikirim ke {} PC Online. Seluruh layar akan terbuka otomatis dalam <= 3 detik.",
            targets.len()
        ),
        0x40,
    );
}

// ============================================================================
// SPLASH SCREEN MODERN ROUNDED CARD
// ============================================================================

fn paint_splash(w: H) {
    unsafe {
        let mut ps = PaintStruct {
            hdc: 0,
            erase: 0,
            rc_paint: Rect::default(),
            restore: 0,
            inc_update: 0,
            rgb_reserved: [0; 32],
        };
        let hdc = BeginPaint(w, &mut ps);
        if hdc == 0 {
            return;
        }

        let mut rc = Rect::default();
        GetClientRect(w, &mut rc);
        let cw = rc.right - rc.left;
        let ch = rc.bottom - rc.top;

        let mem_dc = CreateCompatibleDC(hdc);
        let mem_bmp = CreateCompatibleBitmap(hdc, cw, ch);
        let old_bmp = SelectObject(mem_dc, mem_bmp);

        let bg_br = CreateSolidBrush(COL_PAGE_BG);
        FillRect(mem_dc, &rc, bg_br);
        DeleteObject(bg_br);

        draw_rounded_box(mem_dc, rc, scale(10), COL_PAGE_BG, None);
        let card_pad = scale(22);
        let inner_card = Rect {
            left: card_pad,
            top: card_pad,
            right: cw - card_pad,
            bottom: ch - card_pad,
        };
        draw_elevated_card(mem_dc, inner_card, scale(22), COL_WHITE);

        let (progress, pulse, stage, f_kicker, f_brand, f_sub, f_status, f_badge) =
            STATE.with(|st| {
                let s = &st.borrow().splash;
                (
                    s.progress.clamp(0, 100),
                    s.pulse_tick,
                    s.stage.clone(),
                    s.font_kicker,
                    s.font_brand,
                    s.font_sub,
                    s.font_status,
                    s.font_badge,
                )
            });

        let emb_x = inner_card.left + scale(26);
        let emb_y = inner_card.top + scale(24);
        let emb_sz = scale(62);
        draw_brand_emblem(mem_dc, emb_x, emb_y, emb_sz, pulse.is_multiple_of(2));

        SetBkMode(mem_dc, 1);
        let text_x = emb_x + emb_sz + scale(18);
        SelectObject(mem_dc, f_kicker);
        SetTextColor(mem_dc, COL_PRIMARY);
        let mut rc_kicker = Rect {
            left: text_x,
            top: emb_y + scale(1),
            right: inner_card.right - scale(125),
            bottom: emb_y + scale(18),
        };
        DrawTextW(
            mem_dc,
            wide("INKSCOD LABORATORY SUITE").as_ptr(),
            -1,
            &mut rc_kicker,
            DT_LEFT | DT_VCENTER | DT_SINGLELINE,
        );

        SelectObject(mem_dc, f_brand);
        SetTextColor(mem_dc, COL_CHARCOAL);
        let mut rc_brand = Rect {
            left: text_x,
            top: emb_y + scale(17),
            right: inner_card.right - scale(125),
            bottom: emb_y + scale(50),
        };
        DrawTextW(
            mem_dc,
            wide("InksLab").as_ptr(),
            -1,
            &mut rc_brand,
            DT_LEFT | DT_VCENTER | DT_SINGLELINE,
        );

        SelectObject(mem_dc, f_sub);
        SetTextColor(mem_dc, COL_SLATE);
        let mut rc_sub = Rect {
            left: text_x,
            top: emb_y + scale(49),
            right: inner_card.right - scale(24),
            bottom: emb_y + scale(70),
        };
        DrawTextW(
            mem_dc,
            wide("Server LAN Terenkripsi, Client Installer Mandiri & Kendali Lab").as_ptr(),
            -1,
            &mut rc_sub,
            DT_LEFT | DT_VCENTER | DT_SINGLELINE,
        );

        let badge_w = scale(104);
        let badge_h = scale(26);
        let badge_rc = Rect {
            left: inner_card.right - scale(24) - badge_w,
            top: emb_y + scale(4),
            right: inner_card.right - scale(24),
            bottom: emb_y + scale(4) + badge_h,
        };
        draw_rounded_box(mem_dc, badge_rc, scale(8), COL_SOFT_TINT, None);
        SelectObject(mem_dc, f_badge);
        SetTextColor(mem_dc, COL_SECONDARY);
        let mut rc_btxt = badge_rc;
        DrawTextW(
            mem_dc,
            wide("v2.0 PRO").as_ptr(),
            -1,
            &mut rc_btxt,
            DT_CENTER | DT_VCENTER | DT_SINGLELINE,
        );

        let mod_y = emb_y + emb_sz + scale(22);
        let mod_h = scale(36);
        let mod_area_w = (inner_card.right - inner_card.left) - scale(52);
        let mod_gap = scale(10);
        let mod_w = (mod_area_w - mod_gap * 2) / 3;

        let modules = [
            ("HMAC-SHA256 Auth", 20),
            ("LAN Auto-Discovery", 55),
            ("Kendali & Installer", 85),
        ];
        let no_pen = GetStockObject(8);
        for (i, (label, thresh)) in modules.iter().enumerate() {
            let mx = inner_card.left + scale(26) + i as i32 * (mod_w + mod_gap);
            let active = progress >= *thresh;
            let m_rc = Rect {
                left: mx,
                top: mod_y,
                right: mx + mod_w,
                bottom: mod_y + mod_h,
            };
            let (m_fill, _m_border, m_text, dot_c) = if active {
                (
                    COL_SOFT_TINT,
                    Some(COL_LIGHT_BLUE),
                    COL_SECONDARY,
                    COL_PRIMARY,
                )
            } else {
                (COL_PAGE_BG, Some(COL_CARD_BORDER), COL_SLATE, COL_MUTED)
            };
            draw_rounded_box(mem_dc, m_rc, scale(8), m_fill, None);
            let d_br = CreateSolidBrush(dot_c);
            let op = SelectObject(mem_dc, no_pen);
            let ob = SelectObject(mem_dc, d_br);
            let cy_d = mod_y + mod_h / 2;
            Ellipse(
                mem_dc,
                mx + scale(12),
                cy_d - scale(4),
                mx + scale(20),
                cy_d + scale(4),
            );
            SelectObject(mem_dc, op);
            SelectObject(mem_dc, ob);
            DeleteObject(d_br);

            SelectObject(mem_dc, f_badge);
            SetTextColor(mem_dc, m_text);
            let mut l_rc = Rect {
                left: mx + scale(25),
                top: mod_y,
                right: mx + mod_w - scale(8),
                bottom: mod_y + mod_h,
            };
            DrawTextW(
                mem_dc,
                wide(label).as_ptr(),
                -1,
                &mut l_rc,
                DT_LEFT | DT_VCENTER | DT_SINGLELINE,
            );
        }

        let status_y = inner_card.bottom - scale(68);
        SelectObject(mem_dc, f_status);
        SetTextColor(mem_dc, COL_CHARCOAL);
        let mut rc_st = Rect {
            left: inner_card.left + scale(26),
            top: status_y,
            right: inner_card.right - scale(92),
            bottom: status_y + scale(22),
        };
        DrawTextW(
            mem_dc,
            wide(&stage).as_ptr(),
            -1,
            &mut rc_st,
            DT_LEFT | DT_VCENTER | DT_SINGLELINE,
        );

        let pct_rc = Rect {
            left: inner_card.right - scale(78),
            top: status_y,
            right: inner_card.right - scale(26),
            bottom: status_y + scale(22),
        };
        draw_rounded_box(mem_dc, pct_rc, scale(8), COL_PRIMARY, None);
        SelectObject(mem_dc, f_badge);
        SetTextColor(mem_dc, COL_WHITE);
        let mut pct_txt_rc = pct_rc;
        DrawTextW(
            mem_dc,
            wide(&format!("{progress}%")).as_ptr(),
            -1,
            &mut pct_txt_rc,
            DT_CENTER | DT_VCENTER | DT_SINGLELINE,
        );

        let bar_x = inner_card.left + scale(26);
        let bar_y = status_y + scale(28);
        let bar_w = (inner_card.right - inner_card.left) - scale(52);
        let bar_h = scale(9);
        draw_gauge_bar(
            mem_dc,
            Rect {
                left: bar_x,
                top: bar_y,
                right: bar_x + bar_w,
                bottom: bar_y + bar_h,
            },
            progress as u32,
            COL_PRIMARY,
            COL_SOFT_TINT,
        );

        SelectObject(mem_dc, f_badge);
        SetTextColor(mem_dc, COL_MUTED);
        let mut rc_foot = Rect {
            left: bar_x,
            top: bar_y + bar_h + scale(7),
            right: bar_x + bar_w,
            bottom: inner_card.bottom - scale(6),
        };
        DrawTextW(
            mem_dc,
            wide("Windows 10 / 11 x64 Native  •  100% Custom Modern UI  •  Mode Hybrid LAN + SMB")
                .as_ptr(),
            -1,
            &mut rc_foot,
            DT_LEFT | DT_VCENTER | DT_SINGLELINE,
        );

        BitBlt(hdc, 0, 0, cw, ch, mem_dc, 0, 0, SRCCOPY);
        SelectObject(mem_dc, old_bmp);
        DeleteObject(mem_bmp);
        DeleteDC(mem_dc);
        EndPaint(w, &ps);
    }
}

unsafe extern "system" fn splash_proc(w: H, m: u32, a: usize, b: H) -> H {
    match m {
        WM_ERASEBKGND => 1,
        WM_PAINT => {
            paint_splash(w);
            0
        }
        WM_TIMER => {
            STATE.with(|st| {
                let mut s = st.borrow_mut();
                s.splash.pulse_tick = s.splash.pulse_tick.wrapping_add(1);
            });
            InvalidateRect(w, 0, 0);
            0
        }
        _ => DefWindowProcW(w, m, a, b),
    }
}

fn pump_pending_messages() {
    unsafe {
        let mut msg = [0u64; 8];
        while PeekMessageW(msg.as_mut_ptr(), 0, 0, 0, 1) != 0 {
            TranslateMessage(msg.as_ptr());
            DispatchMessageW(msg.as_ptr());
        }
    }
}

fn set_splash_stage(splash_hwnd: H, target_pct: i32, stage_msg: &str, min_hold_ms: u64) {
    let start_pct = STATE.with(|st| {
        let mut s = st.borrow_mut();
        s.splash.stage = stage_msg.to_string();
        s.splash.progress
    });

    let t0 = unsafe { GetTickCount64() };
    let steps = (target_pct - start_pct).max(1);
    for step in 1..=steps {
        let cur = start_pct + step;
        STATE.with(|st| {
            let mut s = st.borrow_mut();
            s.splash.progress = cur;
            if step % 4 == 0 {
                s.splash.pulse_tick = s.splash.pulse_tick.wrapping_add(1);
            }
        });
        unsafe {
            InvalidateRect(splash_hwnd, 0, 0);
            UpdateWindow(splash_hwnd);
        }
        pump_pending_messages();

        let elapsed = unsafe { GetTickCount64() }.saturating_sub(t0);
        let expected = min_hold_ms * (step as u64) / (steps as u64);
        if expected > elapsed {
            unsafe {
                Sleep((expected - elapsed).min(20) as u32);
            }
        }
    }
}

// ============================================================================
// CUSTOM PAINT DASHBOARD UTAMA
// ============================================================================

fn paint_dashboard(w: H) {
    unsafe {
        let mut ps = PaintStruct {
            hdc: 0,
            erase: 0,
            rc_paint: Rect::default(),
            restore: 0,
            inc_update: 0,
            rgb_reserved: [0; 32],
        };
        let hdc = BeginPaint(w, &mut ps);
        if hdc == 0 {
            return;
        }
        let mut rc = Rect::default();
        GetClientRect(w, &mut rc);
        let cw = rc.right - rc.left;
        let ch = rc.bottom - rc.top;
        if cw <= 0 || ch <= 0 {
            EndPaint(w, &ps);
            return;
        }

        let mem_dc = CreateCompatibleDC(hdc);
        let mem_bmp = CreateCompatibleBitmap(hdc, cw, ch);
        let old_bmp = SelectObject(mem_dc, mem_bmp);

        let sel_pc = selected_record();

        let (
            page,
            dark_mode,
            m,
            total_pcs,
            online_pcs,
            offline_pcs,
            warning_pcs,
            rows_snapshot,
            activity_hist,
            last_sync,
            _last_ping,
            _status_note,
            key_short,
            lan_up,
            cm_mode,
            cm_secs,
            portal_snap,
            f_h1,
            f_h2,
            f_reg,
            f_med,
            f_kpi,
            f_micro,
        ) = STATE.with(|st| {
            let s = st.borrow();
            let lan_active = s
                .lan_hub
                .as_ref()
                .and_then(|h| h.lock().ok().map(|g| g.tcp_listening))
                .unwrap_or(false);
            let p_snap = s.portal_hub.as_ref().and_then(|ph| {
                ph.lock().ok().map(|g| {
                    (
                        g.running,
                        g.config.accepting_uploads,
                        g.config.domain.clone(),
                        g.active_port,
                        g.local_ip.clone(),
                        g.config.assignment_title.clone(),
                        g.config.storage_dir.to_string_lossy().to_string(),
                        g.config.classes.join(", "),
                        g.config.max_file_mb,
                        g.submissions.clone(),
                    )
                })
            });
            (
                s.active_page,
                s.dark_mode,
                s.metrics,
                s.total_pcs,
                s.online_pcs,
                s.offline_pcs,
                s.warning_pcs,
                s.rows.clone(),
                s.activity_history.clone(),
                s.last_sync_stamp,
                s.last_ping_note.clone(),
                s.status_note.clone(),
                s.admin_cfg.secret_key.clone(),
                lan_active,
                s.active_class_mode,
                s.session_secs_left,
                p_snap,
                s.font_h1,
                s.font_h2,
                s.font_regular,
                s.font_medium,
                s.font_kpi_num,
                s.font_micro,
            )
        });

        let _ = dark_mode;
        let t = current_theme();
        let page_anim = STATE.with(|st| st.borrow().page_anim);
        let bg_br = CreateSolidBrush(t.bg);
        FillRect(mem_dc, &rc, bg_br);
        DeleteObject(bg_br);

        let no_pen = GetStockObject(8);
        let old_p = SelectObject(mem_dc, no_pen);
        let card_r = scale(10);
        SetBkMode(mem_dc, 1);

        // ====================================================================
        // 1. STICKY TOP NAVIGATION BAR + OPTIONAL LEFT SIDEBAR (Borderless)
        // ====================================================================
        let top_br = CreateSolidBrush(t.surface);
        FillRect(mem_dc, &m.topbar, top_br);
        let is_sb = STATE.with(|st| st.borrow().nav_sidebar);
        if is_sb {
            let sb_rc = Rect {
                left: 0,
                top: m.topbar.bottom,
                right: scale(236),
                bottom: ch,
            };
            FillRect(mem_dc, &sb_rc, top_br);
        }
        DeleteObject(top_br);
        if page_anim < 0.99 {
            let ease = 1.0 - (1.0 - page_anim) * (1.0 - page_anim);
            let bar_w = ((cw as f32) * ease) as i32;
            let acc_br = CreateSolidBrush(t.green);
            FillRect(
                mem_dc,
                &Rect {
                    left: 0,
                    top: m.topbar.bottom - scale(2),
                    right: bar_w,
                    bottom: m.topbar.bottom,
                },
                acc_br,
            );
            DeleteObject(acc_br);
        }

        // Brand Logo: Monochrome Black Emblem with White "IL" + Green Dot + "InksLab" / "by Inkscod"
        let pad = scale(22);
        let emb_sz = scale(34);
        let emb_y = (m.topbar.bottom - emb_sz) / 2;
        draw_brand_emblem(mem_dc, pad, emb_y, emb_sz, true);

        let bx = pad + emb_sz + scale(10);
        SelectObject(mem_dc, f_h2);
        SetTextColor(mem_dc, t.text);
        let mut r_brand = Rect {
            left: bx,
            top: m.topbar.top + scale(10),
            right: bx + scale(120),
            bottom: m.topbar.top + scale(34),
        };
        DrawTextW(
            mem_dc,
            wide("InksLab").as_ptr(),
            -1,
            &mut r_brand,
            DT_LEFT | DT_VCENTER | DT_SINGLELINE,
        );
        SelectObject(mem_dc, f_micro);
        SetTextColor(mem_dc, t.muted);
        let mut r_subb = Rect {
            left: bx,
            top: m.topbar.top + scale(32),
            right: bx + scale(120),
            bottom: m.topbar.top + scale(48),
        };
        DrawTextW(
            mem_dc,
            wide("by Inkscod").as_ptr(),
            -1,
            &mut r_subb,
            DT_LEFT | DT_VCENTER | DT_SINGLELINE,
        );

        // ====================================================================
        // 2. PAGE HEADER (Matches InksLab-Desktop.html: Title + Sub on Left,
        //    [Semua Lab ⌄] + [⚡ Aksi cepat] buttons on Right)
        // ====================================================================
        let sync_clock = if last_sync > 0 {
            format!(
                "{} WIB",
                format_timestamp_utc_offset(last_sync, 7 * 3600)
                    .get(11..)
                    .unwrap_or("--:--")
            )
        } else {
            "-".into()
        };
        let mode_suffix = if cm_mode != 0 || cm_secs > 0 {
            if cm_secs > 0 {
                format!(
                    "  •  Mode {} {:02}:{:02}",
                    class_mode_name(cm_mode),
                    cm_secs / 60,
                    cm_secs % 60
                )
            } else {
                format!("  •  Mode {}", class_mode_name(cm_mode))
            }
        } else {
            String::new()
        };
        let lan_tag = if lan_up {
            format!("Server LAN :47822 • Sync {sync_clock}{mode_suffix}")
        } else {
            format!("Mode SMB • Sync {sync_clock}{mode_suffix}")
        };
        let (
            lab_view_mode,
            portal_subtab,
            settings_subtab,
            sched_time,
            sched_action,
            nav_sidebar,
            cur_role,
            cur_lab,
            cfg_labs,
        ) = STATE.with(|st| {
            let s = st.borrow();
            (
                s.lab_view_mode,
                s.portal_subtab,
                s.settings_subtab,
                s.sched_time.clone(),
                s.sched_action.clone(),
                s.nav_sidebar,
                s.current_role.clone(),
                s.selected_lab.clone(),
                s.admin_cfg.lab_list.clone(),
            )
        });
        let in_lab_overview = page == 1 && cur_lab.is_empty() && cur_role != "GURU";
        let page1_title = if in_lab_overview {
            format!("Daftar Lab ({} Lab)", cfg_labs.len().max(1))
        } else {
            format!(
                "Ruang Lab  /  {}",
                if cur_lab.is_empty() {
                    "Semua Lab"
                } else {
                    &cur_lab
                }
            )
        };

        let (page_title, page_sub) = match page {
            0 => (
                "Dashboard",
                "Ringkasan kondisi lab real-time · Klik kartu angka untuk langsung ke Ruang Lab"
                    .to_string(),
            ),
            1 => (
                page1_title.as_str(),
                if in_lab_overview {
                    format!("Klik salah satu kartu Lab di bawah untuk masuk ke Ruang Lab tersebut  ·  {lan_tag}")
                } else {
                    format!("Aksi kendali hanya berlaku di lab ini · Klik PC di kiri untuk kendali kanan  ·  {lan_tag}")
                },
            ),
            3 => (
                "Tugas & Materi",
                format!("Portal pengumpulan tugas lokal & kirim materi ke PC siswa tanpa internet  ·  {lan_tag}"),
            ),
            6 => (
                "Riwayat Aktivitas",
                format!("Catatan aplikasi & situs yang dibuka siswa secara otomatis  ·  {lan_tag}"),
            ),
            _ => (
                "Pengaturan",
                format!("Pasang klien, blokir situs, jadwal otomatis, & sistem InksLab  ·  {lan_tag}"),
            ),
        };

        SelectObject(mem_dc, f_h1);
        SetTextColor(mem_dc, t.text);
        let mut r_pt = Rect {
            left: m.page_hdr.left,
            top: m.page_hdr.top,
            right: m.page_hdr.right - scale(172),
            bottom: m.page_hdr.top + scale(26),
        };
        DrawTextW(
            mem_dc,
            wide(page_title).as_ptr(),
            -1,
            &mut r_pt,
            DT_LEFT | DT_VCENTER | DT_SINGLELINE,
        );

        SelectObject(mem_dc, f_reg);
        SetTextColor(mem_dc, t.muted);
        let mut r_ps = Rect {
            left: m.page_hdr.left,
            top: m.page_hdr.top + scale(26),
            right: m.page_hdr.right - scale(172),
            bottom: m.page_hdr.bottom,
        };
        DrawTextW(
            mem_dc,
            wide(&page_sub).as_ptr(),
            -1,
            &mut r_ps,
            DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS,
        );

        // ====================================================================
        // 3. PAGE-SPECIFIC CONTENT RENDERING
        // ====================================================================
        match page {
            0 => {
                // --- ROW 1: 4 METRIC CARDS WITH VECTOR ICONS & FILLED SPARKLINES ---
                let kpi_defs: [(&str, String, u32, u32, [i32; 8]); 4] = [
                    (
                        "Total PC",
                        total_pcs.to_string(),
                        t.pale,
                        t.blue,
                        [20, 40, 30, 50, 40, 70, 60, 82],
                    ),
                    (
                        "Online",
                        online_pcs.to_string(),
                        t.green_bg,
                        t.green,
                        [20, 32, 60, 42, 70, 52, 62, 88],
                    ),
                    (
                        "Offline",
                        offline_pcs.to_string(),
                        t.red_bg,
                        t.red,
                        [62, 50, 70, 42, 60, 30, 48, 30],
                    ),
                    (
                        "Peringatan",
                        warning_pcs.to_string(),
                        t.orange_bg,
                        t.orange,
                        [
                            20,
                            60,
                            30,
                            42,
                            70,
                            40,
                            80,
                            if warning_pcs > 0 { 65 } else { 25 },
                        ],
                    ),
                ];

                for (i, (lbl, val, tile_bg, accent, pts)) in kpi_defs.iter().enumerate() {
                    let krc = m.kpi_cards[i];
                    draw_elevated_card(mem_dc, krc, card_r, t.surface);

                    let ico_sz = scale(38);
                    let ico_rc = Rect {
                        left: krc.left + scale(18),
                        top: krc.top + scale(14),
                        right: krc.left + scale(18) + ico_sz,
                        bottom: krc.top + scale(14) + ico_sz,
                    };
                    draw_rounded_box(mem_dc, ico_rc, scale(8), *tile_bg, None);
                    let icx = (ico_rc.left + ico_rc.right) / 2;
                    let icy = (ico_rc.top + ico_rc.bottom) / 2;
                    match i {
                        0 => draw_icon_monitor(mem_dc, icx, icy, *accent),
                        1 => draw_icon_wifi(mem_dc, icx, icy, *accent, false),
                        2 => draw_icon_wifi(mem_dc, icx, icy, *accent, true),
                        _ => draw_icon_alert(mem_dc, icx, icy, *accent),
                    }

                    SelectObject(mem_dc, f_med);
                    SetTextColor(mem_dc, t.text);
                    let mut rl = Rect {
                        left: ico_rc.right + scale(10),
                        top: ico_rc.top,
                        right: krc.right - scale(14),
                        bottom: ico_rc.bottom,
                    };
                    DrawTextW(
                        mem_dc,
                        wide(lbl).as_ptr(),
                        -1,
                        &mut rl,
                        DT_LEFT | DT_VCENTER | DT_SINGLELINE,
                    );

                    SelectObject(mem_dc, f_kpi);
                    SetTextColor(mem_dc, t.text);
                    let mut rv = Rect {
                        left: krc.left + scale(18),
                        top: ico_rc.bottom + scale(4),
                        right: krc.left + scale(120),
                        bottom: krc.bottom - scale(10),
                    };
                    DrawTextW(
                        mem_dc,
                        wide(val).as_ptr(),
                        -1,
                        &mut rv,
                        DT_LEFT | DT_VCENTER | DT_SINGLELINE,
                    );

                    let sp_rc = Rect {
                        left: (krc.right - scale(102)).max(krc.left + scale(110)),
                        top: krc.top + scale(42),
                        right: krc.right - scale(16),
                        bottom: krc.bottom - scale(14),
                    };
                    draw_sparkline(mem_dc, sp_rc, pts, *accent, *tile_bg);
                }

                // --- ROW 2 LEFT: AKTIVITAS KOMPUTER (AREA LINE CHART) ---
                draw_elevated_card(mem_dc, m.dash_chart_card, card_r, t.surface);
                SelectObject(mem_dc, f_h2);
                SetTextColor(mem_dc, t.text);
                let mut r_ch = Rect {
                    left: m.dash_chart_card.left + scale(18),
                    top: m.dash_chart_card.top + scale(12),
                    right: m.dash_chart_card.right - scale(120),
                    bottom: m.dash_chart_card.top + scale(34),
                };
                DrawTextW(
                    mem_dc,
                    wide("Aktivitas komputer").as_ptr(),
                    -1,
                    &mut r_ch,
                    DT_LEFT | DT_VCENTER | DT_SINGLELINE,
                );
                // Legend dot "● PC online"
                let dot_br = CreateSolidBrush(t.blue);
                let ob_c = SelectObject(mem_dc, dot_br);
                SelectObject(mem_dc, no_pen);
                Ellipse(
                    mem_dc,
                    m.dash_chart_card.left + scale(18),
                    m.dash_chart_card.top + scale(39),
                    m.dash_chart_card.left + scale(25),
                    m.dash_chart_card.top + scale(46),
                );
                SelectObject(mem_dc, ob_c);
                DeleteObject(dot_br);
                SelectObject(mem_dc, f_micro);
                SetTextColor(mem_dc, t.muted);
                let mut r_cl = Rect {
                    left: m.dash_chart_card.left + scale(30),
                    top: m.dash_chart_card.top + scale(34),
                    right: m.dash_chart_card.left + scale(160),
                    bottom: m.dash_chart_card.top + scale(52),
                };
                DrawTextW(
                    mem_dc,
                    wide("PC online").as_ptr(),
                    -1,
                    &mut r_cl,
                    DT_LEFT | DT_VCENTER | DT_SINGLELINE,
                );
                let chart_rc = Rect {
                    left: m.dash_chart_card.left + scale(14),
                    top: m.dash_chart_card.top + scale(54),
                    right: m.dash_chart_card.right - scale(14),
                    bottom: m.dash_chart_card.bottom - scale(10),
                };
                draw_area_chart(mem_dc, chart_rc, &activity_hist, total_pcs.max(4), f_micro);

                // --- ROW 2 CENTER: ANALITIK PALING SERING DIBUKA / DIAKSES ---
                draw_elevated_card(mem_dc, m.dash_top_card, card_r, t.surface);
                SelectObject(mem_dc, f_h2);
                SetTextColor(mem_dc, t.text);
                let mut r_dt = Rect {
                    left: m.dash_top_card.left + scale(18),
                    top: m.dash_top_card.top + scale(12),
                    right: m.dash_top_card.right - scale(110),
                    bottom: m.dash_top_card.top + scale(34),
                };
                DrawTextW(
                    mem_dc,
                    wide("Sering dibuka").as_ptr(),
                    -1,
                    &mut r_dt,
                    DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS,
                );
                let acts_snap = STATE
                    .with(|st| st.borrow().lan_hub.clone())
                    .map(|lh| LanHub::list_activities(&lh))
                    .unwrap_or_default();
                let mut freq_map: HashMap<String, (usize, bool, bool)> = HashMap::new();
                for a in &acts_snap {
                    let is_web = is_browser_app(&a.app);
                    let key_name = if is_web {
                        let tl = a.title.to_ascii_lowercase();
                        if tl.contains("youtube") {
                            "YouTube".to_string()
                        } else if tl.contains("chatgpt") || tl.contains("openai") {
                            "ChatGPT".to_string()
                        } else if tl.contains("instagram") {
                            "Instagram".to_string()
                        } else if tl.contains("tiktok") {
                            "TikTok".to_string()
                        } else if tl.contains("facebook") {
                            "Facebook".to_string()
                        } else if tl.contains("whatsapp") {
                            "WhatsApp Web".to_string()
                        } else if tl.contains("classroom") {
                            "Google Classroom".to_string()
                        } else if tl.contains("google") {
                            "Google Search / Docs".to_string()
                        } else if tl.contains("github") {
                            "GitHub".to_string()
                        } else if tl.contains("canva") {
                            "Canva".to_string()
                        } else if tl.contains("roblox") || tl.contains("poki") {
                            "Game Browser".to_string()
                        } else {
                            let clean_t = a
                                .title
                                .split(" - ")
                                .next()
                                .unwrap_or(&a.title)
                                .trim();
                            if clean_t.is_empty() {
                                a.app.clone()
                            } else {
                                clean_t.chars().take(24).collect()
                            }
                        }
                    } else {
                        a.app.trim_end_matches(".exe").to_string()
                    };
                    let entry = freq_map.entry(key_name).or_insert((0, is_web, a.flagged));
                    entry.0 += 1;
                    entry.2 |= a.flagged;
                }
                let mut top_items: Vec<(String, usize, bool, bool)> = freq_map
                    .into_iter()
                    .map(|(k, (c, w, f))| (k, c, w, f))
                    .collect();
                top_items.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
                let total_hits: usize = top_items.iter().map(|x| x.1).sum();
                if top_items.is_empty() {
                    SelectObject(mem_dc, f_reg);
                    SetTextColor(mem_dc, t.muted);
                    let mut re_top = Rect {
                        left: m.dash_top_card.left + scale(18),
                        top: m.dash_top_card.top + scale(48),
                        right: m.dash_top_card.right - scale(18),
                        bottom: m.dash_top_card.bottom - scale(14),
                    };
                    DrawTextW(
                        mem_dc,
                        wide("Belum ada riwayat akses aplikasi atau website dari PC siswa.\nAktivitas akan terangkum otomatis di sini.").as_ptr(),
                        -1,
                        &mut re_top,
                        DT_LEFT | DT_WORDBREAK,
                    );
                } else {
                    let max_hits = top_items[0].1.max(1);
                    let mut ty = m.dash_top_card.top + scale(42);
                    let row_step = ((m.dash_top_card.bottom - ty - scale(10)) / 5).clamp(scale(28), scale(38));
                    let bar_full = (m.dash_top_card.right - m.dash_top_card.left - scale(36)).max(scale(80));
                    for (idx_t, (name, cnt, is_web, flagged)) in top_items.iter().take(5).enumerate() {
                        if ty + row_step > m.dash_top_card.bottom - scale(6) {
                            break;
                        }
                        let pct = (*cnt * 100) / total_hits.max(1);
                        let tag = if *is_web { "Web" } else { "App" };
                        let (t_bg, t_fg) = if *flagged {
                            (t.red_bg, t.red)
                        } else if *is_web {
                            (t.orange_bg, t.orange)
                        } else {
                            (t.green_bg, t.green)
                        };
                        let tag_rc = Rect {
                            left: m.dash_top_card.left + scale(18),
                            top: ty + scale(2),
                            right: m.dash_top_card.left + scale(54),
                            bottom: ty + scale(18),
                        };
                        draw_rounded_box(mem_dc, tag_rc, scale(4), t_bg, None);
                        SelectObject(mem_dc, f_micro);
                        SetTextColor(mem_dc, t_fg);
                        let mut trc = tag_rc;
                        DrawTextW(
                            mem_dc,
                            wide(tag).as_ptr(),
                            -1,
                            &mut trc,
                            DT_CENTER | DT_VCENTER | DT_SINGLELINE,
                        );
                        SelectObject(mem_dc, f_med);
                        SetTextColor(mem_dc, t.text);
                        let mut rn = Rect {
                            left: tag_rc.right + scale(8),
                            top: ty,
                            right: m.dash_top_card.right - scale(82),
                            bottom: ty + scale(20),
                        };
                        DrawTextW(
                            mem_dc,
                            wide(&format!("{}. {}", idx_t + 1, name)).as_ptr(),
                            -1,
                            &mut rn,
                            DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS,
                        );
                        SelectObject(mem_dc, f_micro);
                        SetTextColor(mem_dc, t.muted);
                        let mut rc_cnt = Rect {
                            left: m.dash_top_card.right - scale(80),
                            top: ty,
                            right: m.dash_top_card.right - scale(18),
                            bottom: ty + scale(20),
                        };
                        DrawTextW(
                            mem_dc,
                            wide(&format!("{cnt}x ({pct}%)")).as_ptr(),
                            -1,
                            &mut rc_cnt,
                            DT_RIGHT | DT_VCENTER | DT_SINGLELINE,
                        );
                        let track_rc = Rect {
                            left: m.dash_top_card.left + scale(18),
                            top: ty + scale(22),
                            right: m.dash_top_card.left + scale(18) + bar_full,
                            bottom: ty + scale(27),
                        };
                        draw_rounded_box(mem_dc, track_rc, scale(2), t.pale, None);
                        let fill_w = ((bar_full as i64 * (*cnt as i64)) / max_hits as i64).clamp(scale(6) as i64, bar_full as i64) as i32;
                        let fill_col = if *flagged { t.red } else if *is_web { t.orange } else { t.blue };
                        draw_rounded_box(
                            mem_dc,
                            Rect {
                                left: track_rc.left,
                                top: track_rc.top,
                                right: track_rc.left + fill_w,
                                bottom: track_rc.bottom,
                            },
                            scale(2),
                            fill_col,
                            None,
                        );
                        ty += row_step;
                    }
                }

                // --- ROW 2 RIGHT: KESEHATAN PERANGKAT (DONUT + 3-COL LEGEND) ---
                draw_elevated_card(mem_dc, m.dash_health_card, card_r, t.surface);
                SelectObject(mem_dc, f_h2);
                SetTextColor(mem_dc, t.text);
                let mut r_dh = Rect {
                    left: m.dash_health_card.left + scale(18),
                    top: m.dash_health_card.top + scale(12),
                    right: m.dash_health_card.right - scale(48),
                    bottom: m.dash_health_card.top + scale(34),
                };
                DrawTextW(
                    mem_dc,
                    wide("Kesehatan perangkat").as_ptr(),
                    -1,
                    &mut r_dh,
                    DT_LEFT | DT_VCENTER | DT_SINGLELINE,
                );

                let healthy_cnt = online_pcs.saturating_sub(warning_pcs);
                let health_pct = (healthy_cnt * 100).checked_div(total_pcs).unwrap_or(100);
                let donut_area_h = (m.dash_health_card.bottom - m.dash_health_card.top) - scale(92);
                let outer_r = (donut_area_h / 2).clamp(scale(38), scale(58));
                let inner_r = outer_r * 70 / 100;
                let d_cx = (m.dash_health_card.left + m.dash_health_card.right) / 2;
                let d_cy = m.dash_health_card.top + scale(38) + donut_area_h / 2;

                draw_donut_chart(
                    mem_dc,
                    d_cx,
                    d_cy,
                    outer_r,
                    inner_r,
                    healthy_cnt,
                    warning_pcs,
                    offline_pcs,
                    t.surface,
                );

                SelectObject(mem_dc, f_h1);
                SetTextColor(mem_dc, t.text);
                let mut r_pct = Rect {
                    left: d_cx - inner_r,
                    top: d_cy - scale(16),
                    right: d_cx + inner_r,
                    bottom: d_cy + scale(6),
                };
                DrawTextW(
                    mem_dc,
                    wide(&format!("{health_pct}%")).as_ptr(),
                    -1,
                    &mut r_pct,
                    DT_CENTER | DT_VCENTER | DT_SINGLELINE,
                );
                SelectObject(mem_dc, f_micro);
                SetTextColor(mem_dc, t.muted);
                let mut r_plbl = Rect {
                    left: d_cx - inner_r,
                    top: d_cy + scale(4),
                    right: d_cx + inner_r,
                    bottom: d_cy + scale(20),
                };
                DrawTextW(
                    mem_dc,
                    wide("Sehat").as_ptr(),
                    -1,
                    &mut r_plbl,
                    DT_CENTER | DT_VCENTER | DT_SINGLELINE,
                );

                // 2-Line 3-Column Legend matching reference (.legend div + b)
                let leg_y = m.dash_health_card.bottom - scale(46);
                let leg_w = (m.dash_health_card.right - m.dash_health_card.left - scale(28)) / 3;
                let track_col = t.line;
                let legends = [
                    ("Sehat", format!("{healthy_cnt} PC"), t.blue),
                    ("Periksa", format!("{warning_pcs} PC"), t.orange),
                    ("Offline", format!("{offline_pcs} PC"), track_col),
                ];
                for (li, (llbl, lval, lcol)) in legends.iter().enumerate() {
                    let lx = m.dash_health_card.left + scale(14) + li as i32 * leg_w;
                    let dbr = CreateSolidBrush(*lcol);
                    let ob = SelectObject(mem_dc, dbr);
                    SelectObject(mem_dc, no_pen);
                    Ellipse(
                        mem_dc,
                        lx + scale(4),
                        leg_y + scale(5),
                        lx + scale(11),
                        leg_y + scale(12),
                    );
                    SelectObject(mem_dc, ob);
                    DeleteObject(dbr);
                    SelectObject(mem_dc, f_micro);
                    SetTextColor(mem_dc, t.muted);
                    let mut r_leg = Rect {
                        left: lx + scale(16),
                        top: leg_y,
                        right: lx + leg_w,
                        bottom: leg_y + scale(16),
                    };
                    DrawTextW(
                        mem_dc,
                        wide(llbl).as_ptr(),
                        -1,
                        &mut r_leg,
                        DT_LEFT | DT_VCENTER | DT_SINGLELINE,
                    );
                    SelectObject(mem_dc, f_med);
                    SetTextColor(mem_dc, t.text);
                    let mut r_lv = Rect {
                        left: lx + scale(16),
                        top: leg_y + scale(16),
                        right: lx + leg_w,
                        bottom: leg_y + scale(36),
                    };
                    DrawTextW(
                        mem_dc,
                        wide(lval).as_ptr(),
                        -1,
                        &mut r_lv,
                        DT_LEFT | DT_VCENTER | DT_SINGLELINE,
                    );
                }

                // --- ROW 3 LEFT: STATUS KOMPUTER ---
                draw_elevated_card(mem_dc, m.dash_left_card, card_r, t.surface);
                SelectObject(mem_dc, f_h2);
                SetTextColor(mem_dc, t.text);
                let mut r_dl = Rect {
                    left: m.dash_left_card.left + scale(18),
                    top: m.dash_left_card.top + scale(12),
                    right: m.dash_left_card.right - scale(140),
                    bottom: m.dash_left_card.top + scale(38),
                };
                DrawTextW(
                    mem_dc,
                    wide("Status komputer").as_ptr(),
                    -1,
                    &mut r_dl,
                    DT_LEFT | DT_VCENTER | DT_SINGLELINE,
                );

                // --- ROW 3 RIGHT: PERINGATAN TERBARU ---
                draw_elevated_card(mem_dc, m.dash_alert_card, card_r, t.surface);
                SelectObject(mem_dc, f_h2);
                SetTextColor(mem_dc, t.text);
                let mut r_da = Rect {
                    left: m.dash_alert_card.left + scale(18),
                    top: m.dash_alert_card.top + scale(12),
                    right: m.dash_alert_card.right - scale(110),
                    bottom: m.dash_alert_card.top + scale(36),
                };
                DrawTextW(
                    mem_dc,
                    wide("Peringatan terbaru").as_ptr(),
                    -1,
                    &mut r_da,
                    DT_LEFT | DT_VCENTER | DT_SINGLELINE,
                );

                let issues: Vec<&PcRecord> = rows_snapshot
                    .iter()
                    .filter(|r| r.has_issue || !r.is_online)
                    .take(4)
                    .collect();
                if issues.is_empty() {
                    SelectObject(mem_dc, f_reg);
                    SetTextColor(mem_dc, t.muted);
                    let mut rt = Rect {
                        left: m.dash_alert_card.left + scale(18),
                        top: m.dash_alert_card.top + scale(48),
                        right: m.dash_alert_card.right - scale(18),
                        bottom: m.dash_alert_card.top + scale(78),
                    };
                    DrawTextW(
                        mem_dc,
                        wide(if total_pcs == 0 {
                            "Belum ada peringatan. Klik 'Aksi cepat' untuk pasang Agent."
                        } else {
                            "Semua peringatan sudah ditangani."
                        })
                        .as_ptr(),
                        -1,
                        &mut rt,
                        DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS,
                    );
                } else {
                    let mut ay = m.dash_alert_card.top + scale(44);
                    let item_h = scale(48);
                    let div_pen = CreatePen(0, 1, t.line);
                    let op_div = SelectObject(mem_dc, div_pen);
                    for (idx_a, r) in issues.iter().enumerate() {
                        if ay + item_h > m.dash_alert_card.bottom - scale(8) {
                            break;
                        }
                        let (ibg, ifg) = if r.has_issue {
                            (t.orange_bg, t.orange)
                        } else {
                            (t.red_bg, t.red)
                        };
                        let tile_sz = scale(34);
                        let trc = Rect {
                            left: m.dash_alert_card.left + scale(18),
                            top: ay + (item_h - tile_sz) / 2,
                            right: m.dash_alert_card.left + scale(18) + tile_sz,
                            bottom: ay + (item_h - tile_sz) / 2 + tile_sz,
                        };
                        draw_rounded_box(mem_dc, trc, scale(8), ibg, None);
                        draw_icon_alert(
                            mem_dc,
                            (trc.left + trc.right) / 2,
                            (trc.top + trc.bottom) / 2,
                            ifg,
                        );

                        SelectObject(mem_dc, f_med);
                        SetTextColor(mem_dc, t.text);
                        let title_s = if r.has_issue {
                            r.issue_summary.clone()
                        } else {
                            "Perangkat offline".into()
                        };
                        let mut r1 = Rect {
                            left: trc.right + scale(10),
                            top: ay + scale(5),
                            right: m.dash_alert_card.right - scale(58),
                            bottom: ay + scale(24),
                        };
                        DrawTextW(
                            mem_dc,
                            wide(&title_s).as_ptr(),
                            -1,
                            &mut r1,
                            DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS,
                        );
                        SelectObject(mem_dc, f_micro);
                        SetTextColor(mem_dc, t.muted);
                        let sub_s = format!("{} · {}", r.pc, r.lab);
                        let mut r2 = Rect {
                            left: trc.right + scale(10),
                            top: ay + scale(24),
                            right: m.dash_alert_card.right - scale(58),
                            bottom: ay + scale(42),
                        };
                        DrawTextW(
                            mem_dc,
                            wide(&sub_s).as_ptr(),
                            -1,
                            &mut r2,
                            DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS,
                        );
                        let ts_s = format_timestamp_utc_offset(r.stamp, 7 * 3600);
                        let hhmm = if ts_s.len() >= 16 { &ts_s[11..16] } else { "-" };
                        let mut r3 = Rect {
                            left: m.dash_alert_card.right - scale(56),
                            top: ay,
                            right: m.dash_alert_card.right - scale(18),
                            bottom: ay + item_h,
                        };
                        DrawTextW(
                            mem_dc,
                            wide(hhmm).as_ptr(),
                            -1,
                            &mut r3,
                            DT_RIGHT | DT_VCENTER | DT_SINGLELINE,
                        );
                        if idx_a + 1 < issues.len() {
                            MoveToEx(
                                mem_dc,
                                m.dash_alert_card.left + scale(18),
                                ay + item_h - 1,
                                0,
                            );
                            LineTo(mem_dc, m.dash_alert_card.right - scale(18), ay + item_h - 1);
                        }
                        ay += item_h;
                    }
                    SelectObject(mem_dc, op_div);
                    DeleteObject(div_pen);
                }
            }
            1 => {
                // --- PAGE 1: DAFTAR LAB (7 Kartu Lab) ATAU RUANG LAB TERPADU ---
                if in_lab_overview {
                    let area_left = m.toolbar_card.left;
                    let area_top = m.toolbar_card.top;
                    let area_w = (m.toolbar_card.right - m.toolbar_card.left).max(scale(400));
                    let cols = if area_w >= scale(860) { 3 } else { 2 };
                    let cgap = scale(14);
                    let card_w = (area_w - cgap * (cols - 1)) / cols;
                    let card_h = scale(148);
                    let mut rects: Vec<(String, Rect)> = Vec::new();
                    for (idx, lname) in cfg_labs.iter().enumerate() {
                        let col = (idx as i32) % cols;
                        let row = (idx as i32) / cols;
                        let cx = area_left + col * (card_w + cgap);
                        let cy = area_top + row * (card_h + cgap);
                        if cy + card_h > ch - scale(12) {
                            break;
                        }
                        let lrc = Rect {
                            left: cx,
                            top: cy,
                            right: cx + card_w,
                            bottom: cy + card_h,
                        };
                        rects.push((lname.clone(), lrc));
                        draw_elevated_card(mem_dc, lrc, card_r, t.surface);

                        // Hitung PC per lab
                        let mut l_on = 0usize;
                        let mut l_off = 0usize;
                        let mut l_warn = 0usize;
                        for r in &rows_snapshot {
                            if r.lab.eq_ignore_ascii_case(lname) {
                                if r.is_online {
                                    l_on += 1;
                                    if r.has_issue {
                                        l_warn += 1;
                                    }
                                } else {
                                    l_off += 1;
                                }
                            }
                        }

                        SelectObject(mem_dc, f_h2);
                        SetTextColor(mem_dc, t.text);
                        let mut r_ln = Rect {
                            left: lrc.left + scale(18),
                            top: lrc.top + scale(16),
                            right: lrc.right - scale(18),
                            bottom: lrc.top + scale(42),
                        };
                        DrawTextW(
                            mem_dc,
                            wide(lname).as_ptr(),
                            -1,
                            &mut r_ln,
                            DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS,
                        );

                        // 3 semantic pills: Online (Green) | Offline (Red) | Peringatan (Yellow)
                        let py = lrc.top + scale(52);
                        let ph = scale(24);
                        let mut px = lrc.left + scale(18);
                        for (ptxt, pbg, pfg) in [
                            (format!("{l_on} Online"), t.green_bg, t.green),
                            (format!("{l_off} Offline"), t.red_bg, t.red),
                            (format!("{l_warn} Cek"), t.orange_bg, t.orange),
                        ] {
                            let pw = scale(76);
                            let prc = Rect {
                                left: px,
                                top: py,
                                right: px + pw,
                                bottom: py + ph,
                            };
                            draw_rounded_box(mem_dc, prc, scale(6), pbg, None);
                            SelectObject(mem_dc, f_micro);
                            SetTextColor(mem_dc, pfg);
                            let mut ptr = prc;
                            DrawTextW(
                                mem_dc,
                                wide(&ptxt).as_ptr(),
                                -1,
                                &mut ptr,
                                DT_CENTER | DT_VCENTER | DT_SINGLELINE,
                            );
                            px += pw + scale(6);
                        }

                        // "Masuk Lab ->" button look at bottom of card
                        let brc = Rect {
                            left: lrc.left + scale(18),
                            top: lrc.bottom - scale(44),
                            right: lrc.right - scale(18),
                            bottom: lrc.bottom - scale(14),
                        };
                        draw_rounded_box(mem_dc, brc, scale(8), t.blue, None);
                        SelectObject(mem_dc, f_med);
                        SetTextColor(mem_dc, COL_WHITE);
                        let mut btr = brc;
                        DrawTextW(
                            mem_dc,
                            wide("Masuk Lab  →").as_ptr(),
                            -1,
                            &mut btr,
                            DT_CENTER | DT_VCENTER | DT_SINGLELINE,
                        );
                    }
                    STATE.with(|st| st.borrow_mut().lab_cards_rects = rects);
                } else {
                    STATE.with(|st| st.borrow_mut().lab_cards_rects.clear());
                    draw_elevated_card(mem_dc, m.toolbar_card, card_r, t.surface);
                    draw_elevated_card(mem_dc, m.table_card, card_r, t.surface);

                    if lab_view_mode == 1 {
                        let s_pill_h = m.search_pill.bottom - m.search_pill.top;
                        draw_rounded_box(mem_dc, m.search_pill, scale(8), t.pale, None);
                        draw_search_magnifier(
                            mem_dc,
                            m.search_pill.left + scale(16),
                            m.search_pill.top + s_pill_h / 2 - scale(1),
                            scale(5),
                            t.muted,
                        );
                        draw_rounded_box(mem_dc, m.segment_pill, scale(8), t.pale, None);
                    }

                    // Right Inspector Panel Card
                    let ic = m.lab_inspector_card;
                    draw_elevated_card(mem_dc, ic, card_r, t.surface);
                    if let Some(ref r) = sel_pc {
                        SelectObject(mem_dc, f_h2);
                        SetTextColor(mem_dc, t.text);
                        let mut r_name = Rect {
                            left: ic.left + scale(16),
                            top: ic.top + scale(14),
                            right: ic.right - scale(86),
                            bottom: ic.top + scale(38),
                        };
                        DrawTextW(
                            mem_dc,
                            wide(&r.pc).as_ptr(),
                            -1,
                            &mut r_name,
                            DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS,
                        );

                        // Online/Offline pill badge
                        let badge_rc = Rect {
                            left: ic.right - scale(80),
                            top: ic.top + scale(16),
                            right: ic.right - scale(16),
                            bottom: ic.top + scale(36),
                        };
                        let (bbg, bfg, btxt) = if r.is_online {
                            (t.green_bg, t.green, "Online")
                        } else {
                            (t.red_bg, t.red, "Offline")
                        };
                        draw_rounded_box(mem_dc, badge_rc, scale(6), bbg, None);
                        SelectObject(mem_dc, f_micro);
                        SetTextColor(mem_dc, bfg);
                        let mut btr = badge_rc;
                        DrawTextW(
                            mem_dc,
                            wide(btxt).as_ptr(),
                            -1,
                            &mut btr,
                            DT_CENTER | DT_VCENTER | DT_SINGLELINE,
                        );

                        SelectObject(mem_dc, f_micro);
                        SetTextColor(mem_dc, t.muted);
                        let mut r_meta = Rect {
                            left: ic.left + scale(16),
                            top: ic.top + scale(38),
                            right: ic.right - scale(16),
                            bottom: ic.top + scale(56),
                        };
                        DrawTextW(
                            mem_dc,
                            wide(&format!("{} · {} · {}", r.lab, r.user, r.ip)).as_ptr(),
                            -1,
                            &mut r_meta,
                            DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS,
                        );

                        // Compact telemetry bars (CPU, RAM, Disk)
                        let disk_used = if r.disk_free_pct_ok {
                            100u32.saturating_sub(r.disk_free_pct.min(100))
                        } else {
                            0
                        };
                        let cpu_col = if r.cpu_load >= 85 {
                            t.red
                        } else if r.cpu_load >= 60 {
                            t.orange
                        } else {
                            t.green
                        };
                        let ram_col = if r.ram_load >= 85 {
                            t.red
                        } else if r.ram_load >= 60 {
                            t.orange
                        } else {
                            t.green
                        };
                        let disk_col = if r.disk_free_pct_ok && r.disk_free_pct < 12 {
                            t.red
                        } else if r.disk_free_pct_ok && r.disk_free_pct < 25 {
                            t.orange
                        } else {
                            t.green
                        };
                        let bars = [
                            ("CPU", format!("{}%", r.cpu_load), r.cpu_load, cpu_col),
                            (
                                "RAM",
                                format!("{}% ({} GB)", r.ram_load, r.ram_total_str),
                                r.ram_load,
                                ram_col,
                            ),
                            (
                                "Disk C:",
                                format!("{}% bebas", r.disk_free_pct),
                                disk_used,
                                disk_col,
                            ),
                        ];
                        for (bi, (blbl, bval, bpct, bcol)) in bars.iter().enumerate() {
                            let by = ic.top + scale(68) + bi as i32 * scale(34);
                            SelectObject(mem_dc, f_micro);
                            SetTextColor(mem_dc, t.muted);
                            let mut rl = Rect {
                                left: ic.left + scale(16),
                                top: by,
                                right: ic.left + scale(90),
                                bottom: by + scale(15),
                            };
                            DrawTextW(
                                mem_dc,
                                wide(blbl).as_ptr(),
                                -1,
                                &mut rl,
                                DT_LEFT | DT_VCENTER | DT_SINGLELINE,
                            );
                            SetTextColor(mem_dc, t.text);
                            let mut rv = Rect {
                                left: ic.left + scale(90),
                                top: by,
                                right: ic.right - scale(16),
                                bottom: by + scale(15),
                            };
                            DrawTextW(
                                mem_dc,
                                wide(bval).as_ptr(),
                                -1,
                                &mut rv,
                                DT_RIGHT | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS,
                            );
                            draw_gauge_bar(
                                mem_dc,
                                Rect {
                                    left: ic.left + scale(16),
                                    top: by + scale(18),
                                    right: ic.right - scale(16),
                                    bottom: by + scale(25),
                                },
                                *bpct,
                                *bcol,
                                t.line,
                            );
                        }

                        // Section caption above action buttons
                        SelectObject(mem_dc, f_micro);
                        SetTextColor(mem_dc, t.muted);
                        let mut r_act = Rect {
                            left: ic.left + scale(16),
                            top: ic.top + scale(178),
                            right: ic.right - scale(16),
                            bottom: ic.top + scale(198),
                        };
                        DrawTextW(
                            mem_dc,
                            wide("KENDALI PC TERPILIH").as_ptr(),
                            -1,
                            &mut r_act,
                            DT_LEFT | DT_VCENTER | DT_SINGLELINE,
                        );
                    } else {
                        SelectObject(mem_dc, f_h2);
                        SetTextColor(mem_dc, t.text);
                        let mut r_eh = Rect {
                            left: ic.left + scale(16),
                            top: ic.top + scale(18),
                            right: ic.right - scale(16),
                            bottom: ic.top + scale(42),
                        };
                        DrawTextW(
                            mem_dc,
                            wide("Panel Kendali PC").as_ptr(),
                            -1,
                            &mut r_eh,
                            DT_LEFT | DT_VCENTER | DT_SINGLELINE,
                        );
                        SelectObject(mem_dc, f_reg);
                        SetTextColor(mem_dc, t.muted);
                        let mut r_eb = Rect {
                            left: ic.left + scale(16),
                            top: ic.top + scale(48),
                            right: ic.right - scale(16),
                            bottom: ic.top + scale(150),
                        };
                        DrawTextW(
                        mem_dc,
                        wide("Klik salah satu PC di sebelah kiri untuk melihat status CPU/RAM dan mengendalikannya.\n\nKlik ganda pada PC untuk langsung membuka Tampil Layar & Remote.").as_ptr(),
                        -1,
                        &mut r_eb,
                        DT_LEFT | DT_WORDBREAK,
                    );
                    }
                }
            }
            2 => {
                // --- PAGE 2: KENDALI (Classroom Card + Power Card + PC Target Table) ---
                draw_elevated_card(mem_dc, m.ctrl_class_card, card_r, t.surface);
                SelectObject(mem_dc, f_h2);
                SetTextColor(mem_dc, t.text);
                let mut r_c1 = Rect {
                    left: m.ctrl_class_card.left + scale(18),
                    top: m.ctrl_class_card.top + scale(14),
                    right: m.ctrl_class_card.right - scale(18),
                    bottom: m.ctrl_class_card.top + scale(36),
                };
                DrawTextW(
                    mem_dc,
                    wide("Kendali Kelas & Layar").as_ptr(),
                    -1,
                    &mut r_c1,
                    DT_LEFT | DT_VCENTER | DT_SINGLELINE,
                );
                SelectObject(mem_dc, f_micro);
                SetTextColor(mem_dc, t.muted);
                let mut r_c1s = Rect {
                    left: m.ctrl_class_card.left + scale(18),
                    top: m.ctrl_class_card.top + scale(34),
                    right: m.ctrl_class_card.right - scale(18),
                    bottom: m.ctrl_class_card.top + scale(50),
                };
                DrawTextW(
                    mem_dc,
                    wide("Atur mode kelas, siarkan pesan/URL, atau kunci & buka layar PC siswa")
                        .as_ptr(),
                    -1,
                    &mut r_c1s,
                    DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS,
                );

                draw_elevated_card(mem_dc, m.ctrl_power_card, card_r, t.surface);
                SelectObject(mem_dc, f_h2);
                SetTextColor(mem_dc, t.text);
                let mut r_c2 = Rect {
                    left: m.ctrl_power_card.left + scale(18),
                    top: m.ctrl_power_card.top + scale(14),
                    right: m.ctrl_power_card.right - scale(18),
                    bottom: m.ctrl_power_card.top + scale(36),
                };
                DrawTextW(
                    mem_dc,
                    wide("Manajemen Daya & Sesi").as_ptr(),
                    -1,
                    &mut r_c2,
                    DT_LEFT | DT_VCENTER | DT_SINGLELINE,
                );
                SelectObject(mem_dc, f_micro);
                SetTextColor(
                    mem_dc,
                    if sel_pc.is_some() {
                        t.brand_accent
                    } else {
                        t.muted
                    },
                );
                let target_txt = if let Some(ref r) = sel_pc {
                    format!("Target dipilih: {} ({}) • IP {}", r.pc, r.lab, r.ip)
                } else {
                    "Pilih salah satu PC pada tabel di bawah untuk kendali 1 PC (atau gunakan tombol massal)".into()
                };
                let mut r_c2s = Rect {
                    left: m.ctrl_power_card.left + scale(18),
                    top: m.ctrl_power_card.top + scale(34),
                    right: m.ctrl_power_card.right - scale(18),
                    bottom: m.ctrl_power_card.top + scale(50),
                };
                DrawTextW(
                    mem_dc,
                    wide(&target_txt).as_ptr(),
                    -1,
                    &mut r_c2s,
                    DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS,
                );

                draw_elevated_card(mem_dc, m.table_card, card_r, t.surface);
                SelectObject(mem_dc, f_h2);
                SetTextColor(mem_dc, t.text);
                let mut r_th = Rect {
                    left: m.table_card.left + scale(18),
                    top: m.table_card.top + scale(10),
                    right: m.table_card.right - scale(18),
                    bottom: m.table_card.top + scale(34),
                };
                DrawTextW(
                    mem_dc,
                    wide("Pilih Komputer Target (Klik 1 Baris atau Klik Kanan untuk Aksi Cepat)")
                        .as_ptr(),
                    -1,
                    &mut r_th,
                    DT_LEFT | DT_VCENTER | DT_SINGLELINE,
                );
            }
            3 => {
                // --- PAGE 3: TUGAS & MATERI (2 Inline Sub-Tabs: Portal Tugas | Kirim Materi) ---
                draw_elevated_card(mem_dc, m.toolbar_card, card_r, t.surface);
                draw_elevated_card(mem_dc, m.portal_status_card, card_r, t.surface);
                draw_elevated_card(mem_dc, m.portal_list_card, card_r, t.surface);

                if let Some((
                    running,
                    accepting,
                    domain,
                    port,
                    ip,
                    title,
                    _dir,
                    _classes,
                    max_mb,
                    subs,
                )) = portal_snap
                {
                    if portal_subtab == 0 {
                        SelectObject(mem_dc, f_h2);
                        SetTextColor(mem_dc, t.text);
                        let mut r_ptl = Rect {
                            left: m.portal_status_card.left + scale(18),
                            top: m.portal_status_card.top + scale(14),
                            right: m.portal_status_card.right - scale(180),
                            bottom: m.portal_status_card.top + scale(38),
                        };
                        DrawTextW(
                            mem_dc,
                            wide(&format!("Pengaturan Portal Tugas  ·  {title}")).as_ptr(),
                            -1,
                            &mut r_ptl,
                            DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS,
                        );

                        let st_rc = Rect {
                            left: m.portal_status_card.right - scale(168),
                            top: m.portal_status_card.top + scale(14),
                            right: m.portal_status_card.right - scale(18),
                            bottom: m.portal_status_card.top + scale(38),
                        };
                        let (sbg, sfg, stxt) = if running && accepting {
                            (t.green_bg, t.green, "Portal Aktif")
                        } else if running {
                            (t.orange_bg, t.orange, "Upload Ditutup")
                        } else {
                            (t.red_bg, t.red, "Nonaktif")
                        };
                        draw_rounded_box(mem_dc, st_rc, scale(8), sbg, None);
                        SelectObject(mem_dc, f_micro);
                        SetTextColor(mem_dc, sfg);
                        let mut st_tr = st_rc;
                        DrawTextW(
                            mem_dc,
                            wide(stxt).as_ptr(),
                            -1,
                            &mut st_tr,
                            DT_CENTER | DT_VCENTER | DT_SINGLELINE,
                        );

                        SelectObject(mem_dc, f_reg);
                        SetTextColor(mem_dc, t.muted);
                        let mut r_l1 = Rect {
                            left: m.portal_status_card.left + scale(18),
                            top: m.portal_status_card.top + scale(42),
                            right: m.portal_status_card.right - scale(18),
                            bottom: m.portal_status_card.top + scale(62),
                        };
                        DrawTextW(
                            mem_dc,
                            wide(&format!(
                                "Alamat Siswa: http://{domain}:{port}  ·  IP: http://{ip}:{port}  ·  Maks {max_mb} MB"
                            ))
                            .as_ptr(),
                            -1,
                            &mut r_l1,
                            DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS,
                        );

                        // 3 Inline Input Pills: Domain:Port | Daftar Kelas | Folder Simpan
                        let f_pad = scale(18);
                        let f_in_w =
                            (m.portal_status_card.right - m.portal_status_card.left) - f_pad * 2;
                        let col3_w = (f_in_w - scale(20)) / 3;
                        let inp_y = m.portal_status_card.top + scale(96);
                        let lbls = [
                            "DOMAIN LOKAL & PORT",
                            "DAFTAR KELAS (PISAH KOMA)",
                            "FOLDER SIMPAN TUGAS",
                        ];
                        for (ci, lbl) in lbls.iter().enumerate() {
                            let cx = m.portal_status_card.left
                                + f_pad
                                + ci as i32 * (col3_w + scale(10));
                            SelectObject(mem_dc, f_micro);
                            SetTextColor(mem_dc, t.muted);
                            let mut rlb = Rect {
                                left: cx,
                                top: inp_y - scale(20),
                                right: cx + col3_w,
                                bottom: inp_y - scale(2),
                            };
                            DrawTextW(
                                mem_dc,
                                wide(lbl).as_ptr(),
                                -1,
                                &mut rlb,
                                DT_LEFT | DT_VCENTER | DT_SINGLELINE,
                            );
                            draw_rounded_box(
                                mem_dc,
                                Rect {
                                    left: cx,
                                    top: inp_y,
                                    right: cx + col3_w,
                                    bottom: inp_y + scale(36),
                                },
                                scale(8),
                                t.pale,
                                None,
                            );
                        }
                    } else {
                        // Sub-tab 1: Kirim Materi ke Klien
                        SelectObject(mem_dc, f_h2);
                        SetTextColor(mem_dc, t.text);
                        let mut r_mt = Rect {
                            left: m.portal_status_card.left + scale(18),
                            top: m.portal_status_card.top + scale(18),
                            right: m.portal_status_card.right - scale(18),
                            bottom: m.portal_status_card.top + scale(42),
                        };
                        DrawTextW(
                            mem_dc,
                            wide("Kirim File & Materi ke Komputer Siswa").as_ptr(),
                            -1,
                            &mut r_mt,
                            DT_LEFT | DT_VCENTER | DT_SINGLELINE,
                        );
                        SelectObject(mem_dc, f_reg);
                        SetTextColor(mem_dc, t.muted);
                        let mut r_md = Rect {
                            left: m.portal_status_card.left + scale(18),
                            top: m.portal_status_card.top + scale(48),
                            right: m.portal_status_card.right - scale(18),
                            bottom: m.portal_status_card.top + scale(104),
                        };
                        DrawTextW(
                            mem_dc,
                            wide(&format!(
                                "Kirim file PDF, modul, soal, atau bahan praktik langsung ke Desktop\\Materi-InksLab di semua PC siswa secara otomatis, atau publikasikan ke Portal Web (http://{ip}:{port}) agar siswa bisa mengunduh lewat browser."
                            ))
                            .as_ptr(),
                            -1,
                            &mut r_md,
                            DT_LEFT | DT_WORDBREAK,
                        );
                    }

                    // Bottom Card: Jika sub-tab Kirim Materi -> tampilkan daftar file _Materi; jika sub-tab Portal Tugas -> tampilkan pengumpulan tugas
                    if portal_subtab == 1 {
                        let mat_dir = PathBuf::from(&_dir).join("_Materi");
                        let mut mat_files: Vec<(String, u64)> = Vec::new();
                        if let Ok(rd) = fs::read_dir(&mat_dir) {
                            for ent in rd.flatten() {
                                if let Ok(meta) = ent.metadata() {
                                    if meta.is_file() {
                                        let nm = ent.file_name().to_string_lossy().into_owned();
                                        if !nm.starts_with('.') {
                                            mat_files.push((nm, meta.len()));
                                        }
                                    }
                                }
                            }
                        }
                        mat_files.sort_by_key(|a| a.0.to_ascii_lowercase());
                        SelectObject(mem_dc, f_h2);
                        SetTextColor(mem_dc, t.text);
                        let mut r_lh = Rect {
                            left: m.portal_list_card.left + scale(18),
                            top: m.portal_list_card.top + scale(14),
                            right: m.portal_list_card.right - scale(18),
                            bottom: m.portal_list_card.top + scale(38),
                        };
                        DrawTextW(
                            mem_dc,
                            wide(&format!(
                                "Materi & File yang Dibagikan di Portal ({} File)",
                                mat_files.len()
                            ))
                            .as_ptr(),
                            -1,
                            &mut r_lh,
                            DT_LEFT | DT_VCENTER | DT_SINGLELINE,
                        );
                        let hdr_rc = Rect {
                            left: m.portal_list_card.left + scale(18),
                            top: m.portal_list_card.top + scale(46),
                            right: m.portal_list_card.right - scale(18),
                            bottom: m.portal_list_card.top + scale(78),
                        };
                        draw_rounded_box(mem_dc, hdr_rc, scale(8), t.surface_alt, None);
                        let lw = hdr_rc.right - hdr_rc.left;
                        let mcols = [
                            ("NO", 0, lw * 7 / 100),
                            ("NAMA FILE MATERI", lw * 7 / 100, lw * 46 / 100),
                            ("UKURAN", lw * 53 / 100, lw * 15 / 100),
                            ("TAUTAN UNDUH PORTAL", lw * 68 / 100, lw * 32 / 100),
                        ];
                        SelectObject(mem_dc, f_micro);
                        SetTextColor(mem_dc, t.muted);
                        for (ct, cx, cw_c) in mcols {
                            let mut cr = Rect {
                                left: hdr_rc.left + cx + scale(8),
                                top: hdr_rc.top,
                                right: hdr_rc.left + cx + cw_c - scale(8),
                                bottom: hdr_rc.bottom,
                            };
                            DrawTextW(
                                mem_dc,
                                wide(ct).as_ptr(),
                                -1,
                                &mut cr,
                                DT_LEFT | DT_VCENTER | DT_SINGLELINE,
                            );
                        }
                        if mat_files.is_empty() {
                            SelectObject(mem_dc, f_reg);
                            SetTextColor(mem_dc, t.muted);
                            let mut re = Rect {
                                left: hdr_rc.left,
                                top: hdr_rc.bottom + scale(28),
                                right: hdr_rc.right,
                                bottom: m.portal_list_card.bottom - scale(20),
                            };
                            DrawTextW(
                                mem_dc,
                                wide("Belum ada file materi. Klik tombol 'Kirim File' di atas untuk memilih file yang ingin dibagikan ke siswa.").as_ptr(),
                                -1,
                                &mut re,
                                DT_CENTER | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS,
                            );
                        } else {
                            let row_h = scale(34);
                            let mut ry = hdr_rc.bottom + scale(6);
                            for (idx, (fname, fsz)) in mat_files.iter().enumerate() {
                                if ry + row_h > m.portal_list_card.bottom - scale(14) {
                                    break;
                                }
                                if idx % 2 == 1 {
                                    draw_rounded_box(
                                        mem_dc,
                                        Rect {
                                            left: hdr_rc.left,
                                            top: ry,
                                            right: hdr_rc.right,
                                            bottom: ry + row_h,
                                        },
                                        scale(8),
                                        t.surface_alt,
                                        None,
                                    );
                                }
                                let sz_str = if *fsz >= 1024 * 1024 {
                                    format!("{:.2} MB", *fsz as f64 / (1024.0 * 1024.0))
                                } else {
                                    format!("{} KB", (*fsz / 1024).max(1))
                                };
                                let url_str = format!("http://{ip}:{port}/materials/{fname}");
                                let vals = [
                                    (idx + 1).to_string(),
                                    fname.clone(),
                                    sz_str,
                                    url_str,
                                ];
                                for (ci, val) in vals.iter().enumerate() {
                                    let (_, cx, cw_c) = mcols[ci];
                                    SelectObject(mem_dc, if ci == 1 { f_med } else { f_reg });
                                    SetTextColor(
                                        mem_dc,
                                        if ci == 3 { t.blue } else if ci == 2 { t.muted } else { t.text },
                                    );
                                    let mut vr = Rect {
                                        left: hdr_rc.left + cx + scale(8),
                                        top: ry,
                                        right: hdr_rc.left + cx + cw_c - scale(8),
                                        bottom: ry + row_h,
                                    };
                                    DrawTextW(
                                        mem_dc,
                                        wide(val).as_ptr(),
                                        -1,
                                        &mut vr,
                                        DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS,
                                    );
                                }
                                ry += row_h + scale(2);
                            }
                        }
                    } else {
                    // Bottom Card: Daftar Pengumpulan Tugas Masuk
                    SelectObject(mem_dc, f_h2);
                    SetTextColor(mem_dc, t.text);
                    let mut r_lh = Rect {
                        left: m.portal_list_card.left + scale(18),
                        top: m.portal_list_card.top + scale(14),
                        right: m.portal_list_card.right - scale(18),
                        bottom: m.portal_list_card.top + scale(38),
                    };
                    DrawTextW(
                        mem_dc,
                        wide(&format!(
                            "Daftar Pengumpulan Tugas Masuk ({} Siswa)",
                            subs.len()
                        ))
                        .as_ptr(),
                        -1,
                        &mut r_lh,
                        DT_LEFT | DT_VCENTER | DT_SINGLELINE,
                    );

                    let hdr_rc = Rect {
                        left: m.portal_list_card.left + scale(18),
                        top: m.portal_list_card.top + scale(46),
                        right: m.portal_list_card.right - scale(18),
                        bottom: m.portal_list_card.top + scale(78),
                    };
                    draw_rounded_box(mem_dc, hdr_rc, scale(8), t.surface_alt, None);
                    let lw = hdr_rc.right - hdr_rc.left;
                    let cols = [
                        ("NO", 0, lw * 6 / 100),
                        ("NAMA SISWA", lw * 6 / 100, lw * 28 / 100),
                        ("KELAS", lw * 34 / 100, lw * 14 / 100),
                        ("FORMAT & UKURAN", lw * 48 / 100, lw * 18 / 100),
                        ("CATATAN / IP", lw * 66 / 100, lw * 20 / 100),
                        ("WAKTU WIB", lw * 86 / 100, lw * 14 / 100),
                    ];
                    SelectObject(mem_dc, f_micro);
                    SetTextColor(mem_dc, t.muted);
                    for (ct, cx, cw_c) in cols {
                        let mut cr = Rect {
                            left: hdr_rc.left + cx + scale(8),
                            top: hdr_rc.top,
                            right: hdr_rc.left + cx + cw_c - scale(8),
                            bottom: hdr_rc.bottom,
                        };
                        DrawTextW(
                            mem_dc,
                            wide(ct).as_ptr(),
                            -1,
                            &mut cr,
                            DT_LEFT | DT_VCENTER | DT_SINGLELINE,
                        );
                    }

                    if subs.is_empty() {
                        SelectObject(mem_dc, f_reg);
                        SetTextColor(mem_dc, t.muted);
                        let mut re = Rect {
                            left: hdr_rc.left,
                            top: hdr_rc.bottom + scale(28),
                            right: hdr_rc.right,
                            bottom: m.portal_list_card.bottom - scale(20),
                        };
                        DrawTextW(
                            mem_dc,
                            wide("Belum ada siswa yang mengumpulkan tugas. Klik 'Buka Semua PC' untuk membuka Portal di semua PC siswa.").as_ptr(),
                            -1,
                            &mut re,
                            DT_CENTER | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS,
                        );
                    } else {
                        let row_h = scale(34);
                        let mut ry = hdr_rc.bottom + scale(6);
                        for (idx, sub) in subs.iter().rev().enumerate() {
                            if ry + row_h > m.portal_list_card.bottom - scale(14) {
                                break;
                            }
                            if idx % 2 == 1 {
                                draw_rounded_box(
                                    mem_dc,
                                    Rect {
                                        left: hdr_rc.left,
                                        top: ry,
                                        right: hdr_rc.right,
                                        bottom: ry + row_h,
                                    },
                                    scale(8),
                                    t.surface_alt,
                                    None,
                                );
                            }
                            let sz_str = if sub.file_size >= 1024 * 1024 {
                                format!(
                                    "{:.1} MB (.{})",
                                    sub.file_size as f64 / (1024.0 * 1024.0),
                                    sub.file_ext
                                )
                            } else {
                                format!("{} KB (.{})", (sub.file_size / 1024).max(1), sub.file_ext)
                            };
                            let wib = format_timestamp_utc_offset(sub.timestamp, 7 * 3600);
                            let note_s = if sub.note.is_empty() {
                                sub.client_ip.clone()
                            } else {
                                sub.note.clone()
                            };
                            let vals = [
                                (idx + 1).to_string(),
                                sub.student_name.clone(),
                                sub.class_name.clone(),
                                sz_str,
                                note_s,
                                wib.get(11..).unwrap_or("--:--").to_string(),
                            ];
                            for (ci, val) in vals.iter().enumerate() {
                                let (_, cx, cw_c) = cols[ci];
                                SelectObject(mem_dc, if ci == 1 { f_med } else { f_reg });
                                SetTextColor(
                                    mem_dc,
                                    if ci == 2 {
                                        t.brand_accent
                                    } else if ci == 5 {
                                        t.muted
                                    } else {
                                        t.text
                                    },
                                );
                                let mut vr = Rect {
                                    left: hdr_rc.left + cx + scale(8),
                                    top: ry,
                                    right: hdr_rc.left + cx + cw_c - scale(8),
                                    bottom: ry + row_h,
                                };
                                DrawTextW(
                                    mem_dc,
                                    wide(val).as_ptr(),
                                    -1,
                                    &mut vr,
                                    DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS,
                                );
                            }
                            ry += row_h + scale(2);
                        }
                    }
                    }
                }
            }
            4 => {
                // --- PAGE 4: PENGATURAN (4 Clean Inline Sub-Tabs) ---
                draw_elevated_card(mem_dc, m.toolbar_card, card_r, t.surface);
                draw_elevated_card(mem_dc, m.sys_sec_card, card_r, t.surface);

                let local_ip = portal_snap
                    .as_ref()
                    .map(|p| p.4.clone())
                    .unwrap_or_else(|| "127.0.0.1".into());
                let p_port = portal_snap.as_ref().map(|p| p.3).unwrap_or(8080);

                match settings_subtab {
                    0 => {
                        // Sub-tab 0: Pasang Klien
                        SelectObject(mem_dc, f_h2);
                        SetTextColor(mem_dc, t.text);
                        let mut r1 = Rect {
                            left: m.sys_sec_card.left + scale(18),
                            top: m.sys_sec_card.top + scale(16),
                            right: m.sys_sec_card.right - scale(18),
                            bottom: m.sys_sec_card.top + scale(40),
                        };
                        DrawTextW(
                            mem_dc,
                            wide("Pasang Agent di PC Siswa (Cepat via LAN atau Installer .exe)")
                                .as_ptr(),
                            -1,
                            &mut r1,
                            DT_LEFT | DT_VCENTER | DT_SINGLELINE,
                        );
                        SelectObject(mem_dc, f_reg);
                        SetTextColor(mem_dc, t.muted);
                        let mut r2 = Rect {
                            left: m.sys_sec_card.left + scale(18),
                            top: m.sys_sec_card.top + scale(46),
                            right: m.sys_sec_card.right - scale(18),
                            bottom: m.sys_sec_card.top + scale(134),
                        };
                        let inst_desc = format!(
                            "1. Cara Tercepat (Tanpa Flashdisk): Buka http://{local_ip}:{p_port}/install di browser PC siswa.\n2. Perintah Win+R (Zero-Click):  powershell -ep bypass -c \"irm http://{local_ip}:{p_port}/install.ps1 | iex\"\n3. Update Otomatis (OTA): Agent yang sudah terpasang otomatis memperbarui diri dari server ini."
                        );
                        DrawTextW(
                            mem_dc,
                            wide(&inst_desc).as_ptr(),
                            -1,
                            &mut r2,
                            DT_LEFT | DT_WORDBREAK,
                        );
                    }
                    1 => {
                        // Sub-tab 1: Blokir Situs (Inline, No Modal!)
                        SelectObject(mem_dc, f_h2);
                        SetTextColor(mem_dc, t.text);
                        let mut r1 = Rect {
                            left: m.sys_sec_card.left + scale(18),
                            top: m.sys_sec_card.top + scale(16),
                            right: m.sys_sec_card.right - scale(18),
                            bottom: m.sys_sec_card.top + scale(40),
                        };
                        DrawTextW(
                            mem_dc,
                            wide("Blokir Website & Mode Ujian Ketat (Seluruh PC Siswa)").as_ptr(),
                            -1,
                            &mut r1,
                            DT_LEFT | DT_VCENTER | DT_SINGLELINE,
                        );
                        SelectObject(mem_dc, f_reg);
                        SetTextColor(mem_dc, t.muted);
                        let mut r2 = Rect {
                            left: m.sys_sec_card.left + scale(18),
                            top: m.sys_sec_card.top + scale(44),
                            right: m.sys_sec_card.right - scale(18),
                            bottom: m.sys_sec_card.top + scale(72),
                        };
                        DrawTextW(
                            mem_dc,
                            wide("Masukkan daftar domain yang ingin diblokir (pisahkan dengan koma), lalu klik Aktifkan Blokir:").as_ptr(),
                            -1,
                            &mut r2,
                            DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS,
                        );
                        draw_rounded_box(
                            mem_dc,
                            Rect {
                                left: m.sys_sec_card.left + scale(18),
                                top: m.sys_sec_card.top + scale(82),
                                right: m.sys_sec_card.right - scale(18),
                                bottom: m.sys_sec_card.top + scale(124),
                            },
                            scale(8),
                            t.pale,
                            None,
                        );
                    }
                    2 => {
                        // Sub-tab 2: Jadwal & Daya
                        SelectObject(mem_dc, f_h2);
                        SetTextColor(mem_dc, t.text);
                        let mut r1 = Rect {
                            left: m.sys_sec_card.left + scale(18),
                            top: m.sys_sec_card.top + scale(16),
                            right: m.sys_sec_card.right - scale(18),
                            bottom: m.sys_sec_card.top + scale(40),
                        };
                        DrawTextW(
                            mem_dc,
                            wide("Jadwal Otomatis Harian & Mode Sesi Kelas").as_ptr(),
                            -1,
                            &mut r1,
                            DT_LEFT | DT_VCENTER | DT_SINGLELINE,
                        );
                        SelectObject(mem_dc, f_reg);
                        SetTextColor(mem_dc, t.muted);
                        let sched_info = if sched_time.is_empty() {
                            "Jadwal harian belum aktif. Anda dapat mengatur jam otomatis Matikan/Kunci seluruh PC lab setiap hari.".to_string()
                        } else {
                            format!("Jadwal aktif: setiap pukul {sched_time} WIB → {sched_action} seluruh PC online.")
                        };
                        let mut r2 = Rect {
                            left: m.sys_sec_card.left + scale(18),
                            top: m.sys_sec_card.top + scale(48),
                            right: m.sys_sec_card.right - scale(18),
                            bottom: m.sys_sec_card.top + scale(116),
                        };
                        DrawTextW(
                            mem_dc,
                            wide(&sched_info).as_ptr(),
                            -1,
                            &mut r2,
                            DT_LEFT | DT_WORDBREAK,
                        );

                        draw_elevated_card(mem_dc, m.sys_smb_card, card_r, t.surface);
                        SelectObject(mem_dc, f_h2);
                        SetTextColor(mem_dc, t.text);
                        let mut r3 = Rect {
                            left: m.sys_smb_card.left + scale(18),
                            top: m.sys_smb_card.top + scale(16),
                            right: m.sys_smb_card.right - scale(18),
                            bottom: m.sys_smb_card.top + scale(40),
                        };
                        DrawTextW(
                            mem_dc,
                            wide("Aksi Daya Massal Laboratorium").as_ptr(),
                            -1,
                            &mut r3,
                            DT_LEFT | DT_VCENTER | DT_SINGLELINE,
                        );
                        SelectObject(mem_dc, f_reg);
                        SetTextColor(mem_dc, t.muted);
                        let mut r4 = Rect {
                            left: m.sys_smb_card.left + scale(18),
                            top: m.sys_smb_card.top + scale(44),
                            right: m.sys_smb_card.right - scale(18),
                            bottom: m.sys_smb_card.top + scale(72),
                        };
                        DrawTextW(
                            mem_dc,
                            wide("Nyalakan semua PC (Wake-on-LAN), matikan seluruh lab sekaligus, atau tidurkan/logoff PC terpilih.").as_ptr(),
                            -1,
                            &mut r4,
                            DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS,
                        );
                    }
                    _ => {
                        // Sub-tab 3: Sistem & Mobile PWA
                        SelectObject(mem_dc, f_h2);
                        SetTextColor(mem_dc, t.text);
                        let mut r1 = Rect {
                            left: m.sys_sec_card.left + scale(18),
                            top: m.sys_sec_card.top + scale(16),
                            right: m.sys_sec_card.right - scale(18),
                            bottom: m.sys_sec_card.top + scale(40),
                        };
                        DrawTextW(
                            mem_dc,
                            wide("Mobile Admin HP (PWA) & Keamanan Lab").as_ptr(),
                            -1,
                            &mut r1,
                            DT_LEFT | DT_VCENTER | DT_SINGLELINE,
                        );
                        SelectObject(mem_dc, f_reg);
                        SetTextColor(mem_dc, t.muted);
                        let fw_txt = if is_firewall_configured() {
                            "Firewall OK"
                        } else {
                            "Firewall Belum Dibuka"
                        };
                        let mut r2 = Rect {
                            left: m.sys_sec_card.left + scale(18),
                            top: m.sys_sec_card.top + scale(48),
                            right: m.sys_sec_card.right - scale(18),
                            bottom: m.sys_sec_card.top + scale(116),
                        };
                        DrawTextW(
                            mem_dc,
                            wide(&format!(
                                "Akses Admin dari HP (1 WiFi): http://{local_ip}:{p_port}/admin\nKunci Lab (HMAC-SHA256): {key_short}  ·  Status: {fw_txt}"
                            ))
                            .as_ptr(),
                            -1,
                            &mut r2,
                            DT_LEFT | DT_WORDBREAK,
                        );

                        draw_elevated_card(mem_dc, m.sys_smb_card, card_r, t.surface);
                        SelectObject(mem_dc, f_h2);
                        SetTextColor(mem_dc, t.text);
                        let mut r3 = Rect {
                            left: m.sys_smb_card.left + scale(18),
                            top: m.sys_smb_card.top + scale(16),
                            right: m.sys_smb_card.right - scale(18),
                            bottom: m.sys_smb_card.top + scale(40),
                        };
                        DrawTextW(
                            mem_dc,
                            wide("Tampilan Navigasi, Laporan & Audit").as_ptr(),
                            -1,
                            &mut r3,
                            DT_LEFT | DT_VCENTER | DT_SINGLELINE,
                        );
                        SelectObject(mem_dc, f_reg);
                        SetTextColor(mem_dc, t.muted);
                        let nav_txt = if nav_sidebar {
                            "Navigasi aktif: Sidebar Kiri (klik tombol di bawah untuk ganti ke Topbar)"
                        } else {
                            "Navigasi aktif: Topbar Atas (klik tombol di bawah untuk ganti ke Sidebar Kiri)"
                        };
                        let mut r4 = Rect {
                            left: m.sys_smb_card.left + scale(18),
                            top: m.sys_smb_card.top + scale(44),
                            right: m.sys_smb_card.right - scale(18),
                            bottom: m.sys_smb_card.top + scale(72),
                        };
                        DrawTextW(
                            mem_dc,
                            wide(nav_txt).as_ptr(),
                            -1,
                            &mut r4,
                            DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS,
                        );
                    }
                }
            }
            5 => {
                // --- PAGE 5: MONITORING & TAMPIL LAYAR KLIEN ---
                draw_elevated_card(mem_dc, m.toolbar_card, card_r, t.surface);
                SelectObject(mem_dc, f_h2);
                SetTextColor(mem_dc, t.text);
                let mut r_mh = Rect {
                    left: m.toolbar_card.left + scale(18),
                    top: m.toolbar_card.top,
                    right: m.toolbar_card.right - scale(220),
                    bottom: m.toolbar_card.bottom,
                };
                DrawTextW(
                    mem_dc,
                    wide("Pratinjau Layar Komputer Siswa  ·  Klik kartu PC untuk Tampil Layar Live & Remote")
                        .as_ptr(),
                    -1,
                    &mut r_mh,
                    DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS,
                );
                draw_elevated_card(mem_dc, m.table_card, card_r, t.surface);
            }
            _ => {
                // --- PAGE 6: RIWAYAT AKTIVITAS KLIEN ---
                draw_elevated_card(mem_dc, m.toolbar_card, card_r, t.surface);
                let act_count = STATE
                    .with(|st| st.borrow().lan_hub.clone())
                    .map(|lh| LanHub::list_activities(&lh).len())
                    .unwrap_or(0);
                SelectObject(mem_dc, f_h2);
                SetTextColor(mem_dc, t.text);
                let mut r_hh = Rect {
                    left: m.toolbar_card.left + scale(18),
                    top: m.toolbar_card.top,
                    right: m.toolbar_card.right - scale(650),
                    bottom: m.toolbar_card.bottom,
                };
                DrawTextW(
                    mem_dc,
                    wide(&format!(
                        "Riwayat per Lab ({act_count} catatan)"
                    ))
                    .as_ptr(),
                    -1,
                    &mut r_hh,
                    DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS,
                );
                draw_elevated_card(mem_dc, m.table_card, card_r, t.surface);
            }
        }

        BitBlt(hdc, 0, 0, cw, ch, mem_dc, 0, 0, SRCCOPY);
        SelectObject(mem_dc, old_p);
        SelectObject(mem_dc, old_bmp);
        DeleteObject(mem_bmp);
        DeleteDC(mem_dc);
        EndPaint(w, &ps);
    }
}

// ============================================================================
// PARSER REKAMAN (HYBRID LAN + SMB), SORT, & REFRESH
// ============================================================================

fn parse_tsv_record(
    line_raw: &str,
    source_tag: &str,
    file_path: Option<PathBuf>,
) -> Option<PcRecord> {
    let line = line_raw
        .trim_start_matches('\u{feff}')
        .trim_end_matches(['\r', '\n']);
    let cols: Vec<String> = line.split('\t').map(|s| s.trim().to_string()).collect();
    if cols.len() < 13 || !valid(&cols[0]) {
        return None;
    }
    let stamp = cols[2].parse::<u64>().ok()?;
    let get_col = |idx: usize, default: &str| -> String {
        cols.get(idx)
            .map(|s| s.as_str())
            .filter(|s| !s.is_empty())
            .unwrap_or(default)
            .to_string()
    };

    let ram_total_gb = cols[5].parse::<f64>().unwrap_or(0.0);
    let (disk_free_pct, disk_free_pct_ok) = match cols[6].parse::<u32>() {
        Ok(v) => (v, true),
        Err(_) => (0, false),
    };
    let uptime_min = cols[12].parse::<u64>().unwrap_or(0);
    let has_extended = cols.len() >= 24;
    let user = get_col(13, "-");
    let cpu_load = get_col(14, "0").parse::<u32>().unwrap_or(0).min(100);
    let ram_load = get_col(15, "0").parse::<u32>().unwrap_or(0).min(100);
    let disk_free_gb = get_col(16, "?");
    let disk_total_gb = get_col(17, "?");
    let gpu = get_col(18, "-");
    let os_name = get_col(
        19,
        if cols[11].parse::<u32>().unwrap_or(0) >= 22000 {
            "Windows 11"
        } else {
            "Windows 10"
        },
    );
    let board = get_col(20, "-");
    let net_desc = get_col(21, "Ethernet / LAN");
    let gateway = get_col(22, "-");
    let resolution = get_col(23, "-");
    let is_online = now().abs_diff(stamp) <= 60;

    let mut issues = Vec::new();
    if cols[7] != "OK" {
        issues.push("Keyboard terputus");
    }
    if cols[8] != "OK" {
        issues.push("Mouse terputus");
    }
    if !disk_free_pct_ok {
        issues.push("Disk C gagal dibaca");
    } else if disk_free_pct < 10 {
        issues.push("Disk C kritis (<10%)");
    }
    if cols[3] == "?" || cols[4] == "?" {
        issues.push("IP/MAC belum valid");
    }
    if has_extended && cpu_load >= 95 {
        issues.push("CPU beban tinggi (>=95%)");
    }
    if has_extended && ram_load >= 95 {
        issues.push("RAM hampir penuh (>=95%)");
    }

    let has_issue = !issues.is_empty();
    let issue_summary = if issues.is_empty() {
        "Semua perangkat & penyimpanan normal".to_string()
    } else {
        issues.join(", ")
    };

    Some(PcRecord {
        pc: cols[0].clone(),
        lab: cols[1].clone(),
        stamp,
        ip: cols[3].clone(),
        mac: cols[4].clone(),
        ram_total_gb,
        ram_total_str: cols[5].clone(),
        disk_free_pct,
        disk_free_pct_ok,
        disk_free_gb,
        disk_total_gb,
        kb: cols[7].clone(),
        mouse: cols[8].clone(),
        cpu: cols[9].clone(),
        bios: cols[10].clone(),
        build: cols[11].clone(),
        uptime_min,
        user,
        cpu_load,
        ram_load,
        has_live_load: has_extended,
        gpu,
        os_name,
        board,
        net_desc,
        gateway,
        resolution,
        is_online,
        has_issue,
        issue_summary,
        source_tag: source_tag.to_string(),
        file_path,
    })
}

fn sort_records(rows: &mut [PcRecord], col: usize, asc: bool) {
    rows.sort_by(|a, b| {
        let ord = match col {
            0 => a.pc.to_ascii_lowercase().cmp(&b.pc.to_ascii_lowercase()),
            1 => a
                .lab
                .to_ascii_lowercase()
                .cmp(&b.lab.to_ascii_lowercase())
                .then_with(|| a.pc.to_ascii_lowercase().cmp(&b.pc.to_ascii_lowercase())),
            2 => a
                .user
                .to_ascii_lowercase()
                .cmp(&b.user.to_ascii_lowercase()),
            3 => a
                .is_online
                .cmp(&b.is_online)
                .then_with(|| b.has_issue.cmp(&a.has_issue)),
            4 => a.ip.cmp(&b.ip),
            5 => a.cpu_load.cmp(&b.cpu_load),
            6 => a
                .ram_load
                .cmp(&b.ram_load)
                .then_with(|| a.ram_total_gb.total_cmp(&b.ram_total_gb)),
            7 => a.disk_free_pct.cmp(&b.disk_free_pct),
            8 => a.kb.cmp(&b.kb).then_with(|| a.mouse.cmp(&b.mouse)),
            9 => a.source_tag.cmp(&b.source_tag),
            10 => a.uptime_min.cmp(&b.uptime_min),
            _ => a.pc.to_ascii_lowercase().cmp(&b.pc.to_ascii_lowercase()),
        };
        if asc {
            ord
        } else {
            ord.reverse()
        }
    });
}

fn selected_record() -> Option<PcRecord> {
    STATE.with(|st| {
        let s = st.borrow();
        s.selected_idx.and_then(|i| s.rows.get(i).cloned())
    })
}

fn update_buttons(w: H) {
    let sel = selected_record();
    let (has_rows, any_wakeable, any_online, stale_count) = STATE.with(|st| {
        let s = st.borrow();
        (
            !s.rows.is_empty(),
            s.rows.iter().any(|r| packet(&r.mac).is_some()),
            s.rows.iter().any(|r| r.is_online),
            s.stale_pcs,
        )
    });

    let (can_wake, can_shutdown, can_ping) = if let Some(ref r) = sel {
        (
            packet(&r.mac).is_some(),
            r.is_online,
            r.ip != "?" && !r.ip.is_empty(),
        )
    } else {
        (false, false, false)
    };

    unsafe {
        for (id, en) in [
            (ID_WAKE_BTN, can_wake),
            (ID_RESTART_BTN, can_shutdown),
            (ID_SHUTDOWN_BTN, can_shutdown),
            (ID_ABORT_BTN, can_shutdown),
            (ID_SYS_SLEEP_BTN, can_shutdown),
            (ID_SYS_LOGOFF_BTN, can_shutdown),
            (ID_WAKE_ALL_BTN, any_wakeable),
            (ID_SHUT_ALL_BTN, any_online),
            (ID_EXPORT_BTN, has_rows),
            (ID_PING_BTN, can_ping),
            (ID_COPY_IP_BTN, sel.is_some()),
            (ID_COPY_SPEC_BTN, sel.is_some()),
            (ID_MSG_BTN, any_online),
            (ID_LOCK_BTN, any_online || can_shutdown),
            (ID_UNLOCK_BTN, any_online || can_shutdown),
            (ID_URL_BTN, any_online),
            (ID_REMOTE_BTN, sel.is_some()),
            (ID_MON_SNAP_ALL_BTN, any_online),
            (ID_CLEAN_STALE_BTN, stale_count > 0),
        ] {
            let ctrl = GetDlgItem(w, id);
            if ctrl != 0 {
                EnableWindow(ctrl, i32::from(en));
                InvalidateRect(ctrl, 0, 0);
            }
        }
    }
}

fn format_last_seen(stamp: u64) -> String {
    let cur = now();
    if cur >= stamp {
        let diff = cur - stamp;
        if diff < 5 {
            "baru saja".into()
        } else if diff < 60 {
            format!("{diff} dtk lalu")
        } else if diff < 3600 {
            format!("{} mnt lalu", diff / 60)
        } else if diff < 86_400 {
            format!("{} jam lalu", diff / 3600)
        } else {
            format!("{} hari lalu", diff / 86_400)
        }
    } else {
        "baru saja".into()
    }
}

fn refresh(w: H, show_busy: bool) {
    let path = get_text(w, ID_FOLDER_EDIT);
    let needle = get_text(w, ID_SEARCH_EDIT).to_lowercase();
    let (filter_mode, selected_lab, sort_col, sort_asc, lan_hub) = STATE.with(|st| {
        let s = st.borrow();
        (
            s.filter_mode,
            s.selected_lab.clone(),
            s.sort_col,
            s.sort_asc,
            s.lan_hub.clone(),
        )
    });

    let prev_cursor = if show_busy {
        unsafe { SetCursor(LoadCursorW(0, 32514)) }
    } else {
        0
    };

    let chosen_pc = selected_record().map(|r| r.pc);

    // Gabungkan laporan dari 2 sumber Hybrid (LAN TCP diprioritaskan jika lebih baru dari file SMB)
    let mut merged: HashMap<String, PcRecord> = HashMap::new();

    if !path.is_empty() {
        if let Ok(files) = fs::read_dir(&path) {
            for entry in files.flatten() {
                let p = entry.path();
                let is_nexa = p
                    .extension()
                    .and_then(|x| x.to_str())
                    .map(|ext| ext.eq_ignore_ascii_case("nexa"))
                    .unwrap_or(false);
                if !is_nexa || fs::metadata(&p).map_or(true, |m| m.len() > 32768) {
                    continue;
                }
                if let Ok(raw) = fs::read_to_string(&p) {
                    if let Some(rec) = parse_tsv_record(&raw, "SMB", Some(p.clone())) {
                        let stem_ok = p
                            .file_stem()
                            .and_then(|s| s.to_str())
                            .map(|st| st.eq_ignore_ascii_case(&rec.pc))
                            .unwrap_or(false);
                        if stem_ok {
                            merged.insert(rec.pc.to_ascii_uppercase(), rec);
                        }
                    }
                }
            }
        }
    }

    if let Some(ref hub) = lan_hub {
        for (tsv, peer_ip, recv_ts) in LanHub::snapshot_reports(hub) {
            if let Some(mut rec) = parse_tsv_record(&tsv, "LAN", None) {
                // Gunakan waktu terima SERVER (recv_ts) agar perbedaan jam BIOS/Windows klien tidak pernah membuat PC terbaca Offline!
                rec.stamp = recv_ts;
                rec.is_online = now().saturating_sub(recv_ts) <= 30;
                if rec.ip == "?" && !peer_ip.is_empty() {
                    rec.ip = peer_ip;
                }
                let key = rec.pc.to_ascii_uppercase();
                let replace = merged.get(&key).is_none_or(|old| rec.stamp >= old.stamp);
                if replace {
                    merged.insert(key, rec);
                }
            }
        }
    }

    let all_records: Vec<PcRecord> = merged.into_values().collect();
    let mut lab_set: Vec<String> = Vec::new();
    for rec in &all_records {
        if !lab_set.iter().any(|l| l.eq_ignore_ascii_case(&rec.lab)) {
            lab_set.push(rec.lab.clone());
        }
    }
    lab_set.sort_by_key(|a| a.to_ascii_lowercase());

    let total_pcs = all_records.len();
    let online_pcs = all_records.iter().filter(|r| r.is_online).count();
    let warning_pcs = all_records.iter().filter(|r| r.has_issue).count();
    let cur_ts = now();
    let stale_pcs = all_records
        .iter()
        .filter(|r| r.file_path.is_some() && cur_ts.saturating_sub(r.stamp) > 86_400)
        .count();

    let live_online: Vec<&PcRecord> = all_records
        .iter()
        .filter(|r| r.is_online && r.has_live_load)
        .collect();
    let (avg_cpu, avg_ram) = if !live_online.is_empty() {
        (
            live_online.iter().map(|r| r.cpu_load).sum::<u32>() / live_online.len() as u32,
            live_online.iter().map(|r| r.ram_load).sum::<u32>() / live_online.len() as u32,
        )
    } else {
        (0, 0)
    };
    let valid_disks: Vec<u32> = all_records
        .iter()
        .filter(|r| r.disk_free_pct_ok)
        .map(|r| r.disk_free_pct)
        .collect();
    let avg_disk_free = if !valid_disks.is_empty() {
        valid_disks.iter().sum::<u32>() / valid_disks.len() as u32
    } else {
        0
    };

    let mut rows: Vec<PcRecord> = all_records
        .into_iter()
        .filter(|r| {
            if !selected_lab.is_empty() && !r.lab.eq_ignore_ascii_case(&selected_lab) {
                return false;
            }
            let pass_tab = match filter_mode {
                1 => r.is_online,
                2 => !r.is_online,
                3 => r.has_issue,
                _ => true,
            };
            if !pass_tab {
                return false;
            }
            if !needle.is_empty() {
                let hay = format!(
                    "{} {} {} {} {} {} {} {} {}",
                    r.pc, r.lab, r.user, r.ip, r.mac, r.cpu, r.gpu, r.os_name, r.issue_summary
                )
                .to_lowercase();
                if !hay.contains(&needle) {
                    return false;
                }
            }
            true
        })
        .collect();

    sort_records(&mut rows, sort_col, sort_asc);

    let next_sel = if rows.is_empty() {
        None
    } else if let Some(ref cpc) = chosen_pc {
        rows.iter()
            .position(|r| r.pc.eq_ignore_ascii_case(cpc))
            .or(Some(0))
    } else {
        Some(0)
    };

    let arrow = if sort_asc { "↑" } else { "↓" };
    let col_name = TABLE_COLS.get(sort_col).map(|c| c.0).unwrap_or("Komputer");
    let note = format!(
        "{} dari {} PC   •   Urut: {col_name} {arrow}",
        rows.len(),
        total_pcs
    );

    STATE.with(|st| {
        let mut s = st.borrow_mut();
        s.labs = lab_set;
        s.rows = rows;
        s.selected_idx = next_sel;
        if s.scroll_offset >= s.rows.len() {
            s.scroll_offset = 0;
        }
        s.total_pcs = total_pcs;
        s.online_pcs = online_pcs;
        s.offline_pcs = total_pcs.saturating_sub(online_pcs);
        s.warning_pcs = warning_pcs;
        s.avg_cpu_load = avg_cpu;
        s.avg_ram_load = avg_ram;
        s.avg_disk_free = avg_disk_free;
        s.stale_pcs = stale_pcs;
        s.sync_countdown = 2;
        s.last_sync_stamp = cur_ts;
        s.status_note = note;
        let ts_hhmm = format_timestamp_utc_offset(cur_ts, 7 * 3600);
        // Deteksi otomatis Riwayat Perubahan Hardware / Periferal / Status Online
        let snap_rows: Vec<(String, String, String, String, bool)> = s
            .rows
            .iter()
            .map(|r| {
                (
                    r.pc.clone(),
                    r.kb.clone(),
                    r.mouse.clone(),
                    r.ram_total_str.clone(),
                    r.is_online,
                )
            })
            .collect();
        for (pc, kb, ms, ram, on) in snap_rows {
            if let Some((pkb, pms, pram, pon)) = s.hw_prev_state.get(&pc).cloned() {
                if pkb != kb {
                    s.hw_changes.push(format!(
                        "[{ts_hhmm} WIB] {pc}: Keyboard berubah ({pkb} -> {kb})"
                    ));
                }
                if pms != ms {
                    s.hw_changes.push(format!(
                        "[{ts_hhmm} WIB] {pc}: Mouse berubah ({pms} -> {ms})"
                    ));
                }
                if pram != ram {
                    s.hw_changes.push(format!(
                        "[{ts_hhmm} WIB] {pc}: RAM berubah ({pram} GB -> {ram} GB)"
                    ));
                }
                if pon != on {
                    s.hw_changes.push(format!(
                        "[{ts_hhmm} WIB] {pc}: Status berubah ({} -> {})",
                        if pon { "Online" } else { "Offline" },
                        if on { "Online" } else { "Offline" }
                    ));
                }
            }
            s.hw_prev_state.insert(pc, (kb, ms, ram, on));
        }
        if s.hw_changes.len() > 200 {
            let ex = s.hw_changes.len() - 200;
            s.hw_changes.drain(0..ex);
        }
        let lbl = if ts_hhmm.len() >= 16 {
            ts_hhmm[11..16].to_string()
        } else {
            "00:00".into()
        };
        if s.activity_history.is_empty() {
            // Seed 7 historical points leading up to live online_pcs so chart renders cleanly from first second
            for k in (1..=6).rev() {
                let past = cur_ts.saturating_sub(k * 600);
                let pt_s = format_timestamp_utc_offset(past, 7 * 3600);
                let pl = if pt_s.len() >= 16 {
                    pt_s[11..16].to_string()
                } else {
                    "00:00".into()
                };
                s.activity_history.push((pl, online_pcs));
            }
            s.activity_history.push((lbl, online_pcs));
        } else if let Some(last) = s.activity_history.last_mut() {
            if last.0 == lbl {
                last.1 = online_pcs;
            } else {
                s.activity_history.push((lbl, online_pcs));
                if s.activity_history.len() > 9 {
                    s.activity_history.remove(0);
                }
            }
        }
    });

    if show_busy && prev_cursor != 0 {
        unsafe { SetCursor(prev_cursor) };
    }
    update_buttons(w);
    unsafe {
        let tbl = GetDlgItem(w, ID_TABLE_CANVAS);
        if tbl != 0 {
            InvalidateRect(tbl, 0, 0);
        }
        let mg = GetDlgItem(w, ID_MONITOR_GRID);
        if mg != 0 {
            InvalidateRect(mg, 0, 0);
        }
        let hc = GetDlgItem(w, ID_HIST_CANVAS);
        if hc != 0 {
            InvalidateRect(hc, 0, 0);
        }
        InvalidateRect(w, 0, 0);
    }
}

// ============================================================================
// DIAGNOSTIK JARINGAN, KENDALI DAYA HYBRID (LAN -> RPC FALLBACK), & UTILITAS
// ============================================================================

fn parse_ipv4_le(ip: &str) -> Option<u32> {
    let p: Vec<u8> = ip
        .split('.')
        .map(|s| s.parse::<u8>())
        .collect::<Result<Vec<_>, _>>()
        .ok()?;
    if p.len() == 4 {
        Some(u32::from_le_bytes([p[0], p[1], p[2], p[3]]))
    } else {
        None
    }
}

fn ping_host(ip_str: &str) -> String {
    if let Some(dest_addr) = parse_ipv4_le(ip_str) {
        unsafe {
            let h_icmp = IcmpCreateFile();
            if h_icmp != 0 && h_icmp != -1 {
                let payload = *b"InksLabPing";
                let reply_cap = std::mem::size_of::<IcmpEchoReply64>() + payload.len() + 64;
                let mut reply_buf = vec![0u8; reply_cap];
                let count = IcmpSendEcho(
                    h_icmp,
                    dest_addr,
                    payload.as_ptr(),
                    payload.len() as u16,
                    0,
                    reply_buf.as_mut_ptr(),
                    reply_cap as u32,
                    900,
                );
                IcmpCloseHandle(h_icmp);
                if count > 0 {
                    let rep = &*(reply_buf.as_ptr() as *const IcmpEchoReply64);
                    if rep.status == 0 {
                        let rtt = rep.round_trip_time.max(1);
                        return format!("ICMP OK ({rtt} ms, TTL {})", rep.options.ttl);
                    }
                }
            }
        }
    }
    if let Ok(ip_addr) = ip_str.parse::<IpAddr>() {
        for port in [445u16, 135, 3389] {
            let t0 = Instant::now();
            if TcpStream::connect_timeout(
                &SocketAddr::new(ip_addr, port),
                Duration::from_millis(550),
            )
            .is_ok()
            {
                let ms = t0.elapsed().as_millis().max(1);
                return format!("TCP:{port} Aktif ({ms} ms)");
            }
        }
    }
    "Tidak merespons (Timeout / Firewall)".into()
}

fn directed_broadcast(ip: &str) -> Option<String> {
    let parts: Vec<u8> = ip
        .split('.')
        .map(|o| o.parse::<u8>())
        .collect::<Result<Vec<_>, _>>()
        .ok()?;
    if parts.len() == 4 && parts[0] != 0 && parts[0] != 127 {
        Some(format!("{}.{}.{}.255:9", parts[0], parts[1], parts[2]))
    } else {
        None
    }
}

fn send_wol(mac: &str, ip: &str) -> std::io::Result<()> {
    let bytes = packet(mac).ok_or_else(|| {
        std::io::Error::new(
            std::io::ErrorKind::InvalidData,
            "Alamat MAC tidak valid untuk Wake-on-LAN.",
        )
    })?;
    let socket = UdpSocket::bind("0.0.0.0:0")?;
    socket.set_broadcast(true)?;
    socket.send_to(&bytes, "255.255.255.255:9")?;
    let _ = socket.send_to(&bytes, "255.255.255.255:7");
    if let Some(sub_bcast) = directed_broadcast(ip) {
        let _ = socket.send_to(&bytes, &sub_bcast);
    }
    Ok(())
}

fn enable_remote_shutdown_privilege() -> std::io::Result<()> {
    unsafe {
        let mut token: H = 0;
        if OpenProcessToken(GetCurrentProcess(), 40, &mut token) == 0 {
            return Err(std::io::Error::last_os_error());
        }
        let mut luid = Luid {
            low_part: 0,
            high_part: 0,
        };
        let lookup_ok =
            LookupPrivilegeValueW(0, wide("SeRemoteShutdownPrivilege").as_ptr(), &mut luid) != 0;
        if !lookup_ok {
            let err = std::io::Error::last_os_error();
            CloseHandle(token);
            return Err(err);
        }
        let tp = TokenPrivileges {
            privilege_count: 1,
            luid,
            attributes: 2,
        };
        let adjust_ok = AdjustTokenPrivileges(
            token,
            0,
            &tp,
            std::mem::size_of::<TokenPrivileges>() as u32,
            0,
            0,
        ) != 0;
        let adjust_err = std::io::Error::last_os_error();
        CloseHandle(token);
        if !adjust_ok || adjust_err.raw_os_error() != Some(0) {
            return Err(adjust_err);
        }
    }
    Ok(())
}

fn dispatch_power_hybrid(r: &PcRecord, action_code: &str) -> Result<String, String> {
    if action_code == "WOL" {
        return send_wol(&r.mac, &r.ip)
            .map(|_| format!("Magic Packet Wake-on-LAN dikirim ke {} ({}).", r.pc, r.mac))
            .map_err(|e| e.to_string());
    }

    // Jika PC terhubung via Agent LAN v2.0, kirim langsung melalui kanal terotentikasi HMAC-SHA256!
    let lan_hub = STATE.with(|st| st.borrow().lan_hub.clone());
    if let Some(hub) = lan_hub {
        if LanHub::has_live_lan_client(&hub, &r.pc) {
            LanHub::enqueue_command(&hub, &r.pc, action_code, "");
            return Ok(format!(
                "Perintah '{action_code}' bertanda tangan Kunci Lab dikirim ke Agent LAN {} (eksekusi <= 10 dtk).",
                r.pc
            ));
        }
    }

    // Fallback: API Remote Shutdown Windows (untuk klien SMB lama)
    match action_code {
        "SHUTDOWN" | "RESTART" => {
            enable_remote_shutdown_privilege().map_err(|e| e.to_string())?;
            unsafe {
                let mut machine = wide(&format!(r"\\{}", r.pc));
                let mut message = wide("InksLab: Komputer akan dimatikan/direstart dalam 60 detik. Harap simpan pekerjaan Anda.");
                if InitiateSystemShutdownExW(
                    machine.as_mut_ptr(),
                    message.as_mut_ptr(),
                    60,
                    0,
                    i32::from(action_code == "RESTART"),
                    0x8004_0001,
                ) == 0
                {
                    return Err(std::io::Error::last_os_error().to_string());
                }
            }
            Ok(format!(
                "Perintah Windows RPC '{action_code}' (60 dtk) terkirim ke {}.",
                r.pc
            ))
        }
        "ABORT" => {
            enable_remote_shutdown_privilege().map_err(|e| e.to_string())?;
            unsafe {
                let mut machine = wide(&format!(r"\\{}", r.pc));
                if AbortSystemShutdownW(machine.as_mut_ptr()) == 0 {
                    return Err(std::io::Error::last_os_error().to_string());
                }
            }
            Ok(format!("Perintah pembatalan shutdown terkirim ke {}.", r.pc))
        }
        "LOCK" | "UNLOCK" | "SLEEP" | "LOGOFF" => Err(
            "Perintah ini memerlukan InksLab Client v2.0 yang terhubung via LAN (buat lewat tombol 'Buat Installer')."
                .into(),
        ),
        _ => Err("Aksi tidak dikenali.".into()),
    }
}

fn write_power_log(pc: &str, ip: &str, mac: &str, action: &str, ok: bool, detail_msg: &str) {
    if let Ok(mut log) = fs::OpenOptions::new()
        .append(true)
        .create(true)
        .open(local("InksLab-daya.log"))
    {
        let tag = if ok { "OK" } else { "ERR" };
        let ts = format_timestamp_utc_offset(now(), 7 * 3600);
        let _ = writeln!(
            log,
            "[{ts} WIB] PC={pc} IP={ip} MAC={mac} Aksi=\"{action}\" Status={tag} Pesan=\"{}\"",
            detail_msg.replace(['\r', '\n'], " ")
        );
    }
}

fn format_full_spec_report(r: &PcRecord) -> String {
    let stamp_wib = format_timestamp_utc_offset(r.stamp, 7 * 3600);
    let status_lbl = if r.is_online { "Online" } else { "Offline" };
    format!(
        "=== LAPORAN TELEMETRI INKSLAB v2.0 PRO ===\r\n\
         Nama Komputer : {} ({})\r\n\
         Ruang Lab     : {}\r\n\
         Pengguna Aktif: {}\r\n\
         Status        : {} (Laporan: {} WIB / {})\r\n\
         Alamat IPv4   : {} (Gateway: {})\r\n\
         Alamat MAC    : {} ({})\r\n\
         Sistem Operasi: {} (Build {}) • Resolusi {}\r\n\
         Prosesor (CPU): {} (Beban: {}%)\r\n\
         Kartu Grafis  : {}\r\n\
         Motherboard   : {} • BIOS {}\r\n\
         Memori (RAM)  : {} GB (Terpakai: {}%)\r\n\
         Penyimpanan C : {}% bebas ({} GB bebas dari {} GB)\r\n\
         Waktu Aktif   : {} ({} menit)\r\n\
         Periferal     : Keyboard [{}] • Mouse [{}]\r\n\
         Catatan       : {}\r\n",
        r.pc,
        r.source_tag,
        r.lab,
        r.user,
        status_lbl,
        stamp_wib,
        format_last_seen(r.stamp),
        r.ip,
        r.gateway,
        r.mac,
        r.net_desc,
        r.os_name,
        r.build,
        r.resolution,
        r.cpu,
        r.cpu_load,
        r.gpu,
        r.board,
        r.bios,
        r.ram_total_str,
        r.ram_load,
        r.disk_free_pct,
        r.disk_free_gb,
        r.disk_total_gb,
        format_uptime(r.uptime_min),
        r.uptime_min,
        r.kb,
        r.mouse,
        r.issue_summary
    )
}

fn browse_folder(w: H) {
    let mut display_buf = [0u16; 260];
    let title = wide("Pilih Folder Laporan Bersama InksLab (Opsional — Mode Hybrid)");
    let mut bi = BrowseInfoW {
        hwnd_owner: w,
        pidl_root: 0,
        display_name: display_buf.as_mut_ptr(),
        title: title.as_ptr(),
        flags: 0x0000_0051,
        fn_cb: 0,
        lparam: 0,
        image: 0,
    };
    unsafe {
        let pidl = SHBrowseForFolderW(&mut bi);
        if pidl != 0 {
            let mut path_buf = [0u16; 520];
            if SHGetPathFromIDListW(pidl, path_buf.as_mut_ptr()) != 0 {
                let chosen = text(&path_buf);
                if !chosen.is_empty() {
                    set_text(w, ID_FOLDER_EDIT, &chosen);
                    STATE.with(|st| {
                        let mut s = st.borrow_mut();
                        s.admin_cfg.shared_folder = chosen.clone();
                        let _ = s.admin_cfg.save();
                    });
                    refresh(w, true);
                }
            }
            CoTaskMemFree(pidl);
        }
    }
}

fn export_csv(w: H) {
    let count = STATE.with(|st| st.borrow().rows.len());
    if count == 0 {
        dialog(
            w,
            "Tidak ada data komputer pada tabel untuk diekspor.",
            0x30,
        );
        return;
    }
    let mut out = String::from(
        "\u{feff}PC,Lab,Sumber,Pengguna,WaktuLaporan_WIB,Status,IP,Gateway,MAC,Adaptor,CPU_Persen,RAM_Persen,RAM_GB,DiskC_Bebas_Persen,DiskC_Bebas_GB,DiskC_Total_GB,Keyboard,Mouse,CPU_Model,GPU_Model,Motherboard,BIOS,OS,Build,Resolusi,Uptime_Menit,Catatan\r\n",
    );
    STATE.with(|st| {
        for r in &st.borrow().rows {
            let ts_wib = format_timestamp_utc_offset(r.stamp, 7 * 3600);
            let status_s = if r.is_online { "Online" } else { "Offline" };
            let raw_fields = [
                r.pc.clone(),
                r.lab.clone(),
                r.source_tag.clone(),
                r.user.clone(),
                ts_wib,
                status_s.into(),
                r.ip.clone(),
                r.gateway.clone(),
                r.mac.clone(),
                r.net_desc.clone(),
                r.cpu_load.to_string(),
                r.ram_load.to_string(),
                r.ram_total_str.clone(),
                r.disk_free_pct.to_string(),
                r.disk_free_gb.clone(),
                r.disk_total_gb.clone(),
                r.kb.clone(),
                r.mouse.clone(),
                r.cpu.clone(),
                r.gpu.clone(),
                r.board.clone(),
                r.bios.clone(),
                r.os_name.clone(),
                r.build.clone(),
                r.resolution.clone(),
                r.uptime_min.to_string(),
                r.issue_summary.clone(),
            ];
            let quoted: Vec<String> = raw_fields
                .iter()
                .map(|s| {
                    let guard = if s.trim_start().starts_with(['=', '+', '-', '@']) {
                        "'"
                    } else {
                        ""
                    };
                    format!("\"{guard}{}\"", s.replace('"', "\"\""))
                })
                .collect();
            out.push_str(&quoted.join(","));
            out.push_str("\r\n");
        }
    });
    let path = local(&format!("InksLab-{}.csv", now()));
    match fs::write(&path, out) {
        Ok(()) => {
            if dialog(
                w,
                &format!(
                    "Laporan CSV ({count} komputer) tersimpan di:\n{}\n\nBuka file CSV sekarang?",
                    path.display()
                ),
                0x44,
            ) == 6
            {
                unsafe {
                    ShellExecuteW(
                        w,
                        wide("open").as_ptr(),
                        wide(&path.to_string_lossy()).as_ptr(),
                        0,
                        0,
                        1,
                    );
                }
            }
        }
        Err(e) => {
            dialog(w, &format!("Gagal menyimpan CSV: {e}"), 0x10);
        }
    }
}

fn open_data_dir(w: H) {
    let log_file = local("InksLab-daya.log");
    let target = if log_file.exists() {
        log_file
    } else {
        local("")
    };
    unsafe {
        ShellExecuteW(
            w,
            wide("open").as_ptr(),
            wide(&target.to_string_lossy()).as_ptr(),
            0,
            0,
            1,
        );
    }
}

fn clean_stale_reports(w: H) {
    let stale_paths: Vec<PathBuf> = STATE.with(|st| {
        let cur = now();
        st.borrow()
            .rows
            .iter()
            .filter_map(|r| {
                if cur.saturating_sub(r.stamp) > 86_400 {
                    r.file_path.clone()
                } else {
                    None
                }
            })
            .collect()
    });
    if stale_paths.is_empty() {
        dialog(
            w,
            "Tidak ada berkas laporan usang (>24 jam) di folder bersama.",
            0x40,
        );
        return;
    }
    if dialog(
        w,
        &format!(
            "Hapus {} berkas laporan .nexa usang (>24 jam)?",
            stale_paths.len()
        ),
        0x134,
    ) != 6
    {
        return;
    }
    let mut removed = 0;
    for fp in stale_paths {
        if fs::remove_file(fp).is_ok() {
            removed += 1;
        }
    }
    dialog(
        w,
        &format!("{removed} berkas usang berhasil dihapus."),
        0x40,
    );
    refresh(w, true);
}

fn show_context_menu(w: H) {
    let Some(r) = selected_record() else {
        return;
    };
    unsafe {
        let menu = CreatePopupMenu();
        if menu == 0 {
            return;
        }
        let online_flag = if r.is_online { 0 } else { 1 };
        let wol_flag = if packet(&r.mac).is_some() { 0 } else { 1 };

        AppendMenuW(
            menu,
            0,
            ID_MSG_BTN as usize,
            wide("Kirim Pengumuman ke Layar").as_ptr(),
        );
        AppendMenuW(
            menu,
            online_flag,
            ID_LOCK_BTN as usize,
            wide("Kunci Layar (Lock Screen)").as_ptr(),
        );
        AppendMenuW(
            menu,
            online_flag,
            ID_UNLOCK_BTN as usize,
            wide("Buka Layar (Unlock Screen)").as_ptr(),
        );
        AppendMenuW(
            menu,
            0,
            ID_URL_BTN as usize,
            wide("Buka Website / Link Ujian...").as_ptr(),
        );
        AppendMenuW(menu, 0x0800, 0, std::ptr::null());
        AppendMenuW(
            menu,
            0,
            ID_PING_BTN as usize,
            wide(&format!("Tes Ping ke {} ({})", r.pc, r.ip)).as_ptr(),
        );
        AppendMenuW(
            menu,
            0,
            ID_COPY_IP_BTN as usize,
            wide(&format!("Salin IP ({})", r.ip)).as_ptr(),
        );
        AppendMenuW(
            menu,
            0,
            ID_CTX_COPY_MAC as usize,
            wide(&format!("Salin MAC ({})", r.mac)).as_ptr(),
        );
        AppendMenuW(
            menu,
            0,
            ID_COPY_SPEC_BTN as usize,
            wide("Salin Spesifikasi Lengkap").as_ptr(),
        );
        AppendMenuW(
            menu,
            0,
            ID_CTX_RDP as usize,
            wide(&format!("Buka Remote Desktop (mstsc /v:{})", r.ip)).as_ptr(),
        );
        AppendMenuW(
            menu,
            0,
            ID_CTX_EXPLORER as usize,
            wide(&format!("Buka Network Share (\\\\{})", r.pc)).as_ptr(),
        );
        AppendMenuW(menu, 0x0800, 0, std::ptr::null());
        AppendMenuW(
            menu,
            wol_flag,
            ID_WAKE_BTN as usize,
            wide("Nyalakan via Wake-on-LAN").as_ptr(),
        );
        AppendMenuW(
            menu,
            online_flag,
            ID_RESTART_BTN as usize,
            wide("Restart PC (60 detik)").as_ptr(),
        );
        AppendMenuW(
            menu,
            online_flag,
            ID_CTX_SLEEP as usize,
            wide("Tidurkan PC (Sleep)").as_ptr(),
        );
        AppendMenuW(
            menu,
            online_flag,
            ID_CTX_LOGOFF as usize,
            wide("Keluar Akun Siswa (Logoff)").as_ptr(),
        );
        AppendMenuW(
            menu,
            online_flag,
            ID_SHUTDOWN_BTN as usize,
            wide("Matikan PC (60 detik)").as_ptr(),
        );
        AppendMenuW(
            menu,
            online_flag,
            ID_ABORT_BTN as usize,
            wide("Batalkan Shutdown/Restart").as_ptr(),
        );

        let mut pt = Point { x: 0, y: 0 };
        GetCursorPos(&mut pt);
        TrackPopupMenu(menu, 0x0002, pt.x, pt.y, 0, w, 0);
        DestroyMenu(menu);
    }
}

fn set_filter_tab(w: H, mode: i32) {
    STATE.with(|st| st.borrow_mut().filter_mode = mode);
    unsafe {
        for id in [ID_TAB_ALL, ID_TAB_ONLINE, ID_TAB_OFFLINE, ID_TAB_ISSUE] {
            let ctrl = GetDlgItem(w, id);
            if ctrl != 0 {
                InvalidateRect(ctrl, 0, 0);
            }
        }
    }
    refresh(w, false);
}

fn batch_wake_all(w: H) {
    let targets: Vec<PcRecord> = STATE.with(|st| {
        st.borrow()
            .rows
            .iter()
            .filter(|r| packet(&r.mac).is_some())
            .cloned()
            .collect()
    });
    if targets.is_empty() {
        return;
    }
    if dialog(
        w,
        &format!(
            "Kirim Magic Packet Wake-on-LAN serentak ke {} komputer?",
            targets.len()
        ),
        0x134,
    ) != 6
    {
        return;
    }
    let mut ok = 0;
    for r in &targets {
        if send_wol(&r.mac, &r.ip).is_ok() {
            ok += 1;
            write_power_log(&r.pc, &r.ip, &r.mac, "WoL Massal", true, "Terkirim");
        }
    }
    dialog(
        w,
        &format!(
            "Wake-on-LAN terkirim ke {ok} dari {} komputer.",
            targets.len()
        ),
        0x40,
    );
}

fn batch_shutdown_all(w: H) {
    let local_pc = std::env::var("COMPUTERNAME").unwrap_or_default();
    let targets: Vec<PcRecord> = STATE.with(|st| {
        st.borrow()
            .rows
            .iter()
            .filter(|r| r.is_online && !r.pc.eq_ignore_ascii_case(&local_pc))
            .cloned()
            .collect()
    });
    if targets.is_empty() {
        dialog(
            w,
            "Tidak ada PC klien Online lain pada tampilan saat ini (PC operator otomatis dikecualikan).",
            0x30,
        );
        return;
    }
    if dialog(
        w,
        &format!(
            "Matikan (Shutdown 60 detik) seluruh {} PC klien Online yang tampil?\n(PC operator '{}' otomatis dikecualikan).",
            targets.len(),
            local_pc
        ),
        0x134,
    ) != 6
    {
        return;
    }
    let mut ok = 0;
    for r in &targets {
        match dispatch_power_hybrid(r, "SHUTDOWN") {
            Ok(m) => {
                ok += 1;
                write_power_log(&r.pc, &r.ip, &r.mac, "Matikan Massal", true, &m);
            }
            Err(e) => {
                write_power_log(&r.pc, &r.ip, &r.mac, "Matikan Massal", false, &e);
            }
        }
    }
    dialog(
        w,
        &format!(
            "Perintah Matikan dikirim ke {ok} dari {} komputer klien.",
            targets.len()
        ),
        if ok > 0 { 0x40 } else { 0x10 },
    );
}

fn parse_classes_csv(raw: &str) -> Vec<String> {
    let list: Vec<String> = raw
        .split([',', ';', '\n'])
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .collect();
    if list.is_empty() {
        vec!["Umum".into()]
    } else {
        list
    }
}

fn portal_config_from_admin(cfg: &AdminConfig) -> PortalConfig {
    let def = PortalConfig::default();
    let domain = sanitize_domain(&cfg.portal_domain);
    PortalConfig {
        domain: if domain.is_empty() {
            def.domain
        } else {
            domain
        },
        port: if cfg.portal_port == 0 {
            8080
        } else {
            cfg.portal_port
        },
        storage_dir: if cfg.portal_dir.trim().is_empty() {
            def.storage_dir
        } else {
            PathBuf::from(cfg.portal_dir.trim())
        },
        classes: parse_classes_csv(&cfg.portal_classes),
        lab_title: if cfg.lab_name.trim().is_empty() {
            def.lab_title
        } else {
            cfg.lab_name.clone()
        },
        accepting_uploads: cfg.portal_accepting,
        assignment_title: if cfg.portal_assignment.trim().is_empty() {
            def.assignment_title
        } else {
            cfg.portal_assignment.clone()
        },
        max_file_mb: if cfg.portal_max_mb == 0 {
            50
        } else {
            cfg.portal_max_mb.clamp(1, 200)
        },
        allowed_exts: cfg.portal_allowed_exts.trim().to_string(),
        show_submitters_list: cfg.portal_show_list,
        allow_resubmit: cfg.portal_allow_resubmit,
    }
}

fn portal_ext_preset_value(id: i32) -> &'static str {
    match id {
        ID_PM_EXT_DOC => "pdf,docx,doc,pptx,ppt,xlsx,xls,txt",
        ID_PM_EXT_ZIP => "zip,rar,7z",
        ID_PM_EXT_IMG => "jpg,jpeg,png,webp,pdf",
        _ => "",
    }
}

fn portal_active_urls() -> (String, String, u16, usize) {
    STATE.with(|st| {
        if let Some(ref ph) = st.borrow().portal_hub {
            if let Ok(g) = ph.lock() {
                return (
                    g.config.domain.clone(),
                    g.local_ip.clone(),
                    if g.active_port == 0 {
                        g.config.port
                    } else {
                        g.active_port
                    },
                    g.submissions.len(),
                );
            }
        }
        ("inkslab.com".into(), "127.0.0.1".into(), 8080, 0)
    })
}

fn apply_portal_settings_from_modal(dlg: H) -> Result<String, String> {
    let title_in = get_text(dlg, ID_PM_ED_TITLE).trim().to_string();
    let dom_in = sanitize_domain(&get_text(dlg, ID_PM_ED_DOMAIN));
    let port_in = get_text(dlg, ID_PM_ED_PORT)
        .trim()
        .parse::<u16>()
        .unwrap_or(8080);
    let classes_in = get_text(dlg, ID_PM_ED_CLASSES).trim().to_string();
    let dir_in = get_text(dlg, ID_PM_ED_DIR).trim().to_string();
    let exts_in = get_text(dlg, ID_PM_ED_EXTS).trim().to_string();

    let final_domain = if dom_in.is_empty() {
        "inkslab.com".to_string()
    } else {
        dom_in
    };
    let final_port = if port_in == 0 { 8080 } else { port_in };
    let final_classes = if classes_in.is_empty() {
        "Umum".to_string()
    } else {
        classes_in
    };
    let final_title = if title_in.is_empty() {
        "Tugas Praktikum".to_string()
    } else {
        title_in
    };
    let final_dir = if dir_in.is_empty() {
        PortalConfig::default()
            .storage_dir
            .to_string_lossy()
            .to_string()
    } else {
        dir_in
    };

    let (new_p_cfg, portal_hub_opt, lan_hub_opt) = STATE.with(|st| {
        let mut s = st.borrow_mut();
        s.admin_cfg.portal_assignment = final_title.clone();
        s.admin_cfg.portal_domain = final_domain.clone();
        s.admin_cfg.portal_port = final_port;
        s.admin_cfg.portal_classes = final_classes.clone();
        s.admin_cfg.portal_dir = final_dir.clone();
        s.admin_cfg.portal_allowed_exts = exts_in.clone();
        s.admin_cfg.portal_accepting = s.portal_modal.accepting;
        s.admin_cfg.portal_show_list = s.portal_modal.show_list;
        s.admin_cfg.portal_allow_resubmit = s.portal_modal.allow_resubmit;
        s.admin_cfg.portal_max_mb = s.portal_modal.max_mb;
        let _ = s.admin_cfg.save();
        (
            portal_config_from_admin(&s.admin_cfg),
            s.portal_hub.clone(),
            s.lan_hub.clone(),
        )
    });

    let Some(ph) = portal_hub_opt else {
        return Err("Layanan Portal Tugas belum siap.".into());
    };
    let active_port = start_or_update_portal(Arc::clone(&ph), new_p_cfg)?;
    let local_ip = ph
        .lock()
        .map(|g| g.local_ip.clone())
        .unwrap_or_else(|_| "127.0.0.1".into());

    // Sinkronkan port aktual ke admin_cfg & field jika fallback
    if active_port != final_port {
        STATE.with(|st| {
            let mut s = st.borrow_mut();
            s.admin_cfg.portal_port = active_port;
            let _ = s.admin_cfg.save();
        });
        set_text(dlg, ID_PM_ED_PORT, &active_port.to_string());
    }

    // Kirim pemetaan domain lokal (HOSTS) ke seluruh PC siswa online
    if let Some(lh) = lan_hub_opt {
        let online_pcs: Vec<String> = STATE.with(|st| {
            st.borrow()
                .rows
                .iter()
                .filter(|r| r.is_online)
                .map(|r| r.pc.clone())
                .collect()
        });
        let hosts_payload = format!("{final_domain},{local_ip}");
        for pc in &online_pcs {
            LanHub::enqueue_command(&lh, pc, "HOSTS", &hosts_payload);
        }
    }

    // Sinkronkan aturan Windows Firewall secara diam-diam jika dijalankan sebagai Admin
    std::thread::spawn(move || {
        let _ = ensure_firewall_rules_silent(active_port);
    });

    Ok(format!(
        "Pengaturan diterapkan! Portal aktif di http://{local_ip}:{active_port}"
    ))
}

unsafe fn draw_portal_modal_button(dis: &DrawItemStruct, hovered: i32) {
    let hdc = dis.hdc;
    let rc = dis.rc_item;
    let id = dis.ctl_id as i32;
    let w = rc.right - rc.left;
    let h = rc.bottom - rc.top;
    if w <= 0 || h <= 0 {
        return;
    }

    let mem_dc = CreateCompatibleDC(hdc);
    let mem_bmp = CreateCompatibleBitmap(hdc, w, h);
    let old_bmp = SelectObject(mem_dc, mem_bmp);

    let (accepting, show_list, allow_resubmit, max_mb, dlg, f_med, f_micro) = STATE.with(|st| {
        let s = st.borrow();
        (
            s.portal_modal.accepting,
            s.portal_modal.show_list,
            s.portal_modal.allow_resubmit,
            s.portal_modal.max_mb,
            s.portal_modal.hwnd,
            s.font_medium,
            s.font_micro,
        )
    });

    let is_hovered = hovered == id;
    let is_pressed = (dis.item_state & ODS_SELECTED) != 0;

    // Latar belakang induk sesuai area tombol
    let parent_bg = match id {
        ID_PM_BTN_BROWSER | ID_PM_BTN_COPY | ID_PM_BTN_PUSH_ALL | ID_PM_BTN_FIREWALL
        | ID_PM_BTN_RESET => COL_SOFT_TINT,
        ID_PM_TOG_ACCEPT | ID_PM_TOG_LIST | ID_PM_TOG_RESUBMIT => COL_PAGE_BG,
        _ => COL_WHITE,
    };
    let p_br = CreateSolidBrush(parent_bg);
    FillRect(
        mem_dc,
        &Rect {
            left: 0,
            top: 0,
            right: w,
            bottom: h,
        },
        p_br,
    );
    DeleteObject(p_br);

    // 1. Custom Toggle Switch Modern (kapsul ON/OFF dengan knob bundar putih)
    if matches!(id, ID_PM_TOG_ACCEPT | ID_PM_TOG_LIST | ID_PM_TOG_RESUBMIT) {
        let is_on = match id {
            ID_PM_TOG_ACCEPT => accepting,
            ID_PM_TOG_LIST => show_list,
            _ => allow_resubmit,
        };
        let track_col = if is_on {
            if id == ID_PM_TOG_ACCEPT {
                COL_ONLINE_FG
            } else {
                COL_PRIMARY
            }
        } else if is_hovered {
            COL_MUTED
        } else {
            COL_CARD_BORDER
        };

        let track_rc = Rect {
            left: 1,
            top: 1,
            right: w - 1,
            bottom: h - 1,
        };
        draw_rounded_box(mem_dc, track_rc, scale(6), track_col, None);

        let pad = scale(3);
        let knob_sz = (h - pad * 2 - 2).max(scale(14));
        let knob_x = if is_on {
            w - pad - 1 - knob_sz
        } else {
            pad + 1
        };
        let knob_y = (h - knob_sz) / 2;
        let knob_br = CreateSolidBrush(COL_WHITE);
        let no_pen = GetStockObject(8);
        let old_b = SelectObject(mem_dc, knob_br);
        let old_p = SelectObject(mem_dc, no_pen);
        Ellipse(mem_dc, knob_x, knob_y, knob_x + knob_sz, knob_y + knob_sz);
        SelectObject(mem_dc, old_b);
        SelectObject(mem_dc, old_p);
        DeleteObject(knob_br);

        SetBkMode(mem_dc, 1);
        SelectObject(mem_dc, f_micro);
        SetTextColor(mem_dc, if is_on { COL_WHITE } else { COL_SLATE });
        let mut tr = if is_on {
            Rect {
                left: scale(6),
                top: 0,
                right: knob_x - scale(2),
                bottom: h,
            }
        } else {
            Rect {
                left: knob_x + knob_sz + scale(2),
                top: 0,
                right: w - scale(6),
                bottom: h,
            }
        };
        let lbl = if is_on { "ON" } else { "OFF" };
        DrawTextW(
            mem_dc,
            wide(lbl).as_ptr(),
            -1,
            &mut tr,
            DT_CENTER | DT_VCENTER | DT_SINGLELINE,
        );

        BitBlt(hdc, rc.left, rc.top, w, h, mem_dc, 0, 0, SRCCOPY);
        SelectObject(mem_dc, old_bmp);
        DeleteObject(mem_bmp);
        DeleteDC(mem_dc);
        return;
    }

    // 2. Pill Button lainnya (Size selector, Preset selector, Quick Actions, Footer)
    let exts_now = if dlg != 0 {
        get_text(dlg, ID_PM_ED_EXTS).trim().to_ascii_lowercase()
    } else {
        String::new()
    };

    let is_selected_chip = match id {
        ID_PM_SZ_10 => max_mb == 10,
        ID_PM_SZ_25 => max_mb == 25,
        ID_PM_SZ_50 => max_mb == 50,
        ID_PM_SZ_100 => max_mb == 100,
        ID_PM_EXT_ALL => exts_now.is_empty(),
        ID_PM_EXT_DOC => exts_now == portal_ext_preset_value(ID_PM_EXT_DOC),
        ID_PM_EXT_ZIP => exts_now == portal_ext_preset_value(ID_PM_EXT_ZIP),
        ID_PM_EXT_IMG => exts_now == portal_ext_preset_value(ID_PM_EXT_IMG),
        _ => false,
    };

    let (fill_col, border_col, text_col, use_micro) = match id {
        ID_PM_BTN_SAVE => {
            if is_pressed || is_hovered {
                (COL_PRIMARY_HOVER, None, COL_WHITE, false)
            } else {
                (COL_PRIMARY, None, COL_WHITE, false)
            }
        }
        ID_PM_BTN_FOLDER => {
            if is_pressed || is_hovered {
                (COL_SECONDARY_DARK, None, COL_WHITE, false)
            } else {
                (COL_SECONDARY, None, COL_WHITE, false)
            }
        }
        ID_PM_BTN_CLOSE => {
            if is_pressed || is_hovered {
                (COL_SOFT_TINT, Some(COL_PRIMARY), COL_PRIMARY, false)
            } else {
                (COL_WHITE, Some(COL_LIGHT_BLUE), COL_CHARCOAL, false)
            }
        }
        ID_PM_BTN_RESET => {
            if is_pressed || is_hovered {
                (COL_CRIT_BG, Some(COL_CRIT_FG), COL_CRIT_FG, true)
            } else {
                (COL_WHITE, Some(COL_WARN_FG), COL_WARN_FG, true)
            }
        }
        ID_PM_BTN_BROWSER | ID_PM_BTN_COPY | ID_PM_BTN_PUSH_ALL | ID_PM_BTN_FIREWALL
        | ID_PM_BTN_BROWSE => {
            if is_pressed || is_hovered {
                (COL_LIGHT_BLUE, Some(COL_PRIMARY), COL_SECONDARY, true)
            } else {
                (COL_WHITE, Some(COL_LIGHT_BLUE), COL_SECONDARY, true)
            }
        }
        ID_PM_SZ_10 | ID_PM_SZ_25 | ID_PM_SZ_50 | ID_PM_SZ_100 | ID_PM_EXT_ALL | ID_PM_EXT_DOC
        | ID_PM_EXT_ZIP | ID_PM_EXT_IMG => {
            if is_selected_chip {
                (COL_PRIMARY, None, COL_WHITE, true)
            } else if is_hovered {
                (COL_LIGHT_BLUE, Some(COL_PRIMARY), COL_SECONDARY, true)
            } else {
                (COL_SOFT_TINT, Some(COL_CARD_BORDER), COL_SLATE, true)
            }
        }
        _ => (COL_WHITE, Some(COL_CARD_BORDER), COL_CHARCOAL, true),
    };

    draw_rounded_box(
        mem_dc,
        Rect {
            left: 1,
            top: 1,
            right: w - 1,
            bottom: h - 1,
        },
        (h - 2).max(scale(10)),
        fill_col,
        border_col,
    );

    let mut buf = [0u16; 128];
    GetWindowTextW(dis.hwnd_item, buf.as_mut_ptr(), buf.len() as i32);
    let label = text(&buf);
    SetBkMode(mem_dc, 1);
    SetTextColor(mem_dc, text_col);
    SelectObject(mem_dc, if use_micro { f_micro } else { f_med });
    let mut tr = Rect {
        left: scale(6),
        top: 0,
        right: w - scale(6),
        bottom: h,
    };
    DrawTextW(
        mem_dc,
        wide(&label).as_ptr(),
        -1,
        &mut tr,
        DT_CENTER | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS,
    );

    BitBlt(hdc, rc.left, rc.top, w, h, mem_dc, 0, 0, SRCCOPY);
    SelectObject(mem_dc, old_bmp);
    DeleteObject(mem_bmp);
    DeleteDC(mem_dc);
}

fn paint_portal_modal(w: H) {
    unsafe {
        let mut ps = PaintStruct {
            hdc: 0,
            erase: 0,
            rc_paint: Rect::default(),
            restore: 0,
            inc_update: 0,
            rgb_reserved: [0; 32],
        };
        let hdc = BeginPaint(w, &mut ps);
        if hdc == 0 {
            return;
        }
        let mut rc = Rect::default();
        GetClientRect(w, &mut rc);
        let cw = rc.right - rc.left;
        let ch = rc.bottom - rc.top;

        let mem_dc = CreateCompatibleDC(hdc);
        let mem_bmp = CreateCompatibleBitmap(hdc, cw, ch);
        let old_bmp = SelectObject(mem_dc, mem_bmp);

        let (accepting, feedback, feedback_ok, f_h1, f_reg, f_med, f_micro) = STATE.with(|st| {
            let s = st.borrow();
            (
                s.portal_modal.accepting,
                s.portal_modal.feedback_note.clone(),
                s.portal_modal.feedback_is_ok,
                s.font_h1,
                s.font_regular,
                s.font_medium,
                s.font_micro,
            )
        });
        let (domain, local_ip, active_port, total_subs) = portal_active_urls();

        // Latar kartu putih bulat
        draw_rounded_box(mem_dc, rc, scale(10), COL_WHITE, None);
        SetBkMode(mem_dc, 1);

        let pad = scale(26);
        let inner_w = cw - pad * 2;

        // 1. Header
        draw_brand_emblem(mem_dc, pad, scale(18), scale(42), true);
        SelectObject(mem_dc, f_h1);
        SetTextColor(mem_dc, COL_CHARCOAL);
        let mut rt = Rect {
            left: pad + scale(54),
            top: scale(15),
            right: cw - pad - scale(145),
            bottom: scale(41),
        };
        DrawTextW(
            mem_dc,
            wide("Pengaturan Portal Tugas Lokal").as_ptr(),
            -1,
            &mut rt,
            DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS,
        );

        SelectObject(mem_dc, f_reg);
        SetTextColor(mem_dc, COL_SLATE);
        let mut rs = Rect {
            left: pad + scale(54),
            top: scale(41),
            right: cw - pad - scale(145),
            bottom: scale(60),
        };
        DrawTextW(
            mem_dc,
            wide("Atur domain, sesi tugas, batas file & privasi pengumpulan dalam 1 klik").as_ptr(),
            -1,
            &mut rs,
            DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS,
        );

        // Live Status Pill di kanan atas
        let st_w = scale(136);
        let st_rc = Rect {
            left: cw - pad - st_w,
            top: scale(24),
            right: cw - pad,
            bottom: scale(52),
        };
        let (st_bg, st_fg, st_txt) = if accepting {
            (COL_ONLINE_BG, COL_ONLINE_FG, "● Portal Dibuka")
        } else {
            (COL_CRIT_BG, COL_CRIT_FG, "■ Portal Ditutup")
        };
        draw_rounded_box(mem_dc, st_rc, scale(8), st_bg, None);
        SelectObject(mem_dc, f_micro);
        SetTextColor(mem_dc, st_fg);
        let mut st_tr = st_rc;
        DrawTextW(
            mem_dc,
            wide(st_txt).as_ptr(),
            -1,
            &mut st_tr,
            DT_CENTER | DT_VCENTER | DT_SINGLELINE,
        );

        // 2. Banner Alamat Live + Strip 4 Aksi Cepat
        let banner_rc = Rect {
            left: pad,
            top: scale(72),
            right: cw - pad,
            bottom: scale(146),
        };
        draw_rounded_box(mem_dc, banner_rc, scale(8), COL_SOFT_TINT, None);
        let info_line = format!(
            "Domain: http://{domain}:{active_port}   •   IP: http://{local_ip}:{active_port}   •   {total_subs} Tugas Masuk"
        );
        SelectObject(mem_dc, f_micro);
        SetTextColor(mem_dc, COL_SECONDARY);
        let mut ri = Rect {
            left: banner_rc.left + scale(12),
            top: banner_rc.top + scale(8),
            right: banner_rc.right - scale(12),
            bottom: banner_rc.top + scale(28),
        };
        DrawTextW(
            mem_dc,
            wide(&info_line).as_ptr(),
            -1,
            &mut ri,
            DT_CENTER | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS,
        );

        let draw_label = |x: i32, y: i32, width: i32, text_s: &str| {
            SelectObject(mem_dc, f_micro);
            SetTextColor(mem_dc, COL_SLATE);
            let mut rl = Rect {
                left: x + scale(4),
                top: y,
                right: x + width,
                bottom: y + scale(17),
            };
            DrawTextW(
                mem_dc,
                wide(text_s).as_ptr(),
                -1,
                &mut rl,
                DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS,
            );
        };
        let draw_input_pill = |x: i32, y: i32, width: i32| {
            draw_rounded_box(
                mem_dc,
                Rect {
                    left: x,
                    top: y,
                    right: x + width,
                    bottom: y + scale(34),
                },
                scale(34),
                COL_SOFT_TINT,
                Some(COL_CARD_BORDER),
            );
        };

        // 3. Baris Form 1: Judul Sesi (50%) | Domain Lokal (32%) | Port (18%)
        let gap = scale(10);
        let w_title = (inner_w - gap * 2) * 50 / 100;
        let w_dom = (inner_w - gap * 2) * 32 / 100;
        let w_port = inner_w - gap * 2 - w_title - w_dom;
        let x_dom = pad + w_title + gap;
        let x_port = x_dom + w_dom + gap;

        let y_r1 = scale(158);
        draw_label(pad, y_r1, w_title, "Judul / Sesi Tugas Aktif");
        draw_input_pill(pad, y_r1 + scale(19), w_title);
        draw_label(x_dom, y_r1, w_dom, "Domain Lokal (tanpa http)");
        draw_input_pill(x_dom, y_r1 + scale(19), w_dom);
        draw_label(x_port, y_r1, w_port, "Port HTTP");
        draw_input_pill(x_port, y_r1 + scale(19), w_port);

        // 4. Baris Form 2: Daftar Kelas (lebar penuh)
        let y_r2 = scale(222);
        draw_label(
            pad,
            y_r2,
            inner_w,
            "Daftar Kelas (pisahkan dengan koma — otomatis membuat folder terpisah)",
        );
        draw_input_pill(pad, y_r2 + scale(19), inner_w);

        // 5. Baris Form 3: Folder Penyimpanan + tombol Pilih...
        let y_r3 = scale(286);
        let browse_w = scale(92);
        let dir_w = inner_w - browse_w - scale(8);
        draw_label(
            pad,
            y_r3,
            inner_w,
            "Folder Penyimpanan Hasil Tugas di PC Admin",
        );
        draw_input_pill(pad, y_r3 + scale(19), dir_w);

        // 6. Baris Form 4: Batas Ukuran (kiri 44%) + Preset Tipe File (kanan 56%)
        let y_r4 = scale(352);
        let sz_area_w = (inner_w - gap) * 44 / 100;
        let ext_area_x = pad + sz_area_w + gap;
        let ext_area_w = inner_w - sz_area_w - gap;
        draw_label(pad, y_r4, sz_area_w, "Batas Ukuran File Maksimal");
        draw_label(
            ext_area_x,
            y_r4,
            ext_area_w,
            "Preset Tipe File Diizinkan (klik 1x)",
        );

        // 7. Baris Ekstensi Kustom (y = 414)
        let y_r5 = scale(414);
        let ext_lbl_w = scale(168);
        SelectObject(mem_dc, f_micro);
        SetTextColor(mem_dc, COL_SLATE);
        let mut r_el = Rect {
            left: pad + scale(4),
            top: y_r5,
            right: pad + ext_lbl_w,
            bottom: y_r5 + scale(34),
        };
        DrawTextW(
            mem_dc,
            wide("Ekstensi Kustom (opsional):").as_ptr(),
            -1,
            &mut r_el,
            DT_LEFT | DT_VCENTER | DT_SINGLELINE,
        );
        draw_input_pill(
            pad + ext_lbl_w + scale(6),
            y_r5,
            inner_w - ext_lbl_w - scale(6),
        );

        // 8. Panel 3 Toggle Privasi & Akses (y = 460..536)
        let tog_y = scale(460);
        let tog_h = scale(74);
        let card_gap = scale(10);
        let card_w = (inner_w - card_gap * 2) / 3;
        let toggle_cards = [
            ("Terima Tugas", "Buka/tutup unggahan"),
            ("Daftar Pengumpul", "Tampil di web siswa"),
            ("Kirim Ulang", "Izinkan revisi tugas"),
        ];
        for (idx, (t_head, t_sub)) in toggle_cards.iter().enumerate() {
            let cx = pad + idx as i32 * (card_w + card_gap);
            let cw_i = if idx == 2 { cw - pad - cx } else { card_w };
            draw_rounded_box(
                mem_dc,
                Rect {
                    left: cx,
                    top: tog_y,
                    right: cx + cw_i,
                    bottom: tog_y + tog_h,
                },
                scale(14),
                COL_PAGE_BG,
                Some(COL_CARD_BORDER),
            );
            SelectObject(mem_dc, f_med);
            SetTextColor(mem_dc, COL_CHARCOAL);
            let mut rh = Rect {
                left: cx + scale(12),
                top: tog_y + scale(13),
                right: cx + cw_i - scale(66),
                bottom: tog_y + scale(35),
            };
            DrawTextW(
                mem_dc,
                wide(t_head).as_ptr(),
                -1,
                &mut rh,
                DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS,
            );

            SelectObject(mem_dc, f_micro);
            SetTextColor(mem_dc, COL_SLATE);
            let mut rsub = Rect {
                left: cx + scale(12),
                top: tog_y + scale(37),
                right: cx + cw_i - scale(66),
                bottom: tog_y + scale(57),
            };
            DrawTextW(
                mem_dc,
                wide(t_sub).as_ptr(),
                -1,
                &mut rsub,
                DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS,
            );
        }

        // 9. Pesan Feedback (bila ada) di atas tombol footer
        if !feedback.is_empty() {
            SelectObject(mem_dc, f_micro);
            SetTextColor(
                mem_dc,
                if feedback_ok {
                    COL_ONLINE_FG
                } else {
                    COL_CRIT_FG
                },
            );
            let mut rf = Rect {
                left: pad + scale(4),
                top: scale(542),
                right: cw - pad,
                bottom: scale(560),
            };
            DrawTextW(
                mem_dc,
                wide(&feedback).as_ptr(),
                -1,
                &mut rf,
                DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS,
            );
        }

        BitBlt(hdc, 0, 0, cw, ch, mem_dc, 0, 0, SRCCOPY);
        SelectObject(mem_dc, old_bmp);
        DeleteObject(mem_bmp);
        DeleteDC(mem_dc);
        EndPaint(w, &ps);
    }
}

fn portal_modal_set_feedback(w: H, msg: &str, ok: bool) {
    STATE.with(|st| {
        let mut s = st.borrow_mut();
        s.portal_modal.feedback_note = msg.to_string();
        s.portal_modal.feedback_is_ok = ok;
    });
    unsafe {
        let tbl = GetDlgItem(w, ID_TABLE_CANVAS);
        if tbl != 0 {
            InvalidateRect(tbl, 0, 1);
        }
        InvalidateRect(w, 0, 0);
    }
}

unsafe extern "system" fn portal_modal_proc(w: H, m: u32, a: usize, b: H) -> H {
    match m {
        WM_ERASEBKGND => return 1,
        WM_PAINT => {
            paint_portal_modal(w);
            return 0;
        }
        WM_DRAWITEM => {
            if b != 0 {
                let dis = &*(b as *const DrawItemStruct);
                if dis.ctl_type == 4 {
                    let hov = STATE.with(|st| st.borrow().portal_modal.hovered_btn);
                    draw_portal_modal_button(dis, hov);
                    return 1;
                }
            }
        }
        WM_SETCURSOR => {
            let child = a as H;
            let cid = if child != 0 && child != w {
                GetDlgCtrlID(child)
            } else {
                0
            };
            let is_btn = matches!(
                cid,
                ID_PM_BTN_BROWSER
                    | ID_PM_BTN_COPY
                    | ID_PM_BTN_PUSH_ALL
                    | ID_PM_BTN_FIREWALL
                    | ID_PM_BTN_RESET
                    | ID_PM_BTN_BROWSE
                    | ID_PM_SZ_10
                    | ID_PM_SZ_25
                    | ID_PM_SZ_50
                    | ID_PM_SZ_100
                    | ID_PM_EXT_ALL
                    | ID_PM_EXT_DOC
                    | ID_PM_EXT_ZIP
                    | ID_PM_EXT_IMG
                    | ID_PM_TOG_ACCEPT
                    | ID_PM_TOG_LIST
                    | ID_PM_TOG_RESUBMIT
                    | ID_PM_BTN_FOLDER
                    | ID_PM_BTN_CLOSE
                    | ID_PM_BTN_SAVE
            );
            let next = if is_btn { cid } else { 0 };
            let prev = STATE.with(|st| st.borrow().portal_modal.hovered_btn);
            if prev != next {
                STATE.with(|st| st.borrow_mut().portal_modal.hovered_btn = next);
                if prev != 0 {
                    InvalidateRect(GetDlgItem(w, prev), 0, 0);
                }
                if next != 0 {
                    InvalidateRect(GetDlgItem(w, next), 0, 0);
                }
            }
            if next != 0 {
                SetCursor(STATE.with(|st| st.borrow().cursor_hand));
                return 1;
            }
            return DefWindowProcW(w, m, a, b);
        }
        WM_CTLCOLOREDIT => {
            let hdc = a as H;
            SetBkMode(hdc, 2);
            SetBkColor(hdc, COL_SOFT_TINT);
            SetTextColor(hdc, COL_CHARCOAL);
            return STATE.with(|st| st.borrow().soft_tint_brush);
        }
        WM_COMMAND => {
            let id = (a & 0xFFFF) as i32;
            let code = (a >> 16) & 0xFFFF;

            // Update sorotan preset ekstensi bila pengguna mengetik manual di ID_PM_ED_EXTS
            if id == ID_PM_ED_EXTS && code == EN_CHANGE {
                for pid in [ID_PM_EXT_ALL, ID_PM_EXT_DOC, ID_PM_EXT_ZIP, ID_PM_EXT_IMG] {
                    InvalidateRect(GetDlgItem(w, pid), 0, 0);
                }
                return 0;
            }

            match id {
                ID_PM_BTN_CLOSE | 2 => {
                    STATE.with(|st| st.borrow_mut().portal_modal.done = true);
                    PostMessageW(w, 0, 0, 0);
                    return 0;
                }
                ID_PM_BTN_SAVE | 1 => {
                    match apply_portal_settings_from_modal(w) {
                        Ok(msg) => {
                            STATE.with(|st| st.borrow_mut().portal_modal.saved = true);
                            portal_modal_set_feedback(w, &format!("✓ {msg}"), true);
                        }
                        Err(err) => {
                            portal_modal_set_feedback(w, &format!("✕ {err}"), false);
                        }
                    }
                    return 0;
                }
                ID_PM_SZ_10 | ID_PM_SZ_25 | ID_PM_SZ_50 | ID_PM_SZ_100 => {
                    let mb = match id {
                        ID_PM_SZ_10 => 10,
                        ID_PM_SZ_25 => 25,
                        ID_PM_SZ_50 => 50,
                        _ => 100,
                    };
                    STATE.with(|st| st.borrow_mut().portal_modal.max_mb = mb);
                    for sid in [ID_PM_SZ_10, ID_PM_SZ_25, ID_PM_SZ_50, ID_PM_SZ_100] {
                        InvalidateRect(GetDlgItem(w, sid), 0, 0);
                    }
                    return 0;
                }
                ID_PM_EXT_ALL | ID_PM_EXT_DOC | ID_PM_EXT_ZIP | ID_PM_EXT_IMG => {
                    set_text(w, ID_PM_ED_EXTS, portal_ext_preset_value(id));
                    for pid in [ID_PM_EXT_ALL, ID_PM_EXT_DOC, ID_PM_EXT_ZIP, ID_PM_EXT_IMG] {
                        InvalidateRect(GetDlgItem(w, pid), 0, 0);
                    }
                    return 0;
                }
                ID_PM_TOG_ACCEPT => {
                    STATE.with(|st| {
                        let mut s = st.borrow_mut();
                        s.portal_modal.accepting = !s.portal_modal.accepting;
                    });
                    InvalidateRect(GetDlgItem(w, ID_PM_TOG_ACCEPT), 0, 0);
                    InvalidateRect(w, 0, 0);
                    return 0;
                }
                ID_PM_TOG_LIST => {
                    STATE.with(|st| {
                        let mut s = st.borrow_mut();
                        s.portal_modal.show_list = !s.portal_modal.show_list;
                    });
                    InvalidateRect(GetDlgItem(w, ID_PM_TOG_LIST), 0, 0);
                    return 0;
                }
                ID_PM_TOG_RESUBMIT => {
                    STATE.with(|st| {
                        let mut s = st.borrow_mut();
                        s.portal_modal.allow_resubmit = !s.portal_modal.allow_resubmit;
                    });
                    InvalidateRect(GetDlgItem(w, ID_PM_TOG_RESUBMIT), 0, 0);
                    return 0;
                }
                ID_PM_BTN_BROWSE => {
                    let mut display_buf = [0u16; 260];
                    let title = wide("Pilih Folder Penyimpanan Hasil Tugas Siswa");
                    let mut bi = BrowseInfoW {
                        hwnd_owner: w,
                        pidl_root: 0,
                        display_name: display_buf.as_mut_ptr(),
                        title: title.as_ptr(),
                        flags: 0x0000_0051,
                        fn_cb: 0,
                        lparam: 0,
                        image: 0,
                    };
                    let pidl = SHBrowseForFolderW(&mut bi);
                    if pidl != 0 {
                        let mut path_buf = [0u16; 520];
                        if SHGetPathFromIDListW(pidl, path_buf.as_mut_ptr()) != 0 {
                            let chosen = text(&path_buf);
                            if !chosen.is_empty() {
                                set_text(w, ID_PM_ED_DIR, &chosen);
                                portal_modal_set_feedback(
                                    w,
                                    "Folder penyimpanan dipilih. Klik 'Simpan & Terapkan' untuk mengaktifkan.",
                                    true,
                                );
                            }
                        }
                        CoTaskMemFree(pidl);
                    }
                    return 0;
                }
                ID_PM_BTN_BROWSER => {
                    let (_, local_ip, active_port, _) = portal_active_urls();
                    let url = format!("http://{local_ip}:{active_port}");
                    ShellExecuteW(w, wide("open").as_ptr(), wide(&url).as_ptr(), 0, 0, 1);
                    portal_modal_set_feedback(w, &format!("✓ Membuka {url} di browser..."), true);
                    return 0;
                }
                ID_PM_BTN_COPY => {
                    let (domain, local_ip, active_port, _) = portal_active_urls();
                    let link = format!(
                        "http://{domain}:{active_port} (IP: http://{local_ip}:{active_port})"
                    );
                    if copy_to_clipboard(w, &link) {
                        portal_modal_set_feedback(
                            w,
                            &format!("✓ Link disalin: http://{local_ip}:{active_port}"),
                            true,
                        );
                    }
                    return 0;
                }
                ID_PM_BTN_PUSH_ALL => {
                    let _ = apply_portal_settings_from_modal(w);
                    let (domain, local_ip, active_port, _) = portal_active_urls();
                    let url = format!("http://{local_ip}:{active_port}");
                    let (lh_opt, online_pcs) = STATE.with(|st| {
                        let s = st.borrow();
                        let pcs: Vec<String> = s
                            .rows
                            .iter()
                            .filter(|r| r.is_online)
                            .map(|r| r.pc.clone())
                            .collect();
                        (s.lan_hub.clone(), pcs)
                    });
                    if let Some(lh) = lh_opt {
                        if online_pcs.is_empty() {
                            portal_modal_set_feedback(
                                w,
                                "Belum ada PC siswa yang terdeteksi Online di jaringan LAN.",
                                false,
                            );
                        } else {
                            let hosts_payload = format!("{domain},{local_ip}");
                            for pc in &online_pcs {
                                LanHub::enqueue_command(&lh, pc, "HOSTS", &hosts_payload);
                                LanHub::enqueue_command(&lh, pc, "URL", &url);
                            }
                            portal_modal_set_feedback(
                                w,
                                &format!(
                                    "✓ Perintah buka portal dikirim ke {} PC siswa Online!",
                                    online_pcs.len()
                                ),
                                true,
                            );
                        }
                    }
                    return 0;
                }
                ID_PM_BTN_FIREWALL => {
                    let (_, _, active_port, _) = portal_active_urls();
                    let batch = format!("/C {}", firewall_netsh_batch_cmd(active_port));
                    let res = ShellExecuteW(
                        w,
                        wide("runas").as_ptr(),
                        wide("cmd.exe").as_ptr(),
                        wide(&batch).as_ptr() as usize,
                        0,
                        0,
                    );
                    if res > 32 {
                        portal_modal_set_feedback(
                            w,
                            &format!(
                                "✓ Aturan Firewall dibuka (UDP 47821, TCP 47822 & TCP {active_port}) untuk semua jaringan!"
                            ),
                            true,
                        );
                    } else {
                        portal_modal_set_feedback(
                            w,
                            "✕ Izin Administrator dibatalkan. Klik 'Buka Firewall' lalu pilih Yes pada UAC.",
                            false,
                        );
                    }
                    return 0;
                }
                ID_PM_BTN_RESET => {
                    let ans = dialog(
                        w,
                        "Reset daftar nama pengumpul untuk memulai sesi tugas baru?\n\nFile tugas lama di folder kelas TIDAK akan dihapus.",
                        0x24,
                    );
                    if ans == 6 {
                        let ph_opt = STATE.with(|st| st.borrow().portal_hub.clone());
                        if let Some(ph) = ph_opt {
                            reset_submissions_index(&ph);
                            portal_modal_set_feedback(
                                w,
                                "✓ Daftar pengumpul dikosongkan untuk sesi baru (file lama tetap aman).",
                                true,
                            );
                        }
                    }
                    return 0;
                }
                ID_PM_BTN_FOLDER => {
                    let dir_in = get_text(w, ID_PM_ED_DIR).trim().to_string();
                    let folder_path = if dir_in.is_empty() {
                        PortalConfig::default()
                            .storage_dir
                            .to_string_lossy()
                            .to_string()
                    } else {
                        dir_in
                    };
                    let _ = fs::create_dir_all(&folder_path);
                    ShellExecuteW(
                        w,
                        wide("open").as_ptr(),
                        wide(&folder_path).as_ptr(),
                        0,
                        0,
                        1,
                    );
                    return 0;
                }
                _ => {}
            }
        }
        WM_DESTROY => {
            STATE.with(|st| {
                let mut s = st.borrow_mut();
                s.portal_modal.done = true;
                s.portal_modal.hwnd = 0;
            });
            return 0;
        }
        _ => return DefWindowProcW(w, m, a, b),
    }
    0
}

fn open_portal_manager_modal(owner: H) {
    let (inst, f_reg, f_med, f_micro, cfg) = STATE.with(|st| {
        let mut s = st.borrow_mut();
        let c = s.admin_cfg.clone();
        s.portal_modal.owner = owner;
        s.portal_modal.done = false;
        s.portal_modal.saved = false;
        s.portal_modal.hovered_btn = 0;
        s.portal_modal.accepting = c.portal_accepting;
        s.portal_modal.show_list = c.portal_show_list;
        s.portal_modal.allow_resubmit = c.portal_allow_resubmit;
        s.portal_modal.max_mb = if c.portal_max_mb == 0 {
            50
        } else {
            c.portal_max_mb
        };
        if !is_firewall_configured() {
            s.portal_modal.feedback_note =
                "⚠ Firewall Windows belum dibuka — klik 'Buka Firewall' di atas agar PC siswa bisa terhubung!".into();
            s.portal_modal.feedback_is_ok = false;
        } else {
            s.portal_modal.feedback_note.clear();
            s.portal_modal.feedback_is_ok = true;
        }
        (s.instance, s.font_regular, s.font_medium, s.font_micro, c)
    });

    let cur_title = if cfg.portal_assignment.trim().is_empty() {
        "Tugas Praktikum".to_string()
    } else {
        cfg.portal_assignment.clone()
    };
    let cur_domain = if cfg.portal_domain.trim().is_empty() {
        "inkslab.com".to_string()
    } else {
        cfg.portal_domain.clone()
    };
    let cur_port = if cfg.portal_port == 0 {
        "8080".to_string()
    } else {
        cfg.portal_port.to_string()
    };
    let cur_classes = if cfg.portal_classes.trim().is_empty() {
        "X-RPL-1, X-RPL-2, XI-TKJ-1, XII-MM-1".to_string()
    } else {
        cfg.portal_classes.clone()
    };
    let cur_dir = if cfg.portal_dir.trim().is_empty() {
        PortalConfig::default()
            .storage_dir
            .to_string_lossy()
            .to_string()
    } else {
        cfg.portal_dir.clone()
    };
    let cur_exts = cfg.portal_allowed_exts.trim().to_string();

    let mw = scale(700);
    let mh = scale(622);

    unsafe {
        if owner != 0 {
            EnableWindow(owner, 0);
        }
        let sw = GetSystemMetrics(0);
        let sh = GetSystemMetrics(1);
        let mx = ((sw - mw) / 2).max(0);
        let my = ((sh - mh) / 2).max(0);

        let dlg = CreateWindowExW(
            WS_EX_TOPMOST,
            wide("InksLabPortalModal").as_ptr(),
            wide("Pengaturan Portal Tugas Lokal").as_ptr(),
            WS_POPUP,
            mx,
            my,
            mw,
            mh,
            owner,
            0,
            inst,
            0,
        );
        if dlg == 0 {
            if owner != 0 {
                EnableWindow(owner, 1);
            }
            return;
        }

        let rgn = CreateRoundRectRgn(0, 0, mw + 1, mh + 1, scale(10), scale(10));
        if rgn != 0 {
            SetWindowRgn(dlg, rgn, 1);
        }
        STATE.with(|st| st.borrow_mut().portal_modal.hwnd = dlg);

        let pad = scale(26);
        let inner_w = mw - pad * 2;
        let gap = scale(10);

        let add_ed = |id: i32, val: &str, cue: &str, x: i32, y: i32, width: i32| {
            let ed = CreateWindowExW(
                0,
                wide("EDIT").as_ptr(),
                wide(val).as_ptr(),
                WS_CHILD | WS_VISIBLE | WS_TABSTOP | ES_AUTOHSCROLL,
                x + scale(13),
                y + scale(7),
                (width - scale(26)).max(24),
                scale(20),
                dlg,
                id as H,
                inst,
                0,
            );
            SendMessageW(ed, WM_SETFONT, f_reg as usize, 1);
            SendMessageW(ed, EM_SETCUEBANNER, 1, wide(cue).as_ptr() as H);
            ed
        };
        let add_btn = |id: i32, lbl: &str, x: i32, y: i32, width: i32, height: i32, font: H| {
            let b = CreateWindowExW(
                0,
                wide("BUTTON").as_ptr(),
                wide(lbl).as_ptr(),
                WS_CHILD | WS_VISIBLE | WS_TABSTOP | BS_OWNERDRAW,
                x,
                y,
                width,
                height,
                dlg,
                id as H,
                inst,
                0,
            );
            SendMessageW(b, WM_SETFONT, font as usize, 1);
            b
        };

        // Quick Action Strip di dalam Banner (5 tombol sejajar)
        let qa_y = scale(105);
        let qa_h = scale(31);
        let qa_gap = scale(6);
        let qa_pad = scale(10);
        let qa_w = (inner_w - qa_pad * 2 - qa_gap * 4) / 5;
        for (idx, (qid, qlbl)) in [
            (ID_PM_BTN_BROWSER, "Buka Browser"),
            (ID_PM_BTN_COPY, "Salin Link"),
            (ID_PM_BTN_PUSH_ALL, "Buka Semua PC"),
            (ID_PM_BTN_FIREWALL, "Buka Firewall"),
            (ID_PM_BTN_RESET, "Reset Daftar"),
        ]
        .iter()
        .enumerate()
        {
            let qx = pad + qa_pad + idx as i32 * (qa_w + qa_gap);
            let qw = if idx == 4 {
                mw - pad - qa_pad - qx
            } else {
                qa_w
            };
            add_btn(*qid, qlbl, qx, qa_y, qw, qa_h, f_micro);
        }

        // Baris 1: Judul Sesi | Domain | Port
        let w_title = (inner_w - gap * 2) * 50 / 100;
        let w_dom = (inner_w - gap * 2) * 32 / 100;
        let w_port = inner_w - gap * 2 - w_title - w_dom;
        let x_dom = pad + w_title + gap;
        let x_port = x_dom + w_dom + gap;

        let ed_title = add_ed(
            ID_PM_ED_TITLE,
            &cur_title,
            "Contoh: Praktikum Bab 3 - Desain Web",
            pad,
            scale(177),
            w_title,
        );
        add_ed(
            ID_PM_ED_DOMAIN,
            &cur_domain,
            "inkslab.com",
            x_dom,
            scale(177),
            w_dom,
        );
        add_ed(ID_PM_ED_PORT, &cur_port, "8080", x_port, scale(177), w_port);

        // Baris 2: Daftar Kelas
        add_ed(
            ID_PM_ED_CLASSES,
            &cur_classes,
            "X-RPL-1, X-RPL-2, XI-TKJ-1, XII-MM-1",
            pad,
            scale(241),
            inner_w,
        );

        // Baris 3: Folder Penyimpanan + Tombol Pilih...
        let browse_w = scale(92);
        let dir_w = inner_w - browse_w - scale(8);
        add_ed(
            ID_PM_ED_DIR,
            &cur_dir,
            r"C:\Users\Admin\Documents\InksLab-Tugas",
            pad,
            scale(305),
            dir_w,
        );
        add_btn(
            ID_PM_BTN_BROWSE,
            "Pilih...",
            pad + dir_w + scale(8),
            scale(305),
            browse_w,
            scale(34),
            f_micro,
        );

        // Baris 4: Batas Ukuran (4 pill) & Preset Ekstensi (4 pill)
        let chip_y = scale(371);
        let chip_h = scale(32);
        let chip_gap = scale(6);
        let sz_area_w = (inner_w - gap) * 44 / 100;
        let sz_w = (sz_area_w - chip_gap * 3) / 4;
        for (idx, (sid, slbl)) in [
            (ID_PM_SZ_10, "10 MB"),
            (ID_PM_SZ_25, "25 MB"),
            (ID_PM_SZ_50, "50 MB"),
            (ID_PM_SZ_100, "100 MB"),
        ]
        .iter()
        .enumerate()
        {
            let sx = pad + idx as i32 * (sz_w + chip_gap);
            let sw_i = if idx == 3 { pad + sz_area_w - sx } else { sz_w };
            add_btn(*sid, slbl, sx, chip_y, sw_i, chip_h, f_micro);
        }

        let ext_area_x = pad + sz_area_w + gap;
        let ext_area_w = inner_w - sz_area_w - gap;
        let ext_w = (ext_area_w - chip_gap * 3) / 4;
        for (idx, (eid, elbl)) in [
            (ID_PM_EXT_ALL, "Semua"),
            (ID_PM_EXT_DOC, "Dokumen"),
            (ID_PM_EXT_ZIP, "Arsip"),
            (ID_PM_EXT_IMG, "Gambar"),
        ]
        .iter()
        .enumerate()
        {
            let ex = ext_area_x + idx as i32 * (ext_w + chip_gap);
            let ew_i = if idx == 3 {
                ext_area_x + ext_area_w - ex
            } else {
                ext_w
            };
            add_btn(*eid, elbl, ex, chip_y, ew_i, chip_h, f_micro);
        }

        // Baris 5: Ekstensi Kustom
        let ext_lbl_w = scale(168);
        add_ed(
            ID_PM_ED_EXTS,
            &cur_exts,
            "Kosong = semua tipe file (atau isi: pdf,docx,zip)",
            pad + ext_lbl_w + scale(6),
            scale(414),
            inner_w - ext_lbl_w - scale(6),
        );

        // Baris 6: 3 Toggle Switch Modern
        let tog_y = scale(460);
        let tog_h = scale(74);
        let card_gap = scale(10);
        let card_w = (inner_w - card_gap * 2) / 3;
        let sw_w = scale(52);
        let sw_h = scale(26);
        for (idx, tid) in [ID_PM_TOG_ACCEPT, ID_PM_TOG_LIST, ID_PM_TOG_RESUBMIT]
            .iter()
            .enumerate()
        {
            let cx = pad + idx as i32 * (card_w + card_gap);
            let cw_i = if idx == 2 { mw - pad - cx } else { card_w };
            add_btn(
                *tid,
                "",
                cx + cw_i - scale(12) - sw_w,
                tog_y + (tog_h - sw_h) / 2,
                sw_w,
                sw_h,
                f_micro,
            );
        }

        // Footer Buttons
        let btn_h = scale(38);
        let btn_y = mh - scale(20) - btn_h;
        let folder_w = scale(168);
        let close_w = scale(96);
        let save_w = scale(172);
        add_btn(
            ID_PM_BTN_FOLDER,
            "Buka Folder Tugas",
            pad,
            btn_y,
            folder_w,
            btn_h,
            f_med,
        );
        add_btn(
            ID_PM_BTN_SAVE,
            "Simpan & Terapkan",
            mw - pad - save_w,
            btn_y,
            save_w,
            btn_h,
            f_med,
        );
        add_btn(
            ID_PM_BTN_CLOSE,
            "Tutup",
            mw - pad - save_w - scale(8) - close_w,
            btn_y,
            close_w,
            btn_h,
            f_med,
        );

        ShowWindow(dlg, 5);
        UpdateWindow(dlg);
        SetForegroundWindow(dlg);
        SetFocus(ed_title);

        let mut msg = [0u64; 8];
        while !STATE.with(|st| st.borrow().portal_modal.done) {
            let r = GetMessageW(msg.as_mut_ptr(), 0, 0, 0);
            if r <= 0 {
                break;
            }
            let m_code = (msg[1] & 0xFFFF_FFFF) as u32;
            let w_param = msg[2] as usize;
            if m_code == WM_KEYDOWN && w_param == 0x1B {
                STATE.with(|st| st.borrow_mut().portal_modal.done = true);
                break;
            }
            if IsDialogMessageW(dlg, msg.as_mut_ptr()) == 0 {
                TranslateMessage(msg.as_ptr());
                DispatchMessageW(msg.as_ptr());
            }
        }

        DestroyWindow(dlg);
        if owner != 0 {
            EnableWindow(owner, 1);
            SetForegroundWindow(owner);
        }
    }
}

// ============================================================================
// MODAL MODE KELAS & TIMER SESI (VISUAL SOLUTION STYLE GUIDE)
// ============================================================================

fn class_mode_name(mode: u8) -> &'static str {
    match mode {
        1 => "Presentasi",
        2 => "Praktikum",
        3 => "Ujian",
        _ => "Normal",
    }
}

fn class_mode_desc(mode: u8) -> &'static str {
    match mode {
        1 => "Mengunci layar seluruh PC Online agar siswa fokus ke presentasi di depan kelas.",
        2 => "Membuka semua layar siswa & otomatis membuka Portal Pengumpulan Tugas di semua PC.",
        3 => {
            "Mengaktifkan Portal mode Ujian (Rahasia Penuh + 1x Kirim) & mengirim pengumuman mulai."
        }
        _ => "Membuka seluruh layar siswa (UNLOCK) dan membuka Portal Tugas seperti biasa.",
    }
}

fn apply_class_mode_now(mode: u8, mins: u32) -> String {
    let (lh_opt, ph_opt, online_pcs) = STATE.with(|st| {
        let mut s = st.borrow_mut();
        s.active_class_mode = mode;
        s.session_secs_left = mins * 60;
        s.session_warned_5m = false;
        let pcs: Vec<String> = s
            .rows
            .iter()
            .filter(|r| r.is_online)
            .map(|r| r.pc.clone())
            .collect();
        (s.lan_hub.clone(), s.portal_hub.clone(), pcs)
    });

    match mode {
        1 => {
            if let Some(lh) = lh_opt {
                for pc in &online_pcs {
                    LanHub::enqueue_command(
                        &lh,
                        pc,
                        "LOCK",
                        "Mode Presentasi Aktif — Harap perhatikan penjelasan Guru di depan kelas.",
                    );
                }
            }
        }
        2 => {
            if let Some(ph) = ph_opt {
                if let Ok(mut g) = ph.lock() {
                    g.config.accepting_uploads = true;
                }
            }
            STATE.with(|st| {
                let mut s = st.borrow_mut();
                s.admin_cfg.portal_accepting = true;
                let _ = s.admin_cfg.save();
            });
            let (dom, ip, port, _) = portal_active_urls();
            let url = format!("http://{ip}:{port}");
            if let Some(lh) = lh_opt {
                let hosts_payload = format!("{dom},{ip}");
                for pc in &online_pcs {
                    LanHub::enqueue_command(&lh, pc, "UNLOCK", "");
                    LanHub::enqueue_command(&lh, pc, "HOSTS", &hosts_payload);
                    LanHub::enqueue_command(&lh, pc, "URL", &url);
                }
            }
        }
        3 => {
            if let Some(ph) = ph_opt {
                if let Ok(mut g) = ph.lock() {
                    g.config.accepting_uploads = true;
                    g.config.show_submitters_list = false;
                    g.config.allow_resubmit = false;
                }
            }
            STATE.with(|st| {
                let mut s = st.borrow_mut();
                s.admin_cfg.portal_accepting = true;
                s.admin_cfg.portal_show_list = false;
                s.admin_cfg.portal_allow_resubmit = false;
                let _ = s.admin_cfg.save();
            });
            if let Some(lh) = lh_opt {
                for pc in &online_pcs {
                    LanHub::enqueue_command(&lh, pc, "UNLOCK", "");
                    LanHub::enqueue_command(
                        &lh,
                        pc,
                        "MSG",
                        "Mode Ujian Dimulai! Kerjakan secara mandiri. Portal tugas hanya menerima 1x pengiriman.",
                    );
                }
            }
        }
        _ => {
            if let Some(ph) = ph_opt {
                if let Ok(mut g) = ph.lock() {
                    g.config.accepting_uploads = true;
                    g.config.show_submitters_list = true;
                    g.config.allow_resubmit = true;
                }
            }
            STATE.with(|st| {
                let mut s = st.borrow_mut();
                s.admin_cfg.portal_accepting = true;
                s.admin_cfg.portal_show_list = true;
                s.admin_cfg.portal_allow_resubmit = true;
                let _ = s.admin_cfg.save();
            });
            if let Some(lh) = lh_opt {
                for pc in &online_pcs {
                    LanHub::enqueue_command(&lh, pc, "UNLOCK", "");
                }
            }
        }
    }

    let timer_txt = if mins > 0 {
        format!(" • Timer {mins} menit aktif")
    } else {
        String::new()
    };
    write_power_log(
        "ALL-LAB",
        "-",
        "-",
        &format!("Mode Kelas: {}", class_mode_name(mode)),
        true,
        &format!("{} PC Online{timer_txt}", online_pcs.len()),
    );
    format!(
        "✓ Mode {} diterapkan ke {} PC Online{timer_txt}!",
        class_mode_name(mode),
        online_pcs.len()
    )
}

unsafe fn draw_class_modal_button(dis: &DrawItemStruct, hovered: i32) {
    let hdc = dis.hdc;
    let rc = dis.rc_item;
    let id = dis.ctl_id as i32;
    let w = rc.right - rc.left;
    let h = rc.bottom - rc.top;
    if w <= 0 || h <= 0 {
        return;
    }

    let mem_dc = CreateCompatibleDC(hdc);
    let mem_bmp = CreateCompatibleBitmap(hdc, w, h);
    let old_bmp = SelectObject(mem_dc, mem_bmp);

    let (draft_mode, draft_mins, f_med, f_micro) = STATE.with(|st| {
        let s = st.borrow();
        (
            s.class_modal.draft_mode,
            s.class_modal.draft_mins,
            s.font_medium,
            s.font_micro,
        )
    });

    let p_br = CreateSolidBrush(COL_WHITE);
    FillRect(
        mem_dc,
        &Rect {
            left: 0,
            top: 0,
            right: w,
            bottom: h,
        },
        p_br,
    );
    DeleteObject(p_br);

    let is_hovered = hovered == id;
    let is_pressed = (dis.item_state & ODS_SELECTED) != 0;
    let is_selected = match id {
        ID_CM_MODE_NORMAL => draft_mode == 0,
        ID_CM_MODE_PRESENT => draft_mode == 1,
        ID_CM_MODE_LAB => draft_mode == 2,
        ID_CM_MODE_EXAM => draft_mode == 3,
        ID_CM_TIM_0 => draft_mins == 0,
        ID_CM_TIM_15 => draft_mins == 15,
        ID_CM_TIM_30 => draft_mins == 30,
        ID_CM_TIM_45 => draft_mins == 45,
        ID_CM_TIM_60 => draft_mins == 60,
        _ => false,
    };

    let (fill_col, border_col, text_col, use_micro) = match id {
        ID_CM_BTN_APPLY => {
            if is_pressed || is_hovered {
                (COL_PRIMARY_HOVER, None, COL_WHITE, false)
            } else {
                (COL_PRIMARY, None, COL_WHITE, false)
            }
        }
        ID_CM_BTN_RESET | ID_CM_BTN_CLOSE => {
            if is_pressed || is_hovered {
                (COL_SOFT_TINT, Some(COL_PRIMARY), COL_PRIMARY, false)
            } else {
                (COL_WHITE, Some(COL_LIGHT_BLUE), COL_CHARCOAL, false)
            }
        }
        _ => {
            if is_selected {
                (COL_PRIMARY, None, COL_WHITE, true)
            } else if is_hovered {
                (COL_LIGHT_BLUE, Some(COL_PRIMARY), COL_SECONDARY, true)
            } else {
                (COL_SOFT_TINT, Some(COL_CARD_BORDER), COL_SLATE, true)
            }
        }
    };

    draw_rounded_box(
        mem_dc,
        Rect {
            left: 1,
            top: 1,
            right: w - 1,
            bottom: h - 1,
        },
        (h - 2).max(scale(10)),
        fill_col,
        border_col,
    );

    let mut buf = [0u16; 96];
    GetWindowTextW(dis.hwnd_item, buf.as_mut_ptr(), buf.len() as i32);
    let label = text(&buf);
    SetBkMode(mem_dc, 1);
    SetTextColor(mem_dc, text_col);
    SelectObject(mem_dc, if use_micro { f_micro } else { f_med });
    let mut tr = Rect {
        left: scale(6),
        top: 0,
        right: w - scale(6),
        bottom: h,
    };
    DrawTextW(
        mem_dc,
        wide(&label).as_ptr(),
        -1,
        &mut tr,
        DT_CENTER | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS,
    );

    BitBlt(hdc, rc.left, rc.top, w, h, mem_dc, 0, 0, SRCCOPY);
    SelectObject(mem_dc, old_bmp);
    DeleteObject(mem_bmp);
    DeleteDC(mem_dc);
}

fn paint_class_modal(w: H) {
    unsafe {
        let mut ps = PaintStruct {
            hdc: 0,
            erase: 0,
            rc_paint: Rect::default(),
            restore: 0,
            inc_update: 0,
            rgb_reserved: [0; 32],
        };
        let hdc = BeginPaint(w, &mut ps);
        if hdc == 0 {
            return;
        }
        let mut rc = Rect::default();
        GetClientRect(w, &mut rc);
        let cw = rc.right - rc.left;
        let ch = rc.bottom - rc.top;

        let mem_dc = CreateCompatibleDC(hdc);
        let mem_bmp = CreateCompatibleBitmap(hdc, cw, ch);
        let old_bmp = SelectObject(mem_dc, mem_bmp);

        let (draft_mode, feedback, f_h1, f_reg, f_micro) = STATE.with(|st| {
            let s = st.borrow();
            (
                s.class_modal.draft_mode,
                s.class_modal.feedback.clone(),
                s.font_h1,
                s.font_regular,
                s.font_micro,
            )
        });

        draw_rounded_box(mem_dc, rc, scale(10), COL_WHITE, None);
        SetBkMode(mem_dc, 1);
        let pad = scale(26);

        draw_brand_emblem(mem_dc, pad, scale(18), scale(42), true);
        SelectObject(mem_dc, f_h1);
        SetTextColor(mem_dc, COL_CHARCOAL);
        let mut rt = Rect {
            left: pad + scale(54),
            top: scale(15),
            right: cw - pad,
            bottom: scale(41),
        };
        DrawTextW(
            mem_dc,
            wide("Mode Kelas & Timer Sesi").as_ptr(),
            -1,
            &mut rt,
            DT_LEFT | DT_VCENTER | DT_SINGLELINE,
        );

        SelectObject(mem_dc, f_reg);
        SetTextColor(mem_dc, COL_SLATE);
        let mut rs = Rect {
            left: pad + scale(54),
            top: scale(41),
            right: cw - pad,
            bottom: scale(60),
        };
        DrawTextW(
            mem_dc,
            wide("Atur suasana kelas, pengingat waktu 5 menit & penutupan portal otomatis")
                .as_ptr(),
            -1,
            &mut rs,
            DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS,
        );

        // Label Mode Kelas
        SelectObject(mem_dc, f_micro);
        SetTextColor(mem_dc, COL_SLATE);
        let mut l1 = Rect {
            left: pad + scale(4),
            top: scale(78),
            right: cw - pad,
            bottom: scale(96),
        };
        DrawTextW(
            mem_dc,
            wide("Pilih Mode Kelas (1-Klik Terapkan ke Seluruh PC Online)").as_ptr(),
            -1,
            &mut l1,
            DT_LEFT | DT_VCENTER | DT_SINGLELINE,
        );

        // Kotak Deskripsi Mode
        let desc_rc = Rect {
            left: pad,
            top: scale(142),
            right: cw - pad,
            bottom: scale(190),
        };
        draw_rounded_box(mem_dc, desc_rc, scale(8), COL_SOFT_TINT, None);
        SelectObject(mem_dc, f_micro);
        SetTextColor(mem_dc, COL_SECONDARY);
        let mut dr = Rect {
            left: desc_rc.left + scale(14),
            top: desc_rc.top + scale(8),
            right: desc_rc.right - scale(14),
            bottom: desc_rc.bottom - scale(8),
        };
        DrawTextW(
            mem_dc,
            wide(class_mode_desc(draft_mode)).as_ptr(),
            -1,
            &mut dr,
            DT_LEFT | 0x0010 | 0x0800,
        );

        // Label Timer Sesi
        SelectObject(mem_dc, f_micro);
        SetTextColor(mem_dc, COL_SLATE);
        let mut l2 = Rect {
            left: pad + scale(4),
            top: scale(206),
            right: cw - pad,
            bottom: scale(224),
        };
        DrawTextW(
            mem_dc,
            wide("Timer Hitung Mundur Sesi (otomatis kirim pengingat 5 menit & tutup Portal saat habis)")
                .as_ptr(),
            -1,
            &mut l2,
            DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS,
        );

        if !feedback.is_empty() {
            SelectObject(mem_dc, f_micro);
            SetTextColor(mem_dc, COL_ONLINE_FG);
            let mut rf = Rect {
                left: pad + scale(4),
                top: scale(280),
                right: cw - pad,
                bottom: scale(302),
            };
            DrawTextW(
                mem_dc,
                wide(&feedback).as_ptr(),
                -1,
                &mut rf,
                DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS,
            );
        }

        BitBlt(hdc, 0, 0, cw, ch, mem_dc, 0, 0, SRCCOPY);
        SelectObject(mem_dc, old_bmp);
        DeleteObject(mem_bmp);
        DeleteDC(mem_dc);
        EndPaint(w, &ps);
    }
}

unsafe extern "system" fn class_modal_proc(w: H, m: u32, a: usize, b: H) -> H {
    match m {
        WM_ERASEBKGND => return 1,
        WM_PAINT => {
            paint_class_modal(w);
            return 0;
        }
        WM_DRAWITEM => {
            if b != 0 {
                let dis = &*(b as *const DrawItemStruct);
                if dis.ctl_type == 4 {
                    let hov = STATE.with(|st| st.borrow().class_modal.hovered_btn);
                    draw_class_modal_button(dis, hov);
                    return 1;
                }
            }
        }
        WM_SETCURSOR => {
            let child = a as H;
            let cid = if child != 0 && child != w {
                GetDlgCtrlID(child)
            } else {
                0
            };
            let is_btn = matches!(
                cid,
                ID_CM_MODE_NORMAL
                    | ID_CM_MODE_PRESENT
                    | ID_CM_MODE_LAB
                    | ID_CM_MODE_EXAM
                    | ID_CM_TIM_0
                    | ID_CM_TIM_15
                    | ID_CM_TIM_30
                    | ID_CM_TIM_45
                    | ID_CM_TIM_60
                    | ID_CM_BTN_RESET
                    | ID_CM_BTN_CLOSE
                    | ID_CM_BTN_APPLY
            );
            let next = if is_btn { cid } else { 0 };
            let prev = STATE.with(|st| st.borrow().class_modal.hovered_btn);
            if prev != next {
                STATE.with(|st| st.borrow_mut().class_modal.hovered_btn = next);
                if prev != 0 {
                    InvalidateRect(GetDlgItem(w, prev), 0, 0);
                }
                if next != 0 {
                    InvalidateRect(GetDlgItem(w, next), 0, 0);
                }
            }
            if next != 0 {
                SetCursor(STATE.with(|st| st.borrow().cursor_hand));
                return 1;
            }
            return DefWindowProcW(w, m, a, b);
        }
        WM_COMMAND => {
            let id = (a & 0xFFFF) as i32;
            match id {
                ID_CM_MODE_NORMAL | ID_CM_MODE_PRESENT | ID_CM_MODE_LAB | ID_CM_MODE_EXAM => {
                    let dm = (id - ID_CM_MODE_NORMAL) as u8;
                    STATE.with(|st| st.borrow_mut().class_modal.draft_mode = dm);
                    for mid in [
                        ID_CM_MODE_NORMAL,
                        ID_CM_MODE_PRESENT,
                        ID_CM_MODE_LAB,
                        ID_CM_MODE_EXAM,
                    ] {
                        InvalidateRect(GetDlgItem(w, mid), 0, 0);
                    }
                    InvalidateRect(w, 0, 0);
                    return 0;
                }
                ID_CM_TIM_0 | ID_CM_TIM_15 | ID_CM_TIM_30 | ID_CM_TIM_45 | ID_CM_TIM_60 => {
                    let mins = match id {
                        ID_CM_TIM_15 => 15,
                        ID_CM_TIM_30 => 30,
                        ID_CM_TIM_45 => 45,
                        ID_CM_TIM_60 => 60,
                        _ => 0,
                    };
                    STATE.with(|st| st.borrow_mut().class_modal.draft_mins = mins);
                    for tid in [
                        ID_CM_TIM_0,
                        ID_CM_TIM_15,
                        ID_CM_TIM_30,
                        ID_CM_TIM_45,
                        ID_CM_TIM_60,
                    ] {
                        InvalidateRect(GetDlgItem(w, tid), 0, 0);
                    }
                    return 0;
                }
                ID_CM_BTN_RESET => {
                    let msg = apply_class_mode_now(0, 0);
                    STATE.with(|st| {
                        let mut s = st.borrow_mut();
                        s.class_modal.draft_mode = 0;
                        s.class_modal.draft_mins = 0;
                        s.class_modal.feedback = msg;
                    });
                    InvalidateRect(w, 0, 0);
                    let main_w = STATE.with(|st| st.borrow().main_hwnd);
                    if main_w != 0 {
                        InvalidateRect(main_w, 0, 0);
                    }
                    return 0;
                }
                ID_CM_BTN_APPLY | 1 => {
                    let (dm, dmins) = STATE.with(|st| {
                        let s = st.borrow();
                        (s.class_modal.draft_mode, s.class_modal.draft_mins)
                    });
                    let msg = apply_class_mode_now(dm, dmins);
                    STATE.with(|st| st.borrow_mut().class_modal.feedback = msg);
                    InvalidateRect(w, 0, 0);
                    let main_w = STATE.with(|st| st.borrow().main_hwnd);
                    if main_w != 0 {
                        InvalidateRect(main_w, 0, 0);
                    }
                    return 0;
                }
                ID_CM_BTN_CLOSE | 2 => {
                    STATE.with(|st| st.borrow_mut().class_modal.done = true);
                    PostMessageW(w, 0, 0, 0);
                    return 0;
                }
                _ => {}
            }
        }
        WM_DESTROY => {
            STATE.with(|st| {
                let mut s = st.borrow_mut();
                s.class_modal.done = true;
                s.class_modal.hwnd = 0;
            });
            return 0;
        }
        _ => return DefWindowProcW(w, m, a, b),
    }
    0
}

fn open_class_mode_modal(owner: H) {
    let (inst, f_med, f_micro) = STATE.with(|st| {
        let mut s = st.borrow_mut();
        s.class_modal.done = false;
        s.class_modal.hovered_btn = 0;
        s.class_modal.draft_mode = s.active_class_mode;
        s.class_modal.draft_mins = s.session_secs_left.div_ceil(60);
        s.class_modal.feedback.clear();
        (s.instance, s.font_medium, s.font_micro)
    });

    let mw = scale(600);
    let mh = scale(366);
    unsafe {
        if owner != 0 {
            EnableWindow(owner, 0);
        }
        let mx = ((GetSystemMetrics(0) - mw) / 2).max(0);
        let my = ((GetSystemMetrics(1) - mh) / 2).max(0);
        let dlg = CreateWindowExW(
            WS_EX_TOPMOST,
            wide("InksLabClassModal").as_ptr(),
            wide("Mode Kelas & Timer Sesi").as_ptr(),
            WS_POPUP,
            mx,
            my,
            mw,
            mh,
            owner,
            0,
            inst,
            0,
        );
        if dlg == 0 {
            if owner != 0 {
                EnableWindow(owner, 1);
            }
            return;
        }
        let rgn = CreateRoundRectRgn(0, 0, mw + 1, mh + 1, scale(10), scale(10));
        if rgn != 0 {
            SetWindowRgn(dlg, rgn, 1);
        }
        STATE.with(|st| st.borrow_mut().class_modal.hwnd = dlg);

        let pad = scale(26);
        let inner_w = mw - pad * 2;
        let add_btn = |id: i32, lbl: &str, x: i32, y: i32, width: i32, height: i32, font: H| {
            let b = CreateWindowExW(
                0,
                wide("BUTTON").as_ptr(),
                wide(lbl).as_ptr(),
                WS_CHILD | WS_VISIBLE | WS_TABSTOP | BS_OWNERDRAW,
                x,
                y,
                width,
                height,
                dlg,
                id as H,
                inst,
                0,
            );
            SendMessageW(b, WM_SETFONT, font as usize, 1);
        };

        // 4 Pill Mode Kelas
        let m_gap = scale(8);
        let m_w = (inner_w - m_gap * 3) / 4;
        for (idx, (mid, mlbl)) in [
            (ID_CM_MODE_NORMAL, "Normal"),
            (ID_CM_MODE_PRESENT, "Presentasi"),
            (ID_CM_MODE_LAB, "Praktikum"),
            (ID_CM_MODE_EXAM, "Ujian"),
        ]
        .iter()
        .enumerate()
        {
            let x = pad + idx as i32 * (m_w + m_gap);
            let w_i = if idx == 3 { mw - pad - x } else { m_w };
            add_btn(*mid, mlbl, x, scale(100), w_i, scale(34), f_micro);
        }

        // 5 Pill Timer Sesi
        let t_gap = scale(7);
        let t_w = (inner_w - t_gap * 4) / 5;
        for (idx, (tid, tlbl)) in [
            (ID_CM_TIM_0, "Tanpa Timer"),
            (ID_CM_TIM_15, "15 Menit"),
            (ID_CM_TIM_30, "30 Menit"),
            (ID_CM_TIM_45, "45 Menit"),
            (ID_CM_TIM_60, "60 Menit"),
        ]
        .iter()
        .enumerate()
        {
            let x = pad + idx as i32 * (t_w + t_gap);
            let w_i = if idx == 4 { mw - pad - x } else { t_w };
            add_btn(*tid, tlbl, x, scale(230), w_i, scale(34), f_micro);
        }

        // Footer
        let btn_h = scale(38);
        let btn_y = mh - scale(22) - btn_h;
        add_btn(
            ID_CM_BTN_RESET,
            "Reset ke Normal",
            pad,
            btn_y,
            scale(148),
            btn_h,
            f_med,
        );
        let apply_w = scale(156);
        let close_w = scale(92);
        add_btn(
            ID_CM_BTN_APPLY,
            "Terapkan Mode",
            mw - pad - apply_w,
            btn_y,
            apply_w,
            btn_h,
            f_med,
        );
        add_btn(
            ID_CM_BTN_CLOSE,
            "Tutup",
            mw - pad - apply_w - scale(8) - close_w,
            btn_y,
            close_w,
            btn_h,
            f_med,
        );

        ShowWindow(dlg, 5);
        UpdateWindow(dlg);
        SetForegroundWindow(dlg);

        let mut msg = [0u64; 8];
        while !STATE.with(|st| st.borrow().class_modal.done) {
            let r = GetMessageW(msg.as_mut_ptr(), 0, 0, 0);
            if r <= 0 {
                break;
            }
            let m_code = (msg[1] & 0xFFFF_FFFF) as u32;
            let w_param = msg[2] as usize;
            if m_code == WM_KEYDOWN && w_param == 0x1B {
                STATE.with(|st| st.borrow_mut().class_modal.done = true);
                break;
            }
            if IsDialogMessageW(dlg, msg.as_mut_ptr()) == 0 {
                TranslateMessage(msg.as_ptr());
                DispatchMessageW(msg.as_ptr());
            }
        }

        DestroyWindow(dlg);
        if owner != 0 {
            EnableWindow(owner, 1);
            SetForegroundWindow(owner);
        }
    }
}

fn pick_file_to_send(owner: H) -> Option<PathBuf> {
    let filter: Vec<u16> = "Semua File (*.*)\0*.*\0Dokumen & Materi (*.pdf;*.docx;*.pptx;*.xlsx;*.zip)\0*.pdf;*.docx;*.pptx;*.xlsx;*.zip\0\0"
        .encode_utf16()
        .collect();
    let title: Vec<u16> = "Pilih File / Materi untuk Dikirim ke Klien\0"
        .encode_utf16()
        .collect();
    let mut file_buf = vec![0u16; 4096];
    let mut ofn = OpenFileNameW {
        l_struct_size: std::mem::size_of::<OpenFileNameW>() as u32,
        hwnd_owner: owner,
        h_instance: 0,
        lpstr_filter: filter.as_ptr(),
        lpstr_custom_filter: std::ptr::null_mut(),
        n_max_cust_filter: 0,
        n_filter_index: 1,
        lpstr_file: file_buf.as_mut_ptr(),
        n_max_file: file_buf.len() as u32,
        lpstr_file_title: std::ptr::null_mut(),
        n_max_file_title: 0,
        lpstr_initial_dir: std::ptr::null(),
        lpstr_title: title.as_ptr(),
        flags: 0x0008_0000 | 0x0000_1000 | 0x0000_0800 | 0x0000_0008, // OFN_EXPLORER | OFN_FILEMUSTEXIST | OFN_PATHMUSTEXIST | OFN_NOCHANGEDIR
        n_file_offset: 0,
        n_file_extension: 0,
        lpstr_def_ext: std::ptr::null(),
        l_cust_data: 0,
        lpfn_hook: 0,
        lp_template_name: std::ptr::null(),
        pv_reserved: 0,
        dw_reserved: 0,
        flags_ex: 0,
    };
    let ok = unsafe { GetOpenFileNameW(&mut ofn) };
    if ok == 0 {
        return None;
    }
    let len = file_buf
        .iter()
        .position(|&c| c == 0)
        .unwrap_or(file_buf.len());
    let path_str = String::from_utf16_lossy(&file_buf[..len]);
    if path_str.trim().is_empty() {
        None
    } else {
        Some(PathBuf::from(path_str))
    }
}

fn send_file_to_clients_flow(w: H) {
    let Some(src_path) = pick_file_to_send(w) else {
        return;
    };
    let Ok(meta) = std::fs::metadata(&src_path) else {
        dialog(w, "Gagal membaca file yang dipilih.", 0x30);
        return;
    };
    if meta.len() == 0 || meta.len() > 100 * 1024 * 1024 {
        dialog(
            w,
            "Ukuran file harus antara 1 byte hingga maksimal 100 MB.",
            0x30,
        );
        return;
    }

    let raw_name = src_path
        .file_name()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_else(|| "materi.bin".to_string());
    let mut safe_name: String = raw_name
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || matches!(c, ' ' | '-' | '_' | '.') {
                c
            } else {
                '_'
            }
        })
        .collect();
    while safe_name.contains("..") {
        safe_name = safe_name.replace("..", ".");
    }
    safe_name = safe_name.trim_matches(|c| c == '.' || c == ' ').to_string();
    if safe_name.is_empty() {
        safe_name = "materi.bin".to_string();
    }

    let (lh_opt, portal_dir, online_pcs, ph_opt) = STATE.with(|st| {
        let s = st.borrow();
        let pdir = s
            .portal_hub
            .as_ref()
            .and_then(|ph| ph.lock().ok().map(|g| g.config.storage_dir.clone()))
            .unwrap_or_else(|| {
                if s.admin_cfg.portal_dir.trim().is_empty() {
                    PortalConfig::default().storage_dir
                } else {
                    PathBuf::from(s.admin_cfg.portal_dir.trim())
                }
            });
        let pcs = s
            .rows
            .iter()
            .filter(|r| r.is_online)
            .map(|r| r.pc.clone())
            .collect::<Vec<_>>();
        (s.lan_hub.clone(), pdir, pcs, s.portal_hub.clone())
    });

    let materi_dir = portal_dir.join("_Materi");
    if let Err(e) = std::fs::create_dir_all(&materi_dir) {
        dialog(
            w,
            &format!("Gagal menyiapkan folder _Materi di PC Admin:\n{e}"),
            0x30,
        );
        return;
    }
    let dest_path = materi_dir.join(&safe_name);
    if src_path != dest_path {
        if let Err(e) = std::fs::copy(&src_path, &dest_path) {
            dialog(
                w,
                &format!("Gagal menyalin file ke folder _Materi:\n{e}"),
                0x30,
            );
            return;
        }
    }

    let (ip, port) = ph_opt
        .as_ref()
        .and_then(|ph| ph.lock().ok().map(|g| (g.local_ip.clone(), g.active_port)))
        .unwrap_or_else(|| ("127.0.0.1".to_string(), 8080));

    let file_id = lh_opt
        .as_ref()
        .map(|lh| LanHub::register_shared_file(lh, safe_name.clone(), dest_path.clone()));

    let sel_online = selected_record().filter(|r| r.is_online);
    let size_kb = meta.len().div_ceil(1024);
    let prompt = format!(
        "File: {safe_name} ({size_kb} KB)\n\n\
         File sudah dipublikasikan di Portal Web (http://{ip}:{port}) tab 'Materi dari Guru'.\n\
         Pilih aksi pengiriman ke PC siswa (Desktop\\Materi-InksLab):"
    );
    if online_pcs.is_empty() {
        record_audit_log(&format!("Mempublikasikan materi '{safe_name}' ke Portal Web"));
        unsafe { InvalidateRect(w, 0, 0); }
        dialog(
            w,
            &format!(
                "File '{safe_name}' berhasil dipublikasikan ke Portal Web!\n\n\
                 • Alamat Portal: http://{ip}:{port} (tab 'Materi dari Guru')\n\
                 • Lokasi Server: {}\n\n\
                 (Saat ini belum ada PC siswa yang Online untuk pengiriman langsung ke Desktop.)",
                dest_path.display()
            ),
            0x40,
        );
        return;
    }
    let btn2_lbl = if let Some(ref sel) = sel_online {
        format!("Hanya {}", sel.pc)
    } else {
        String::new()
    };
    let choice = dialog_actions(
        w,
        "Kirim File / Materi ke Klien",
        &prompt,
        2,
        &format!("Semua ({} PC)", online_pcs.len()),
        &btn2_lbl,
        "Portal Saja",
    );
    unsafe { InvalidateRect(w, 0, 0); }
    match choice {
        1 => {
            if let (Some(lh), Some(fid)) = (lh_opt.as_ref(), file_id.as_deref()) {
                for pc in &online_pcs {
                    LanHub::enqueue_command(lh, pc, "PUSHFILE", fid);
                }
                record_audit_log(&format!(
                    "Mengirim file '{safe_name}' ke {} PC Online + Portal Web",
                    online_pcs.len()
                ));
                dialog(
                    w,
                    &format!(
                        "File '{safe_name}' dikirim ke {} PC Online!\n\n\
                         Di PC siswa, file otomatis tersimpan di Desktop\\Materi-InksLab dan juga bisa diunduh lewat Portal Web.",
                        online_pcs.len()
                    ),
                    0x40,
                );
            }
        }
        2 => {
            if let (Some(sel), Some(lh), Some(fid)) =
                (sel_online, lh_opt.as_ref(), file_id.as_deref())
            {
                LanHub::enqueue_command(lh, &sel.pc, "PUSHFILE", fid);
                record_audit_log(&format!("Mengirim file '{safe_name}' ke {}", sel.pc));
                dialog(
                    w,
                    &format!(
                        "File '{safe_name}' dikirim ke {}!\nTersimpan di Desktop\\Materi-InksLab dan juga tersedia di Portal Web.",
                        sel.pc
                    ),
                    0x40,
                );
            }
        }
        _ => {
            dialog(
                w,
                &format!(
                    "File '{safe_name}' siap diunduh siswa lewat Portal Web (bagian 'Materi & File dari Guru')."
                ),
                0x40,
            );
        }
    }
}

fn sync_installer_source_to_portal() {
    let (ph_opt, cfg) = STATE.with(|st| {
        let s = st.borrow();
        (s.portal_hub.clone(), s.admin_cfg.clone())
    });
    let Some(ph) = ph_opt else {
        return;
    };
    let Some(tpl) = locate_agent_template() else {
        return;
    };
    let all_ips = detect_all_local_ipv4();
    let host_hint = if !all_ips.is_empty() {
        all_ips.join(",")
    } else if !cfg.master_host_hint.trim().is_empty() {
        cfg.master_host_hint.trim().to_string()
    } else {
        ph.lock()
            .ok()
            .map(|g| g.local_ip.clone())
            .unwrap_or_default()
    };
    let bundle = ClientBundleConfig {
        lab_name: if cfg.lab_name.trim().is_empty() {
            "Lab Komputer".to_string()
        } else {
            cfg.lab_name.trim().to_string()
        },
        secret_key: cfg.secret_key,
        master_host: host_hint,
        shared_folder: cfg.shared_folder,
        tcp_port: CONTROL_PORT,
    };
    set_installer_source(&ph, tpl, bundle);
}

fn show_fast_installer_link_dialog(w: H) {
    sync_installer_source_to_portal();
    let (ip, port, domain) = STATE.with(|st| {
        let s = st.borrow();
        if let Some(ref ph) = s.portal_hub {
            if let Ok(g) = ph.lock() {
                return (g.local_ip.clone(), g.active_port, g.config.domain.clone());
            }
        }
        (
            "127.0.0.1".to_string(),
            s.admin_cfg.portal_port.max(8080),
            s.admin_cfg.portal_domain.clone(),
        )
    });
    let ip_url = format!("http://{ip}:{port}/install");
    let dom_url = format!("http://{domain}:{port}/install");
    let ps_cmd =
        format!("powershell -ep bypass -w hidden \"irm http://{ip}:{port}/install.ps1 | iex\"");

    let msg = format!(
        "Pasang InksLab Agent di PC Siswa Tanpa Flashdisk:\n\n\
         Cara 1 — Lewat Browser PC Siswa:\n\
         Buka {ip_url} (atau {dom_url}), lalu klik hasil unduhan 1x.\n\n\
         Cara 2 — Otomatis 0-Klik (Win + R):\n\
         Tekan Win + R di PC siswa, tempel perintah di bawah, lalu Enter:\n\
         {ps_cmd}"
    );
    match dialog_actions(
        w,
        "Pasang Klien Cepat (LAN)",
        &msg,
        0,
        "Salin Link Browser",
        "Salin Win+R (0-Klik)",
        "Tutup",
    ) {
        1 => {
            let _ = copy_to_clipboard(w, &ip_url);
            dialog(w, &format!("Link browser disalin:\n{ip_url}"), 0x40);
        }
        2 => {
            let _ = copy_to_clipboard(w, &ps_cmd);
            dialog(
                w,
                &format!("Perintah Win+R disalin:\n{ps_cmd}\n\nDi PC siswa: tekan Win+R → Paste → Enter."),
                0x40,
            );
        }
        _ => {}
    }
}

fn dash_bulk_lock(w: H, lock: bool) {
    let (lh_opt, online_pcs) = STATE.with(|st| {
        let s = st.borrow();
        (
            s.lan_hub.clone(),
            s.rows
                .iter()
                .filter(|r| r.is_online)
                .map(|r| r.pc.clone())
                .collect::<Vec<_>>(),
        )
    });
    if online_pcs.is_empty() {
        dialog(w, "Belum ada PC klien yang Online saat ini.", 0x30);
        return;
    }
    let Some(lh) = lh_opt else {
        return;
    };
    let verb = if lock { "mengunci" } else { "membuka kunci" };
    if dialog(
        w,
        &format!(
            "Yakin ingin {verb} layar seluruh {} PC Online sekarang?",
            online_pcs.len()
        ),
        0x24,
    ) != 6
    {
        return;
    }
    let cmd = if lock { "LOCK" } else { "UNLOCK" };
    for pc in &online_pcs {
        LanHub::enqueue_command(&lh, pc, cmd, "");
    }
    record_audit_log(&format!(
        "{} layar ke {} PC Online",
        if lock { "Mengunci" } else { "Membuka kunci" },
        online_pcs.len()
    ));
    dialog(
        w,
        &format!(
            "Perintah {} layar telah dikirim ke {} PC Online.",
            if lock { "KUNCI" } else { "BUKA KUNCI" },
            online_pcs.len()
        ),
        0x40,
    );
}

unsafe extern "system" fn hist_canvas_proc(w: H, msg: u32, wp: usize, lp: H) -> H {
    match msg {
        WM_ERASEBKGND => 1,
        WM_MOUSEWHEEL => {
            let delta = ((wp >> 16) as u16) as i16;
            STATE.with(|st| {
                let mut s = st.borrow_mut();
                if delta > 0 {
                    s.hist_scroll = s.hist_scroll.saturating_sub(2);
                } else {
                    s.hist_scroll = s.hist_scroll.saturating_add(2);
                }
            });
            InvalidateRect(w, 0, 0);
            0
        }
        WM_PAINT => {
            let mut ps = std::mem::zeroed::<PaintStruct>();
            let hdc = BeginPaint(w, &mut ps);
            let mut rc = Rect::default();
            GetClientRect(w, &mut rc);
            let cw = (rc.right - rc.left).max(1);
            let ch = (rc.bottom - rc.top).max(1);

            let mem_dc = CreateCompatibleDC(hdc);
            let mem_bmp = CreateCompatibleBitmap(hdc, cw, ch);
            let old_bmp = SelectObject(mem_dc, mem_bmp);
            SetBkMode(mem_dc, 1);

            let (dark_mode, f_reg, f_med, f_micro, filter_mode, scroll_req, lh_opt) =
                STATE.with(|st| {
                    let s = st.borrow();
                    (
                        s.dark_mode,
                        s.font_regular,
                        s.font_medium,
                        s.font_micro,
                        s.hist_filter_mode,
                        s.hist_scroll,
                        s.lan_hub.clone(),
                    )
                });
            let _ = dark_mode;
            let t = current_theme();
            let bg_br = CreateSolidBrush(t.surface);
            FillRect(mem_dc, &rc, bg_br);
            DeleteObject(bg_br);

            let mut items: Vec<ClientActivity> = lh_opt
                .as_ref()
                .map(LanHub::list_activities)
                .unwrap_or_default();
            items.reverse();
            match filter_mode {
                1 => items.retain(|a| is_browser_app(&a.app)),
                2 => items.retain(|a| !is_browser_app(&a.app)),
                3 => items.retain(|a| a.flagged),
                _ => {}
            }

            // Kategori Lab: tentukan lab tiap aktivitas (dari data PC terbaru, fallback ke lab saat dicatat)
            let (lab_filter, pc_lab_map, cfg_labs): (String, HashMap<String, String>, Vec<String>) =
                STATE.with(|st| {
                    let s = st.borrow();
                    let mut m = HashMap::new();
                    for r in &s.rows {
                        if !r.lab.trim().is_empty() {
                            m.insert(r.pc.to_ascii_uppercase(), r.lab.clone());
                        }
                    }
                    (s.hist_lab_filter.clone(), m, s.labs.clone())
                });
            for a in items.iter_mut() {
                if let Some(l) = pc_lab_map.get(&a.pc.to_ascii_uppercase()) {
                    a.lab = l.clone();
                } else if a.lab.trim().is_empty() {
                    a.lab = "Umum".to_string();
                }
            }
            if !lab_filter.is_empty() {
                items.retain(|a| a.lab.eq_ignore_ascii_case(&lab_filter));
            }
            // Urutkan per kategori lab (mengikuti urutan daftar lab), terbaru di atas dalam tiap lab
            let lab_rank = |l: &str| -> usize {
                cfg_labs
                    .iter()
                    .position(|x| x.eq_ignore_ascii_case(l))
                    .unwrap_or(usize::MAX)
            };
            items.sort_by(|a, b| {
                lab_rank(&a.lab)
                    .cmp(&lab_rank(&b.lab))
                    .then_with(|| a.lab.to_ascii_lowercase().cmp(&b.lab.to_ascii_lowercase()))
                    .then_with(|| b.timestamp.cmp(&a.timestamp))
            });
            // Susun baris: header kategori lab + item
            let mut entries: Vec<(Option<(String, usize, usize)>, Option<ClientActivity>)> = Vec::new();
            let mut idx_i = 0;
            while idx_i < items.len() {
                let lab_n = items[idx_i].lab.clone();
                let mut j = idx_i;
                let mut flagged_n = 0;
                while j < items.len() && items[j].lab.eq_ignore_ascii_case(&lab_n) {
                    if items[j].flagged {
                        flagged_n += 1;
                    }
                    j += 1;
                }
                entries.push((Some((lab_n, j - idx_i, flagged_n)), None));
                for it in &items[idx_i..j] {
                    entries.push((None, Some(it.clone())));
                }
                idx_i = j;
            }

            let hdr_h = scale(34);
            let hdr_rc = Rect {
                left: scale(10),
                top: scale(6),
                right: cw - scale(10),
                bottom: scale(6) + hdr_h,
            };
            draw_rounded_box(mem_dc, hdr_rc, scale(8), t.surface_alt, None);

            let lw = (hdr_rc.right - hdr_rc.left).max(100);
            let cols = [
                ("WAKTU WIB", 0, lw * 12 / 100),
                ("KOMPUTER", lw * 12 / 100, lw * 15 / 100),
                ("APLIKASI", lw * 27 / 100, lw * 16 / 100),
                ("JUDUL JENDELA / TAB BROWSER", lw * 43 / 100, lw * 44 / 100),
                ("STATUS", lw * 87 / 100, lw * 13 / 100),
            ];
            SelectObject(mem_dc, f_micro);
            SetTextColor(mem_dc, t.muted);
            for (ct, cx, cw_c) in cols {
                let mut cr = Rect {
                    left: hdr_rc.left + cx + scale(10),
                    top: hdr_rc.top,
                    right: hdr_rc.left + cx + cw_c - scale(8),
                    bottom: hdr_rc.bottom,
                };
                DrawTextW(
                    mem_dc,
                    wide(ct).as_ptr(),
                    -1,
                    &mut cr,
                    DT_LEFT | DT_VCENTER | DT_SINGLELINE,
                );
            }

            let row_h = scale(38);
            let list_top = hdr_rc.bottom + scale(6);
            let vis_rows = ((ch - list_top - scale(8)) / row_h).max(1) as usize;
            let max_scroll = entries.len().saturating_sub(vis_rows);
            let scroll = scroll_req.min(max_scroll);
            if scroll != scroll_req {
                STATE.with(|st| st.borrow_mut().hist_scroll = scroll);
            }

            if items.is_empty() {
                SelectObject(mem_dc, f_reg);
                SetTextColor(mem_dc, t.muted);
                let mut re = Rect {
                    left: hdr_rc.left + scale(10),
                    top: list_top + scale(28),
                    right: hdr_rc.right - scale(10),
                    bottom: list_top + scale(80),
                };
                let empty_msg = match filter_mode {
                    1 => "Belum ada aktivitas Website/Browser (Chrome/Edge/Firefox) yang tercatat.",
                    2 => "Belum ada aktivitas Aplikasi desktop non-browser yang tercatat.",
                    3 => "Tidak ada aktivitas peringatan (YouTube/Game/Sosmed) yang terdeteksi.",
                    _ => "Belum ada riwayat aktivitas klien. Pastikan Agent sudah berjalan & otomatis diperbarui (OTA) — setiap aplikasi atau tab browser yang dibuka siswa akan otomatis tercatat di sini.",
                };
                DrawTextW(
                    mem_dc,
                    wide(empty_msg).as_ptr(),
                    -1,
                    &mut re,
                    DT_LEFT | 0x0010,
                );
            } else {
                for (vi, entry) in entries.iter().skip(scroll).take(vis_rows).enumerate() {
                    let y = list_top + vi as i32 * row_h;
                    let rrc = Rect {
                        left: hdr_rc.left,
                        top: y,
                        right: hdr_rc.right,
                        bottom: y + row_h - scale(4),
                    };
                    if let Some((ref lab_n, cnt, flg)) = entry.0 {
                        // Header kategori lab
                        draw_rounded_box(mem_dc, rrc, scale(8), t.pale, None);
                        let tile = Rect {
                            left: rrc.left + scale(10),
                            top: rrc.top + scale(8),
                            right: rrc.left + scale(14),
                            bottom: rrc.bottom - scale(8),
                        };
                        draw_rounded_box(mem_dc, tile, scale(2), t.blue, None);
                        SelectObject(mem_dc, f_med);
                        SetTextColor(mem_dc, t.text);
                        let mut hr = Rect {
                            left: rrc.left + scale(24),
                            top: rrc.top,
                            right: rrc.right - scale(12),
                            bottom: rrc.bottom,
                        };
                        let hdr_txt = if flg > 0 {
                            format!("{lab_n}   ·   {cnt} aktivitas   ·   {flg} peringatan")
                        } else {
                            format!("{lab_n}   ·   {cnt} aktivitas")
                        };
                        DrawTextW(
                            mem_dc,
                            wide(&hdr_txt).as_ptr(),
                            -1,
                            &mut hr,
                            DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS,
                        );
                        continue;
                    }
                    let Some(ref act) = entry.1 else {
                        continue;
                    };
                    if vi % 2 == 1 {
                        draw_rounded_box(mem_dc, rrc, scale(8), t.surface_alt, None);
                    }
                    let waktu = format_timestamp_utc_offset(act.timestamp, 7 * 3600);

                    // Col 0: Waktu
                    SelectObject(mem_dc, f_micro);
                    SetTextColor(mem_dc, t.muted);
                    let mut c0 = Rect {
                        left: rrc.left + cols[0].1 + scale(10),
                        top: rrc.top,
                        right: rrc.left + cols[0].1 + cols[0].2 - scale(6),
                        bottom: rrc.bottom,
                    };
                    DrawTextW(
                        mem_dc,
                        wide(&waktu).as_ptr(),
                        -1,
                        &mut c0,
                        DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS,
                    );

                    // Col 1: Komputer
                    SelectObject(mem_dc, f_med);
                    SetTextColor(mem_dc, t.text);
                    let mut c1 = Rect {
                        left: rrc.left + cols[1].1 + scale(10),
                        top: rrc.top,
                        right: rrc.left + cols[1].1 + cols[1].2 - scale(6),
                        bottom: rrc.bottom,
                    };
                    DrawTextW(
                        mem_dc,
                        wide(&act.pc).as_ptr(),
                        -1,
                        &mut c1,
                        DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS,
                    );

                    // Col 2: Aplikasi
                    SelectObject(mem_dc, f_reg);
                    SetTextColor(mem_dc, t.blue);
                    let mut c2 = Rect {
                        left: rrc.left + cols[2].1 + scale(10),
                        top: rrc.top,
                        right: rrc.left + cols[2].1 + cols[2].2 - scale(6),
                        bottom: rrc.bottom,
                    };
                    DrawTextW(
                        mem_dc,
                        wide(&act.app).as_ptr(),
                        -1,
                        &mut c2,
                        DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS,
                    );

                    // Col 3: Judul Jendela / Tab Browser
                    SelectObject(mem_dc, f_reg);
                    SetTextColor(mem_dc, t.text);
                    let mut c3 = Rect {
                        left: rrc.left + cols[3].1 + scale(10),
                        top: rrc.top,
                        right: rrc.left + cols[3].1 + cols[3].2 - scale(8),
                        bottom: rrc.bottom,
                    };
                    DrawTextW(
                        mem_dc,
                        wide(&act.title).as_ptr(),
                        -1,
                        &mut c3,
                        DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS,
                    );

                    // Col 4: Status Badge
                    let (bbg, bfg, btxt) = if act.flagged {
                        (t.red_bg, t.red, "Peringatan")
                    } else {
                        (t.green_bg, t.green, "Normal")
                    };
                    let brc = Rect {
                        left: rrc.left + cols[4].1 + scale(8),
                        top: rrc.top + scale(6),
                        right: (rrc.left + cols[4].1 + scale(96)).min(rrc.right - scale(8)),
                        bottom: rrc.bottom - scale(6),
                    };
                    draw_rounded_box(mem_dc, brc, scale(6), bbg, None);
                    SelectObject(mem_dc, f_micro);
                    SetTextColor(mem_dc, bfg);
                    let mut bt = brc;
                    DrawTextW(
                        mem_dc,
                        wide(btxt).as_ptr(),
                        -1,
                        &mut bt,
                        DT_CENTER | DT_VCENTER | DT_SINGLELINE,
                    );
                }
            }

            BitBlt(hdc, 0, 0, cw, ch, mem_dc, 0, 0, SRCCOPY);
            SelectObject(mem_dc, old_bmp);
            DeleteObject(mem_bmp);
            DeleteDC(mem_dc);
            EndPaint(w, &ps);
            0
        }
        _ => DefWindowProcW(w, msg, wp, lp),
    }
}

fn export_activities_csv(w: H) {
    let items = STATE
        .with(|st| st.borrow().lan_hub.clone())
        .map(|lh| LanHub::list_activities(&lh))
        .unwrap_or_default();
    if items.is_empty() {
        dialog(
            w,
            "Belum ada data riwayat aktivitas klien untuk diekspor.",
            0x30,
        );
        return;
    }
    let out_dir = std::env::var_os("USERPROFILE")
        .map(|p| PathBuf::from(p).join("Documents"))
        .unwrap_or_else(|| local("InksLab"));
    let _ = fs::create_dir_all(&out_dir);
    let out_file = out_dir.join(format!("InksLab-Riwayat-Klien-{}.csv", now()));
    let mut csv = String::from("Waktu_WIB,Lab,Komputer,Aplikasi,Judul_Jendela_Atau_Tab,Status\r\n");
    for a in items.iter().rev() {
        let waktu = format_timestamp_utc_offset(a.timestamp, 7 * 3600);
        let esc = |s: &str| format!("\"{}\"", s.replace('"', "\"\""));
        let st_lbl = if a.flagged { "Peringatan" } else { "Normal" };
        csv.push_str(&format!(
            "{},{},{},{},{},{}\r\n",
            esc(&waktu),
            esc(&a.lab),
            esc(&a.pc),
            esc(&a.app),
            esc(&a.title),
            esc(st_lbl)
        ));
    }
    match fs::write(&out_file, csv.as_bytes()) {
        Ok(()) => {
            dialog(
                w,
                &format!(
                    "Riwayat aktivitas ({} catatan) berhasil diekspor ke:\n{}",
                    items.len(),
                    out_file.display()
                ),
                0x40,
            );
        }
        Err(e) => {
            dialog(w, &format!("Gagal menyimpan CSV riwayat:\n{e}"), 0x30);
        }
    }
}

fn is_browser_app(app: &str) -> bool {
    let low = app.to_ascii_lowercase();
    [
        "chrome", "msedge", "firefox", "brave", "opera", "vivaldi", "iexplore",
    ]
    .iter()
    .any(|b| low.contains(b))
}

fn hist_filter_label(mode: u8) -> &'static str {
    match mode {
        1 => "Aktivitas Website",
        2 => "Aktivitas Aplikasi",
        3 => "Hanya Peringatan",
        _ => "Semua Aktivitas",
    }
}

fn record_audit_log(action: &str) {
    let ts = format_timestamp_utc_offset(now(), 7 * 3600);
    let line = format!("[{ts} WIB] {action}");
    STATE.with(|st| {
        let mut s = st.borrow_mut();
        s.audit_logs.push(line.clone());
        if s.audit_logs.len() > 250 {
            let ex = s.audit_logs.len() - 250;
            s.audit_logs.drain(0..ex);
        }
    });
    let dir = local("InksLab");
    let _ = fs::create_dir_all(&dir);
    if let Ok(mut f) = fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(dir.join("InksLab-Audit.log"))
    {
        use std::io::Write;
        let _ = writeln!(f, "{line}");
    }
}

fn open_app_control_modal(w: H) {
    let sel_pc = selected_record().filter(|r| r.is_online).map(|r| r.pc);
    let sub = if let Some(ref pc) = sel_pc {
        format!("Target: {pc} (PC terpilih). Kosongkan pilihan untuk mengirim ke semua PC Online.")
    } else {
        "Target: Seluruh PC Online di laboratorium.".to_string()
    };
    let (res, app_input, _, _) = show_custom_modal(
        w,
        ModalKind::SendMessage,
        "Kelola Aplikasi Klien",
        &sub,
        &[(
            "Nama Aplikasi / Proses (.exe)",
            "",
            "Contoh: chrome.exe, roblox, notepad.exe, calc.exe, code",
            false,
        )],
        "Tutup Paksa (Kill)",
        Some("Jalankan Aplikasi"),
        "Batal",
        "",
    );
    let app_name = app_input.trim();
    if (res != 1 && res != 2) || app_name.is_empty() {
        return;
    }
    let (lh_opt, online_pcs) = STATE.with(|st| {
        let s = st.borrow();
        (
            s.lan_hub.clone(),
            s.rows
                .iter()
                .filter(|r| r.is_online)
                .map(|r| r.pc.clone())
                .collect::<Vec<_>>(),
        )
    });
    let Some(lh) = lh_opt else {
        return;
    };
    let targets: Vec<String> = if let Some(pc) = sel_pc {
        vec![pc]
    } else {
        online_pcs
    };
    if targets.is_empty() {
        dialog(w, "Belum ada PC klien yang Online.", 0x30);
        return;
    }
    let action_code = if res == 1 { "KILLAPP" } else { "RUNAPP" };
    let action_desc = if res == 1 { "Tutup paksa" } else { "Jalankan" };
    for pc in &targets {
        LanHub::enqueue_command(&lh, pc, action_code, app_name);
    }
    record_audit_log(&format!(
        "{action_desc} aplikasi '{app_name}' pada {} PC",
        targets.len()
    ));
    dialog(
        w,
        &format!(
            "Perintah '{action_desc} {app_name}' telah dikirim ke {} PC Online.",
            targets.len()
        ),
        0x40,
    );
}

fn open_schedule_modal(w: H) {
    let (cur_t, cur_a) = STATE.with(|st| {
        let s = st.borrow();
        (s.sched_time.clone(), s.sched_action.clone())
    });
    let (res, t_in, a_in, _) = show_custom_modal(
        w,
        ModalKind::SendMessage,
        "Penjadwalan Otomatis Harian",
        "Atur jadwal otomatis harian (WIB) untuk seluruh PC Online di laboratorium.",
        &[
            (
                "Jam Eksekusi (HH:MM WIB, kosongkan untuk nonaktif)",
                &cur_t,
                "Contoh: 16:00 atau 17:30",
                false,
            ),
            (
                "Aksi Otomatis (SHUTDOWN / RESTART / LOCK)",
                if cur_a.is_empty() { "SHUTDOWN" } else { &cur_a },
                "Ketik: SHUTDOWN, RESTART, atau LOCK",
                false,
            ),
        ],
        "Simpan Jadwal",
        Some("Nonaktifkan"),
        "Batal",
        "",
    );
    if res == 2 {
        STATE.with(|st| {
            let mut s = st.borrow_mut();
            s.sched_time.clear();
        });
        record_audit_log("Penjadwalan otomatis dinonaktifkan");
        dialog(w, "Penjadwalan otomatis harian dinonaktifkan.", 0x40);
        return;
    }
    if res != 1 {
        return;
    }
    let clean_t = t_in.trim().to_string();
    if clean_t.is_empty() {
        STATE.with(|st| st.borrow_mut().sched_time.clear());
        record_audit_log("Penjadwalan otomatis dikosongkan (nonaktif)");
        dialog(w, "Penjadwalan otomatis dinonaktifkan.", 0x40);
        return;
    }
    let valid_t = clean_t.len() == 5
        && clean_t.as_bytes()[2] == b':'
        && clean_t[..2].parse::<u32>().map(|h| h < 24).unwrap_or(false)
        && clean_t[3..].parse::<u32>().map(|m| m < 60).unwrap_or(false);
    if !valid_t {
        dialog(w, "Format jam harus HH:MM (contoh: 16:00).", 0x30);
        return;
    }
    let act_up = a_in.trim().to_ascii_uppercase();
    let final_act = match act_up.as_str() {
        "RESTART" => "RESTART".to_string(),
        "LOCK" => "LOCK".to_string(),
        _ => "SHUTDOWN".to_string(),
    };
    STATE.with(|st| {
        let mut s = st.borrow_mut();
        s.sched_time = clean_t.clone();
        s.sched_action = final_act.clone();
        s.sched_last_day = 0;
    });
    record_audit_log(&format!(
        "Jadwal otomatis disetel: {final_act} setiap jam {clean_t} WIB"
    ));
    dialog(
        w,
        &format!("Jadwal otomatis aktif!\n\nAksi: {final_act} (semua PC Online)\nJam: {clean_t} WIB setiap hari selama InksLab.exe aktif."),
        0x40,
    );
}

fn show_hw_changes_dialog(w: H) {
    let list = STATE.with(|st| st.borrow().hw_changes.clone());
    if list.is_empty() {
        dialog(
            w,
            "Belum ada perubahan hardware atau status perangkat yang tercatat pada sesi ini.\n\nPerubahan seperti Keyboard/Mouse terlepas, RAM berubah, atau PC Online/Offline akan otomatis direkam di sini.",
            0x40,
        );
        return;
    }
    let recent: Vec<String> = list.iter().rev().take(18).cloned().collect();
    let msg = format!(
        "Riwayat Perubahan Hardware & Perangkat ({} total, 18 terbaru):\n\n{}",
        list.len(),
        recent.join("\n")
    );
    dialog(w, &msg, 0x40);
}

fn show_audit_log_dialog(w: H) {
    let logs = STATE.with(|st| st.borrow().audit_logs.clone());
    let body = if logs.is_empty() {
        "Belum ada aksi admin yang tercatat pada sesi ini.\nFile log permanen tersimpan di folder %LOCALAPPDATA%\\InksLab.".to_string()
    } else {
        let recent: Vec<String> = logs.iter().rev().take(18).cloned().collect();
        format!(
            "Audit Log Aksi Admin ({} entri sesi ini, 18 terbaru):\n\n{}",
            logs.len(),
            recent.join("\n")
        )
    };
    if dialog(
        w,
        &format!("{body}\n\nBuka folder file Audit Log & Log Daya lengkap?"),
        0x44,
    ) == 6
    {
        let dir = local("InksLab");
        let _ = fs::create_dir_all(&dir);
        unsafe {
            ShellExecuteW(
                w,
                wide("open").as_ptr(),
                wide(&dir.to_string_lossy()).as_ptr(),
                0,
                0,
                1,
            );
        }
    }
}

fn open_rename_current_lab_modal(w: H) {
    let (is_super, old_lab) = STATE.with(|st| {
        let s = st.borrow();
        (s.current_role == "SUPERADMIN", s.selected_lab.clone())
    });
    if !is_super {
        dialog(w, "Hanya Superadmin yang dapat mengganti nama Lab.", 0x30);
        return;
    }
    if old_lab.is_empty() {
        open_manage_labs_modal(w);
        return;
    }
    let (res, new_name_raw, _, _) = show_custom_modal(
        w,
        ModalKind::SendMessage,
        "Ganti Nama Laboratorium",
        &format!(
            "Ubah nama '{old_lab}' — otomatis memperbarui akun Guru & seluruh PC siswa di lab ini."
        ),
        &[(
            "Nama Laboratorium Baru",
            &old_lab,
            "Contoh: Lab TKJ 1 / Lab RPL 1...",
            false,
        )],
        "Simpan Nama",
        None,
        "Batal",
        "",
    );
    let new_lab = new_name_raw
        .trim()
        .replace(['|', ',', ';', '\r', '\n'], " ");
    let new_lab = new_lab.trim().to_string();
    if res != 1 || new_lab.is_empty() || new_lab == old_lab {
        return;
    }
    let (labs_ser, cfg_clone, ph_opt, lh_opt, pcs_in_lab) = STATE.with(|st| {
        let mut s = st.borrow_mut();
        for item in &mut s.admin_cfg.lab_list {
            if item.eq_ignore_ascii_case(&old_lab) {
                *item = new_lab.clone();
            }
        }
        if s.admin_cfg.lab_name.eq_ignore_ascii_case(&old_lab) {
            s.admin_cfg.lab_name = new_lab.clone();
        }
        for u in &mut s.admin_cfg.users {
            if u.assigned_lab.eq_ignore_ascii_case(&old_lab) {
                u.assigned_lab = new_lab.clone();
            }
        }
        let _ = s.admin_cfg.save();
        s.selected_lab = new_lab.clone();
        let pcs: Vec<String> = s
            .rows
            .iter()
            .filter(|r| r.is_online && r.lab.eq_ignore_ascii_case(&old_lab))
            .map(|r| r.pc.clone())
            .collect();
        (
            s.admin_cfg.labs_serialized(),
            s.admin_cfg.clone(),
            s.portal_hub.clone(),
            s.lan_hub.clone(),
            pcs,
        )
    });
    if let Some(lh) = lh_opt {
        for pc in &pcs_in_lab {
            LanHub::enqueue_command(&lh, pc, "SETLAB", &new_lab);
        }
    }
    if let Some(ph) = ph_opt {
        if let Some(tpl) = locate_agent_template() {
            let all_ips = detect_all_local_ipv4();
            let host = if !all_ips.is_empty() {
                all_ips.join(",")
            } else {
                cfg_clone.master_host_hint.clone()
            };
            set_installer_source(
                &ph,
                tpl,
                ClientBundleConfig {
                    lab_name: labs_ser,
                    secret_key: cfg_clone.secret_key,
                    master_host: host,
                    shared_folder: cfg_clone.shared_folder,
                    tcp_port: CONTROL_PORT,
                },
            );
        }
    }
    set_text(w, ID_LAB_DROP_BTN, &new_lab);
    record_audit_log(&format!("Mengganti nama Lab '{old_lab}' -> '{new_lab}'"));
    refresh(w, false);
    layout(w);
    dialog(
        w,
        &format!(
            "Nama Lab berhasil diubah menjadi '{new_lab}'!\nDisinkronkan ke {} PC siswa online & akun Guru terkait.",
            pcs_in_lab.len()
        ),
        0x40,
    );
}

fn open_manage_labs_modal(w: H) {
    let (is_super, cur_spec) = STATE.with(|st| {
        let s = st.borrow();
        (
            s.current_role == "SUPERADMIN",
            s.admin_cfg.lab_list.join(", "),
        )
    });
    if !is_super {
        dialog(
            w,
            "Hanya Superadmin yang dapat mengubah jumlah atau daftar Lab.",
            0x30,
        );
        return;
    }
    let (res, spec, _, _) = show_custom_modal(
        w,
        ModalKind::SendMessage,
        "Atur Jumlah / Daftar Laboratorium",
        "Ketik angka jumlah lab (mis. 7) atau daftar nama lab dipisah koma (mis. Lab TKJ 1, Lab RPL 1)",
        &[(
            "Jumlah Lab atau Daftar Nama Lab",
            &cur_spec,
            "Contoh: 7  atau  Lab 1, Lab 2, Lab 3, Lab 4, Lab 5, Lab 6, Lab 7",
            false,
        )],
        "Simpan Daftar Lab",
        None,
        "Batal",
        "",
    );
    if res != 1 || spec.trim().is_empty() {
        return;
    }
    let new_labs = parse_labs_spec(&spec);
    let (labs_ser, cfg_clone, ph_opt) = STATE.with(|st| {
        let mut s = st.borrow_mut();
        s.admin_cfg.lab_list = new_labs.clone();
        if let Some(first) = new_labs.first() {
            s.admin_cfg.lab_name = first.clone();
        }
        let _ = s.admin_cfg.save();
        (
            s.admin_cfg.labs_serialized(),
            s.admin_cfg.clone(),
            s.portal_hub.clone(),
        )
    });
    // Perbarui daftar lab di installer /install secara otomatis
    if let Some(ph) = ph_opt {
        if let Some(tpl) = locate_agent_template() {
            let all_ips = detect_all_local_ipv4();
            let host = if !all_ips.is_empty() {
                all_ips.join(",")
            } else {
                cfg_clone.master_host_hint.clone()
            };
            set_installer_source(
                &ph,
                tpl,
                ClientBundleConfig {
                    lab_name: labs_ser,
                    secret_key: cfg_clone.secret_key,
                    master_host: host,
                    shared_folder: cfg_clone.shared_folder,
                    tcp_port: CONTROL_PORT,
                },
            );
        }
    }
    record_audit_log(&format!("Memperbarui daftar Lab ({} lab)", new_labs.len()));
    refresh(w, false);
    layout(w);
    dialog(
        w,
        &format!(
            "Daftar Lab berhasil diperbarui ({} lab):\n{}",
            new_labs.len(),
            new_labs.join(", ")
        ),
        0x40,
    );
}

fn show_users_dialog(w: H) {
    let (is_super, users, labs_hint) = STATE.with(|st| {
        let s = st.borrow();
        (
            s.current_role == "SUPERADMIN",
            s.admin_cfg.users.clone(),
            s.admin_cfg.lab_list.join(", "),
        )
    });
    if !is_super {
        dialog(
            w,
            "Hanya Superadmin yang dapat mengelola akun & peran pengguna.",
            0x30,
        );
        return;
    }
    let acc_list = if users.is_empty() {
        "• admin  →  SUPERADMIN (Semua Lab)\n(Belum ada akun Teknisi Lab / Guru Lab tambahan)"
            .to_string()
    } else {
        let mut lines = vec!["• admin  →  SUPERADMIN (Semua Lab)".to_string()];
        for u in &users {
            let scope = if u.role == "GURU" {
                format!("Lab: {}", u.assigned_lab)
            } else {
                "Semua Lab".to_string()
            };
            lines.push(format!("• {}  →  {} ({})", u.username, u.role, scope));
        }
        lines.join("\n")
    };
    let act = dialog_actions(
        w,
        "Kelola Akun (Superadmin / Teknisi / Guru Lab)",
        &format!(
            "Daftar Akun Terdaftar:\n{acc_list}\n\n\
             • SUPERADMIN : Akses penuh semua lab & pengaturan inti\n\
             • TEKNISI    : Semua lab (diagnostik, remote, daya, OTA)\n\
             • GURU       : Terkunci hanya pada 1 lab miliknya"
        ),
        0,
        "Tambah Akun",
        "Hapus Akun",
        "Tutup",
    );
    if act == 1 {
        let (res, uname, pwd, role_spec) = show_custom_modal(
            w,
            ModalKind::SetupAdmin,
            "Tambah Akun Teknisi / Guru Lab",
            &format!("Lab tersedia: {labs_hint}"),
            &[
                (
                    "Username Baru",
                    "",
                    "Contoh: teknisi1 atau guru_lab1",
                    false,
                ),
                (
                    "Password (minimal 4 karakter)",
                    "",
                    "Password akun...",
                    true,
                ),
                (
                    "Peran: ketik TEKNISI  atau  GURU:<NamaLab>",
                    "GURU:Lab 1",
                    "Contoh: TEKNISI  atau  GURU:Lab 1",
                    false,
                ),
            ],
            "Simpan Akun",
            None,
            "Batal",
            "",
        );
        if res == 1 && !uname.trim().is_empty() && pwd.len() >= 4 {
            let r_trim = role_spec.trim();
            let (role, assigned) = if r_trim.eq_ignore_ascii_case("TEKNISI") {
                ("TEKNISI".to_string(), String::new())
            } else if let Some((_, lb)) = r_trim.split_once(':') {
                ("GURU".to_string(), lb.trim().to_string())
            } else {
                ("GURU".to_string(), r_trim.to_string())
            };
            let salt = generate_lab_key();
            let pw_hash = hash_password(&salt, &pwd);
            STATE.with(|st| {
                let mut s = st.borrow_mut();
                s.admin_cfg
                    .users
                    .retain(|u| !u.username.eq_ignore_ascii_case(uname.trim()));
                s.admin_cfg.users.push(UserAccount {
                    username: uname.trim().to_string(),
                    role: role.clone(),
                    assigned_lab: assigned.clone(),
                    salt,
                    pw_hash,
                });
                let _ = s.admin_cfg.save();
            });
            record_audit_log(&format!("Menambah akun {} ({role})", uname.trim()));
            dialog(
                w,
                &format!("Akun '{}' ({role}) berhasil ditambahkan!", uname.trim()),
                0x40,
            );
        }
    } else if act == 2 {
        let (res, uname, _, _) = show_custom_modal(
            w,
            ModalKind::SendMessage,
            "Hapus Akun Operator / Guru Lab",
            "Masukkan username yang ingin dihapus (akun Superadmin utama tidak dapat dihapus).",
            &[("Username yang Dihapus", "", "Contoh: guru_lab1", false)],
            "Hapus Akun",
            None,
            "Batal",
            "",
        );
        if res == 1 && !uname.trim().is_empty() {
            STATE.with(|st| {
                let mut s = st.borrow_mut();
                s.admin_cfg
                    .users
                    .retain(|u| !u.username.eq_ignore_ascii_case(uname.trim()));
                let _ = s.admin_cfg.save();
            });
            record_audit_log(&format!("Menghapus akun {}", uname.trim()));
            dialog(
                w,
                &format!("Akun '{}' berhasil dihapus.", uname.trim()),
                0x40,
            );
        }
    }
}

fn show_about_dialog(w: H) {
    let (udp_ok, tcp_ok, ota_sha, port, ip) = STATE.with(|st| {
        let s = st.borrow();
        let (u, t, sha) = s
            .lan_hub
            .as_ref()
            .and_then(|lh| {
                lh.lock().ok().map(|g| {
                    (
                        g.udp_listening,
                        g.tcp_listening,
                        g.latest_agent_sha256.clone(),
                    )
                })
            })
            .unwrap_or((false, false, String::new()));
        let (p, i) = s
            .portal_hub
            .as_ref()
            .and_then(|ph| ph.lock().ok().map(|g| (g.active_port, g.local_ip.clone())))
            .unwrap_or((8080, "127.0.0.1".to_string()));
        (u, t, sha, p, i)
    });
    let sha_short = if ota_sha.len() >= 12 {
        &ota_sha[..12]
    } else {
        "-"
    };
    let msg = format!(
        "InksLab v2.0 PRO by Inkscod — Sistem Manajemen Laboratorium Komputer\n\n\
         • Pengembang     : Inkscod\n\
         • Arsitektur     : Native Rust + Win32 Windows x64 (Zero Dependency)\n\
         • Keamanan LAN   : Enkripsi & Autentikasi HMAC-SHA256\n\
         • UDP Discovery  : Port 47821 ({})\n\
         • TCP Control/OTA: Port 47822 ({})\n\
         • Portal Web     : http://{ip}:{port} (Tugas, Materi & /install)\n\
         • Auto-Update OTA: Aktif (Agent SHA: {sha_short})\n\
         • Windows Firewall: {}\n\n\
         Seluruh 21 modul Manajemen, Diagnostik, Aktivitas, dan Sistem aktif.",
        if udp_ok { "Aktif" } else { "Standby" },
        if tcp_ok { "Aktif" } else { "Standby" },
        if is_firewall_configured() {
            "Terbuka (OK)"
        } else {
            "Belum dikonfigurasi"
        }
    );
    dialog(w, &msg, 0x40);
}

#[allow(dead_code)]
#[derive(Clone, Copy)]
enum SbRow {
    PrimaryItem {
        label: &'static str,
        icon: UiIcon,
        cmd_id: i32,
        page_match: u8,
    },
    Section(&'static str),
    Group {
        idx: usize,
        label: &'static str,
        icon: UiIcon,
    },
    SubItem {
        label: &'static str,
        icon: UiIcon,
        cmd_id: i32,
        page_match: u8,
        hist_mode: Option<u8>,
    },
}

fn build_sidebar_rows(_exp: [bool; 5]) -> Vec<SbRow> {
    vec![
        SbRow::PrimaryItem {
            label: "Dashboard",
            icon: UiIcon::Dashboard,
            cmd_id: ID_NAV_DASH,
            page_match: 0,
        },
        SbRow::Section("KELOLA LAB"),
        SbRow::PrimaryItem {
            label: "Ruang Lab",
            icon: UiIcon::Monitor,
            cmd_id: ID_NAV_DEVICES,
            page_match: 1,
        },
        SbRow::PrimaryItem {
            label: "Tugas & Materi",
            icon: UiIcon::Globe,
            cmd_id: ID_NAV_PORTAL,
            page_match: 3,
        },
        SbRow::Section("PENGAWASAN & SISTEM"),
        SbRow::PrimaryItem {
            label: "Riwayat Aktivitas",
            icon: UiIcon::Activity,
            cmd_id: ID_NAV_HISTORY,
            page_match: 6,
        },
        SbRow::PrimaryItem {
            label: "Pengaturan",
            icon: UiIcon::Settings,
            cmd_id: ID_NAV_SYSTEM,
            page_match: 4,
        },
    ]
}

fn sb_row_height(row: SbRow) -> i32 {
    match row {
        SbRow::PrimaryItem { .. } => scale(44),
        SbRow::Section(_) => scale(30),
        SbRow::Group { .. } => scale(38),
        SbRow::SubItem { .. } => scale(34),
    }
}

fn sb_hit_test(y_click: i32, scroll: i32, rows: &[SbRow]) -> Option<usize> {
    let mut y = scale(10) - scroll;
    for (idx, row) in rows.iter().enumerate() {
        let rh = sb_row_height(*row);
        if y_click >= y && y_click < y + rh {
            return if matches!(row, SbRow::Section(_)) {
                None
            } else {
                Some(idx)
            };
        }
        y += rh;
    }
    None
}

unsafe extern "system" fn sidebar_canvas_proc(w: H, msg: u32, wp: usize, lp: H) -> H {
    match msg {
        WM_ERASEBKGND => 1,
        WM_MOUSEWHEEL => {
            let delta = ((wp >> 16) as u16) as i16;
            let mut rc = Rect::default();
            GetClientRect(w, &mut rc);
            let ch = (rc.bottom - rc.top).max(1);
            let exp = STATE.with(|st| st.borrow().sb_expanded);
            let rows = build_sidebar_rows(exp);
            let total_h: i32 = rows.iter().map(|r| sb_row_height(*r)).sum::<i32>() + scale(24);
            let max_sc = (total_h - ch).max(0);
            let step = scale(36);
            STATE.with(|st| {
                let mut s = st.borrow_mut();
                let next = if delta > 0 {
                    s.sb_scroll - step
                } else {
                    s.sb_scroll + step
                };
                s.sb_scroll = next.clamp(0, max_sc);
            });
            InvalidateRect(w, 0, 0);
            0
        }
        WM_MOUSEMOVE => {
            let my = ((lp >> 16) & 0xFFFF) as i16 as i32;
            let (exp, sc, prev) = STATE.with(|st| {
                let s = st.borrow();
                (s.sb_expanded, s.sb_scroll, s.sb_hover_idx)
            });
            let rows = build_sidebar_rows(exp);
            let hit = sb_hit_test(my, sc, &rows);
            if hit != prev {
                STATE.with(|st| st.borrow_mut().sb_hover_idx = hit);
                InvalidateRect(w, 0, 0);
            }
            0
        }
        WM_LBUTTONDOWN => {
            let my = ((lp >> 16) & 0xFFFF) as i16 as i32;
            let (exp, sc, main_w) = STATE.with(|st| {
                let s = st.borrow();
                (s.sb_expanded, s.sb_scroll, s.main_hwnd)
            });
            let rows = build_sidebar_rows(exp);
            if let Some(idx) = sb_hit_test(my, sc, &rows) {
                match rows[idx] {
                    SbRow::Group { idx: gidx, .. } => {
                        STATE.with(|st| {
                            let mut s = st.borrow_mut();
                            s.sb_expanded[gidx] = !s.sb_expanded[gidx];
                        });
                        InvalidateRect(w, 0, 0);
                    }
                    SbRow::PrimaryItem { cmd_id, .. } | SbRow::SubItem { cmd_id, .. } => {
                        if main_w != 0 {
                            command(main_w, cmd_id, 0);
                        }
                        InvalidateRect(w, 0, 0);
                    }
                    SbRow::Section(_) => {}
                }
            }
            0
        }
        WM_PAINT => {
            let mut ps = std::mem::zeroed::<PaintStruct>();
            let hdc = BeginPaint(w, &mut ps);
            let mut rc = Rect::default();
            GetClientRect(w, &mut rc);
            let cw = (rc.right - rc.left).max(1);
            let ch = (rc.bottom - rc.top).max(1);

            let mem_dc = CreateCompatibleDC(hdc);
            let mem_bmp = CreateCompatibleBitmap(hdc, cw, ch);
            let old_bmp = SelectObject(mem_dc, mem_bmp);
            SetBkMode(mem_dc, 1);

            let (dark, exp, sc_req, hov, active_page, cur_hist_mode, f_reg, f_med, f_micro) = STATE
                .with(|st| {
                    let s = st.borrow();
                    (
                        s.dark_mode,
                        s.sb_expanded,
                        s.sb_scroll,
                        s.sb_hover_idx,
                        s.active_page,
                        s.hist_filter_mode,
                        s.font_regular,
                        s.font_medium,
                        s.font_micro,
                    )
                });
            let _ = dark;
            let t = current_theme();
            let bg_br = CreateSolidBrush(t.surface);
            FillRect(mem_dc, &rc, bg_br);
            DeleteObject(bg_br);

            let rows = build_sidebar_rows(exp);
            let total_h: i32 = rows.iter().map(|r| sb_row_height(*r)).sum::<i32>() + scale(24);
            let max_sc = (total_h - ch).max(0);
            let sc = sc_req.clamp(0, max_sc);
            if sc != sc_req {
                STATE.with(|st| st.borrow_mut().sb_scroll = sc);
            }

            let pad_x = scale(12);
            let mut y = scale(10) - sc;
            for (idx, row) in rows.iter().enumerate() {
                let rh = sb_row_height(*row);
                let is_hov = hov == Some(idx);
                if y + rh >= 0 && y <= ch {
                    match *row {
                        SbRow::PrimaryItem {
                            label,
                            icon,
                            page_match,
                            ..
                        } => {
                            let active = active_page == page_match;
                            let item_rc = Rect {
                                left: pad_x,
                                top: y + scale(2),
                                right: cw - pad_x,
                                bottom: y + rh - scale(2),
                            };
                            if active {
                                draw_rounded_box(mem_dc, item_rc, scale(8), t.pale, None);
                            } else if is_hov {
                                draw_rounded_box(mem_dc, item_rc, scale(8), t.surface_alt, None);
                            }
                            let ibox = scale(28);
                            let ib_rc = Rect {
                                left: item_rc.left + scale(8),
                                top: item_rc.top + (item_rc.bottom - item_rc.top - ibox) / 2,
                                right: item_rc.left + scale(8) + ibox,
                                bottom: item_rc.top
                                    + (item_rc.bottom - item_rc.top - ibox) / 2
                                    + ibox,
                            };
                            if active {
                                draw_rounded_box(mem_dc, ib_rc, scale(6), t.surface, None);
                            }
                            let ic_col = if active { t.blue } else { t.muted };
                            draw_ui_icon(
                                mem_dc,
                                icon,
                                (ib_rc.left + ib_rc.right) / 2,
                                (ib_rc.top + ib_rc.bottom) / 2,
                                ic_col,
                            );
                            SelectObject(mem_dc, if active { f_med } else { f_reg });
                            SetTextColor(mem_dc, if active { t.blue } else { t.text });
                            let mut tr = Rect {
                                left: ib_rc.right + scale(10),
                                top: item_rc.top,
                                right: item_rc.right - scale(8),
                                bottom: item_rc.bottom,
                            };
                            DrawTextW(
                                mem_dc,
                                wide(label).as_ptr(),
                                -1,
                                &mut tr,
                                DT_LEFT | DT_VCENTER | DT_SINGLELINE,
                            );
                        }
                        SbRow::Section(sec) => {
                            SelectObject(mem_dc, f_micro);
                            SetTextColor(mem_dc, t.muted);
                            let mut sr = Rect {
                                left: pad_x + scale(8),
                                top: y + scale(10),
                                right: cw - pad_x,
                                bottom: y + rh,
                            };
                            DrawTextW(
                                mem_dc,
                                wide(sec).as_ptr(),
                                -1,
                                &mut sr,
                                DT_LEFT | DT_VCENTER | DT_SINGLELINE,
                            );
                        }
                        SbRow::Group {
                            idx: gidx,
                            label,
                            icon,
                        } => {
                            let is_open = exp[gidx];
                            let item_rc = Rect {
                                left: pad_x,
                                top: y + scale(2),
                                right: cw - pad_x,
                                bottom: y + rh - scale(2),
                            };
                            if is_hov {
                                draw_rounded_box(mem_dc, item_rc, scale(8), t.surface_alt, None);
                            }
                            let icx = item_rc.left + scale(18);
                            let icy = (item_rc.top + item_rc.bottom) / 2;
                            draw_ui_icon(
                                mem_dc,
                                icon,
                                icx,
                                icy,
                                if is_open { t.text } else { t.muted },
                            );
                            SelectObject(mem_dc, f_med);
                            SetTextColor(mem_dc, t.text);
                            let mut tr = Rect {
                                left: item_rc.left + scale(38),
                                top: item_rc.top,
                                right: item_rc.right - scale(26),
                                bottom: item_rc.bottom,
                            };
                            DrawTextW(
                                mem_dc,
                                wide(label).as_ptr(),
                let next = if cur.is_empty() {
                    labs.first().cloned().unwrap_or_default()
                } else {
                    match labs.iter().position(|l| l.eq_ignore_ascii_case(&cur)) {
                        Some(i) if i + 1 < labs.len() => labs[i + 1].clone(),
                        _ => String::new(),
                    }
                };
                STATE.with(|st| {
                    let mut s = st.borrow_mut();
                    s.hist_lab_filter = next.clone();
                    s.hist_scroll = 0;
                });
                set_text(
                    w,
                    ID_HIST_LAB_BTN,
                    if next.is_empty() { "Semua Lab" } else { &next },
                );
            }
            unsafe {
                let hc = GetDlgItem(w, ID_HIST_CANVAS);
                if hc != 0 {
                    InvalidateRect(hc, 0, 1);
                }
                InvalidateRect(w, 0, 0);
            }
        }
        ID_MENU_APP_CTRL => open_app_control_modal(w),
        ID_MENU_SCHEDULE => open_schedule_modal(w),
        ID_MENU_HW_HIST => show_hw_changes_dialog(w),
        ID_MENU_AUDIT => show_audit_log_dialog(w),
        ID_MENU_USERS => show_users_dialog(w),
        ID_MENU_ABOUT => show_about_dialog(w),
        ID_MENU_GUIDE => show_quick_guide_dialog(w),
        ID_MENU_MOBILE_PWA => show_mobile_pwa_dialog(w),
        ID_BROADCAST_BTN => toggle_screen_broadcast(w),
        id if (ID_BCAST_SRC_BASE..ID_BCAST_SRC_BASE + 16).contains(&id) => {
            let idx = (id - ID_BCAST_SRC_BASE) as usize;
            let chosen = STATE.with(|st| st.borrow().broadcast_sources.get(idx).cloned());
            if let Some((label, hwnd)) = chosen {
                start_screen_broadcast(w, hwnd, &label);
            }
        }
        ID_WEB_BLOCK_BTN => {
            STATE.with(|st| {
                let mut s = st.borrow_mut();
                s.active_page = 4;
                s.settings_subtab = 1;
            });
            let doms = STATE.with(|st| st.borrow().blocked_domains.clone());
            set_text(w, ID_INL_BLOCK_EDIT, &doms);
            layout(w);
        }
        ID_LAB_BACK_ALL => {
            STATE.with(|st| {
                let mut s = st.borrow_mut();
                if s.current_role != "GURU" {
                    s.selected_lab.clear();
                    s.selected_idx = None;
                    s.page_anim = 0.0;
                }
            });
            set_text(w, ID_LAB_DROP_BTN, "Semua lab");
            trigger_anim(w);
            refresh(w, false);
            layout(w);
        }
        ID_SET_MANAGE_LABS => open_manage_labs_modal(w),
        ID_RENAME_LAB_BTN => open_rename_current_lab_modal(w),
        ID_LAB_VIEW_GRID | ID_LAB_VIEW_TABLE | ID_LAB_VIEW_MAP => {
            let mode = (id - ID_LAB_VIEW_GRID) as u8;
            STATE.with(|st| {
                let mut s = st.borrow_mut();
                s.lab_view_mode = mode;
                s.seating_map_mode = mode == 2;
                s.monitor_scroll = 0;
            });
            layout(w);
        }
        ID_LAB_LOCK_ALL => {
            let (lh_opt, pcs) = STATE.with(|st| {
                let s = st.borrow();
                (
                    s.lan_hub.clone(),
                    s.rows
                        .iter()
                        .filter(|r| r.is_online)
                        .map(|r| r.pc.clone())
                        .collect::<Vec<_>>(),
                )
            });
            if let Some(lh) = lh_opt {
                for pc in &pcs {
                    LanHub::enqueue_command(&lh, pc, "LOCK", "Perhatikan layar guru.");
                }
                record_audit_log(&format!("Kunci Layar Massal ke {} PC", pcs.len()));
                dialog(
                    w,
                    &format!("Layar {} PC siswa berhasil dikunci.", pcs.len()),
                    0x40,
                );
            }
        }
        ID_LAB_UNLOCK_ALL => {
            let (lh_opt, pcs) = STATE.with(|st| {
                let s = st.borrow();
                (
                    s.lan_hub.clone(),
                    s.rows
                        .iter()
                        .filter(|r| r.is_online)
                        .map(|r| r.pc.clone())
                        .collect::<Vec<_>>(),
                )
            });
            if let Some(lh) = lh_opt {
                for pc in &pcs {
                    LanHub::enqueue_command(&lh, pc, "UNLOCK", "");
                }
                record_audit_log(&format!("Buka Layar Massal ke {} PC", pcs.len()));
                dialog(
                    w,
                    &format!("Kunci layar pada {} PC siswa telah dibuka.", pcs.len()),
                    0x40,
                );
            }
        }
        ID_PORTAL_SUB_TUGAS | ID_PORTAL_SUB_MATERI => {
            let sub = (id - ID_PORTAL_SUB_TUGAS) as u8;
            STATE.with(|st| st.borrow_mut().portal_subtab = sub);
            layout(w);
        }
        ID_INL_PORTAL_SAVE => {
            let dom_raw = get_text(w, ID_INL_PORTAL_DOM);
            let cls_raw = get_text(w, ID_INL_PORTAL_CLS);
            let dir_raw = get_text(w, ID_INL_PORTAL_DIR);
            let (dom, port) = if let Some((d, p)) = dom_raw.trim().rsplit_once(':') {
                (
                    d.trim().to_string(),
                    p.trim().parse::<u16>().unwrap_or(8080),
                )
            } else {
                (dom_raw.trim().to_string(), 8080)
            };
            let (ph_opt, lh_opt, pcfg, final_dom, online_pcs) = STATE.with(|st| {
                let mut s = st.borrow_mut();
                if !dom.is_empty() {
                    s.admin_cfg.portal_domain = dom;
                }
                s.admin_cfg.portal_port = port;
                if !cls_raw.trim().is_empty() {
                    s.admin_cfg.portal_classes = cls_raw.trim().to_string();
                }
                if !dir_raw.trim().is_empty() {
                    s.admin_cfg.portal_dir = dir_raw.trim().to_string();
                }
                let _ = s.admin_cfg.save();
                let pcs: Vec<String> = s
                    .rows
                    .iter()
                    .filter(|r| r.is_online)
                    .map(|r| r.pc.clone())
                    .collect();
                (
                    s.portal_hub.clone(),
                    s.lan_hub.clone(),
                    portal_config_from_admin(&s.admin_cfg),
                    s.admin_cfg.portal_domain.clone(),
                    pcs,
                )
            });
            if let Some(ph) = ph_opt {
                let _ = start_or_update_portal(ph, pcfg);
            }
            // Petakan domain lokal di PC Guru (hosts) + broadcast HOSTS ke semua PC siswa online
            let local_ip = detect_local_ipv4().unwrap_or_else(|| "127.0.0.1".into());
            let mut local_hosts_ok = false;
            let hosts_path = PathBuf::from(r"C:\Windows\System32\drivers\etc\hosts");
            if let Ok(existing) = fs::read_to_string(&hosts_path) {
                let mut out = String::new();
                for line in existing.lines() {
                    if !line.contains("# InksLab-Portal") && !line.contains("# LabNexa-Portal") {
                        out.push_str(line);
                        out.push_str("\r\n");
                    }
                }
                out.push_str(&format!("127.0.0.1 {final_dom} # InksLab-Portal\r\n"));
                if fs::write(&hosts_path, out).is_ok() {
                    local_hosts_ok = true;
                    let _ = std::process::Command::new("ipconfig")
                        .arg("/flushdns")
                        .spawn();
                }
            }
            if !local_hosts_ok {
                // Minta izin Admin (UAC) otomatis untuk menulis hosts di PC Guru agar domain lokal langsung bisa dibuka
                let ps_cmd = format!(
                    "-NoProfile -WindowStyle Hidden -Command \"$p='C:\\Windows\\System32\\drivers\\etc\\hosts'; $c=(Get-Content $p | Where-Object {{ $_ -notmatch 'InksLab-Portal|LabNexa-Portal' }}); $c += '127.0.0.1 {final_dom} # InksLab-Portal'; Set-Content -Path $p -Value $c -Encoding ascii; ipconfig /flushdns\""
                );
                unsafe {
                    ShellExecuteW(
                        w,
                        wide("runas").as_ptr(),
                        wide("powershell.exe").as_ptr(),
                        wide(&ps_cmd).as_ptr() as usize,
                        0,
                        0,
                    );
                }
            }
            if let Some(lh) = lh_opt {
                let hosts_payload = format!("{final_dom},{local_ip}");
                for pc in &online_pcs {
                    LanHub::enqueue_command(&lh, pc, "HOSTS", &hosts_payload);
                }
            }
            refresh(w, false);
            dialog(
                w,
                &format!(
                    "Pengaturan Portal Tugas berhasil disimpan & domain lokal diterapkan!\n\n\
                     • Domain Lokal : http://{final_dom}:{port}\n\
                     • Alamat IP    : http://{local_ip}:{port}\n\
                     • Disinkron ke : {} PC siswa online",
                    online_pcs.len()
                ),
                0x40,
            );
        }
        ID_SET_SUB_INSTALL | ID_SET_SUB_BLOCK | ID_SET_SUB_SCHED | ID_SET_SUB_SYS => {
            let sub = (id - ID_SET_SUB_INSTALL) as u8;
            STATE.with(|st| st.borrow_mut().settings_subtab = sub);
            if sub == 1 {
                let doms = STATE.with(|st| st.borrow().blocked_domains.clone());
                set_text(w, ID_INL_BLOCK_EDIT, &doms);
            }
            layout(w);
        }
        ID_SET_COPY_INSTALL => {
            let (_, ip, port, _) = portal_active_urls();
            let link = format!("http://{ip}:{port}/install");
            copy_to_clipboard(w, &link);
            dialog(
                w,
                &format!("Link pemasangan klien disalin ke clipboard:\n{link}"),
                0x40,
            );
        }
        ID_SET_COPY_PS => {
            let (_, ip, port, _) = portal_active_urls();
            let ps_cmd = format!(
                "powershell -ep bypass -w hidden \"irm http://{ip}:{port}/install.ps1 | iex\""
            );
            copy_to_clipboard(w, &ps_cmd);
            dialog(
                w,
                &format!("Perintah 0-Klik Win+R berhasil disalin:\n{ps_cmd}\n\nDi PC siswa: tekan Win+R → Paste → Enter."),
                0x40,
            );
        }
        ID_DASH_TOP_BTN => {
            command(w, ID_NAV_HISTORY, 0);
        }
        ID_BLK_PRESET_SOC | ID_BLK_PRESET_GAME | ID_BLK_PRESET_AI => {
            let add_doms: &[&str] = match id {
                ID_BLK_PRESET_SOC => &["youtube.com", "tiktok.com", "instagram.com", "facebook.com", "x.com"],
                ID_BLK_PRESET_GAME => &["roblox.com", "poki.com", "crazygames.com", "friv.com", "steampowered.com"],
                _ => &["chatgpt.com", "gemini.google.com", "claude.ai", "perplexity.ai"],
            };
            let cur = get_text(w, ID_INL_BLOCK_EDIT);
            let mut list: Vec<String> = cur
                .split([',', ';', ' '])
                .map(|s| s.trim().to_ascii_lowercase())
                .filter(|s| !s.is_empty())
                .collect();
            for d in add_doms {
                if !list.iter().any(|x| x == d) {
                    list.push((*d).to_string());
                }
            }
            let joined = list.join(", ");
            set_text(w, ID_INL_BLOCK_EDIT, &joined);
            STATE.with(|st| {
                let mut s = st.borrow_mut();
                s.blocked_domains = joined;
            });
        }
        ID_SET_CHANGE_PW => {
            if STATE.with(|st| st.borrow().current_role != "SUPERADMIN") {
                dialog(w, "Hanya Superadmin yang dapat mengubah password Admin utama.", 0x30);
                return;
            }
            let (res, old_pw, new_pw, new_pw2) = show_custom_modal(
                w,
                ModalKind::OpenUrl,
                "Ubah Password Admin Utama",
                "Masukkan password saat ini dan password baru minimal 6 karakter.",
                &[
                    ("Password Saat Ini", "", "Password lama...", true),
                    ("Password Baru (Min. 6 Karakter)", "", "Password baru...", true),
                    ("Ulangi Password Baru", "", "Ketik ulang...", true),
                ],
                "Simpan Password",
                None,
                "Batal",
                "",
            );
            if res == 1 {
                let ok_old = STATE.with(|st| st.borrow().admin_cfg.verify_password(&old_pw));
                if !ok_old {
                    dialog(w, "Password saat ini tidak cocok!", 0x10);
                    return;
                }
                if new_pw.len() < 6 || new_pw != new_pw2 {
                    dialog(w, "Password baru minimal 6 karakter dan harus sama dengan konfirmasi.", 0x30);
                    return;
                }
                let new_salt = generate_lab_key();
                let new_hash = hash_password(&new_salt, &new_pw);
                STATE.with(|st| {
                    let mut s = st.borrow_mut();
                    s.admin_cfg.password_salt = new_salt;
                    s.admin_cfg.password_hash = new_hash;
                    let _ = s.admin_cfg.save();
                });
                record_audit_log("Superadmin memperbarui password Admin utama");
                dialog(w, "Password Admin utama berhasil diperbarui!", 0x40);
            }
        }
        ID_INL_BLOCK_ON => {
            let doms = get_text(w, ID_INL_BLOCK_EDIT).trim().to_string();
            let (lh_opt, pcs) = STATE.with(|st| {
                let mut s = st.borrow_mut();
                s.blocked_domains = doms.clone();
                s.admin_cfg.blocked_domains = doms.clone();
                let _ = s.admin_cfg.save();
                (
                    s.lan_hub.clone(),
                    s.rows
                        .iter()
                        .filter(|r| r.is_online)
                        .map(|r| r.pc.clone())
                        .collect::<Vec<_>>(),
                )
            });
            if let Some(lh) = lh_opt {
                for pc in &pcs {
                    LanHub::enqueue_command(&lh, pc, "BLOCKWEB", &doms);
                }
                record_audit_log(&format!("Blokir Situs diaktifkan ke {} PC", pcs.len()));
                dialog(
                    w,
                    &format!("Blokir situs diterapkan ke {} PC siswa online.", pcs.len()),
                    0x40,
                );
            }
        }
        ID_INL_BLOCK_OFF => {
            let (lh_opt, pcs) = STATE.with(|st| {
                let s = st.borrow();
                (
                    s.lan_hub.clone(),
                    s.rows
                        .iter()
                        .filter(|r| r.is_online)
                        .map(|r| r.pc.clone())
                        .collect::<Vec<_>>(),
                )
            });
            if let Some(lh) = lh_opt {
                for pc in &pcs {
                    LanHub::enqueue_command(&lh, pc, "UNBLOCKWEB", "");
                }
                record_audit_log(&format!("Blokir Situs dibuka pada {} PC", pcs.len()));
                dialog(
                    w,
                    &format!("Semua situs dibuka kembali pada {} PC siswa.", pcs.len()),
                    0x40,
                );
            }
        }
        ID_MON_MAP_BTN => {
            let map_on = STATE.with(|st| {
                let mut s = st.borrow_mut();
                s.seating_map_mode = !s.seating_map_mode;
                s.monitor_scroll = 0;
                s.seating_map_mode
            });
            set_text(
                w,
                ID_MON_MAP_BTN,
                if map_on { "Mode Grid" } else { "Denah Lab" },
            );
            unsafe {
                let mg = GetDlgItem(w, ID_MONITOR_GRID);
                if mg != 0 {
                    InvalidateRect(mg, 0, 1);
                }
            }
        }
        ID_LAYOUT_TOGGLE_BTN => {
            STATE.with(|st| {
                let mut s = st.borrow_mut();
                s.nav_sidebar = !s.nav_sidebar;
            });
            layout(w);
            unsafe {
                InvalidateRect(w, 0, 1);
            }
        }
        ID_FULLSCREEN_BTN => toggle_fullscreen(w),
        ID_HIST_EXPORT_BTN => {
            export_activities_csv(w);
        }
        ID_HIST_CLEAR_BTN => {
            if dialog(
                w,
                "Bersihkan seluruh daftar riwayat aktivitas klien saat ini?",
                0x24,
            ) == 6
            {
                if let Some(lh) = STATE.with(|st| st.borrow().lan_hub.clone()) {
                    LanHub::clear_activities(&lh);
                }
                STATE.with(|st| st.borrow_mut().hist_scroll = 0);
                unsafe {
                    let hc = GetDlgItem(w, ID_HIST_CANVAS);
                    if hc != 0 {
                        InvalidateRect(hc, 0, 1);
                    }
                    InvalidateRect(w, 0, 0);
                }
            }
        }
        ID_SYS_OTA_BTN => {
            let (lh_opt, pcs) = STATE.with(|st| {
                let s = st.borrow();
                (
                    s.lan_hub.clone(),
                    s.rows
                        .iter()
                        .filter(|r| r.is_online)
                        .map(|r| r.pc.clone())
                        .collect::<Vec<_>>(),
                )
            });
            let Some(lh) = lh_opt else {
                return;
            };
            let agent_path = std::env::current_exe()
                .ok()
                .and_then(|p| p.parent().map(|d| d.join("InksLab-Agent.exe")))
                .filter(|p| p.exists())
                .unwrap_or_else(|| PathBuf::from("InksLab-Agent.exe"));
            let Some(sha) = LanHub::load_agent_template(&lh, &agent_path) else {
                dialog(
                    w,
                    "File 'InksLab-Agent.exe' tidak ditemukan di sebelah InksLab.exe.",
                    0x30,
                );
                return;
            };
            for pc in &pcs {
                LanHub::enqueue_command(&lh, pc, "UPDATE", &sha);
            }
            record_audit_log(&format!(
                "Memicu Auto-Update OTA ({}) ke {} PC Online",
                sha.get(..8).unwrap_or(&sha),
                pcs.len()
            ));
            dialog(
                w,
                &format!(
                    "Auto-Update OTA Siap (SHA: {}).\n\nPerintah pembaruan otomatis telah dikirim ke {} PC Online. Semua PC klien yang memakai Agent berfitur OTA juga akan otomatis memperbarui dirinya sendiri tanpa instal ulang!",
                    sha.get(..8).unwrap_or(&sha),
                    pcs.len()
                ),
                0x40,
            );
        }
        ID_QUICK_ACT_BTN => {
            open_flyout_menu(
                w,
                ID_QUICK_ACT_BTN,
                &[
                    ("Kirim File / Materi ke Klien", ID_SEND_FILE_BTN),
                    ("Link Installer Cepat (LAN)", ID_DASH_SC_INSTALL),
                    ("Mobile Admin (HP / PWA)", ID_MENU_MOBILE_PWA),
                    ("Monitoring Layar Klien", ID_NAV_MONITOR),
                    ("Riwayat Aplikasi & Situs Klien", ID_NAV_HISTORY),
                    ("Buat Installer Agent (Client)", ID_INSTALLER_BTN),
                    ("Mode Kelas & Timer Sesi", ID_CLASS_MODE_BTN),
                    ("Portal Pengumpulan Tugas", ID_NAV_PORTAL),
                    ("Kendali Layar & Daya", ID_NAV_CONTROL),
                    ("Buka Windows Firewall", ID_SYS_FIREWALL_BTN),
                    ("Ekspor Laporan CSV", ID_EXPORT_BTN),
                ],
                usize::MAX,
            );
        }
        ID_TOP_SEARCH_BTN => {
            STATE.with(|st| st.borrow_mut().active_page = 1);
            layout(w);
            unsafe {
                SetFocus(GetDlgItem(w, ID_SEARCH_EDIT));
            }
        }
        ID_TOP_BELL_BTN | ID_DASH_ALERT_ALL_BTN => {
            STATE.with(|st| st.borrow_mut().active_page = 1);
            layout(w);
            set_filter_tab(w, 3);
        }
        ID_TOP_AVATAR_BTN => {
            command(w, ID_NAV_SYSTEM, 0);
        }
        ID_DASH_PERIOD_BTN => {
            let next = STATE.with(|st| {
                let mut s = st.borrow_mut();
                s.dash_period = 1 - s.dash_period;
                s.dash_period
            });
            set_text(
                w,
                ID_DASH_PERIOD_BTN,
                if next == 0 {
                    "Hari ini"
                } else {
                    "7 hari terakhir"
                },
            );
            unsafe {
                InvalidateRect(w, 0, 0);
            }
        }
        ID_DASH_HEALTH_BTN | ID_DASH_ALL_PC_BTN => {
            command(w, ID_NAV_DEVICES, 0);
        }
        ID_THEME_BTN => {
            let now_dark = STATE.with(|st| {
                let mut s = st.borrow_mut();
                s.dark_mode = !s.dark_mode;
                s.theme_anim = if s.dark_mode { 1.0 } else { 0.0 };
                s.page_anim = 0.0;
                s.dark_mode
            });
            set_text(
                w,
                ID_THEME_BTN,
                if now_dark {
                    "Mode Terang"
                } else {
                    "Mode Gelap"
                },
            );
            trigger_anim(w);
            unsafe {
                RedrawWindow(w, 0, 0, 0x0185);
            }
        }
        ID_PORTAL_BROWSER_BTN => {
            let port = STATE.with(|st| st.borrow().admin_cfg.portal_port);
            let ip = detect_local_ipv4().unwrap_or_else(|| "127.0.0.1".into());
            let url = format!("http://{ip}:{port}");
            unsafe {
                ShellExecuteW(w, wide("open").as_ptr(), wide(&url).as_ptr(), 0, 0, 1);
            }
        }
        ID_PORTAL_COPY_BTN => {
            let (dom, port) = STATE.with(|st| {
                let s = st.borrow();
                (s.admin_cfg.portal_domain.clone(), s.admin_cfg.portal_port)
            });
            let ip = detect_local_ipv4().unwrap_or_else(|| "127.0.0.1".into());
            let link = format!("http://{dom}:{port}  (atau http://{ip}:{port})");
            if copy_to_clipboard(w, &link) {
                dialog(
                    w,
                    &format!("Link Portal Tugas berhasil disalin ke Clipboard:\n\n{link}"),
                    0x40,
                );
            }
        }
        ID_PORTAL_PUSH_BTN => {
            let (lh_opt, pcs, port) = STATE.with(|st| {
                let s = st.borrow();
                (
                    s.lan_hub.clone(),
                    s.rows
                        .iter()
                        .filter(|r| r.is_online)
                        .map(|r| r.pc.clone())
                        .collect::<Vec<_>>(),
                    s.admin_cfg.portal_port,
                )
            });
            if pcs.is_empty() {
                dialog(w, "Belum ada PC siswa yang berstatus Online.", 0x30);
                return;
            }
            let ip = detect_local_ipv4().unwrap_or_else(|| "127.0.0.1".into());
            let url = format!("http://{ip}:{port}");
            if let Some(lh) = lh_opt {
                for pc in &pcs {
                    LanHub::enqueue_command(&lh, pc, "URL", &url);
                }
                dialog(
                    w,
                    &format!(
                        "Perintah buka Portal ({url}) telah dikirim ke {} PC siswa yang Online.",
                        pcs.len()
                    ),
                    0x40,
                );
            }
        }
        ID_PORTAL_FOLDER_BTN => {
            let dir = STATE.with(|st| st.borrow().admin_cfg.portal_dir.clone());
            let _ = fs::create_dir_all(&dir);
            unsafe {
                ShellExecuteW(w, wide("open").as_ptr(), wide(&dir).as_ptr(), 0, 0, 1);
            }
        }
        ID_SYS_FIREWALL_BTN => {
            let port = STATE.with(|st| st.borrow().admin_cfg.portal_port);
            let cmd = firewall_netsh_batch_cmd(port);
            unsafe {
                ShellExecuteW(
                    w,
                    wide("runas").as_ptr(),
                    wide("cmd.exe").as_ptr(),
                    wide(&cmd).as_ptr() as usize,
                    0,
                    0,
                );
            }
            dialog(
                w,
                &format!(
                    "Permintaan buka Windows Firewall dikirim (Port UDP 47821, TCP 47822, dan HTTP {port}).\n\nKlik 'Yes' pada jendela UAC bila muncul."
                ),
                0x40,
            );
        }
        ID_SYS_COPYKEY_BTN => {
            let key = STATE.with(|st| st.borrow().admin_cfg.secret_key.clone());
            if copy_to_clipboard(w, &key) {
                dialog(
                    w,
                    &format!("Kode Kunci Lab Admin berhasil disalin:\n\n{key}"),
                    0x40,
                );
            }
        }
        ID_SYS_SLEEP_BTN => command(w, ID_CTX_SLEEP, 0),
        ID_SYS_LOGOFF_BTN => command(w, ID_CTX_LOGOFF, 0),
        ID_BROWSE_BTN => browse_folder(w),
        ID_LAB_DROP_BTN => open_lab_dropdown(w),
        ID_REFRESH_BTN => {
            let folder = get_text(w, ID_FOLDER_EDIT);
            STATE.with(|st| {
                let mut s = st.borrow_mut();
                s.admin_cfg.shared_folder = folder;
                let _ = s.admin_cfg.save();
            });
            refresh(w, true);
        }
        ID_AUTOSYNC_BTN => {
            let new_state = STATE.with(|st| {
                let mut s = st.borrow_mut();
                s.auto_sync = !s.auto_sync;
                s.sync_countdown = 2;
                s.auto_sync
            });
            set_text(
                w,
                ID_AUTOSYNC_BTN,
                if new_state { "Sync 2d" } else { "Dijeda" },
            );
        }
        ID_SEARCH_EDIT if notify_code == EN_CHANGE => refresh(w, false),
        ID_TAB_ALL => set_filter_tab(w, 0),
        ID_TAB_ONLINE => set_filter_tab(w, 1),
        ID_TAB_OFFLINE => set_filter_tab(w, 2),
        ID_TAB_ISSUE => set_filter_tab(w, 3),

        ID_INSTALLER_BTN => open_installer_builder_modal(w),
        ID_PORTAL_BTN => open_portal_manager_modal(w),
        ID_CLASS_MODE_BTN => open_class_mode_modal(w),
        ID_MSG_BTN => open_send_message_modal(w),
        ID_URL_BTN => open_launch_url_modal(w),
        ID_LOCK_BTN => open_lock_screen_modal(w),
        ID_UNLOCK_BTN => open_unlock_screen_flow(w),
        ID_PING_BTN => {
            let Some(r) = selected_record() else {
                return;
            };
            let prev = unsafe { SetCursor(LoadCursorW(0, 32514)) };
            let res = ping_host(&r.ip);
            if prev != 0 {
                unsafe { SetCursor(prev) };
            }
            STATE.with(|st| {
                st.borrow_mut().last_ping_note = format!("{} ({}) -> {res}", r.pc, r.ip)
            });
            unsafe { InvalidateRect(w, 0, 0) };
            dialog(
                w,
                &format!(
                    "Hasil Tes Ping:\n\n• PC: {} ({})\n• IP: {}\n• Respons: {res}",
                    r.pc, r.lab, r.ip
                ),
                0x40,
            );
        }
        ID_COPY_IP_BTN => {
            if let Some(r) = selected_record() {
                if copy_to_clipboard(w, &r.ip) {
                    STATE.with(|st| {
                        st.borrow_mut().last_ping_note = format!("{} -> IP {} disalin", r.pc, r.ip);
                    });
                    unsafe { InvalidateRect(w, 0, 0) };
                }
            }
        }
        ID_CTX_COPY_MAC => {
            if let Some(r) = selected_record() {
                if copy_to_clipboard(w, &r.mac) {
                    STATE.with(|st| {
                        st.borrow_mut().last_ping_note =
                            format!("{} -> MAC {} disalin", r.pc, r.mac);
                    });
                    unsafe { InvalidateRect(w, 0, 0) };
                }
            }
        }
        ID_CTX_SLEEP => {
            if let Some(r) = selected_record() {
                if dialog(
                    w,
                    &format!("Tidurkan (Sleep) komputer {} ({}) sekarang?", r.pc, r.user),
                    0x134,
                ) == 6
                {
                    match dispatch_power_hybrid(&r, "SLEEP") {
                        Ok(m) => {
                            write_power_log(&r.pc, &r.ip, &r.mac, "Sleep", true, &m);
                            dialog(w, &m, 0x40);
                        }
                        Err(e) => {
                            write_power_log(&r.pc, &r.ip, &r.mac, "Sleep", false, &e);
                            dialog(w, &e, 0x30);
                        }
                    }
                }
            }
        }
        ID_CTX_LOGOFF => {
            if let Some(r) = selected_record() {
                if dialog(
                    w,
                    &format!(
                        "Keluarkan akun aktif (Logoff) pada komputer {} ({}) sekarang?",
                        r.pc, r.user
                    ),
                    0x134,
                ) == 6
                {
                    match dispatch_power_hybrid(&r, "LOGOFF") {
                        Ok(m) => {
                            write_power_log(&r.pc, &r.ip, &r.mac, "Logoff", true, &m);
                            dialog(w, &m, 0x40);
                        }
                        Err(e) => {
                            write_power_log(&r.pc, &r.ip, &r.mac, "Logoff", false, &e);
                            dialog(w, &e, 0x30);
                        }
                    }
                }
            }
        }
        ID_COPY_SPEC_BTN => {
            if let Some(r) = selected_record() {
                if copy_to_clipboard(w, &format_full_spec_report(&r)) {
                    dialog(
                        w,
                        &format!("Laporan spesifikasi lengkap {} disalin ke Clipboard.", r.pc),
                        0x40,
                    );
                }
            }
        }
        ID_CTX_RDP => {
            if let Some(r) = selected_record() {
                let arg = format!("/v:{}", r.ip);
                unsafe {
                    ShellExecuteW(
                        w,
                        wide("open").as_ptr(),
                        wide("mstsc.exe").as_ptr(),
                        wide(&arg).as_ptr() as usize,
                        0,
                        1,
                    );
                }
            }
        }
        ID_CTX_EXPLORER => {
            if let Some(r) = selected_record() {
                let unc = format!(r"\\{}", r.pc);
                unsafe {
                    ShellExecuteW(w, wide("open").as_ptr(), wide(&unc).as_ptr(), 0, 0, 1);
                }
            }
        }

        ID_WAKE_BTN | ID_RESTART_BTN | ID_SHUTDOWN_BTN | ID_ABORT_BTN => {
            let Some(r) = selected_record() else {
                return;
            };
            let (code, label) = match id {
                ID_WAKE_BTN => ("WOL", "Nyalakan (Wake-on-LAN)"),
                ID_RESTART_BTN => ("RESTART", "Restart (60 detik)"),
                ID_SHUTDOWN_BTN => ("SHUTDOWN", "Matikan (60 detik)"),
                _ => ("ABORT", "Batalkan Shutdown/Restart"),
            };
            if id != ID_WAKE_BTN && !r.is_online {
                dialog(w, "Komputer berstatus Offline.", 0x30);
                return;
            }
            if dialog(
                w,
                &format!(
                    "Kirim perintah [{label}] ke:\n\n• Komputer : {} ({})\n• Pengguna : {}\n• IP / MAC : {} • {}",
                    r.pc, r.lab, r.user, r.ip, r.mac
                ),
                0x134,
            ) != 6
            {
                return;
            }
            let prev = unsafe { SetCursor(LoadCursorW(0, 32514)) };
            let res = dispatch_power_hybrid(&r, code);
            if prev != 0 {
                unsafe { SetCursor(prev) };
            }
            match res {
                Ok(m) => {
                    write_power_log(&r.pc, &r.ip, &r.mac, label, true, &m);
                    dialog(w, &m, 0x40);
                }
                Err(e) => {
                    write_power_log(&r.pc, &r.ip, &r.mac, label, false, &e);
                    dialog(w, &format!("Gagal: {e}"), 0x10);
                }
            }
        }
        ID_WAKE_ALL_BTN => batch_wake_all(w),
        ID_SHUT_ALL_BTN => batch_shutdown_all(w),
        ID_CLEAN_STALE_BTN => clean_stale_reports(w),
        ID_EXPORT_BTN => export_csv(w),
        ID_OPENLOG_BTN => open_data_dir(w),
        _ => {}
    }
}

// ============================================================================
// TATA LETAK RESPONSIF
// ============================================================================

fn layout(w: H) {
    let mut rc = Rect::default();
    unsafe {
        if GetClientRect(w, &mut rc) == 0 {
            return;
        }
    }
    let cw = rc.right - rc.left;
    let ch = rc.bottom - rc.top;
    if cw <= 0 || ch <= 0 {
        return;
    }

    let (page, nav_sidebar, lab_view, portal_sub, set_sub, cur_role, cur_lab) = STATE.with(|st| {
        let s = st.borrow();
        (
            s.active_page,
            s.nav_sidebar,
            s.lab_view_mode,
            s.portal_subtab,
            s.settings_subtab,
            s.current_role.clone(),
            s.selected_lab.clone(),
        )
    });
    let in_lab_overview = page == 1 && cur_lab.is_empty() && cur_role != "GURU";
    let in_specific_lab = page == 1 && !in_lab_overview;
    let is_super = cur_role == "SUPERADMIN";
    let sidebar_w = if nav_sidebar { scale(232) } else { 0 };
    let pad = sidebar_w + scale(22);
    let gap = scale(14);
    let inner_w = (cw - pad - scale(22)).max(scale(620));

    // 1. Minimal Sticky Topbar (60px)
    let topbar_h = scale(60);
    let topbar = Rect {
        left: 0,
        top: 0,
        right: cw,
        bottom: topbar_h,
    };

    // 2. Clean Page Header
    let hdr_top = topbar_h + scale(16);
    let hdr_h = scale(46);
    let page_hdr = Rect {
        left: pad,
        top: hdr_top,
        right: pad + inner_w,
        bottom: hdr_top + hdr_h,
    };
    let content_top = page_hdr.bottom + scale(14);
    let content_bot = ch - scale(18);

    // 3. Page 0 (Dashboard) — Clean 3-Row Summary (No extra shortcut clutter!)
    let kpi_h = scale(96);
    let kpi_gap = scale(14);
    let kpi_w = (inner_w - kpi_gap * 3) / 4;
    let mut kpi_cards = [Rect::default(); 4];
    for (i, kc) in kpi_cards.iter_mut().enumerate() {
        let kx = pad + i as i32 * (kpi_w + kpi_gap);
        let kr = if i == 3 { pad + inner_w } else { kx + kpi_w };
        *kc = Rect {
            left: kx,
            top: content_top,
            right: kr,
            bottom: content_top + kpi_h,
        };
    }

    let row2_top = content_top + kpi_h + gap;
    let avail_h = (content_bot - row2_top - gap).max(scale(320));
    let row2_h = (avail_h * 50 / 100).clamp(scale(204), scale(268));
    let left_w = ((inner_w - gap) * 65) / 100;
    let right_x = pad + left_w + gap;

    let r2_avail = inner_w - gap * 2;
    let r2_c1_w = (r2_avail * 37) / 100;
    let r2_c2_w = (r2_avail * 33) / 100;
    let dash_chart_card = Rect {
        left: pad,
        top: row2_top,
        right: pad + r2_c1_w,
        bottom: row2_top + row2_h,
    };
    let dash_top_card = Rect {
        left: dash_chart_card.right + gap,
        top: row2_top,
        right: dash_chart_card.right + gap + r2_c2_w,
        bottom: row2_top + row2_h,
    };
    let dash_health_card = Rect {
        left: dash_top_card.right + gap,
        top: row2_top,
        right: pad + inner_w,
        bottom: row2_top + row2_h,
    };
    let row3_top = row2_top + row2_h + gap;
    let dash_left_card = Rect {
        left: pad,
        top: row3_top,
        right: pad + left_w,
        bottom: content_bot,
    };
    let dash_alert_card = Rect {
        left: right_x,
        top: row3_top,
        right: pad + inner_w,
        bottom: content_bot,
    };

    // 4. Shared Toolbar Card (Ruang Lab / Tugas & Materi / Riwayat / Pengaturan)
    let tb_h = scale(54);
    let toolbar_card = Rect {
        left: pad,
        top: content_top,
        right: pad + inner_w,
        bottom: content_top + tb_h,
    };
    let pill_h = scale(34);
    let pill_y = toolbar_card.top + (tb_h - pill_h) / 2;

    // Ruang Lab (Page 1): Main Left Canvas + Right Inspector Panel (326px, zero clipping)
    let insp_w = scale(326);
    let lab_main_right = (pad + inner_w - insp_w - gap).max(pad + scale(380));
    let lab_inspector_card = Rect {
        left: lab_main_right + gap,
        top: toolbar_card.bottom + gap,
        right: pad + inner_w,
        bottom: content_bot,
    };

    let search_pill = Rect {
        left: pad + scale(14),
        top: toolbar_card.bottom + gap + scale(12),
        right: (lab_main_right - scale(296)).max(pad + scale(180)),
        bottom: toolbar_card.bottom + gap + scale(12) + scale(32),
    };
    let seg_w = scale(268);
    let segment_pill = Rect {
        left: lab_main_right - scale(14) - seg_w,
        top: search_pill.top,
        right: lab_main_right - scale(14),
        bottom: search_pill.bottom,
    };

    let detail_card = lab_inspector_card;
    let ctrl_class_card = Rect::default();
    let ctrl_power_card = Rect::default();

    let table_card = if page == 1 {
        Rect {
            left: pad,
            top: toolbar_card.bottom + gap,
            right: lab_main_right,
            bottom: content_bot,
        }
    } else {
        Rect {
            left: pad,
            top: toolbar_card.bottom + gap,
            right: pad + inner_w,
            bottom: content_bot,
        }
    };

    // Page 3 (Tugas & Materi) cards below sub-tab bar
    let pstat_h = if portal_sub == 0 {
        scale(236)
    } else {
        scale(186)
    };
    let portal_status_card = Rect {
        left: pad,
        top: toolbar_card.bottom + gap,
        right: pad + inner_w,
        bottom: toolbar_card.bottom + gap + pstat_h,
    };
    let portal_list_card = Rect {
        left: pad,
        top: portal_status_card.bottom + gap,
        right: pad + inner_w,
        bottom: content_bot,
    };

    // Page 4 (Pengaturan) cards below sub-tab bar
    let sys_sec_card = Rect {
        left: pad,
        top: toolbar_card.bottom + gap,
        right: pad + inner_w,
        bottom: toolbar_card.bottom + gap + scale(210),
    };
    let sys_smb_card = Rect {
        left: pad,
        top: sys_sec_card.bottom + gap,
        right: pad + inner_w,
        bottom: (sys_sec_card.bottom + gap + scale(186)).min(content_bot),
    };
    let sys_app_card = Rect {
        left: pad,
        top: sys_smb_card.bottom + gap,
        right: pad + inner_w,
        bottom: content_bot,
    };
    let folder_pill = Rect {
        left: sys_smb_card.left + scale(18),
        top: sys_smb_card.top + scale(78),
        right: (sys_smb_card.right - scale(240)).max(sys_smb_card.left + scale(240)),
        bottom: sys_smb_card.top + scale(78) + scale(36),
    };

    STATE.with(|st| {
        st.borrow_mut().metrics = LayoutMetrics {
            topbar,
            page_hdr,
            kpi_cards,
            dash_chart_card,
            dash_top_card,
            dash_health_card,
            dash_left_card,
            dash_alert_card,
            toolbar_card,
            folder_pill,
            search_pill,
            segment_pill,
            table_card,
            detail_card,
            lab_inspector_card,
            ctrl_class_card,
            ctrl_power_card,
            portal_status_card,
            portal_list_card,
            sys_sec_card,
            sys_smb_card,
            sys_app_card,
        };
    });

    let show_mv = |id: i32, vis: bool, x: i32, y: i32, width: i32, height: i32| unsafe {
        let ctrl = GetDlgItem(w, id);
        if ctrl != 0 {
            if vis {
                MoveWindow(ctrl, x, y, width.max(10), height.max(10), 1);
                ShowWindow(ctrl, 5);
            } else {
                ShowWindow(ctrl, 0);
            }
        }
    };

    // Hide all legacy / unused controls cleanly
    for unused in [
        ID_CAT_DIAG,
        ID_CAT_KELOLA,
        ID_TOP_SEARCH_BTN,
        ID_TOP_BELL_BTN,
        ID_TOP_AVATAR_BTN,
        ID_QUICK_ACT_BTN,
        ID_DASH_SC_FILE,
        ID_DASH_SC_INSTALL,
        ID_DASH_SC_MON,
        ID_DASH_SC_LOCK,
        ID_DASH_SC_UNLOCK,
        ID_DASH_SC_MSG,
        ID_DASH_SC_PORTAL,
        ID_DASH_SC_HIST,
        ID_NAV_MONITOR,
        ID_MON_MAP_BTN,
        ID_PING_BTN,
        ID_COPY_IP_BTN,
        ID_COPY_SPEC_BTN,
        ID_WAKE_BTN,
        ID_PORTAL_BTN,
        ID_FOLDER_EDIT,
        ID_BROWSE_BTN,
        ID_CLEAN_STALE_BTN,
        ID_OPENLOG_BTN,
        ID_MENU_GUIDE,
    ] {
        show_mv(unused, false, 0, 0, 10, 10);
    }

    // --- 5-MENU NAVIGATION (Sidebar default, toggleable to Topbar) ---
    let tb_btn_h = scale(34);
    let tb_btn_y = (topbar_h - tb_btn_h) / 2;
    let nav_items = [
        (ID_NAV_DASH, scale(116)),
        (ID_CAT_LAB, scale(116)),
        (ID_NAV_PORTAL, scale(136)),
        (ID_CAT_AKTIV, scale(116)),
        (ID_CAT_SISTEM, scale(122)),
    ];
    if nav_sidebar {
        for (nid, _) in nav_items {
            show_mv(nid, false, 0, 0, 10, 10);
        }
        show_mv(
            ID_SIDEBAR_CANVAS,
            true,
            0,
            topbar_h,
            sidebar_w,
            (ch - topbar_h).max(100),
        );
        unsafe {
            let sb = GetDlgItem(w, ID_SIDEBAR_CANVAS);
            if sb != 0 {
                InvalidateRect(sb, 0, 1);
            }
        }
    } else {
        show_mv(ID_SIDEBAR_CANVAS, false, 0, 0, 10, 10);
        let mut nx = scale(22) + scale(158);
        for (nid, nw) in nav_items {
            show_mv(nid, true, nx, tb_btn_y, nw, tb_btn_h);
            nx += nw + scale(4);
        }
    }

    // Minimal Topbar Right: [Sync 2d] [Tema] [Fullscreen]
    let icon_sz = scale(34);
    let sync_w = scale(88);
    let tool_y = (topbar_h - icon_sz) / 2;
    let x_fs = cw - scale(22) - icon_sz;
    let x_theme = x_fs - scale(6) - icon_sz;
    let x_sync = x_theme - scale(10) - sync_w;
    show_mv(ID_AUTOSYNC_BTN, true, x_sync, tool_y + 1, sync_w, scale(32));
    show_mv(ID_THEME_BTN, true, x_theme, tool_y, icon_sz, icon_sz);
    show_mv(ID_FULLSCREEN_BTN, true, x_fs, tool_y, icon_sz, icon_sz);

    // Clean Page Header Right: [← Semua Lab] (when inside a Lab) + [Semua Lab ⌄] (hidden for GURU)
    let ph_btn_h = scale(36);
    let ph_btn_y = page_hdr.top + (hdr_h - ph_btn_h) / 2;
    let lab_w = scale(156);
    show_mv(
        ID_LAB_DROP_BTN,
        cur_role != "GURU",
        page_hdr.right - lab_w,
        ph_btn_y,
        lab_w,
        ph_btn_h,
    );
    show_mv(
        ID_LAB_BACK_ALL,
        in_specific_lab && cur_role != "GURU",
        page_hdr.right - lab_w - scale(8) - scale(126),
        ph_btn_y,
        scale(126),
        ph_btn_h,
    );
    show_mv(
        ID_RENAME_LAB_BTN,
        page == 1 && is_super,
        if in_specific_lab {
            page_hdr.right - lab_w - scale(8) - scale(126) - scale(8) - scale(134)
        } else {
            page_hdr.right - lab_w - scale(8) - scale(134)
        },
        ph_btn_y,
        scale(134),
        ph_btn_h,
    );

    // --- PAGE 0: DASHBOARD CARD LINKS ---
    show_mv(
        ID_DASH_ALL_PC_BTN,
        page == 0,
        dash_left_card.right - scale(128),
        dash_left_card.top + scale(12),
        scale(112),
        scale(26),
    );
    show_mv(
        ID_DASH_ALERT_ALL_BTN,
        page == 0,
        dash_alert_card.right - scale(116),
        dash_alert_card.top + scale(12),
        scale(100),
        scale(26),
    );
    show_mv(
        ID_DASH_HEALTH_BTN,
        page == 0,
        dash_health_card.right - scale(40),
        dash_health_card.top + scale(10),
        scale(28),
        scale(28),
    );
    show_mv(
        ID_DASH_PERIOD_BTN,
        page == 0,
        dash_chart_card.right - scale(138),
        dash_chart_card.top + scale(10),
        scale(122),
        scale(30),
    );
    show_mv(
        ID_DASH_TOP_BTN,
        page == 0,
        dash_top_card.right - scale(116),
        dash_top_card.top + scale(10),
        scale(102),
        scale(26),
    );

    // --- PAGE 1: RUANG LAB (Unified Grid / Tabel / Denah + Right Inspector Panel) ---
    let mut lx = toolbar_card.left + scale(12);
    for (vid, vw) in [
        (ID_LAB_VIEW_GRID, scale(88)),
        (ID_LAB_VIEW_TABLE, scale(84)),
        (ID_LAB_VIEW_MAP, scale(90)),
    ] {
        show_mv(vid, in_specific_lab, lx, pill_y, vw, pill_h);
        lx += vw + scale(6);
    }
    show_mv(
        ID_MON_SNAP_ALL_BTN,
        in_specific_lab && lab_view != 1,
        lx + scale(4),
        pill_y,
        scale(106),
        pill_h,
    );
    show_mv(
        ID_REFRESH_BTN,
        in_specific_lab && lab_view == 1,
        lx + scale(4),
        pill_y,
        scale(104),
        pill_h,
    );

    // Right side of Ruang Lab Toolbar: 1-Click Class Actions (spacious, never clipped)
    let mut rx = toolbar_card.right - scale(12);
    for (cid, cw_b) in [
        (ID_WEB_BLOCK_BTN, scale(114)),
        (ID_LAB_UNLOCK_ALL, scale(104)),
        (ID_LAB_LOCK_ALL, scale(108)),
        (ID_BROADCAST_BTN, scale(122)),
    ] {
        rx -= cw_b;
        show_mv(cid, in_specific_lab, rx, pill_y, cw_b, pill_h);
        rx -= scale(6);
    }

    // Search & Status Filter (only in Ruang Lab -> Tabel mode)
    let is_lab_table = in_specific_lab && lab_view == 1;
    let edit_h = scale(20);
    let s_edit_y = search_pill.top + ((search_pill.bottom - search_pill.top) - edit_h) / 2;
    show_mv(
        ID_SEARCH_EDIT,
        is_lab_table,
        search_pill.left + scale(32),
        s_edit_y,
        (search_pill.right - search_pill.left) - scale(42),
        edit_h,
    );
    let seg_pad = scale(3);
    let tab_h = (segment_pill.bottom - segment_pill.top) - seg_pad * 2;
    let tab_w = (seg_w - seg_pad * 2) / 4;
    for (idx, tab_id) in [ID_TAB_ALL, ID_TAB_ONLINE, ID_TAB_OFFLINE, ID_TAB_ISSUE]
        .iter()
        .enumerate()
    {
        let tx = segment_pill.left + seg_pad + idx as i32 * tab_w;
        let tw = if idx == 3 {
            segment_pill.right - seg_pad - tx
        } else {
            tab_w
        };
        show_mv(
            *tab_id,
            is_lab_table,
            tx,
            segment_pill.top + seg_pad,
            tw,
            tab_h,
        );
    }

    // Main Canvas in Page 0 (Dashboard table) & Page 1 (Ruang Lab Grid/Denah or Table)
    if page == 0 {
        show_mv(
            ID_TABLE_CANVAS,
            true,
            dash_left_card.left + scale(14),
            dash_left_card.top + scale(48),
            (dash_left_card.right - dash_left_card.left) - scale(28),
            (dash_left_card.bottom - dash_left_card.top) - scale(60),
        );
        show_mv(ID_MONITOR_GRID, false, 0, 0, 10, 10);
    } else if in_specific_lab && lab_view == 1 {
        show_mv(
            ID_TABLE_CANVAS,
            true,
            table_card.left + scale(12),
            table_card.top + scale(54),
            (table_card.right - table_card.left) - scale(24),
            (table_card.bottom - table_card.top) - scale(64),
        );
        show_mv(ID_MONITOR_GRID, false, 0, 0, 10, 10);
    } else if in_specific_lab {
        show_mv(ID_TABLE_CANVAS, false, 0, 0, 10, 10);
        show_mv(
            ID_MONITOR_GRID,
            true,
            table_card.left + scale(8),
            table_card.top + scale(8),
            (table_card.right - table_card.left) - scale(16),
            (table_card.bottom - table_card.top) - scale(16),
        );
        unsafe {
            let mg = GetDlgItem(w, ID_MONITOR_GRID);
            if mg != 0 {
                InvalidateRect(mg, 0, 1);
            }
        }
    } else {
        show_mv(ID_TABLE_CANVAS, false, 0, 0, 10, 10);
        show_mv(ID_MONITOR_GRID, false, 0, 0, 10, 10);
    }

    // Right Inspector Panel Buttons (Page 1 Ruang Lab)
    let ix0 = lab_inspector_card.left + scale(16);
    let iw_full = (lab_inspector_card.right - lab_inspector_card.left) - scale(32);
    let igap = scale(8);
    let iw_half = (iw_full - igap) / 2;
    let ibtn_h = scale(36);
    let iy_base = (lab_inspector_card.bottom - scale(16) - (ibtn_h * 5 + igap * 4))
        .max(lab_inspector_card.top + scale(215));
    show_mv(
        ID_REMOTE_BTN,
        in_specific_lab,
        ix0,
        iy_base,
        iw_full,
        scale(38),
    );
    let r1 = iy_base + scale(38) + igap;
    show_mv(ID_LOCK_BTN, in_specific_lab, ix0, r1, iw_half, ibtn_h);
    show_mv(
        ID_UNLOCK_BTN,
        in_specific_lab,
        ix0 + iw_half + igap,
        r1,
        iw_half,
        ibtn_h,
    );
    let r2 = r1 + ibtn_h + igap;
    show_mv(ID_MSG_BTN, in_specific_lab, ix0, r2, iw_half, ibtn_h);
    show_mv(
        ID_SEND_FILE_BTN,
        in_specific_lab || (page == 3 && portal_sub == 1),
        if in_specific_lab {
            ix0 + iw_half + igap
        } else {
            portal_status_card.left + scale(18)
        },
        if in_specific_lab {
            r2
        } else {
            portal_status_card.top + scale(118)
        },
        if in_specific_lab { iw_half } else { scale(172) },
        if in_specific_lab { ibtn_h } else { scale(38) },
    );
    let r3 = r2 + ibtn_h + igap;
    show_mv(ID_URL_BTN, in_specific_lab, ix0, r3, iw_half, ibtn_h);
    show_mv(
        ID_MENU_APP_CTRL,
        in_specific_lab,
        ix0 + iw_half + igap,
        r3,
        iw_half,
        ibtn_h,
    );
    let r4 = r3 + ibtn_h + igap;
    show_mv(ID_RESTART_BTN, in_specific_lab, ix0, r4, iw_half, ibtn_h);
    show_mv(
        ID_SHUTDOWN_BTN,
        in_specific_lab,
        ix0 + iw_half + igap,
        r4,
        iw_half,
        ibtn_h,
    );

    // --- PAGE 3: TUGAS & MATERI (2 Inline Sub-Tabs, No Modal Needed!) ---
    show_mv(
        ID_PORTAL_SUB_TUGAS,
        page == 3,
        toolbar_card.left + scale(12),
        pill_y,
        scale(138),
        pill_h,
    );
    show_mv(
        ID_PORTAL_SUB_MATERI,
        page == 3,
        toolbar_card.left + scale(158),
        pill_y,
        scale(168),
        pill_h,
    );

    let is_p_tugas = page == 3 && portal_sub == 0;
    let is_p_materi = page == 3 && portal_sub == 1;
    let f_pad = scale(18);
    let f_in_w = (portal_status_card.right - portal_status_card.left) - f_pad * 2;
    let col3_w = (f_in_w - scale(20)) / 3;
    let inp_y = portal_status_card.top + scale(96);
    show_mv(
        ID_INL_PORTAL_DOM,
        is_p_tugas,
        portal_status_card.left + f_pad + scale(10),
        inp_y + scale(8),
        col3_w - scale(20),
        scale(20),
    );
    show_mv(
        ID_INL_PORTAL_CLS,
        is_p_tugas,
        portal_status_card.left + f_pad + col3_w + scale(20),
        inp_y + scale(8),
        col3_w - scale(20),
        scale(20),
    );
    show_mv(
        ID_INL_PORTAL_DIR,
        is_p_tugas,
        portal_status_card.left + f_pad + (col3_w + scale(10)) * 2 + scale(10),
        inp_y + scale(8),
        col3_w - scale(20),
        scale(20),
    );
    let p_btn_y = portal_status_card.bottom - scale(50);
    let mut px = portal_status_card.left + f_pad;
    for (pid, pw) in [
        (ID_INL_PORTAL_SAVE, scale(172)),
        (ID_PORTAL_BROWSER_BTN, scale(142)),
        (ID_PORTAL_COPY_BTN, scale(122)),
        (ID_PORTAL_FOLDER_BTN, scale(140)),
        (ID_PORTAL_PUSH_BTN, scale(152)),
    ] {
        if is_p_tugas {
            show_mv(pid, true, px, p_btn_y, pw, scale(36));
            px += pw + scale(8);
        } else if is_p_materi && (pid == ID_PORTAL_FOLDER_BTN || pid == ID_PORTAL_BROWSER_BTN) {
            let mx = if pid == ID_PORTAL_FOLDER_BTN {
                portal_status_card.left + scale(198)
            } else {
                portal_status_card.left + scale(350)
            };
            show_mv(
                pid,
                true,
                mx,
                portal_status_card.top + scale(118),
                scale(144),
                scale(38),
            );
        } else {
            show_mv(pid, false, 0, 0, 10, 10);
        }
    }

    // --- PAGE 6: RIWAYAT AKTIVITAS ---
    let hx_clr = toolbar_card.right - scale(14) - scale(118);
    let hx_exp = hx_clr - scale(8) - scale(130);
    let hx_flg = hx_exp - scale(8) - scale(164);
    let hx_lab = hx_flg - scale(8) - scale(170);
    show_mv(
        ID_HIST_LAB_BTN,
        page == 6,
        hx_lab,
        pill_y,
        scale(170),
        pill_h,
    );
    show_mv(
        ID_HIST_CLEAR_BTN,
        page == 6,
        hx_clr,
        pill_y,
        scale(118),
        pill_h,
    );
    show_mv(
        ID_HIST_EXPORT_BTN,
        page == 6,
        hx_exp,
        pill_y,
        scale(130),
        pill_h,
    );
    show_mv(
        ID_HIST_FLAG_BTN,
        page == 6,
        hx_flg,
        pill_y,
        scale(164),
        pill_h,
    );
    show_mv(
        ID_HIST_CANVAS,
        page == 6,
        table_card.left + scale(8),
        table_card.top + scale(8),
        (table_card.right - table_card.left) - scale(16),
        (table_card.bottom - table_card.top) - scale(16),
    );
    if page == 6 {
        unsafe {
            let hc = GetDlgItem(w, ID_HIST_CANVAS);
            if hc != 0 {
                InvalidateRect(hc, 0, 1);
            }
        }
    }

    // --- PAGE 4: PENGATURAN (4 Clean Inline Sub-Tabs) ---
    let mut stx = toolbar_card.left + scale(12);
    for (sid, sw) in [
        (ID_SET_SUB_INSTALL, scale(140)),
        (ID_SET_SUB_BLOCK, scale(132)),
        (ID_SET_SUB_SCHED, scale(148)),
        (ID_SET_SUB_SYS, scale(154)),
    ] {
        show_mv(sid, page == 4, stx, pill_y, sw, pill_h);
        stx += sw + scale(6);
    }

    let is_s_inst = page == 4 && set_sub == 0;
    let is_s_blk = page == 4 && set_sub == 1;
    let is_s_sch = page == 4 && set_sub == 2;
    let is_s_sys = page == 4 && set_sub == 3;

    // Sub-tab 0: Pasang Klien
    let s0_y = sys_sec_card.top + scale(146);
    show_mv(
        ID_INSTALLER_BTN,
        is_s_inst,
        sys_sec_card.left + scale(18),
        s0_y,
        scale(164),
        scale(38),
    );
    show_mv(
        ID_SET_COPY_INSTALL,
        is_s_inst,
        sys_sec_card.left + scale(190),
        s0_y,
        scale(142),
        scale(38),
    );
    show_mv(
        ID_SET_COPY_PS,
        is_s_inst,
        sys_sec_card.left + scale(340),
        s0_y,
        scale(146),
        scale(38),
    );
    show_mv(
        ID_SYS_OTA_BTN,
        is_s_inst,
        sys_sec_card.left + scale(494),
        s0_y,
        scale(178),
        scale(38),
    );

    // Sub-tab 1: Blokir Situs (Inline Edit + Quick Presets!)
    show_mv(
        ID_INL_BLOCK_EDIT,
        is_s_blk,
        sys_sec_card.left + scale(28),
        sys_sec_card.top + scale(92),
        (sys_sec_card.right - sys_sec_card.left) - scale(56),
        scale(22),
    );
    let mut bx_p = sys_sec_card.left + scale(18);
    for (bid, bw) in [
        (ID_INL_BLOCK_ON, scale(178)),
        (ID_INL_BLOCK_OFF, scale(172)),
        (ID_BLK_PRESET_SOC, scale(122)),
        (ID_BLK_PRESET_GAME, scale(114)),
        (ID_BLK_PRESET_AI, scale(126)),
    ] {
        show_mv(bid, is_s_blk, bx_p, sys_sec_card.top + scale(146), bw, scale(38));
        bx_p += bw + scale(8);
    }

    // Sub-tab 2: Jadwal & Daya
    show_mv(
        ID_MENU_SCHEDULE,
        is_s_sch,
        sys_sec_card.left + scale(18),
        sys_sec_card.top + scale(134),
        scale(178),
        scale(38),
    );
    show_mv(
        ID_CLASS_MODE_BTN,
        is_s_sch,
        sys_sec_card.left + scale(206),
        sys_sec_card.top + scale(134),
        scale(164),
        scale(38),
    );
    let mut dy_x = sys_smb_card.left + scale(18);
    let dy_y = sys_smb_card.top + scale(88);
    for (bid, bw) in [
        (ID_WAKE_ALL_BTN, scale(152)),
        (ID_SHUT_ALL_BTN, scale(152)),
        (ID_ABORT_BTN, scale(138)),
        (ID_SYS_SLEEP_BTN, scale(146)),
        (ID_SYS_LOGOFF_BTN, scale(148)),
    ] {
        show_mv(bid, is_s_sch, dy_x, dy_y, bw, scale(38));
        dy_x += bw + scale(8);
    }

    // Sub-tab 3: Sistem & Mobile PWA (Kelola Lab & Akun khusus Superadmin)
    let mut sy_x1 = sys_sec_card.left + scale(18);
    let sy_y1 = sys_sec_card.top + scale(134);
    for (bid, bw) in [
        (ID_MENU_MOBILE_PWA, scale(156)),
        (ID_SET_MANAGE_LABS, scale(148)),
        (ID_MENU_USERS, scale(126)),
        (ID_SET_CHANGE_PW, scale(146)),
        (ID_SYS_COPYKEY_BTN, scale(144)),
        (ID_SYS_FIREWALL_BTN, scale(136)),
    ] {
        let vis = match bid {
            ID_SYS_FIREWALL_BTN => {
                if is_s_inst {
                    show_mv(
                        bid,
                        true,
                        sys_sec_card.left + scale(680),
                        s0_y,
                        scale(152),
                        scale(38),
                    );
                    continue;
                }
                is_s_sys && is_super
            }
            ID_SET_MANAGE_LABS | ID_MENU_USERS | ID_SYS_COPYKEY_BTN | ID_SET_CHANGE_PW => {
                is_s_sys && is_super
            }
            _ => is_s_sys,
        };
        show_mv(bid, vis, sy_x1, sy_y1, bw, scale(38));
        if vis {
            sy_x1 += bw + scale(8);
        }
    }
    let mut sy_x2 = sys_smb_card.left + scale(18);
    let sy_y2 = sys_smb_card.top + scale(88);
    for (bid, bw) in [
        (ID_LAYOUT_TOGGLE_BTN, scale(184)),
        (ID_EXPORT_BTN, scale(148)),
        (ID_MENU_AUDIT, scale(132)),
        (ID_MENU_HW_HIST, scale(162)),
        (ID_MENU_ABOUT, scale(136)),
    ] {
        show_mv(bid, is_s_sys, sy_x2, sy_y2, bw, scale(38));
        sy_x2 += bw + scale(8);
    }

    unsafe {
        let tbl = GetDlgItem(w, ID_TABLE_CANVAS);
        if tbl != 0 {
            InvalidateRect(tbl, 0, 1);
        }
        InvalidateRect(w, 0, 0);
    }
}

fn is_pill_button_id(id: i32) -> bool {
    matches!(
        id,
        ID_NAV_DASH
            | ID_NAV_PORTAL
            | ID_CAT_LAB
            | ID_CAT_KELOLA
            | ID_CAT_DIAG
            | ID_CAT_AKTIV
            | ID_CAT_SISTEM
            | ID_TOP_SEARCH_BTN
            | ID_LAYOUT_TOGGLE_BTN
            | ID_FULLSCREEN_BTN
            | ID_TOP_BELL_BTN
            | ID_TOP_AVATAR_BTN
            | ID_QUICK_ACT_BTN
            | ID_DASH_ALERT_ALL_BTN
            | ID_DASH_HEALTH_BTN
            | ID_DASH_PERIOD_BTN
            | ID_NAV_MONITOR
            | ID_MON_SNAP_ALL_BTN
            | ID_REMOTE_BTN
            | ID_THEME_BTN
            | ID_DASH_ALL_PC_BTN
            | ID_PORTAL_BROWSER_BTN
            | ID_PORTAL_COPY_BTN
            | ID_PORTAL_PUSH_BTN
            | ID_PORTAL_FOLDER_BTN
            | ID_SEND_FILE_BTN
            | ID_DASH_SC_FILE
            | ID_DASH_SC_INSTALL
            | ID_DASH_SC_MON
            | ID_DASH_SC_LOCK
            | ID_DASH_SC_UNLOCK
            | ID_DASH_SC_MSG
            | ID_DASH_SC_PORTAL
            | ID_DASH_SC_HIST
            | ID_HIST_FLAG_BTN
            | ID_HIST_EXPORT_BTN
            | ID_HIST_CLEAR_BTN
            | ID_MENU_APP_CTRL
            | ID_MENU_SCHEDULE
            | ID_MENU_HW_HIST
            | ID_MENU_AUDIT
            | ID_MENU_USERS
            | ID_MENU_ABOUT
            | ID_MENU_GUIDE
            | ID_MENU_MOBILE_PWA
            | ID_BROADCAST_BTN
            | ID_WEB_BLOCK_BTN
            | ID_MON_MAP_BTN
            | ID_LAB_VIEW_GRID
            | ID_LAB_VIEW_TABLE
            | ID_LAB_VIEW_MAP
            | ID_LAB_LOCK_ALL
            | ID_LAB_UNLOCK_ALL
            | ID_PORTAL_SUB_TUGAS
            | ID_PORTAL_SUB_MATERI
            | ID_INL_PORTAL_SAVE
            | ID_SET_SUB_INSTALL
            | ID_SET_SUB_BLOCK
            | ID_SET_SUB_SCHED
            | ID_SET_SUB_SYS
            | ID_SET_COPY_INSTALL
            | ID_INL_BLOCK_ON
            | ID_INL_BLOCK_OFF
            | ID_LAB_BACK_ALL
            | ID_SET_MANAGE_LABS
            | ID_RENAME_LAB_BTN
            | ID_SYS_FIREWALL_BTN
            | ID_SYS_COPYKEY_BTN
            | ID_SYS_OTA_BTN
            | ID_SYS_SLEEP_BTN
            | ID_SYS_LOGOFF_BTN
            | ID_BROWSE_BTN
            | ID_LAB_DROP_BTN
            | ID_REFRESH_BTN
            | ID_WAKE_BTN
            | ID_RESTART_BTN
            | ID_SHUTDOWN_BTN
            | ID_ABORT_BTN
            | ID_WAKE_ALL_BTN
            | ID_SHUT_ALL_BTN
            | ID_EXPORT_BTN
            | ID_OPENLOG_BTN
            | ID_INSTALLER_BTN
            | ID_PORTAL_BTN
            | ID_CLASS_MODE_BTN
            | ID_AUTOSYNC_BTN
            | ID_PING_BTN
            | ID_COPY_IP_BTN
            | ID_COPY_SPEC_BTN
            | ID_CLEAN_STALE_BTN
            | ID_MSG_BTN
            | ID_LOCK_BTN
            | ID_UNLOCK_BTN
            | ID_URL_BTN
            | ID_TAB_ALL
            | ID_TAB_ONLINE
            | ID_TAB_OFFLINE
            | ID_TAB_ISSUE
            | ID_HIST_LAB_BTN
            | ID_DASH_TOP_BTN
            | ID_SET_COPY_PS
            | ID_BLK_PRESET_SOC
            | ID_BLK_PRESET_GAME
            | ID_BLK_PRESET_AI
            | ID_SET_CHANGE_PW
    )
}

unsafe extern "system" fn proc(w: H, m: u32, a: usize, b: H) -> H {
    match m {
        WM_ERASEBKGND => return 1,
        WM_PAINT => {
            paint_dashboard(w);
            return 0;
        }
        WM_DRAWITEM => {
            if b != 0 {
                let dis = &*(b as *const DrawItemStruct);
                if dis.ctl_type == 4 {
                    draw_pill_button(dis, 0);
                    return 1;
                }
            }
        }
        WM_SETCURSOR => {
            let child = a as H;
            let cid = if child != 0 && child != w {
                GetDlgCtrlID(child)
            } else {
                0
            };
            let prev_hover = STATE.with(|st| st.borrow().hovered_btn);
            let next_hover = if is_pill_button_id(cid) { cid } else { 0 };
            if prev_hover != next_hover {
                STATE.with(|st| st.borrow_mut().hovered_btn = next_hover);
                if prev_hover != 0 {
                    InvalidateRect(GetDlgItem(w, prev_hover), 0, 0);
                }
                if next_hover != 0 {
                    InvalidateRect(GetDlgItem(w, next_hover), 0, 0);
                }
            }
            if next_hover != 0 {
                SetCursor(STATE.with(|st| st.borrow().cursor_hand));
                return 1;
            }
            if child == w {
                let (is_dash, kpis, hand) = STATE.with(|st| {
                    let s = st.borrow();
                    (s.active_page == 0, s.metrics.kpi_cards, s.cursor_hand)
                });
                if is_dash {
                    let mut pt = Point { x: 0, y: 0 };
                    let mut wrc = Rect::default();
                    let mut crc = Rect::default();
                    if GetCursorPos(&mut pt) != 0
                        && GetWindowRect(w, &mut wrc) != 0
                        && GetClientRect(w, &mut crc) != 0
                    {
                        let border_x = ((wrc.right - wrc.left) - (crc.right - crc.left)) / 2;
                        let title_y = (wrc.bottom - wrc.top) - (crc.bottom - crc.top) - border_x;
                        let cx = pt.x - wrc.left - border_x;
                        let cy = pt.y - wrc.top - title_y;
                        if kpis
                            .iter()
                            .any(|r| cx >= r.left && cx <= r.right && cy >= r.top && cy <= r.bottom)
                        {
                            SetCursor(hand);
                            return 1;
                        }
                    }
                }
            }
            return DefWindowProcW(w, m, a, b);
        }
        WM_LBUTTONDOWN => {
            let x = (b & 0xFFFF) as i16 as i32;
            let y = ((b >> 16) & 0xFFFF) as i16 as i32;
            let hit_kpi = STATE.with(|st| {
                let s = st.borrow();
                if s.active_page != 0 {
                    return None;
                }
                s.metrics
                    .kpi_cards
                    .iter()
                    .position(|r| x >= r.left && x <= r.right && y >= r.top && y <= r.bottom)
            });
            if let Some(kpi_idx) = hit_kpi {
                STATE.with(|st| st.borrow_mut().active_page = 1);
                layout(w);
                set_filter_tab(w, kpi_idx as i32);
            } else {
                // Klik pada Kartu Daftar Lab (Page 1 overview) -> langsung Masuk Lab tersebut!
                let hit_lab = STATE.with(|st| {
                    let s = st.borrow();
                    if s.active_page != 1 || !s.selected_lab.is_empty() || s.current_role == "GURU"
                    {
                        return None;
                    }
                    s.lab_cards_rects
                        .iter()
                        .find(|(_, r)| x >= r.left && x <= r.right && y >= r.top && y <= r.bottom)
                        .map(|(name, _)| name.clone())
                });
                if let Some(lname) = hit_lab {
                    STATE.with(|st| {
                        let mut s = st.borrow_mut();
                        s.selected_lab = lname.clone();
                        s.selected_idx = None;
                        s.page_anim = 0.0;
                    });
                    set_text(w, ID_LAB_DROP_BTN, &lname);
                    trigger_anim(w);
                    refresh(w, false);
                    layout(w);
                }
            }
        }
        WM_COMMAND => {
            let id = (a & 0xFFFF) as i32;
            let code = (a >> 16) & 0xFFFF;
            command(w, id, code);
        }
        WM_SIZE => layout(w),
        WM_GETMINMAXINFO => {
            if b != 0 {
                let mmi = &mut *(b as *mut MinMaxInfo);
                mmi.min_track_x = scale(1140);
                mmi.min_track_y = scale(700);
            }
        }
        WM_CTLCOLOREDIT => {
            let hdc = a as H;
            let t = current_theme();
            SetBkMode(hdc, 2);
            SetBkColor(hdc, t.pale);
            SetTextColor(hdc, t.text);
            return STATE.with(|st| {
                let s = st.borrow();
                if s.dark_mode {
                    s.pale_brush_dark
                } else {
                    s.soft_tint_brush
                }
            });
        }
        WM_CTLCOLORSTATIC => {
            let hdc = a as H;
            let t = current_theme();
            SetBkMode(hdc, 2);
            SetBkColor(hdc, t.surface);
            SetTextColor(hdc, t.text);
            return STATE.with(|st| {
                let s = st.borrow();
                if s.dark_mode {
                    s.surface_brush_dark
                } else {
                    s.white_brush
                }
            });
        }
        WM_TIMER => {
            if a == 2 {
                let mut pt = Point { x: 0, y: 0 };
                if GetCursorPos(&mut pt) != 0 {
                    let under = WindowFromPoint(pt);
                    let cid = if under != 0 { GetDlgCtrlID(under) } else { 0 };
                    let next = if is_pill_button_id(cid) { cid } else { 0 };
                    let prev = STATE.with(|st| st.borrow().hovered_btn);
                    if prev != next {
                        STATE.with(|st| st.borrow_mut().hovered_btn = next);
                        trigger_anim(w);
                        if prev != 0 {
                            InvalidateRect(GetDlgItem(w, prev), 0, 0);
                        }
                        if next != 0 {
                            InvalidateRect(GetDlgItem(w, next), 0, 0);
                        }
                    }
                }
            } else if a == 3 {
                // Smooth 60fps UI Animation Engine (Dark/Light crossfade, Hover, Click, Page/Tab glide)
                let (keep_going, repaint_main, dirty_btns) = STATE.with(|st| {
                    let mut s = st.borrow_mut();
                    let mut active = false;
                    let mut main_dirty = false;
                    let mut btns = Vec::new();

                    let target_theme = if s.dark_mode { 1.0f32 } else { 0.0f32 };
                    if (s.theme_anim - target_theme).abs() > 0.015 {
                        s.theme_anim += (target_theme - s.theme_anim) * 0.24;
                        active = true;
                        main_dirty = true;
                    } else if (s.theme_anim - target_theme).abs() > 0.0 {
                        s.theme_anim = target_theme;
                        main_dirty = true;
                    }

                    if s.page_anim < 0.995 {
                        s.page_anim = (s.page_anim + 0.14).min(1.0);
                        active = true;
                        main_dirty = true;
                    }

                    if s.btn_click_anim > 0.01 {
                        s.btn_click_anim = (s.btn_click_anim - 0.16).max(0.0);
                        if s.btn_click_id != 0 {
                            btns.push(s.btn_click_id);
                        }
                        if s.btn_click_anim > 0.01 {
                            active = true;
                        }
                    }

                    let hov = s.hovered_btn;
                    if hov != 0 {
                        s.btn_anim.entry(hov).or_insert(0.0);
                    }
                    let keys: Vec<i32> = s.btn_anim.keys().copied().collect();
                    for k in keys {
                        let target = if k == hov { 1.0f32 } else { 0.0f32 };
                        if let Some(v) = s.btn_anim.get_mut(&k) {
                            if (*v - target).abs() > 0.02 {
                                *v += (target - *v) * 0.28;
                                btns.push(k);
                                active = true;
                            } else {
                                *v = target;
                                btns.push(k);
                                if target == 0.0 {
                                    s.btn_anim.remove(&k);
                                }
                            }
                        }
                    }
                    (active, main_dirty, btns)
                });
                if repaint_main {
                    InvalidateRect(w, 0, 0);
                    for cid in [
                        ID_SIDEBAR_CANVAS,
                        ID_TABLE_CANVAS,
                        ID_MONITOR_GRID,
                        ID_HIST_CANVAS,
                    ] {
                        let ch = GetDlgItem(w, cid);
                        if ch != 0 {
                            InvalidateRect(ch, 0, 0);
                        }
                    }
                }
                for bid in dirty_btns {
                    let bh = GetDlgItem(w, bid);
                    if bh != 0 {
                        InvalidateRect(bh, 0, 0);
                    }
                }
                if !keep_going {
                    KillTimer(w, 3);
                }
            } else if a == 1 {
                let (do_refresh, new_lbl) = STATE.with(|st| {
                    let mut s = st.borrow_mut();
                    if !s.auto_sync {
                        return (false, None);
                    }
                    if s.sync_countdown <= 1 {
                        s.sync_countdown = 2;
                        (true, Some("Sync 2d".to_string()))
                    } else {
                        s.sync_countdown -= 1;
                        (false, Some(format!("Sync {}d", s.sync_countdown)))
                    }
                });
                if let Some(lbl) = new_lbl {
                    set_text(w, ID_AUTOSYNC_BTN, &lbl);
                }
                if do_refresh {
                    refresh(w, false);
                }

                // Penjadwalan Otomatis Harian (WIB)
                let sched_fire = STATE.with(|st| {
                    let mut s = st.borrow_mut();
                    if s.sched_time.is_empty() {
                        return None;
                    }
                    let wib = now() + 7 * 3600;
                    let day = wib / 86_400;
                    if day == s.sched_last_day {
                        return None;
                    }
                    let hh = (wib % 86_400) / 3600;
                    let mm = (wib % 3600) / 60;
                    let cur_hhmm = format!("{hh:02}:{mm:02}");
                    if cur_hhmm == s.sched_time {
                        s.sched_last_day = day;
                        let pcs: Vec<String> = s
                            .rows
                            .iter()
                            .filter(|r| r.is_online)
                            .map(|r| r.pc.clone())
                            .collect();
                        Some((s.lan_hub.clone(), s.sched_action.clone(), pcs))
                    } else {
                        None
                    }
                });
                if let Some((Some(lh), act, pcs)) = sched_fire {
                    for pc in &pcs {
                        LanHub::enqueue_command(&lh, pc, &act, "");
                    }
                    record_audit_log(&format!(
                        "Jadwal otomatis mengeksekusi {act} ke {} PC Online",
                        pcs.len()
                    ));
                }

                // Timer Sesi Kelas (peringatan 5 menit & tutup Portal otomatis saat 00:00)
                let timer_event = STATE.with(|st| {
                    let mut s = st.borrow_mut();
                    if s.session_secs_left == 0 {
                        return 0u8;
                    }
                    s.session_secs_left -= 1;
                    if s.session_secs_left == 300 && !s.session_warned_5m {
                        s.session_warned_5m = true;
                        1
                    } else if s.session_secs_left == 0 {
                        2
                    } else {
                        3
                    }
                });
                if timer_event == 1 {
                    let (lh_opt, pcs) = STATE.with(|st| {
                        let s = st.borrow();
                        (
                            s.lan_hub.clone(),
                            s.rows
                                .iter()
                                .filter(|r| r.is_online)
                                .map(|r| r.pc.clone())
                                .collect::<Vec<_>>(),
                        )
                    });
                    if let Some(lh) = lh_opt {
                        for pc in &pcs {
                            LanHub::enqueue_command(
                                &lh,
                                pc,
                                "MSG",
                                "Perhatian: Waktu sesi tinggal 5 menit! Harap segera simpan dan kumpulkan tugas Anda.",
                            );
                        }
                    }
                    InvalidateRect(w, 0, 0);
                } else if timer_event == 2 {
                    let ph_opt = STATE.with(|st| {
                        let mut s = st.borrow_mut();
                        s.admin_cfg.portal_accepting = false;
                        let _ = s.admin_cfg.save();
                        s.portal_hub.clone()
                    });
                    if let Some(ph) = ph_opt {
                        if let Ok(mut g) = ph.lock() {
                            g.config.accepting_uploads = false;
                        }
                    }
                    InvalidateRect(w, 0, 0);
                    dialog(
                        w,
                        "Waktu Sesi Kelas telah selesai (00:00).\n\nPortal Pengumpulan Tugas otomatis ditutup agar tidak ada unggahan terlambat.",
                        0x40,
                    );
                } else if timer_event == 3 {
                    InvalidateRect(w, 0, 0);
                }
            }
        }
        WM_DESTROY => PostQuitMessage(0),
        _ => return DefWindowProcW(w, m, a, b),
    }
    0
}

fn resolve_design_font_family(dpi: i32) -> String {
    unsafe {
        let hdc = GetDC(0);
        if hdc == 0 {
            return "Segoe UI".into();
        }
        let candidates = [
            "Plus Jakarta Sans",
            "Jakarta Plus Sans",
            "Segoe UI Variable Text",
            "Poppins",
        ];
        for fam in candidates {
            let test_font = CreateFontW(
                -MulDiv(10, dpi, 72),
                0,
                0,
                0,
                400,
                0,
                0,
                0,
                1,
                0,
                0,
                5,
                0,
                wide(fam).as_ptr(),
            );
            let old = SelectObject(hdc, test_font);
            let mut face_buf = [0u16; 64];
            GetTextFaceW(hdc, face_buf.len() as i32, face_buf.as_mut_ptr());
            SelectObject(hdc, old);
            DeleteObject(test_font);
            let got = text(&face_buf).to_ascii_lowercase();
            let want = fam.to_ascii_lowercase();
            if got.contains(&want) || (want.contains("jakarta") && got.contains("jakarta")) {
                ReleaseDC(0, hdc);
                return fam.into();
            }
        }
        ReleaseDC(0, hdc);
        "Segoe UI".into()
    }
}

fn create_design_font(family: &str, pt: i32, weight: i32, dpi: i32) -> H {
    unsafe {
        CreateFontW(
            -MulDiv(pt, dpi, 72),
            0,
            0,
            0,
            weight,
            0,
            0,
            0,
            1,
            0,
            0,
            5,
            0,
            wide(family).as_ptr(),
        )
    }
}

fn main() {
    std::panic::set_hook(Box::new(|info| {
        let dir = local("InksLab");
        let _ = fs::create_dir_all(&dir);
        if let Ok(mut f) = fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(dir.join("InksLab-Crash.log"))
        {
            use std::io::Write;
            let ts = format_timestamp_utc_offset(now(), 7 * 3600);
            let _ = writeln!(f, "[{ts} WIB] PANIC: {info}");
        }
    }));
    let args: Vec<String> = std::env::args().collect();
    let allow_splash = !args.iter().any(|a| a == "--no-splash");

    unsafe {
        let _ = SetProcessDPIAware();
        let _ = CoInitializeEx(0, 2);

        let hdc = GetDC(0);
        let dpi = if hdc != 0 {
            let d = GetDeviceCaps(hdc, 90);
            ReleaseDC(0, hdc);
            if d > 0 {
                d
            } else {
                96
            }
        } else {
            96
        };

        let family = resolve_design_font_family(dpi);
        let instance = GetModuleHandleW(0);
        let mut app_icon = LoadIconW(instance, 1);
        if app_icon == 0 {
            app_icon = LoadIconW(0, 32512);
        }
        let arrow_cursor = LoadCursorW(0, 32512);
        let hand_cursor = LoadCursorW(0, 32649);

        let bg_brush = CreateSolidBrush(COL_PAGE_BG);
        let white_brush = CreateSolidBrush(COL_WHITE);
        let soft_tint_brush = CreateSolidBrush(COL_SOFT_TINT);
        let dark_t = theme_colors(true);
        let bg_brush_dark = CreateSolidBrush(dark_t.bg);
        let surface_brush_dark = CreateSolidBrush(dark_t.surface);
        let pale_brush_dark = CreateSolidBrush(dark_t.pale);

        let font_regular = create_design_font(&family, 9, 400, dpi);
        let font_medium = create_design_font(&family, 9, 600, dpi);
        let font_bold = create_design_font(&family, 10, 700, dpi);
        let font_h1 = create_design_font(&family, 18, 600, dpi);
        let font_h2 = create_design_font(&family, 12, 600, dpi);
        let font_kpi_num = create_design_font(&family, 21, 600, dpi);
        let font_micro = create_design_font(&family, 8, 500, dpi);

        let splash_kicker = create_design_font(&family, 8, 600, dpi);
        let splash_brand = create_design_font(&family, 21, 700, dpi);
        let splash_sub = create_design_font(&family, 9, 400, dpi);
        let splash_status = create_design_font(&family, 9, 600, dpi);
        let splash_badge = create_design_font(&family, 8, 600, dpi);

        GLOBAL_DPI.store(dpi, std::sync::atomic::Ordering::Relaxed);
        STATE.with(|st| {
            let mut s = st.borrow_mut();
            s.instance = instance;
            s.dpi = dpi;
            s.font_name = family.clone();
            s.bg_brush = bg_brush;
            s.white_brush = white_brush;
            s.soft_tint_brush = soft_tint_brush;
            s.bg_brush_dark = bg_brush_dark;
            s.surface_brush_dark = surface_brush_dark;
            s.pale_brush_dark = pale_brush_dark;
            s.font_regular = font_regular;
            s.font_medium = font_medium;
            s.font_bold = font_bold;
            s.font_h1 = font_h1;
            s.font_h2 = font_h2;
            s.font_kpi_num = font_kpi_num;
            s.font_micro = font_micro;
            s.cursor_hand = hand_cursor;
            s.cursor_arrow = arrow_cursor;
            s.splash.font_kicker = splash_kicker;
            s.splash.font_brand = splash_brand;
            s.splash.font_sub = splash_sub;
            s.splash.font_status = splash_status;
            s.splash.font_badge = splash_badge;
            s.splash.stage = "Menyiapkan kriptografi & server LAN InksLab...".into();
        });

        // Daftarkan seluruh kelas jendela kustom terlebih dahulu
        let modal_cls = wide("InksLabModal");
        RegisterClassW(&Class {
            style: CS_DROPSHADOW,
            proc: modal_proc,
            extra: 0,
            window: 0,
            instance,
            icon: app_icon,
            cursor: arrow_cursor,
            brush: white_brush,
            menu: 0,
            name: modal_cls.as_ptr(),
        });

        let portal_modal_cls = wide("InksLabPortalModal");
        RegisterClassW(&Class {
            style: CS_DROPSHADOW,
            proc: portal_modal_proc,
            extra: 0,
            window: 0,
            instance,
            icon: app_icon,
            cursor: arrow_cursor,
            brush: white_brush,
            menu: 0,
            name: portal_modal_cls.as_ptr(),
        });

        let class_modal_cls = wide("InksLabClassModal");
        RegisterClassW(&Class {
            style: CS_DROPSHADOW,
            proc: class_modal_proc,
            extra: 0,
            window: 0,
            instance,
            icon: app_icon,
            cursor: arrow_cursor,
            brush: white_brush,
            menu: 0,
            name: class_modal_cls.as_ptr(),
        });

        let drop_cls = wide("InksLabDropdownPopup");
        RegisterClassW(&Class {
            style: CS_DROPSHADOW,
            proc: dropdown_proc,
            extra: 0,
            window: 0,
            instance,
            icon: 0,
            cursor: hand_cursor,
            brush: white_brush,
            menu: 0,
            name: drop_cls.as_ptr(),
        });

        let table_cls = wide("InksLabTable");
        RegisterClassW(&Class {
            style: CS_DBLCLKS | 0x0003,
            proc: table_proc,
            extra: 0,
            window: 0,
            instance,
            icon: 0,
            cursor: arrow_cursor,
            brush: white_brush,
            menu: 0,
            name: table_cls.as_ptr(),
        });

        let mon_cls = wide("InksLabMonitorGrid");
        RegisterClassW(&Class {
            style: CS_DBLCLKS | 0x0003,
            proc: monitor_grid_proc,
            extra: 0,
            window: 0,
            instance,
            icon: 0,
            cursor: arrow_cursor,
            brush: white_brush,
            menu: 0,
            name: mon_cls.as_ptr(),
        });

        let hist_cls = wide("InksLabHistCanvas");
        RegisterClassW(&Class {
            style: 0x0003,
            proc: hist_canvas_proc,
            extra: 0,
            window: 0,
            instance,
            icon: 0,
            cursor: arrow_cursor,
            brush: white_brush,
            menu: 0,
            name: hist_cls.as_ptr(),
        });

        let sb_cls = wide("InksLabSidebarCanvas");
        RegisterClassW(&Class {
            style: 0x0003,
            proc: sidebar_canvas_proc,
            extra: 0,
            window: 0,
            instance,
            icon: 0,
            cursor: arrow_cursor,
            brush: white_brush,
            menu: 0,
            name: sb_cls.as_ptr(),
        });

        let rem_cls = wide("InksLabRemoteModal");
        RegisterClassW(&Class {
            style: CS_DROPSHADOW,
            proc: remote_modal_proc,
            extra: 0,
            window: 0,
            instance,
            icon: app_icon,
            cursor: arrow_cursor,
            brush: white_brush,
            menu: 0,
            name: rem_cls.as_ptr(),
        });

        // 1. Autentikasi Multi-Peran (Setup Awal Jumlah Lab atau Login Superadmin / Teknisi / Guru)
        let Some((admin_cfg, cur_user, cur_role, locked_lab)) = authenticate_admin_flow() else {
            return;
        };

        // 2. Jalankan Server LAN Terotentikasi (UDP :47821 + TCP :47822) & Portal Tugas Lokal (HTTP :8080)
        let hub = LanHub::new(admin_cfg.secret_key.clone());
        let agent_tpl = std::env::current_exe()
            .ok()
            .and_then(|p| p.parent().map(|d| d.join("InksLab-Agent.exe")))
            .filter(|p| p.exists())
            .unwrap_or_else(|| PathBuf::from("InksLab-Agent.exe"));
        let _ = LanHub::load_agent_template(&hub, &agent_tpl);
        start_lan_services(Arc::clone(&hub));

        let p_cfg = portal_config_from_admin(&admin_cfg);
        let p_port_init = p_cfg.port;
        let p_hub = PortalHub::new(p_cfg.clone());
        attach_mobile_admin(
            &p_hub,
            Arc::clone(&hub),
            admin_cfg.password_salt.clone(),
            admin_cfg.password_hash.clone(),
        );
        let _ = start_or_update_portal(Arc::clone(&p_hub), p_cfg);
        if agent_tpl.exists() {
            let all_ips = detect_all_local_ipv4();
            let init_host = if !all_ips.is_empty() {
                all_ips.join(",")
            } else if !admin_cfg.master_host_hint.trim().is_empty() {
                admin_cfg.master_host_hint.trim().to_string()
            } else {
                p_hub
                    .lock()
                    .ok()
                    .map(|g| g.local_ip.clone())
                    .unwrap_or_default()
            };
            set_installer_source(
                &p_hub,
                agent_tpl.clone(),
                ClientBundleConfig {
                    lab_name: admin_cfg.labs_serialized(),
                    secret_key: admin_cfg.secret_key.clone(),
                    master_host: init_host,
                    shared_folder: admin_cfg.shared_folder.clone(),
                    tcp_port: CONTROL_PORT,
                },
            );
        }

        // Coba buka aturan Windows Firewall secara diam-diam di background (otomatis sukses bila Admin)
        std::thread::spawn(move || {
            let _ = ensure_firewall_rules_silent(p_port_init);
        });

        STATE.with(|st| {
            let mut s = st.borrow_mut();
            s.admin_cfg = admin_cfg.clone();
            s.labs = admin_cfg.lab_list.clone();
            s.current_user = cur_user.clone();
            s.current_role = cur_role.clone();
            s.locked_lab = locked_lab.clone();
            if cur_role == "GURU" && !locked_lab.is_empty() {
                s.selected_lab = locked_lab.clone();
                s.active_page = 1;
            }
            if !admin_cfg.blocked_domains.trim().is_empty() {
                s.blocked_domains = admin_cfg.blocked_domains.clone();
            }
            if cur_role == "GURU" && !locked_lab.is_empty() {
                s.hist_lab_filter = locked_lab.clone();
            }
            s.lan_hub = Some(Arc::clone(&hub));
            s.portal_hub = Some(Arc::clone(&p_hub));
            s.seating_pos = load_seating_map();
        });

        // 3. Tampilkan Splash Screen Modern
        let splash_cls = wide("InksLabSplash");
        let mut splash_hwnd: H = 0;
        if allow_splash {
            RegisterClassW(&Class {
                style: CS_DROPSHADOW,
                proc: splash_proc,
                extra: 0,
                window: 0,
                instance,
                icon: app_icon,
                cursor: arrow_cursor,
                brush: 0,
                menu: 0,
                name: splash_cls.as_ptr(),
            });
            let sw = scale(595);
            let sh = scale(320);
            let sx = (GetSystemMetrics(0) - sw) / 2;
            let sy = (GetSystemMetrics(1) - sh) / 2;
            splash_hwnd = CreateWindowExW(
                WS_EX_TOPMOST | WS_EX_TOOLWINDOW,
                splash_cls.as_ptr(),
                wide("Memuat InksLab...").as_ptr(),
                WS_POPUP,
                sx,
                sy,
                sw,
                sh,
                0,
                0,
                instance,
                0,
            );
            if splash_hwnd != 0 {
                let rgn = CreateRoundRectRgn(0, 0, sw + 1, sh + 1, scale(10), scale(10));
                if rgn != 0 {
                    SetWindowRgn(splash_hwnd, rgn, 1);
                }
                ShowWindow(splash_hwnd, 5);
                SetTimer(splash_hwnd, 99, 120, 0);
                UpdateWindow(splash_hwnd);
                set_splash_stage(
                    splash_hwnd,
                    30,
                    "Mengaktifkan UDP Auto-Discovery & Server TCP Terenkripsi...",
                    200,
                );
            }
        }

        // 4. Bangun Jendela Dashboard Utama
        let main_cls = wide("InksLabNative");
        RegisterClassW(&Class {
            style: 0,
            proc,
            extra: 0,
            window: 0,
            instance,
            icon: app_icon,
            cursor: arrow_cursor,
            brush: bg_brush,
            menu: 0,
            name: main_cls.as_ptr(),
        });

        let win_w = scale(1340);
        let win_h = scale(820);
        let win_x = ((GetSystemMetrics(0) - win_w) / 2).max(0);
        let win_y = ((GetSystemMetrics(1) - win_h) / 2).max(0);

        let w = CreateWindowExW(
            0,
            main_cls.as_ptr(),
            wide("InksLab 2.0 PRO  •  Telemetri, Keamanan Kunci Lab & Kendali Terpusat").as_ptr(),
            WS_OVERLAPPEDWINDOW | WS_CLIPCHILDREN,
            win_x,
            win_y,
            win_w,
            win_h,
            0,
            0,
            instance,
            0,
        );
        if w == 0 {
            if splash_hwnd != 0 {
                DestroyWindow(splash_hwnd);
            }
            return;
        }
        STATE.with(|st| st.borrow_mut().main_hwnd = w);

        let add = |class: &str, id: i32, s: &str, style: u32, font: H| -> H {
            let ctrl = CreateWindowExW(
                0,
                wide(class).as_ptr(),
                wide(s).as_ptr(),
                WS_CHILD | WS_VISIBLE | style,
                0,
                0,
                10,
                10,
                w,
                id as H,
                instance,
                0,
            );
            if font != 0 {
                SendMessageW(ctrl, WM_SETFONT, font as usize, 1);
            }
            ctrl
        };
        let add_pill = |id: i32, label: &str| -> H {
            add("BUTTON", id, label, WS_TABSTOP | BS_OWNERDRAW, font_medium)
        };

        // Topbar 5 Clean Tabs (mirrors Sidebar 5 Menus)
        add_pill(ID_NAV_DASH, "Dashboard");
        add_pill(ID_CAT_LAB, "Ruang Lab");
        add_pill(ID_CAT_DIAG, "Layar");
        add_pill(ID_CAT_KELOLA, "Kendali");
        add_pill(ID_NAV_PORTAL, "Tugas & Materi");
        add_pill(ID_CAT_AKTIV, "Riwayat");
        add_pill(ID_CAT_SISTEM, "Pengaturan");
        add_pill(ID_MENU_APP_CTRL, "Aplikasi");
        add_pill(ID_MENU_SCHEDULE, "Atur Jadwal");
        add_pill(ID_MENU_MOBILE_PWA, "Admin HP (PWA)");
        add_pill(ID_MENU_USERS, "Pengguna");
        add_pill(ID_MENU_AUDIT, "Audit Log");
        add_pill(ID_MENU_HW_HIST, "Riwayat HW");
        add_pill(ID_MENU_GUIDE, "Panduan");
        add_pill(ID_MENU_ABOUT, "Tentang");
        add_pill(ID_BROADCAST_BTN, "Siaran HD");
        add_pill(ID_WEB_BLOCK_BTN, "Blokir Web");
        add_pill(ID_MON_MAP_BTN, "Denah");
        add_pill(ID_LAB_VIEW_GRID, "Grid");
        add_pill(ID_LAB_VIEW_TABLE, "Tabel");
        add_pill(ID_LAB_VIEW_MAP, "Denah");
        add_pill(ID_LAB_LOCK_ALL, "Kunci All");
        add_pill(ID_LAB_UNLOCK_ALL, "Buka All");
        add_pill(ID_PORTAL_SUB_TUGAS, "Portal Tugas");
        add_pill(ID_PORTAL_SUB_MATERI, "Kirim Materi");
        add_pill(ID_INL_PORTAL_SAVE, "Simpan Portal");
        add_pill(ID_SET_SUB_INSTALL, "Pasang Klien");
        add_pill(ID_SET_SUB_BLOCK, "Blokir Situs");
        add_pill(ID_SET_SUB_SCHED, "Jadwal & Daya");
        add_pill(ID_SET_SUB_SYS, "Sistem & HP");
        add_pill(ID_SET_COPY_INSTALL, "Salin Link");
        add_pill(ID_INL_BLOCK_ON, "Aktifkan Blokir");
        add_pill(ID_INL_BLOCK_OFF, "Buka Semua Situs");
        add_pill(ID_LAB_BACK_ALL, "← Semua Lab");
        add_pill(ID_SET_MANAGE_LABS, "Atur Jumlah Lab");
        add_pill(ID_RENAME_LAB_BTN, "Ganti Nama Lab");
        add_pill(ID_DASH_TOP_BTN, "Lihat semua");
        add_pill(ID_SET_COPY_PS, "Salin Win+R");
        add_pill(ID_BLK_PRESET_SOC, "+ Sosmed");
        add_pill(ID_BLK_PRESET_GAME, "+ Game");
        add_pill(ID_BLK_PRESET_AI, "+ AI / GPT");
        add_pill(ID_SET_CHANGE_PW, "Ubah Password");
        let ed_pdom = add(
            "EDIT",
            ID_INL_PORTAL_DOM,
            &format!("{}:{}", admin_cfg.portal_domain, admin_cfg.portal_port),
            WS_TABSTOP | ES_AUTOHSCROLL,
            font_regular,
        );
        SendMessageW(
            ed_pdom,
            EM_SETCUEBANNER,
            1,
            wide("inkslab.com:8080").as_ptr() as H,
        );
        let ed_pcls = add(
            "EDIT",
            ID_INL_PORTAL_CLS,
            &admin_cfg.portal_classes,
            WS_TABSTOP | ES_AUTOHSCROLL,
            font_regular,
        );
        SendMessageW(
            ed_pcls,
            EM_SETCUEBANNER,
            1,
            wide("X-RPL-1, XI-TKJ-1").as_ptr() as H,
        );
        let ed_pdir = add(
            "EDIT",
            ID_INL_PORTAL_DIR,
            &admin_cfg.portal_dir,
            WS_TABSTOP | ES_AUTOHSCROLL,
            font_regular,
        );
        SendMessageW(
            ed_pdir,
            EM_SETCUEBANNER,
            1,
            wide("Folder tugas...").as_ptr() as H,
        );
        let ed_blk = add(
            "EDIT",
            ID_INL_BLOCK_EDIT,
            "youtube.com, tiktok.com, instagram.com, facebook.com, chatgpt.com, poki.com, crazygames.com, roblox.com",
            WS_TABSTOP | ES_AUTOHSCROLL,
            font_regular,
        );
        SendMessageW(
            ed_blk,
            EM_SETCUEBANNER,
            1,
            wide("youtube.com, tiktok.com, ...").as_ptr() as H,
        );
        add_pill(ID_TOP_SEARCH_BTN, "");
        add_pill(ID_LAYOUT_TOGGLE_BTN, "Sidebar / Topbar");
        add_pill(ID_FULLSCREEN_BTN, "");
        add_pill(ID_THEME_BTN, "");
        add_pill(ID_TOP_BELL_BTN, "");
        add_pill(ID_TOP_AVATAR_BTN, "AD");
        add_pill(ID_QUICK_ACT_BTN, "Aksi cepat");
        add_pill(ID_DASH_ALL_PC_BTN, "Lihat semua");
        add_pill(ID_DASH_ALERT_ALL_BTN, "Lihat semua");
        add_pill(ID_DASH_HEALTH_BTN, "");
        add_pill(ID_DASH_PERIOD_BTN, "Hari ini");

        // Header & Global Action Buttons
        add_pill(ID_CLEAN_STALE_BTN, "Bersih Usang");
        add_pill(ID_AUTOSYNC_BTN, "Sync 2d");
        add_pill(ID_CLASS_MODE_BTN, "Mode Kelas");
        add_pill(ID_PORTAL_BTN, "Atur Portal Lengkap");
        add_pill(ID_INSTALLER_BTN, "Buat Installer");

        // Portal & System Dedicated Page Buttons
        add_pill(ID_PORTAL_BROWSER_BTN, "Buka Browser");
        add_pill(ID_PORTAL_COPY_BTN, "Salin Link");
        add_pill(ID_PORTAL_PUSH_BTN, "Buka Semua PC");
        add_pill(ID_PORTAL_FOLDER_BTN, "Folder Tugas");
        add_pill(ID_SEND_FILE_BTN, "Kirim File");
        add_pill(ID_DASH_SC_FILE, "Kirim File");
        add_pill(ID_DASH_SC_INSTALL, "Pasang Klien");
        add_pill(ID_DASH_SC_MON, "Pantau Layar");
        add_pill(ID_DASH_SC_LOCK, "Kunci Layar");
        add_pill(ID_DASH_SC_UNLOCK, "Buka Layar");
        add_pill(ID_DASH_SC_MSG, "Pesan Siaran");
        add_pill(ID_DASH_SC_PORTAL, "Portal Tugas");
        add_pill(ID_DASH_SC_HIST, "Riwayat Klien");
        add_pill(ID_HIST_FLAG_BTN, "Semua Aktivitas");
        add_pill(ID_HIST_LAB_BTN, "Semua Lab");
        add_pill(ID_HIST_EXPORT_BTN, "Ekspor CSV");
        add_pill(ID_HIST_CLEAR_BTN, "Bersihkan");
        add_pill(ID_SYS_FIREWALL_BTN, "Buka Firewall");
        add_pill(ID_SYS_COPYKEY_BTN, "Salin Kode Admin");
        add_pill(ID_SYS_OTA_BTN, "Perbarui Agent (OTA)");
        add_pill(ID_SYS_SLEEP_BTN, "Tidurkan (Sleep)");
        add_pill(ID_SYS_LOGOFF_BTN, "Keluarkan (Logoff)");

        if splash_hwnd != 0 {
            set_splash_stage(
                splash_hwnd,
                62,
                "Menyiapkan tabel kustom, dropdown modern & panel inspeksi...",
                200,
            );
        }

        // Toolbar (100% kustom — tanpa COMBOBOX default!)
        let ed_folder = add(
            "EDIT",
            ID_FOLDER_EDIT,
            &admin_cfg.shared_folder,
            WS_TABSTOP | ES_AUTOHSCROLL,
            font_regular,
        );
        SendMessageW(
            ed_folder,
            EM_SETCUEBANNER,
            1,
            wide("Folder SMB opsional (Mode Hybrid)...").as_ptr() as H,
        );
        add_pill(ID_BROWSE_BTN, "Folder...");
        add_pill(ID_LAB_DROP_BTN, "Semua lab");

        let ed_search = add(
            "EDIT",
            ID_SEARCH_EDIT,
            "",
            WS_TABSTOP | ES_AUTOHSCROLL,
            font_regular,
        );
        SendMessageW(
            ed_search,
            EM_SETCUEBANNER,
            1,
            wide("Cari PC, user, IP, GPU...").as_ptr() as H,
        );

        add_pill(ID_TAB_ALL, "Semua");
        add_pill(ID_TAB_ONLINE, "Online");
        add_pill(ID_TAB_OFFLINE, "Offline");
        add_pill(ID_TAB_ISSUE, "Perlu Cek");
        add_pill(ID_REFRESH_BTN, "Segarkan");

        // 100% Custom Table Canvas & Monitoring Client Screen Grid
        add("InksLabTable", ID_TABLE_CANVAS, "", WS_TABSTOP, 0);
        add("InksLabMonitorGrid", ID_MONITOR_GRID, "", WS_TABSTOP, 0);
        add("InksLabHistCanvas", ID_HIST_CANVAS, "", WS_TABSTOP, 0);
        add("InksLabSidebarCanvas", ID_SIDEBAR_CANVAS, "", WS_TABSTOP, 0);
        add_pill(ID_NAV_MONITOR, "Mode Grid");
        add_pill(ID_MON_SNAP_ALL_BTN, "Segarkan");
        add_pill(ID_REMOTE_BTN, "Remote & Layar");

        // Inspector Quick Control & Diagnostic Tools
        add_pill(ID_MSG_BTN, "Pesan");
        add_pill(ID_LOCK_BTN, "Kunci");
        add_pill(ID_UNLOCK_BTN, "Buka");
        add_pill(ID_URL_BTN, "Buka URL");
        add_pill(ID_PING_BTN, "Tes Ping");
        add_pill(ID_COPY_IP_BTN, "Salin IP");
        add_pill(ID_COPY_SPEC_BTN, "Salin Spek");

        // Bottom Power & Data Actions
        add_pill(ID_WAKE_BTN, "Nyalakan");
        add_pill(ID_RESTART_BTN, "Restart");
        add_pill(ID_SHUTDOWN_BTN, "Matikan");
        add_pill(ID_ABORT_BTN, "Batal Mati");
        add_pill(ID_WAKE_ALL_BTN, "WoL Semua");
        add_pill(ID_SHUT_ALL_BTN, "Matikan Lab");
        add_pill(ID_EXPORT_BTN, "Ekspor CSV");
        add_pill(ID_OPENLOG_BTN, "Log Daya");

        if splash_hwnd != 0 {
            set_splash_stage(splash_hwnd, 100, "InksLab v2.0 PRO siap digunakan!", 180);
            KillTimer(splash_hwnd, 99);
            DestroyWindow(splash_hwnd);
        }

        layout(w);
        refresh(w, false);

        ShowWindow(w, 5);
        UpdateWindow(w);
        SetForegroundWindow(w);

        SetTimer(w, 1, 1000, 0);
        SetTimer(w, 2, 16, 0);

        let mut msg = [0u64; 8];
        while GetMessageW(msg.as_mut_ptr(), 0, 0, 0) > 0 {
            let m_code = (msg[1] & 0xFFFF_FFFF) as u32;
            let w_param = msg[2] as usize;
            if m_code == WM_KEYDOWN {
                if w_param == 0x7A {
                    toggle_fullscreen(w);
                    continue;
                }
                if w_param == 0x1B && STATE.with(|st| st.borrow().is_fullscreen) {
                    toggle_fullscreen(w);
                    continue;
                }
                if w_param == 0x74 {
                    refresh(w, true);
                    continue;
                }
                if w_param == 0x46 && (GetKeyState(0x11) as u16 & 0x8000) != 0 {
                    SetFocus(ed_search);
                    continue;
                }
                if w_param == 0x1B && GetFocus() == ed_search {
                    set_text(w, ID_SEARCH_EDIT, "");
                    refresh(w, false);
                    continue;
                }
            }
            if IsDialogMessageW(w, msg.as_mut_ptr()) == 0 {
                TranslateMessage(msg.as_ptr());
                DispatchMessageW(msg.as_ptr());
            }
        }
    }
}
