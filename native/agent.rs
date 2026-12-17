#![windows_subsystem = "windows"]
mod common;
use common::*;
use std::{
    collections::HashSet,
    fs,
    io::{BufRead, BufReader, Read, Write},
    net::{SocketAddr, TcpStream, UdpSocket},
    os::windows::process::CommandExt,
    path::{Path, PathBuf},
    process::Command,
    sync::{
        atomic::{AtomicBool, AtomicIsize, AtomicU64, Ordering},
        Mutex, OnceLock,
    },
    thread,
    time::Duration,
};

const CREATE_NO_WINDOW: u32 = 0x0800_0000;

#[repr(C)]
struct MemoryStatusEx {
    length: u32,
    memory_load: u32,
    total_phys: u64,
    avail_phys: u64,
    total_page_file: u64,
    avail_page_file: u64,
    total_virtual: u64,
    avail_virtual: u64,
    avail_extended_virtual: u64,
}

#[repr(C)]
#[derive(Copy, Clone, Default)]
struct FileTime {
    low: u32,
    high: u32,
}

impl FileTime {
    fn to_u64(self) -> u64 {
        ((self.high as u64) << 32) | (self.low as u64)
    }
}

#[repr(C)]
#[derive(Copy, Clone)]
struct RawInputDeviceList {
    device: usize,
    device_type: u32,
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
struct PaintStruct {
    hdc: isize,
    erase: i32,
    rc_paint: Rect,
    restore: i32,
    inc_update: i32,
    rgb_reserved: [u8; 32],
}

#[repr(C)]
struct WndClassW {
    style: u32,
    proc: unsafe extern "system" fn(isize, u32, usize, isize) -> isize,
    extra: i32,
    window: i32,
    instance: isize,
    icon: isize,
    cursor: isize,
    brush: isize,
    menu: isize,
    name: *const u16,
}

#[repr(C)]
#[derive(Copy, Clone)]
struct MouseInput {
    dx: i32,
    dy: i32,
    mouse_data: u32,
    dw_flags: u32,
    time: u32,
    _pad: u32,
    dw_extra_info: usize,
}

#[repr(C)]
#[derive(Copy, Clone)]
struct KeybdInput {
    w_vk: u16,
    w_scan: u16,
    dw_flags: u32,
    time: u32,
    _pad: u32,
    dw_extra_info: usize,
    _pad2: [u8; 8],
}

#[repr(C)]
#[derive(Copy, Clone)]
union InputUnion {
    mi: MouseInput,
    ki: KeybdInput,
}

#[repr(C)]
#[derive(Copy, Clone)]
struct WinInput {
    input_type: u32,
    _pad: u32,
    u: InputUnion,
}

#[link(name = "kernel32")]
extern "system" {
    fn GetComputerNameW(buf: *mut u16, size: *mut u32) -> i32;
    fn GetModuleHandleW(name: usize) -> isize;
    fn GlobalMemoryStatusEx(data: *mut MemoryStatusEx) -> i32;
    fn GetDiskFreeSpaceExW(
        path: *const u16,
        free_avail: *mut u64,
        total: *mut u64,
        total_free: *mut u64,
    ) -> i32;
    fn GetSystemTimes(
        idle_time: *mut FileTime,
        kernel_time: *mut FileTime,
        user_time: *mut FileTime,
    ) -> i32;
    fn GetTickCount64() -> u64;
    fn CreateMutexW(attrs: usize, initial_owner: i32, name: *const u16) -> isize;
    fn GetLastError() -> u32;
    fn OpenProcess(access: u32, inherit: i32, pid: u32) -> isize;
    fn CloseHandle(handle: isize) -> i32;
    fn QueryFullProcessImageNameW(
        process: isize,
        flags: u32,
        exe_name: *mut u16,
        size: *mut u32,
    ) -> i32;
}

#[link(name = "user32")]
extern "system" {
    fn GetForegroundWindow() -> isize;
    fn GetWindowTextW(hwnd: isize, buf: *mut u16, max_count: i32) -> i32;
    fn GetWindowThreadProcessId(hwnd: isize, pid: *mut u32) -> u32;
    fn GetRawInputDeviceList(buf: *mut RawInputDeviceList, count: *mut u32, size: u32) -> u32;
    fn GetSystemMetrics(index: i32) -> i32;
    fn MessageBoxW(w: isize, msg: *const u16, title: *const u16, style: u32) -> i32;
    fn RegisterClassW(c: *const WndClassW) -> u16;
    fn CreateWindowExW(
        ex: u32,
        cls: *const u16,
        title: *const u16,
        style: u32,
        x: i32,
        y: i32,
        w: i32,
        h: i32,
        parent: isize,
        menu: isize,
        inst: isize,
        param: usize,
    ) -> isize;
    fn DefWindowProcW(w: isize, m: u32, a: usize, b: isize) -> isize;
    fn ShowWindow(w: isize, cmd: i32) -> i32;
    fn UpdateWindow(w: isize) -> i32;
    fn DestroyWindow(w: isize) -> i32;
    fn SetForegroundWindow(w: isize) -> i32;
    fn SetWindowPos(w: isize, after: isize, x: i32, y: i32, cx: i32, cy: i32, flags: u32) -> i32;
    fn SetTimer(w: isize, id: usize, ms: u32, cb: usize) -> usize;
    fn KillTimer(w: isize, id: usize) -> i32;
    fn PostMessageW(w: isize, m: u32, a: usize, b: isize) -> i32;
    fn PostQuitMessage(code: i32);
    fn GetMessageW(msg: *mut u64, w: isize, min: u32, max: u32) -> i32;
    fn TranslateMessage(msg: *const u64) -> i32;
    fn DispatchMessageW(msg: *const u64) -> isize;
    fn BeginPaint(w: isize, ps: *mut PaintStruct) -> isize;
    fn EndPaint(w: isize, ps: *const PaintStruct) -> i32;
    fn GetClientRect(w: isize, rc: *mut Rect) -> i32;
    fn FillRect(hdc: isize, rc: *const Rect, br: isize) -> i32;
    fn DrawTextW(hdc: isize, s: *const u16, len: i32, rc: *mut Rect, fmt: u32) -> i32;
    fn InvalidateRect(w: isize, rc: usize, erase: i32) -> i32;
    fn LoadCursorW(inst: isize, id: usize) -> isize;
    fn GetKeyState(vk: i32) -> i16;
    fn GetDC(w: isize) -> isize;
    fn ReleaseDC(w: isize, dc: isize) -> i32;
    fn SetProcessDPIAware() -> i32;
    fn SendInput(count: u32, inputs: *const WinInput, cb_size: i32) -> u32;
    fn SetCursorPos(x: i32, y: i32) -> i32;
    fn SetCursor(cursor: isize) -> isize;
    fn SetWindowRgn(w: isize, rgn: isize, redraw: i32) -> i32;
}

#[link(name = "kernel32")]
extern "system" {
    fn LoadLibraryW(name: *const u16) -> isize;
    fn GetProcAddress(module: isize, name: *const u8) -> usize;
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

#[link(name = "gdi32")]
extern "system" {
    fn CreateSolidBrush(color: u32) -> isize;
    fn CreatePen(style: i32, width: i32, color: u32) -> isize;
    fn CreateFontW(
        h: i32,
        w: i32,
        esc: i32,
        ori: i32,
        weight: i32,
        italic: u32,
        underline: u32,
        strikeout: u32,
        charset: u32,
        out_p: u32,
        clip_p: u32,
        qual: u32,
        pitch: u32,
        face: *const u16,
    ) -> isize;
    fn SelectObject(hdc: isize, obj: isize) -> isize;
    fn DeleteObject(obj: isize) -> i32;
    fn CreateCompatibleDC(hdc: isize) -> isize;
    fn DeleteDC(hdc: isize) -> i32;
    fn CreateCompatibleBitmap(hdc: isize, cx: i32, cy: i32) -> isize;
    fn SetStretchBltMode(hdc: isize, mode: i32) -> i32;
    fn StretchBlt(
        hdc_dest: isize,
        xd: i32,
        yd: i32,
        wd: i32,
        hd: i32,
        hdc_src: isize,
        xs: i32,
        ys: i32,
        ws: i32,
        hs: i32,
        rop: u32,
    ) -> i32;
    fn GetDIBits(
        hdc: isize,
        hbm: isize,
        start: u32,
        lines: u32,
        bits: *mut u8,
        bmi: *mut BitmapInfoHeader,
        usage: u32,
    ) -> i32;
    fn RoundRect(hdc: isize, l: i32, t: i32, r: i32, b: i32, rw: i32, rh: i32) -> i32;
    fn CreateRoundRectRgn(l: i32, t: i32, r: i32, b: i32, rw: i32, rh: i32) -> isize;
    fn MoveToEx(hdc: isize, x: i32, y: i32, pt: usize) -> i32;
    fn LineTo(hdc: isize, x: i32, y: i32) -> i32;
    fn SetBkMode(hdc: isize, mode: i32) -> i32;
    fn SetTextColor(hdc: isize, color: u32) -> u32;
    fn BitBlt(
        hdc_dest: isize,
        x: i32,
        y: i32,
        cx: i32,
        cy: i32,
        hdc_src: isize,
        x1: i32,
        y1: i32,
        rop: u32,
    ) -> i32;
    fn StretchDIBits(
        hdc: isize,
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
}

#[link(name = "iphlpapi")]
extern "system" {
    fn GetAdaptersInfo(data: *mut u8, length: *mut u32) -> u32;
}

#[link(name = "advapi32")]
extern "system" {
    fn GetUserNameW(buf: *mut u16, size: *mut u32) -> i32;
    fn RegGetValueW(
        key: isize,
        path: *const u16,
        name: *const u16,
        flags: u32,
        typ: *mut u32,
        out: *mut u16,
        size: *mut u32,
    ) -> i32;
    fn RegSetKeyValueW(
        key: isize,
        sub_key: *const u16,
        value_name: *const u16,
        dw_type: u32,
        data: *const u8,
        cb_data: u32,
    ) -> i32;
    fn RegDeleteKeyValueW(key: isize, sub_key: *const u16, value_name: *const u16) -> i32;
}

#[link(name = "shell32")]
extern "system" {
    fn ShellExecuteW(
        hwnd: isize,
        op: *const u16,
        file: *const u16,
        params: usize,
        dir: usize,
        show: i32,
    ) -> isize;
}

unsafe fn notify_wininet_refresh() {
    let h = LoadLibraryW(wide("wininet.dll").as_ptr());
    if h != 0 {
        let proc = GetProcAddress(h, b"InternetSetOptionW\0".as_ptr());
        if proc != 0 {
            let f: unsafe extern "system" fn(isize, u32, usize, u32) -> i32 =
                std::mem::transmute(proc);
            let _ = f(0, 39, 0, 0); // INTERNET_OPTION_SETTINGS_CHANGED
            let _ = f(0, 37, 0, 0); // INTERNET_OPTION_REFRESH
        }
    }
}

const HKEY_CURRENT_USER: isize = -2147483647i32 as isize;
const HKEY_LOCAL_MACHINE: isize = -2147483646i32 as isize;
const REG_SZ: u32 = 1;
const RRF_RT_REG_SZ: u32 = 0x0000_0002;
const RRF_RT_REG_MULTI_SZ: u32 = 0x0000_0020;

static MSG_MODAL_CLASS_REG: AtomicBool = AtomicBool::new(false);
static MSG_MODAL_DATA: OnceLock<Mutex<(String, String, u32, bool)>> = OnceLock::new();

unsafe extern "system" fn client_msg_modal_proc(w: isize, m: u32, a: usize, b: isize) -> isize {
    match m {
        0x0014 => 1, // WM_ERASEBKGND
        0x0010 => {
            // WM_CLOSE
            DestroyWindow(w);
            0
        }
        0x0002 => {
            // WM_DESTROY
            PostQuitMessage(0);
            0
        }
        0x0100 => {
            // WM_KEYDOWN: Esc or Enter or Space closes modal
            if a == 0x1B || a == 0x0D || a == 0x20 {
                DestroyWindow(w);
            }
            0
        }
        0x0200 => {
            // WM_MOUSEMOVE: hover state on OK button
            let x = (b & 0xFFFF) as i16 as i32;
            let y = ((b >> 16) & 0xFFFF) as i16 as i32;
            let mut rc = Rect::default();
            GetClientRect(w, &mut rc);
            let cw = rc.right - rc.left;
            let ch = rc.bottom - rc.top;
            let over = x >= cw - 156 && x <= cw - 24 && y >= ch - 58 && y <= ch - 20;
            let changed = MSG_MODAL_DATA
                .get()
                .and_then(|d| d.lock().ok())
                .map(|mut g| {
                    let prev = g.3;
                    g.3 = over;
                    prev != over
                })
                .unwrap_or(false);
            if over {
                SetCursor(LoadCursorW(0, 32649)); // IDC_HAND
            }
            if changed {
                InvalidateRect(w, 0, 0);
            }
            0
        }
        0x0202 => {
            // WM_LBUTTONUP: click OK button or top-right X
            let x = (b & 0xFFFF) as i16 as i32;
            let y = ((b >> 16) & 0xFFFF) as i16 as i32;
            let mut rc = Rect::default();
            GetClientRect(w, &mut rc);
            let cw = rc.right - rc.left;
            let ch = rc.bottom - rc.top;
            let on_btn = x >= cw - 156 && x <= cw - 24 && y >= ch - 58 && y <= ch - 20;
            let on_close = x >= cw - 44 && x <= cw - 12 && y >= 12 && y <= 44;
            if on_btn || on_close {
                DestroyWindow(w);
            }
            0
        }
        0x000F => {
            // WM_PAINT
            let mut ps = std::mem::zeroed::<PaintStruct>();
            let hdc = BeginPaint(w, &mut ps);
            if hdc != 0 {
                let mut rc = Rect::default();
                GetClientRect(w, &mut rc);
                let cw = (rc.right - rc.left).max(1);
                let ch = (rc.bottom - rc.top).max(1);
                let mem_dc = CreateCompatibleDC(hdc);
                let mem_bmp = CreateCompatibleBitmap(hdc, cw, ch);
                let old_bmp = SelectObject(mem_dc, mem_bmp);

                let (title, body, flags, hovered) = MSG_MODAL_DATA
                    .get()
                    .and_then(|d| d.lock().ok())
                    .map(|g| g.clone())
                    .unwrap_or_else(|| ("InksLab".into(), String::new(), 0x40, false));

                // Clean white card with subtle border
                let bg_br = CreateSolidBrush(0x00FF_FFFF);
                let brd_pen = CreatePen(0, 2, 0x00E7_E4E4);
                let ob = SelectObject(mem_dc, bg_br);
                let op = SelectObject(mem_dc, brd_pen);
                RoundRect(mem_dc, 0, 0, cw, ch, 18, 18);

                // Accent icon badge (warn=amber, err=red, info=obsidian/green)
                let (ico_bg, ico_fg, is_warn) = if (flags & 0x30) == 0x30 {
                    (0x00C7_F3FE, 0x0006_77D9, true)
                } else if (flags & 0x10) == 0x10 {
                    (0x00E2_E2FE, 0x0026_26DC, true)
                } else {
                    (0x00E7_FCDC, 0x004A_A316, false)
                };
                let ib_br = CreateSolidBrush(ico_bg);
                let ib_pen = CreatePen(0, 1, ico_bg);
                SelectObject(mem_dc, ib_br);
                SelectObject(mem_dc, ib_pen);
                RoundRect(mem_dc, 24, 22, 68, 66, 12, 12);

                // Vector icon inside badge (checkmark or exclamation)
                let ic_pen = CreatePen(0, 3, ico_fg);
                SelectObject(mem_dc, ic_pen);
                if is_warn {
                    MoveToEx(mem_dc, 46, 33, 0);
                    LineTo(mem_dc, 46, 47);
                    MoveToEx(mem_dc, 46, 52, 0);
                    LineTo(mem_dc, 46, 55);
                } else {
                    MoveToEx(mem_dc, 36, 45, 0);
                    LineTo(mem_dc, 43, 52);
                    LineTo(mem_dc, 56, 37);
                }

                // Close X icon top-right
                let x_pen = CreatePen(0, 2, 0x007A_7171);
                SelectObject(mem_dc, x_pen);
                MoveToEx(mem_dc, cw - 33, 23, 0);
                LineTo(mem_dc, cw - 23, 33);
                MoveToEx(mem_dc, cw - 23, 23, 0);
                LineTo(mem_dc, cw - 33, 33);

                let f_title = CreateFontW(
                    -18, 0, 0, 0, 700, 0, 0, 0, 1, 0, 0, 5, 0,
                    wide("Segoe UI").as_ptr(),
                );
                let f_body = CreateFontW(
                    -14, 0, 0, 0, 400, 0, 0, 0, 1, 0, 0, 5, 0,
                    wide("Segoe UI").as_ptr(),
                );
                let f_btn = CreateFontW(
                    -14, 0, 0, 0, 600, 0, 0, 0, 1, 0, 0, 5, 0,
                    wide("Segoe UI").as_ptr(),
                );

                SetBkMode(mem_dc, 1);
                SelectObject(mem_dc, f_title);
                SetTextColor(mem_dc, 0x000B_0909);
                let mut rt = Rect { left: 82, top: 22, right: cw - 48, bottom: 48 };
                DrawTextW(mem_dc, wide(&title).as_ptr(), -1, &mut rt, 0x8024);

                SelectObject(mem_dc, f_body);
                SetTextColor(mem_dc, 0x005B_5252);
                let mut rs = Rect { left: 82, top: 46, right: cw - 48, bottom: 66 };
                DrawTextW(mem_dc, wide("Pemberitahuan Sistem · InksLab Client").as_ptr(), -1, &mut rs, 0x8024);

                // Divider
                let div_pen = CreatePen(0, 1, 0x00E7_E4E4);
                SelectObject(mem_dc, div_pen);
                MoveToEx(mem_dc, 24, 80, 0);
                LineTo(mem_dc, cw - 24, 80);

                // Message Body
                SelectObject(mem_dc, f_body);
                SetTextColor(mem_dc, 0x001B_1818);
                let mut rb = Rect { left: 26, top: 94, right: cw - 26, bottom: ch - 72 };
                DrawTextW(mem_dc, wide(&body).as_ptr(), -1, &mut rb, 0x0010);

                // Styled Primary Pill Button with Check Icon ("Mengerti")
                let btn_col = if hovered { 0x002A_2727 } else { 0x0013_1111 };
                let btn_br = CreateSolidBrush(btn_col);
                let btn_pen = CreatePen(0, 1, btn_col);
                SelectObject(mem_dc, btn_br);
                SelectObject(mem_dc, btn_pen);
                let bx1 = cw - 156;
                let by1 = ch - 58;
                let bx2 = cw - 24;
                let by2 = ch - 20;
                RoundRect(mem_dc, bx1, by1, bx2, by2, 10, 10);

                let chk_pen = CreatePen(0, 2, 0x00FF_FFFF);
                SelectObject(mem_dc, chk_pen);
                MoveToEx(mem_dc, bx1 + 20, by1 + 19, 0);
                LineTo(mem_dc, bx1 + 25, by1 + 24);
                LineTo(mem_dc, bx1 + 33, by1 + 14);

                SelectObject(mem_dc, f_btn);
                SetTextColor(mem_dc, 0x00FF_FFFF);
                let mut rbtn = Rect { left: bx1 + 36, top: by1, right: bx2 - 12, bottom: by2 };
                DrawTextW(mem_dc, wide("Mengerti").as_ptr(), -1, &mut rbtn, 0x0025);

                BitBlt(hdc, 0, 0, cw, ch, mem_dc, 0, 0, 0x00CC_0020);
                SelectObject(mem_dc, ob);
                SelectObject(mem_dc, op);
                SelectObject(mem_dc, old_bmp);
                DeleteObject(mem_bmp);
                DeleteDC(mem_dc);
                DeleteObject(bg_br);
                DeleteObject(brd_pen);
                DeleteObject(ib_br);
                DeleteObject(ib_pen);
                DeleteObject(ic_pen);
                DeleteObject(x_pen);
                DeleteObject(div_pen);
                DeleteObject(btn_br);
                DeleteObject(btn_pen);
                DeleteObject(chk_pen);
                DeleteObject(f_title);
                DeleteObject(f_body);
                DeleteObject(f_btn);
            }
            EndPaint(w, &ps);
            0
        }
        _ => DefWindowProcW(w, m, a, b),
    }
}

fn show_msg(title: &str, msg: &str, flags: u32) {
    let store = MSG_MODAL_DATA.get_or_init(|| Mutex::new((String::new(), String::new(), 0x40, false)));
    if let Ok(mut g) = store.lock() {
        *g = (title.to_string(), msg.to_string(), flags, false);
    }
    unsafe {
        let inst = GetModuleHandleW(0);
        let cls = wide("InksLabClientModal");
        if !MSG_MODAL_CLASS_REG.swap(true, Ordering::SeqCst) {
            let wc = WndClassW {
                style: 0,
                proc: client_msg_modal_proc,
                extra: 0,
                window: 0,
                instance: inst,
                icon: 0,
                cursor: LoadCursorW(0, 32512),
                brush: 0,
                menu: 0,
                name: cls.as_ptr(),
            };
            RegisterClassW(&wc);
        }
        let line_cnt = msg.lines().count().max(2).min(12) as i32;
        let mw = 480;
        let mh = (195 + line_cnt * 20).clamp(220, 440);
        let sw = GetSystemMetrics(0).max(800);
        let sh = GetSystemMetrics(1).max(600);
        let mx = (sw - mw) / 2;
        let my = (sh - mh) / 2;
        let hwnd = CreateWindowExW(
            0x0000_0008, // WS_EX_TOPMOST
            cls.as_ptr(),
            wide(title).as_ptr(),
            0x8000_0000, // WS_POPUP
            mx,
            my,
            mw,
            mh,
            0,
            0,
            inst,
            0,
        );
        if hwnd == 0 {
            MessageBoxW(0, wide(msg).as_ptr(), wide(title).as_ptr(), flags | 0x0001_1000);
            return;
        }
        let rgn = CreateRoundRectRgn(0, 0, mw + 1, mh + 1, 18, 18);
        if rgn != 0 {
            SetWindowRgn(hwnd, rgn, 1);
        }
        ShowWindow(hwnd, 5);
        UpdateWindow(hwnd);
        SetForegroundWindow(hwnd);
        let mut wmsg = [0u64; 8];
        while GetMessageW(wmsg.as_mut_ptr(), 0, 0, 0) > 0 {
            TranslateMessage(wmsg.as_ptr());
            DispatchMessageW(wmsg.as_ptr());
        }
    }
}

fn registry(path: &str, key: &str) -> String {
    let mut buf = [0u16; 512];
    let mut size = (buf.len() * 2) as u32;
    let p_wide = wide(path);
    let k_wide = wide(key);

    let status = unsafe {
        RegGetValueW(
            HKEY_LOCAL_MACHINE,
            p_wide.as_ptr(),
            k_wide.as_ptr(),
            RRF_RT_REG_SZ,
            std::ptr::null_mut(),
            buf.as_mut_ptr(),
            &mut size,
        )
    };
    if status == 0 {
        let val = text(&buf).trim().to_string();
        if !val.is_empty() {
            return val;
        }
    }

    let mut size_multi = (buf.len() * 2) as u32;
    let status_multi = unsafe {
        RegGetValueW(
            HKEY_LOCAL_MACHINE,
            p_wide.as_ptr(),
            k_wide.as_ptr(),
            RRF_RT_REG_MULTI_SZ,
            std::ptr::null_mut(),
            buf.as_mut_ptr(),
            &mut size_multi,
        )
    };
    if status_multi == 0 {
        let count = (size_multi as usize / 2).min(buf.len());
        let parts: Vec<String> = buf[..count]
            .split(|&c| c == 0)
            .map(|seg| String::from_utf16_lossy(seg).trim().to_string())
            .filter(|s| !s.is_empty())
            .collect();
        if !parts.is_empty() {
            return parts.join(" / ");
        }
    }

    "?".into()
}

fn gpu_name() -> String {
    for sub in ["0000", "0001", "0002", "0003"] {
        let path = format!(
            r"SYSTEM\CurrentControlSet\Control\Class\{{4d36e968-e325-11ce-bfc1-08002be10318}}\{sub}"
        );
        let desc = registry(&path, "DriverDesc");
        if desc != "?" && !desc.to_ascii_lowercase().contains("basic display") {
            return desc;
        }
    }
    registry(
        r"SYSTEM\CurrentControlSet\Control\Class\{4d36e968-e325-11ce-bfc1-08002be10318}\0000",
        "DriverDesc",
    )
}

fn os_display_name(build: &str) -> String {
    let prod = registry(
        r"SOFTWARE\Microsoft\Windows NT\CurrentVersion",
        "ProductName",
    );
    let disp_ver = registry(
        r"SOFTWARE\Microsoft\Windows NT\CurrentVersion",
        "DisplayVersion",
    );
    let build_num = build.parse::<u32>().unwrap_or(0);
    let mut clean_prod = if prod == "?" {
        "Windows".to_string()
    } else if build_num >= 22000 && prod.contains("Windows 10") {
        prod.replace("Windows 10", "Windows 11")
    } else {
        prod
    };
    if disp_ver != "?" && !clean_prod.contains(&disp_ver) {
        clean_prod = format!("{clean_prod} ({disp_ver})");
    }
    clean_prod
}

fn board_model() -> String {
    let mfg = registry(r"HARDWARE\DESCRIPTION\System\BIOS", "BaseBoardManufacturer");
    let prod = registry(r"HARDWARE\DESCRIPTION\System\BIOS", "BaseBoardProduct");
    let sys_prod = registry(r"HARDWARE\DESCRIPTION\System\BIOS", "SystemProductName");
    match (mfg.as_str(), prod.as_str()) {
        ("?", "?") => sys_prod,
        (m, "?") => m.to_string(),
        ("?", p) => p.to_string(),
        (m, p) => format!("{m} {p}"),
    }
}

fn active_user() -> String {
    let mut buf = [0u16; 128];
    let mut sz = buf.len() as u32;
    if unsafe { GetUserNameW(buf.as_mut_ptr(), &mut sz) } != 0 {
        let u = text(&buf).trim().to_string();
        if !u.is_empty() {
            return u;
        }
    }
    std::env::var("USERNAME").unwrap_or_else(|_| "?".into())
}

fn screen_resolution() -> String {
    unsafe {
        let w = GetSystemMetrics(0);
        let h = GetSystemMetrics(1);
        if w > 0 && h > 0 {
            format!("{w}x{h}")
        } else {
            "?".into()
        }
    }
}

struct CpuSampler {
    prev_idle: u64,
    prev_total: u64,
}

impl CpuSampler {
    fn new() -> Self {
        let (idle, total) = Self::read_times();
        Self {
            prev_idle: idle,
            prev_total: total,
        }
    }

    fn read_times() -> (u64, u64) {
        let mut idle = FileTime::default();
        let mut kernel = FileTime::default();
        let mut user = FileTime::default();
        if unsafe { GetSystemTimes(&mut idle, &mut kernel, &mut user) } != 0 {
            let i = idle.to_u64();
            let tot = kernel.to_u64().saturating_add(user.to_u64());
            (i, tot)
        } else {
            (0, 0)
        }
    }

    fn sample_percent(&mut self) -> u32 {
        let (idle, total) = Self::read_times();
        let d_idle = idle.saturating_sub(self.prev_idle);
        let d_total = total.saturating_sub(self.prev_total);
        self.prev_idle = idle;
        self.prev_total = total;
        if d_total == 0 {
            return 0;
        }
        let busy = d_total.saturating_sub(d_idle);
        ((busy * 100) / d_total).min(100) as u32
    }
}

fn is_virtual_adapter(desc: &str) -> bool {
    let d = desc.to_ascii_lowercase();
    [
        "virtual",
        "vmware",
        "vbox",
        "hyper-v",
        "tap-",
        "tun",
        "wintun",
        "wireguard",
        "tailscale",
        "zerotier",
        "loopback",
        "bluetooth",
        "npcap",
    ]
    .iter()
    .any(|kw| d.contains(kw))
}

struct NetInfo {
    ip: String,
    mac: String,
    gateway: String,
    kind_desc: String,
}

fn network_adapter() -> NetInfo {
    let fallback = NetInfo {
        ip: "?".into(),
        mac: "?".into(),
        gateway: "?".into(),
        kind_desc: "?".into(),
    };
    let mut size: u32 = 0;
    let first = unsafe { GetAdaptersInfo(std::ptr::null_mut(), &mut size) };
    if first != 111 && first != 0 {
        return fallback;
    }
    let alloc_len = (size as usize).max(32768);
    let mut buf = vec![0u8; alloc_len];
    let mut actual_size = alloc_len as u32;
    if unsafe { GetAdaptersInfo(buf.as_mut_ptr(), &mut actual_size) } != 0 {
        return fallback;
    }

    let mut candidates: Vec<(u8, NetInfo)> = Vec::new();
    let mut ptr = buf.as_ptr();

    while !ptr.is_null() {
        unsafe {
            let addr_len = std::ptr::read_unaligned(ptr.add(404) as *const u32);
            let adapter_type = std::ptr::read_unaligned(ptr.add(420) as *const u32);

            let desc_bytes = std::slice::from_raw_parts(ptr.add(272), 132);
            let desc_end = desc_bytes
                .iter()
                .position(|&b| b == 0)
                .unwrap_or(desc_bytes.len());
            let desc = String::from_utf8_lossy(&desc_bytes[..desc_end])
                .trim()
                .to_string();

            let cur_ip_ptr = std::ptr::read_unaligned(ptr.add(432) as *const *const u8);
            let ip_field_ptr = if !cur_ip_ptr.is_null() {
                cur_ip_ptr.add(8)
            } else {
                ptr.add(448)
            };
            let ip_bytes = std::slice::from_raw_parts(ip_field_ptr, 16);
            let ip_end = ip_bytes
                .iter()
                .position(|&b| b == 0)
                .unwrap_or(ip_bytes.len());
            let ip = String::from_utf8_lossy(&ip_bytes[..ip_end])
                .trim()
                .to_string();

            let gw_bytes = std::slice::from_raw_parts(ptr.add(496), 16);
            let gw_end = gw_bytes
                .iter()
                .position(|&b| b == 0)
                .unwrap_or(gw_bytes.len());
            let gw_raw = String::from_utf8_lossy(&gw_bytes[..gw_end])
                .trim()
                .to_string();
            let gateway = if gw_raw.is_empty() || gw_raw == "0.0.0.0" {
                "-".into()
            } else {
                gw_raw
            };

            if addr_len == 6 && !ip.is_empty() && ip != "0.0.0.0" {
                let mac = (408..414)
                    .map(|i| format!("{:02X}", *ptr.add(i)))
                    .collect::<Vec<_>>()
                    .join("-");

                let apipa = ip.starts_with("169.254.");
                let virt = is_virtual_adapter(&desc);
                let kind_prefix = match (adapter_type, virt) {
                    (6, false) => "Ethernet",
                    (71, false) => "Wi-Fi",
                    (_, true) => "Virtual",
                    _ => "LAN",
                };
                let kind_desc = if desc.is_empty() {
                    kind_prefix.to_string()
                } else {
                    format!("{kind_prefix} - {desc}")
                };

                let rank = match (adapter_type, virt, apipa) {
                    (6, false, false) => 1,
                    (71, false, false) => 2,
                    (_, false, false) => 3,
                    (6, true, false) => 4,
                    (_, _, false) => 5,
                    _ => 6,
                };
                candidates.push((
                    rank,
                    NetInfo {
                        ip,
                        mac,
                        gateway,
                        kind_desc,
                    },
                ));
            }

            ptr = std::ptr::read_unaligned(ptr as *const *const u8);
        }
    }

    candidates.sort_by_key(|c| c.0);
    candidates
        .into_iter()
        .next()
        .map(|(_, info)| info)
        .unwrap_or(fallback)
}

fn devices() -> (&'static str, &'static str) {
    let entry_size = std::mem::size_of::<RawInputDeviceList>() as u32;
    let mut count: u32 = 0;
    if unsafe { GetRawInputDeviceList(std::ptr::null_mut(), &mut count, entry_size) } == u32::MAX {
        return ("?", "?");
    }
    if count == 0 {
        return ("HILANG", "HILANG");
    }
    let mut cap = (count + 16) as usize;
    let mut list = vec![
        RawInputDeviceList {
            device: 0,
            device_type: 0,
        };
        cap
    ];
    let mut n = cap as u32;
    let len = unsafe { GetRawInputDeviceList(list.as_mut_ptr(), &mut n, entry_size) };
    if len == u32::MAX {
        return ("?", "?");
    }
    cap = (len as usize).min(list.len());
    let has_kb = list[..cap].iter().any(|d| d.device_type == 1);
    let has_mouse = list[..cap].iter().any(|d| d.device_type == 0);
    (
        if has_kb { "OK" } else { "HILANG" },
        if has_mouse { "OK" } else { "HILANG" },
    )
}

fn computer_name() -> String {
    let mut name = [0u16; 64];
    let mut size = name.len() as u32;
    if unsafe { GetComputerNameW(name.as_mut_ptr(), &mut size) } != 0 {
        text(&name)
    } else {
        std::env::var("COMPUTERNAME").unwrap_or_default()
    }
}

fn bios_info() -> String {
    let ver = registry(r"HARDWARE\DESCRIPTION\System\BIOS", "BIOSVersion");
    if ver != "?" {
        return ver;
    }
    let vendor = registry(r"HARDWARE\DESCRIPTION\System\BIOS", "BIOSVendor");
    let release = registry(r"HARDWARE\DESCRIPTION\System\BIOS", "BIOSReleaseDate");
    match (vendor.as_str(), release.as_str()) {
        ("?", "?") => "?".into(),
        (v, "?") => v.into(),
        ("?", r) => r.into(),
        (v, r) => format!("{v} ({r})"),
    }
}

// ============================================================================
// SELF-INSTALLER & AUTO-START WINDOWS (HKLM / HKCU RUN)
// ============================================================================

fn install_target_path() -> PathBuf {
    // Jika memiliki hak tulis ke C:\ProgramData\InksLab (All Users), gunakan itu;
    // jika tidak (akun non-admin), fallback mulus ke %LOCALAPPDATA%\InksLab.
    if let Some(pd) = std::env::var_os("ProgramData") {
        let dir = PathBuf::from(pd).join("InksLab");
        if fs::create_dir_all(&dir).is_ok() {
            let probe = dir.join(".write_test");
            if fs::write(&probe, b"ok").is_ok() {
                let _ = fs::remove_file(&probe);
                return dir.join("InksLab-Agent.exe");
            }
        }
    }
    let base = std::env::var_os("LOCALAPPDATA")
        .map(PathBuf::from)
        .unwrap_or_else(std::env::temp_dir);
    let dir = base.join("InksLab");
    let _ = fs::create_dir_all(&dir);
    dir.join("InksLab-Agent.exe")
}

fn register_autostart(installed_exe: &Path) -> bool {
    let cmd_str = format!("\"{}\" --run-agent", installed_exe.display());
    let w_sub = wide(r"SOFTWARE\Microsoft\Windows\CurrentVersion\Run");
    let w_name = wide("InksLabClientAgent");
    let w_val = wide(&cmd_str);
    let byte_len = (w_val.len() * 2) as u32;

    // Coba HKLM (semua akun siswa) terlebih dahulu, lalu HKCU (akun saat ini)
    let hklm_ok = unsafe {
        RegSetKeyValueW(
            HKEY_LOCAL_MACHINE,
            w_sub.as_ptr(),
            w_name.as_ptr(),
            REG_SZ,
            w_val.as_ptr() as *const u8,
            byte_len,
        ) == 0
    };
    let hkcu_ok = unsafe {
        RegSetKeyValueW(
            HKEY_CURRENT_USER,
            w_sub.as_ptr(),
            w_name.as_ptr(),
            REG_SZ,
            w_val.as_ptr() as *const u8,
            byte_len,
        ) == 0
    };
    hklm_ok || hkcu_ok
}

fn unregister_autostart() {
    let w_sub = wide(r"SOFTWARE\Microsoft\Windows\CurrentVersion\Run");
    let w_name = wide("InksLabClientAgent");
    unsafe {
        let _ = RegDeleteKeyValueW(HKEY_LOCAL_MACHINE, w_sub.as_ptr(), w_name.as_ptr());
        let _ = RegDeleteKeyValueW(HKEY_CURRENT_USER, w_sub.as_ptr(), w_name.as_ptr());
    }
}

fn client_lab_file() -> PathBuf {
    let base = std::env::var_os("LOCALAPPDATA")
        .or_else(|| std::env::var_os("APPDATA"))
        .map(PathBuf::from)
        .unwrap_or_else(std::env::temp_dir);
    let dir = base.join("InksLab");
    let _ = fs::create_dir_all(&dir);
    dir.join("client_lab.txt")
}

fn resolve_client_lab(raw_cfg_lab: &str) -> String {
    if let Ok(saved) = fs::read_to_string(client_lab_file()) {
        let t = saved.trim();
        if !t.is_empty() {
            return t.to_string();
        }
    }
    raw_cfg_lab
        .split('|')
        .map(str::trim)
        .find(|s| !s.is_empty())
        .unwrap_or("Lab 1")
        .to_string()
}

static PICK_RESULT: AtomicIsize = AtomicIsize::new(-1);

unsafe extern "system" fn lab_picker_proc(w: isize, m: u32, a: usize, b: isize) -> isize {
    match m {
        0x0111 => {
            // WM_COMMAND
            let id = (a & 0xFFFF) as isize;
            if id >= 500 {
                PICK_RESULT.store(id - 500, Ordering::SeqCst);
                DestroyWindow(w);
                return 0;
            }
            0
        }
        WM_CLOSE_OV => {
            PICK_RESULT.store(-1, Ordering::SeqCst);
            DestroyWindow(w);
            0
        }
        WM_DESTROY_OV => {
            PostQuitMessage(0);
            0
        }
        _ => DefWindowProcW(w, m, a, b),
    }
}

fn pick_lab_dialog(labs: &[String]) -> Option<String> {
    if labs.is_empty() {
        return None;
    }
    if labs.len() == 1 {
        return Some(labs[0].clone());
    }
    PICK_RESULT.store(-1, Ordering::SeqCst);
    unsafe {
        let inst = GetModuleHandleW(0);
        let cls = wide("InksLabLabPicker");
        let wc = WndClassW {
            style: 0x0003,
            proc: lab_picker_proc,
            extra: 0,
            window: 0,
            instance: inst,
            icon: 0,
            cursor: LoadCursorW(0, 32512),
            brush: CreateSolidBrush(0x00F5_F4F4),
            menu: 0,
            name: cls.as_ptr(),
        };
        RegisterClassW(&wc);

        let count = labs.len().min(16);
        let cols = if count > 6 { 2 } else { 1 };
        let rows = count.div_ceil(cols);
        let ww = if cols == 2 { 480 } else { 340 };
        let wh = 120 + (rows as i32) * 44;
        let sx = (GetSystemMetrics(0) - ww) / 2;
        let sy = (GetSystemMetrics(1) - wh) / 2;

        let hw = CreateWindowExW(
            0x0000_0008,
            cls.as_ptr(),
            wide("Pilih Ruangan Lab — InksLab").as_ptr(),
            0x00C8_0000 | 0x1000_0000, // WS_CAPTION | WS_SYSMENU | WS_VISIBLE
            sx.max(20),
            sy.max(20),
            ww,
            wh,
            0,
            0,
            inst,
            0,
        );
        if hw == 0 {
            return Some(labs[0].clone());
        }
        let font = CreateFontW(
            -15,
            0,
            0,
            0,
            600,
            0,
            0,
            0,
            1,
            0,
            0,
            5,
            0,
            wide("Segoe UI").as_ptr(),
        );
        let lbl = CreateWindowExW(
            0,
            wide("STATIC").as_ptr(),
            wide("Pilih ruangan Lab untuk komputer ini:").as_ptr(),
            0x5000_0000,
            18,
            14,
            ww - 44,
            24,
            hw,
            0,
            inst,
            0,
        );
        if lbl != 0 && font != 0 {
            let _ = PostMessageW(lbl, 0x0030, font as usize, 1);
        }
        let bw = if cols == 2 { 206 } else { ww - 48 };
        for (i, name) in labs.iter().take(count).enumerate() {
            let c = (i % cols) as i32;
            let r = (i / cols) as i32;
            let bx = 18 + c * (bw + 12);
            let by = 48 + r * 44;
            let btn = CreateWindowExW(
                0,
                wide("BUTTON").as_ptr(),
                wide(name).as_ptr(),
                0x5001_0000, // WS_CHILD | WS_VISIBLE | WS_TABSTOP
                bx,
                by,
                bw,
                36,
                hw,
                (500 + i) as isize,
                inst,
                0,
            );
            if btn != 0 && font != 0 {
                let _ = PostMessageW(btn, 0x0030, font as usize, 1);
            }
        }
        ShowWindow(hw, 5);
        UpdateWindow(hw);
        SetForegroundWindow(hw);
        let mut msg = [0u64; 8];
        while GetMessageW(msg.as_mut_ptr(), 0, 0, 0) > 0 {
            TranslateMessage(msg.as_ptr());
            DispatchMessageW(msg.as_ptr());
        }
        if font != 0 {
            DeleteObject(font);
        }
    }
    let idx = PICK_RESULT.load(Ordering::SeqCst);
    if idx >= 0 && (idx as usize) < labs.len() {
        Some(labs[idx as usize].clone())
    } else {
        None
    }
}

fn run_self_installer(current_exe: &Path, cfg: &ClientBundleConfig) {
    let pc = computer_name();
    let target = install_target_path();

    // Jika Superadmin mengonfigurasi beberapa Lab (mis. 7 Lab), tampilkan pemilih Lab 1-klik
    let labs: Vec<String> = cfg
        .lab_name
        .split('|')
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string)
        .collect();
    let chosen_lab = if labs.len() > 1 {
        let Some(picked) = pick_lab_dialog(&labs) else {
            return;
        };
        let _ = fs::write(client_lab_file(), &picked);
        picked
    } else {
        let single = labs.first().cloned().unwrap_or_else(|| "Lab 1".to_string());
        let _ = fs::write(client_lab_file(), &single);
        single
    };

    // Hentikan agen lama (termasuk LabNexa-Agent.exe lama) agar file diganti bersih
    let _ = Command::new("taskkill")
        .args(["/F", "/IM", "InksLab-Agent.exe", "/IM", "LabNexa-Agent.exe"])
        .creation_flags(CREATE_NO_WINDOW)
        .status();
    let _ = Command::new("reg.exe")
        .args([
            "delete",
            r"HKCU\Software\Microsoft\Windows\CurrentVersion\Run",
            "/v",
            "LabNexaAgent",
            "/f",
        ])
        .creation_flags(CREATE_NO_WINDOW)
        .status();
    thread::sleep(Duration::from_millis(250));

    if let Err(e) = fs::copy(current_exe, &target) {
        show_msg(
            "InksLab Client Setup",
            &format!(
                "Gagal menyalin agen ke {}:\n{e}\n\nCoba klik kanan lalu pilih 'Run as administrator'.",
                target.display()
            ),
            0x10,
        );
        return;
    }

    let autostart_ok = register_autostart(&target);

    // Uji koneksi langsung ke PC Admin agar teknisi langsung tahu apakah sudah tembus atau diblokir Firewall
    let conn_status = if !cfg.secret_key.is_empty() {
        if let Some(addr) = probe_master_connection(cfg) {
            format!("TERHUBUNG ke Master ({addr}) — PC ini siap tampil di Dashboard!")
        } else {
            let target_info = if cfg.master_host.is_empty() {
                "Auto-Discovery LAN".to_string()
            } else {
                format!("{} (Port {})", cfg.master_host, cfg.tcp_port)
            };
            format!(
                "Belum terjangkau ({target_info}). Pastikan InksLab.exe aktif & klik 'Buka Firewall' di PC Admin."
            )
        }
    } else {
        "Mode Folder Bersama (SMB)".into()
    };

    // Jalankan agen latar belakang langsung sekarang
    let spawned = Command::new(&target)
        .arg("--run-agent")
        .creation_flags(CREATE_NO_WINDOW)
        .spawn()
        .is_ok();

    let mode_net = if !cfg.master_host.is_empty() {
        format!("LAN Multi-IP ({}) + Auto-Discovery", cfg.master_host)
    } else {
        "LAN Auto-Discovery Otomatis".into()
    };

    show_msg(
        "InksLab Client Setup — Berhasil Dipasang",
        &format!(
            "InksLab Client Agent v2.0 berhasil dipasang dan aktif diam-diam di latar belakang!\n\n\
             • Komputer       : {pc}\n\
             • Ruang Lab      : {}\n\
             • Mode Koneksi   : {mode_net}\n\
             • Status Koneksi : {conn_status}\n\
             • Lokasi File    : {}\n\
             • Auto-Start     : {}\n\
             • Status Agen    : {}\n\n\
             Agen akan terus mengirim laporan otomatis setiap 2 detik (LAN TCP :47822 + cadangan HTTP :8080).",
            chosen_lab,
            target.display(),
            if autostart_ok { "Aktif saat Windows menyala" } else { "Perlu izin Admin" },
            if spawned { "Berjalan di latar belakang" } else { "Menunggu restart" }
        ),
        0x40,
    );
}

// ============================================================================
// KOMUNIKASI LAN HYBRID (MULTI-IP + MULTI-NIC UDP AUTO-DISCOVERY + TCP)
// ============================================================================

fn local_ipv4_list() -> Vec<String> {
    let mut ips = Vec::new();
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
                            && !ips.contains(&ip)
                        {
                            ips.push(ip);
                        }
                        ip_node = std::ptr::read_unaligned(ip_node as *const *const u8);
                    }
                    ptr = std::ptr::read_unaligned(ptr as *const *const u8);
                }
            }
        }
    }
    ips
}

fn discover_master_lan(secret_key: &str) -> Option<SocketAddr> {
    let ts = now();
    let sig = sign_text(secret_key, &format!("DISCOVER|{ts}"));
    let probe = format!("LNX_DISCOVER|{ts}|{sig}");

    let local_ips = local_ipv4_list();
    let mut targets: Vec<String> = vec![
        format!("255.255.255.255:{DISCOVERY_PORT}"),
        format!("127.0.0.1:{DISCOVERY_PORT}"),
    ];
    for ip in &local_ips {
        let octs: Vec<&str> = ip.split('.').collect();
        if octs.len() == 4 {
            let bcast = format!("{}.{}.{}.255:{DISCOVERY_PORT}", octs[0], octs[1], octs[2]);
            if !targets.contains(&bcast) {
                targets.push(bcast);
            }
        }
    }

    // Bind cepat ke 0.0.0.0:0 lalu kirim ke semua broadcast subnet + 127.0.0.1 (timeout total 350ms)
    let Ok(sock) = UdpSocket::bind("0.0.0.0:0") else {
        return None;
    };
    let _ = sock.set_broadcast(true);
    let _ = sock.set_read_timeout(Some(Duration::from_millis(350)));

    for dst in &targets {
        let _ = sock.send_to(probe.as_bytes(), dst);
    }

    let mut buf = [0u8; 512];
    if let Ok((n, src)) = sock.recv_from(&mut buf) {
        let resp = String::from_utf8_lossy(&buf[..n]);
        let parts: Vec<&str> = resp.trim().split('|').collect();
        // Format balasan Master: LNX_MASTER|<tcp_port>|<ts>|<hmac>
        if parts.len() == 4 && parts[0] == "LNX_MASTER" {
            let port = parts[1].parse::<u16>().unwrap_or(CONTROL_PORT);
            let r_ts = parts[2].parse::<u64>().unwrap_or(0);
            if verify_text(secret_key, &format!("MASTER|{port}|{r_ts}"), parts[3]) {
                return Some(SocketAddr::new(src.ip(), port));
            }
        }
    }
    None
}

fn candidate_master_addrs(master_host: &str, tcp_port: u16) -> Vec<SocketAddr> {
    let port = if tcp_port == 0 {
        CONTROL_PORT
    } else {
        tcp_port
    };
    let mut out: Vec<SocketAddr> = Vec::new();
    for raw in master_host.split([',', ';', ' ']) {
        let h = raw.trim();
        if h.is_empty() {
            continue;
        }
        let target = if h.contains(':') {
            h.to_string()
        } else {
            format!("{h}:{port}")
        };
        if let Ok(addrs) = std::net::ToSocketAddrs::to_socket_addrs(&target) {
            for a in addrs {
                if a.is_ipv4() && !out.contains(&a) {
                    out.push(a);
                }
            }
        }
    }
    out
}

fn probe_master_connection(cfg: &ClientBundleConfig) -> Option<SocketAddr> {
    let port = if cfg.tcp_port == 0 {
        CONTROL_PORT
    } else {
        cfg.tcp_port
    };
    for addr in candidate_master_addrs(&cfg.master_host, port) {
        if TcpStream::connect_timeout(&addr, Duration::from_millis(600)).is_ok() {
            return Some(addr);
        }
    }
    for addr in candidate_master_addrs(&cfg.master_host, 8080) {
        if TcpStream::connect_timeout(&addr, Duration::from_millis(600)).is_ok() {
            return Some(addr);
        }
    }
    if let Some(found) = discover_master_lan(&cfg.secret_key) {
        if TcpStream::connect_timeout(&found, Duration::from_millis(600)).is_ok() {
            return Some(found);
        }
    }
    if let Ok(local_addr) = format!("127.0.0.1:{port}").parse::<SocketAddr>() {
        if TcpStream::connect_timeout(&local_addr, Duration::from_millis(400)).is_ok() {
            return Some(local_addr);
        }
    }
    None
}

// ============================================================================
// OVERLAY KUNCI LAYAR JARAK JAUH (LOCK & UNLOCK TANPA PASSWORD WINDOWS)
// ============================================================================
const WM_DESTROY_OV: u32 = 0x0002;
const WM_PAINT_OV: u32 = 0x000F;
const WM_CLOSE_OV: u32 = 0x0010;
const WM_ERASEBKGND_OV: u32 = 0x0014;
const WM_KEYDOWN_OV: u32 = 0x0100;
const WM_SYSCOMMAND_OV: u32 = 0x0112;
const WM_TIMER_OV: u32 = 0x0113;
const WM_APP_UNLOCK: u32 = 0x8001;

static LOCK_ACTIVE: AtomicBool = AtomicBool::new(false);
static LOCK_HWND: AtomicIsize = AtomicIsize::new(0);
static LOCK_CLASS_REG: AtomicBool = AtomicBool::new(false);
static LOCK_MSG: OnceLock<Mutex<String>> = OnceLock::new();
static SCREEN_FAST_UNTIL: AtomicU64 = AtomicU64::new(0);
static OTA_UPDATE_REQUESTED: AtomicBool = AtomicBool::new(false);

fn current_lock_message() -> String {
    LOCK_MSG
        .get_or_init(|| Mutex::new("Harap perhatikan penjelasan Guru di depan kelas.".to_string()))
        .lock()
        .map(|g| g.clone())
        .unwrap_or_else(|_| "Harap perhatikan penjelasan Guru di depan kelas.".into())
}

unsafe extern "system" fn lock_overlay_proc(w: isize, m: u32, a: usize, b: isize) -> isize {
    match m {
        WM_ERASEBKGND_OV => 1,
        WM_CLOSE_OV => {
            if !LOCK_ACTIVE.load(Ordering::SeqCst) {
                DestroyWindow(w);
            }
            0
        }
        WM_SYSCOMMAND_OV => {
            // Blokir Alt+F4 / Close dari siswa selama terkunci
            if (a & 0xFFF0) == 0xF060 && LOCK_ACTIVE.load(Ordering::SeqCst) {
                return 0;
            }
            DefWindowProcW(w, m, a, b)
        }
        WM_KEYDOWN_OV => {
            // Shortcut darurat khusus Teknisi/Guru: Ctrl + Shift + Alt + U
            let ctrl = (GetKeyState(0x11) as u16 & 0x8000) != 0;
            let shift = (GetKeyState(0x10) as u16 & 0x8000) != 0;
            let alt = (GetKeyState(0x12) as u16 & 0x8000) != 0;
            if a == 0x55 && ctrl && shift && alt {
                LOCK_ACTIVE.store(false, Ordering::SeqCst);
                DestroyWindow(w);
                return 0;
            }
            0
        }
        WM_TIMER_OV => {
            if !LOCK_ACTIVE.load(Ordering::SeqCst) {
                DestroyWindow(w);
            } else {
                // Pastikan selalu berada paling depan & fokus
                SetWindowPos(w, -1, 0, 0, 0, 0, 0x0003);
                SetForegroundWindow(w);
            }
            0
        }
        WM_APP_UNLOCK => {
            LOCK_ACTIVE.store(false, Ordering::SeqCst);
            DestroyWindow(w);
            0
        }
        WM_PAINT_OV => {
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

                // Latar belakang Deep Indigo (#2B308B -> BGR 0x008B302B)
                let bg = CreateSolidBrush(0x000B_0909);
                FillRect(hdc, &rc, bg);
                DeleteObject(bg);

                // Kartu putih bulat di tengah layar
                let card_w = 580.min(cw - 48).max(320);
                let card_h = 280.min(ch - 48).max(200);
                let cx = (cw - card_w) / 2;
                let cy = (ch - card_h) / 2;

                let white_br = CreateSolidBrush(0x00FF_FFFF);
                let border_pen = CreatePen(0, 2, 0x00E7_E4E4); // #E4E4E7
                let old_b = SelectObject(hdc, white_br);
                let old_p = SelectObject(hdc, border_pen);
                RoundRect(hdc, cx, cy, cx + card_w, cy + card_h, 28, 28);

                // Badge ikon obsidian (#111113) di atas kartu
                let pri_br = CreateSolidBrush(0x0013_1111);
                let pri_pen = CreatePen(0, 1, 0x0013_1111);
                SelectObject(hdc, pri_br);
                SelectObject(hdc, pri_pen);
                let bx = cx + (card_w - 64) / 2;
                let by = cy + 28;
                RoundRect(hdc, bx, by, bx + 64, by + 64, 18, 18);

                let f_title = CreateFontW(
                    -24,
                    0,
                    0,
                    0,
                    700,
                    0,
                    0,
                    0,
                    1,
                    0,
                    0,
                    5,
                    0,
                    wide("Poppins").as_ptr(),
                );
                let f_body = CreateFontW(
                    -16,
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
                    wide("Poppins").as_ptr(),
                );
                let f_sub = CreateFontW(
                    -13,
                    0,
                    0,
                    0,
                    500,
                    0,
                    0,
                    0,
                    1,
                    0,
                    0,
                    5,
                    0,
                    wide("Poppins").as_ptr(),
                );

                SetBkMode(hdc, 1);
                // Vector Padlock Icon inside badge
                let lock_pen = CreatePen(0, 3, 0x00FF_FFFF);
                let old_lp = SelectObject(hdc, lock_pen);
                // Shackle arch
                MoveToEx(hdc, bx + 22, by + 30, 0);
                LineTo(hdc, bx + 22, by + 20);
                LineTo(hdc, bx + 27, by + 15);
                LineTo(hdc, bx + 37, by + 15);
                LineTo(hdc, bx + 42, by + 20);
                LineTo(hdc, bx + 42, by + 30);
                // Lock body
                let body_br = CreateSolidBrush(0x00FF_FFFF);
                SelectObject(hdc, body_br);
                RoundRect(hdc, bx + 17, by + 29, bx + 47, by + 49, 6, 6);
                let key_br = CreateSolidBrush(0x0013_1111);
                let key_pen = CreatePen(0, 2, 0x0013_1111);
                SelectObject(hdc, key_br);
                SelectObject(hdc, key_pen);
                RoundRect(hdc, bx + 29, by + 36, bx + 35, by + 43, 3, 3);
                SelectObject(hdc, old_lp);
                DeleteObject(lock_pen);
                DeleteObject(body_br);
                DeleteObject(key_br);
                DeleteObject(key_pen);

                SelectObject(hdc, f_title);
                SetTextColor(hdc, 0x001F_1F1F);
                let mut r_t = Rect {
                    left: cx + 28,
                    top: by + 76,
                    right: cx + card_w - 28,
                    bottom: by + 114,
                };
                DrawTextW(
                    hdc,
                    wide("Layar Dikunci Sementara oleh Guru").as_ptr(),
                    -1,
                    &mut r_t,
                    0x0025,
                );

                SelectObject(hdc, f_body);
                SetTextColor(hdc, 0x0082_6E69); // #696E82
                let msg_txt = current_lock_message();
                let mut r_m = Rect {
                    left: cx + 36,
                    top: by + 120,
                    right: cx + card_w - 36,
                    bottom: by + 186,
                };
                DrawTextW(hdc, wide(&msg_txt).as_ptr(), -1, &mut r_m, 0x0011);

                // Kapsul info di bawah kartu
                let tint_br = CreateSolidBrush(0x00C7_F3FE); // #FEF3C7 amber warning tint
                let tint_pen = CreatePen(0, 1, 0x0006_77D9);
                SelectObject(hdc, tint_br);
                SelectObject(hdc, tint_pen);
                RoundRect(
                    hdc,
                    cx + 36,
                    cy + card_h - 54,
                    cx + card_w - 36,
                    cy + card_h - 20,
                    18,
                    18,
                );
                SelectObject(hdc, f_sub);
                SetTextColor(hdc, 0x0006_77D9);
                let mut r_s = Rect {
                    left: cx + 44,
                    top: cy + card_h - 54,
                    right: cx + card_w - 44,
                    bottom: cy + card_h - 20,
                };
                DrawTextW(
                    hdc,
                    wide("Layar akan terbuka otomatis saat Guru menekan 'Buka Layar'").as_ptr(),
                    -1,
                    &mut r_s,
                    0x0025,
                );

                SelectObject(hdc, old_b);
                SelectObject(hdc, old_p);
                DeleteObject(white_br);
                DeleteObject(border_pen);
                DeleteObject(pri_br);
                DeleteObject(pri_pen);
                DeleteObject(tint_br);
                DeleteObject(tint_pen);
                DeleteObject(f_title);
                DeleteObject(f_body);
                DeleteObject(f_sub);
            }
            EndPaint(w, &ps);
            0
        }
        WM_DESTROY_OV => {
            KillTimer(w, 1);
            LOCK_HWND.store(0, Ordering::SeqCst);
            LOCK_ACTIVE.store(false, Ordering::SeqCst);
            PostQuitMessage(0);
            0
        }
        _ => DefWindowProcW(w, m, a, b),
    }
}

fn show_lock_overlay(message: &str) {
    let clean = if message.trim().is_empty() {
        "Harap perhatikan penjelasan Guru di depan kelas.".to_string()
    } else {
        message.replace("\\n", "\n").trim().to_string()
    };
    if let Ok(mut g) = LOCK_MSG.get_or_init(|| Mutex::new(String::new())).lock() {
        *g = clean;
    }

    let existing = LOCK_HWND.load(Ordering::SeqCst);
    if LOCK_ACTIVE.load(Ordering::SeqCst) && existing != 0 {
        unsafe {
            InvalidateRect(existing, 0, 1);
            SetForegroundWindow(existing);
        }
        return;
    }

    LOCK_ACTIVE.store(true, Ordering::SeqCst);
    thread::spawn(|| unsafe {
        let inst = GetModuleHandleW(0);
        let cls = wide("InksLabLockOverlay");
        if !LOCK_CLASS_REG.swap(true, Ordering::SeqCst) {
            let wc = WndClassW {
                style: 0,
                proc: lock_overlay_proc,
                extra: 0,
                window: 0,
                instance: inst,
                icon: 0,
                cursor: LoadCursorW(0, 32512),
                brush: 0,
                menu: 0,
                name: cls.as_ptr(),
            };
            RegisterClassW(&wc);
        }

        let vx = GetSystemMetrics(76); // SM_XVIRTUALSCREEN
        let vy = GetSystemMetrics(77); // SM_YVIRTUALSCREEN
        let vw = GetSystemMetrics(78).max(GetSystemMetrics(0)).max(800);
        let vh = GetSystemMetrics(79).max(GetSystemMetrics(1)).max(600);

        let hwnd = CreateWindowExW(
            0x0000_0088, // WS_EX_TOPMOST | WS_EX_TOOLWINDOW
            cls.as_ptr(),
            wide("InksLab Lock").as_ptr(),
            0x8000_0000, // WS_POPUP
            vx,
            vy,
            vw,
            vh,
            0,
            0,
            inst,
            0,
        );
        if hwnd == 0 {
            LOCK_ACTIVE.store(false, Ordering::SeqCst);
            return;
        }
        LOCK_HWND.store(hwnd, Ordering::SeqCst);
        ShowWindow(hwnd, 5);
        UpdateWindow(hwnd);
        SetForegroundWindow(hwnd);
        SetTimer(hwnd, 1, 250, 0);

        let mut msg = [0u64; 8];
        while GetMessageW(msg.as_mut_ptr(), 0, 0, 0) > 0 {
            TranslateMessage(msg.as_ptr());
            DispatchMessageW(msg.as_ptr());
        }
    });
}

fn hide_lock_overlay() {
    LOCK_ACTIVE.store(false, Ordering::SeqCst);
    let hwnd = LOCK_HWND.load(Ordering::SeqCst);
    if hwnd != 0 {
        unsafe {
            PostMessageW(hwnd, WM_APP_UNLOCK, 0, 0);
        }
    }
}

fn execute_remote_input(payload: &str) {
    // Format payload: <kind>:<p1>:<p2>
    // MM:x:y (mouse move 0..65535), MLD:x:y / MLU:x:y (left click), MRD:x:y / MRU:x:y (right click),
    // MW:delta:0 (mouse wheel), KD:vk:0 / KU:vk:0 (key), KC:utf16:0 (unicode char)
    let p: Vec<&str> = payload.trim().split(':').collect();
    if p.len() < 2 {
        return;
    }
    let kind = p[0];
    let p1 = p[1].parse::<i32>().unwrap_or(0);
    let p2 = p.get(2).and_then(|s| s.parse::<i32>().ok()).unwrap_or(0);

    const MOUSEEVENTF_MOVE: u32 = 0x0001;
    const MOUSEEVENTF_LEFTDOWN: u32 = 0x0002;
    const MOUSEEVENTF_LEFTUP: u32 = 0x0004;
    const MOUSEEVENTF_RIGHTDOWN: u32 = 0x0008;
    const MOUSEEVENTF_RIGHTUP: u32 = 0x0010;
    const MOUSEEVENTF_WHEEL: u32 = 0x0800;
    const MOUSEEVENTF_ABSOLUTE: u32 = 0x8000; // Primary monitor 0..65535 matches capture_desktop_bgr
    const KEYEVENTF_KEYUP: u32 = 0x0002;
    const KEYEVENTF_UNICODE: u32 = 0x0004;

    let sync_cursor_pos = |dx: i32, dy: i32| unsafe {
        let sw = GetSystemMetrics(0).max(1) as i64;
        let sh = GetSystemMetrics(1).max(1) as i64;
        let px = ((dx.clamp(0, 65535) as i64 * (sw - 1)) / 65535) as i32;
        let py = ((dy.clamp(0, 65535) as i64 * (sh - 1)) / 65535) as i32;
        let _ = SetCursorPos(px, py);
    };

    let send_mouse = |dx: i32, dy: i32, data: u32, flags: u32| {
        if (flags & MOUSEEVENTF_ABSOLUTE) != 0 {
            sync_cursor_pos(dx, dy);
        }
        let inp = WinInput {
            input_type: 0,
            _pad: 0,
            u: InputUnion {
                mi: MouseInput {
                    dx: dx.clamp(0, 65535),
                    dy: dy.clamp(0, 65535),
                    mouse_data: data,
                    dw_flags: flags,
                    time: 0,
                    _pad: 0,
                    dw_extra_info: 0,
                },
            },
        };
        unsafe {
            let _ = SendInput(1, &inp, std::mem::size_of::<WinInput>() as i32);
        }
    };
    let send_key = |vk: u16, scan: u16, flags: u32| {
        let inp = WinInput {
            input_type: 1,
            _pad: 0,
            u: InputUnion {
                ki: KeybdInput {
                    w_vk: vk,
                    w_scan: scan,
                    dw_flags: flags,
                    time: 0,
                    _pad: 0,
                    dw_extra_info: 0,
                    _pad2: [0; 8],
                },
            },
        };
        unsafe {
            let _ = SendInput(1, &inp, std::mem::size_of::<WinInput>() as i32);
        }
    };

    SCREEN_FAST_UNTIL.store(now() + 25, Ordering::Relaxed);
    match kind {
        "MM" => send_mouse(p1, p2, 0, MOUSEEVENTF_MOVE | MOUSEEVENTF_ABSOLUTE),
        "MLD" => {
            send_mouse(
                p1,
                p2,
                0,
                MOUSEEVENTF_MOVE | MOUSEEVENTF_ABSOLUTE | MOUSEEVENTF_LEFTDOWN,
            );
            thread::sleep(Duration::from_millis(12));
        }
        "MLU" => send_mouse(
            p1,
            p2,
            0,
            MOUSEEVENTF_MOVE | MOUSEEVENTF_ABSOLUTE | MOUSEEVENTF_LEFTUP,
        ),
        "MRD" => {
            send_mouse(
                p1,
                p2,
                0,
                MOUSEEVENTF_MOVE | MOUSEEVENTF_ABSOLUTE | MOUSEEVENTF_RIGHTDOWN,
            );
            thread::sleep(Duration::from_millis(12));
        }
        "MRU" => send_mouse(
            p1,
            p2,
            0,
            MOUSEEVENTF_MOVE | MOUSEEVENTF_ABSOLUTE | MOUSEEVENTF_RIGHTUP,
        ),
        "MW" => send_mouse(0, 0, p1 as u32, MOUSEEVENTF_WHEEL),
        "KD" => {
            send_key(p1 as u16, 0, 0);
            thread::sleep(Duration::from_millis(10));
        }
        "KU" => send_key(p1 as u16, 0, KEYEVENTF_KEYUP),
        "KC" => {
            let ch = p1 as u16;
            if ch >= 32 {
                send_key(0, ch, KEYEVENTF_UNICODE);
                thread::sleep(Duration::from_millis(6));
                send_key(0, ch, KEYEVENTF_UNICODE | KEYEVENTF_KEYUP);
            }
        }
        _ => {}
    }
}

static BCAST_ACTIVE: AtomicBool = AtomicBool::new(false);
static BCAST_HWND: AtomicIsize = AtomicIsize::new(0);
static BCAST_CLASS_REG: AtomicBool = AtomicBool::new(false);
type BcastFrame = (u32, u32, Vec<u8>);
static BCAST_FRAME: OnceLock<Mutex<Option<BcastFrame>>> = OnceLock::new();

fn bcast_store() -> &'static Mutex<Option<BcastFrame>> {
    BCAST_FRAME.get_or_init(|| Mutex::new(None))
}

fn fetch_broadcast_frame_http(host_port: &str) -> Result<Option<(u32, u32, Vec<u8>)>, ()> {
    let Ok(addrs) = std::net::ToSocketAddrs::to_socket_addrs(host_port) else {
        return Ok(None);
    };
    let Some(addr) = addrs.into_iter().find(|a| a.is_ipv4()) else {
        return Ok(None);
    };
    let Ok(mut stream) = TcpStream::connect_timeout(&addr, Duration::from_millis(1500)) else {
        return Ok(None);
    };
    let _ = stream.set_read_timeout(Some(Duration::from_millis(4000)));
    let _ = stream.set_write_timeout(Some(Duration::from_millis(1200)));
    let req = format!(
        "GET /api/broadcast/frame HTTP/1.1\r\nHost: {host_port}\r\nConnection: close\r\n\r\n"
    );
    if stream.write_all(req.as_bytes()).is_err() {
        return Ok(None);
    }
    let mut raw = Vec::new();
    let _ = stream.read_to_end(&mut raw);
    let sep = raw.windows(4).position(|w| w == b"\r\n\r\n");
    let Some(pos) = sep else {
        return Ok(None);
    };
    let hdr = String::from_utf8_lossy(&raw[..pos]);
    if hdr.starts_with("HTTP/1.1 204") || hdr.starts_with("HTTP/1.0 204") {
        return Err(()); // Siaran dihentikan oleh Guru
    }
    if !hdr.starts_with("HTTP/1.1 200") && !hdr.starts_with("HTTP/1.0 200") {
        return Ok(None);
    }
    Ok(decode_rle565_to_bgr(&raw[pos + 4..]))
}

unsafe extern "system" fn bcast_wnd_proc(w: isize, m: u32, a: usize, b: isize) -> isize {
    match m {
        WM_ERASEBKGND_OV => 1,
        WM_CLOSE_OV => {
            // Selalu izinkan pengguna menutup jendela siaran dengan tombol X
            BCAST_ACTIVE.store(false, Ordering::SeqCst);
            DestroyWindow(w);
            0
        }
        0x0100 => {
            // WM_KEYDOWN: Esc untuk menutup jendela siaran
            if a == 0x1B {
                BCAST_ACTIVE.store(false, Ordering::SeqCst);
                DestroyWindow(w);
            }
            0
        }
        0x8002 => {
            BCAST_ACTIVE.store(false, Ordering::SeqCst);
            DestroyWindow(w);
            0
        }
        WM_DESTROY_OV => {
            BCAST_HWND.store(0, Ordering::SeqCst);
            BCAST_ACTIVE.store(false, Ordering::SeqCst);
            PostQuitMessage(0);
            0
        }
        WM_PAINT_OV => {
            let mut ps = std::mem::zeroed::<PaintStruct>();
            let hdc = BeginPaint(w, &mut ps);
            let mut rc = Rect::default();
            GetClientRect(w, &mut rc);
            let cw = (rc.right - rc.left).max(1);
            let ch = (rc.bottom - rc.top).max(1);
            let bar_h = 34;

            let mem_dc = CreateCompatibleDC(hdc);
            let mem_bmp = CreateCompatibleBitmap(hdc, cw, ch);
            let old_bmp = SelectObject(mem_dc, mem_bmp);

            let bar_br = CreateSolidBrush(0x0013_1111);
            FillRect(
                mem_dc,
                &Rect {
                    left: 0,
                    top: 0,
                    right: cw,
                    bottom: bar_h,
                },
                bar_br,
            );
            DeleteObject(bar_br);
            SetBkMode(mem_dc, 1);
            SetTextColor(mem_dc, 0x00FF_FFFF);
            let mut tr = Rect {
                left: 16,
                top: 0,
                right: cw - 16,
                bottom: bar_h,
            };

            let bg_br = CreateSolidBrush(0x000B_0909);
            FillRect(
                mem_dc,
                &Rect {
                    left: 0,
                    top: bar_h,
                    right: cw,
                    bottom: ch,
                },
                bg_br,
            );
            DeleteObject(bg_br);

            let frame_opt = bcast_store().lock().ok().and_then(|g| g.clone());
            if let Some((fw, fh, ref bgr)) = frame_opt {
                DrawTextW(
                    mem_dc,
                    wide(&format!(
                        "SIARAN LAYAR GURU (Full HD {fw}x{fh}) — InksLab  ·  Tekan Esc atau X untuk menutup"
                    ))
                    .as_ptr(),
                    -1,
                    &mut tr,
                    0x24,
                );
                let bmi = BitmapInfoHeader {
                    bi_size: std::mem::size_of::<BitmapInfoHeader>() as u32,
                    bi_width: fw as i32,
                    bi_height: -(fh as i32),
                    bi_planes: 1,
                    bi_bit_count: 24,
                    bi_compression: 0,
                    bi_size_image: bgr.len() as u32,
                    bi_x_pels_per_meter: 0,
                    bi_y_pels_per_meter: 0,
                    bi_clr_used: 0,
                    bi_clr_important: 0,
                };
                // Pertahankan rasio aspek HD agar gambar tajam & tidak gepeng/pecah
                let avail_w = cw.max(1);
                let avail_h = (ch - bar_h).max(1);
                let (dw, dh) = if (fw as i64) * (avail_h as i64) >= (fh as i64) * (avail_w as i64) {
                    let dw = avail_w;
                    let dh = ((fh as i64 * avail_w as i64) / (fw as i64).max(1)).max(1) as i32;
                    (dw, dh)
                } else {
                    let dh = avail_h;
                    let dw = ((fw as i64 * avail_h as i64) / (fh as i64).max(1)).max(1) as i32;
                    (dw, dh)
                };
                let dx = (avail_w - dw) / 2;
                let dy = bar_h + (avail_h - dh) / 2;
                SetStretchBltMode(mem_dc, 4); // HALFTONE Full HD sharp scaling
                StretchDIBits(
                    mem_dc,
                    dx,
                    dy,
                    dw,
                    dh,
                    0,
                    0,
                    fw as i32,
                    fh as i32,
                    bgr.as_ptr(),
                    &bmi,
                    0,
                    0x00CC_0020,
                );
            } else {
                DrawTextW(
                    mem_dc,
                    wide("SIARAN LAYAR GURU (Full HD) — InksLab").as_ptr(),
                    -1,
                    &mut tr,
                    0x24,
                );
                let mut wr = Rect {
                    left: 20,
                    top: bar_h,
                    right: cw - 20,
                    bottom: ch,
                };
                DrawTextW(
                    mem_dc,
                    wide("Menghubungkan ke Siaran Layar Full HD Guru...").as_ptr(),
                    -1,
                    &mut wr,
                    0x25,
                );
            }
            BitBlt(hdc, 0, 0, cw, ch, mem_dc, 0, 0, 0x00CC_0020);
            SelectObject(mem_dc, old_bmp);
            DeleteObject(mem_bmp);
            DeleteDC(mem_dc);
            EndPaint(w, &ps);
            0
        }
        _ => DefWindowProcW(w, m, a, b),
    }
}

fn parse_bcast_candidates(payload: &str) -> Vec<String> {
    let trimmed = payload.trim();
    if let Some((ips_part, port_part)) = trimmed.split_once('|') {
        let port = port_part.trim();
        let mut out = Vec::new();
        for ip in ips_part.split(',') {
            let ip_c = ip.trim();
            if !ip_c.is_empty() {
                out.push(format!("{ip_c}:{port}"));
            }
        }
        if !out.is_empty() {
            return out;
        }
    }
    if !trimmed.is_empty() {
        vec![trimmed.to_string()]
    } else {
        Vec::new()
    }
}

fn show_broadcast_viewer(host_port: &str) {
    if BCAST_ACTIVE.swap(true, Ordering::SeqCst) {
        return;
    }
    let candidates = parse_bcast_candidates(host_port);
    thread::spawn(move || {
        let mut locked_host: Option<String> = None;
        while BCAST_ACTIVE.load(Ordering::Relaxed) {
            let mut got_frame = None;
            let mut stopped = false;
            if let Some(ref hp) = locked_host {
                match fetch_broadcast_frame_http(hp) {
                    Ok(Some(f)) => got_frame = Some(f),
                    Ok(None) => locked_host = None,
                    Err(()) => stopped = true,
                }
            }
            if !stopped && got_frame.is_none() {
                for hp in &candidates {
                    match fetch_broadcast_frame_http(hp) {
                        Ok(Some(f)) => {
                            locked_host = Some(hp.clone());
                            got_frame = Some(f);
                            break;
                        }
                        Ok(None) => {}
                        Err(()) => {
                            stopped = true;
                            break;
                        }
                    }
                }
            }
            if stopped {
                stop_broadcast_viewer();
                break;
            }
            if let Some(frame) = got_frame {
                if let Ok(mut g) = bcast_store().lock() {
                    *g = Some(frame);
                }
                let hw = BCAST_HWND.load(Ordering::Relaxed);
                if hw != 0 {
                    unsafe {
                        InvalidateRect(hw, 0, 0);
                    }
                }
            }
            thread::sleep(Duration::from_millis(200));
        }
    });

    thread::spawn(move || unsafe {
        let inst = GetModuleHandleW(0);
        let cls = wide("InksLabBroadcastView");
        if !BCAST_CLASS_REG.swap(true, Ordering::SeqCst) {
            let wc = WndClassW {
                style: 0x0003,
                proc: bcast_wnd_proc,
                extra: 0,
                window: 0,
                instance: inst,
                icon: 0,
                cursor: LoadCursorW(0, 32512),
                brush: 0,
                menu: 0,
                name: cls.as_ptr(),
            };
            RegisterClassW(&wc);
        }
        let sw = GetSystemMetrics(0).max(1024);
        let sh = GetSystemMetrics(1).max(640);
        let ww = (sw * 88 / 100).max(960);
        let wh = (sh * 88 / 100).max(580);
        let wx = (sw - ww) / 2;
        let wy = (sh - wh) / 2;
        let hw = CreateWindowExW(
            0, // Normal window (bisa minimize, maximize, resize, & close!)
            cls.as_ptr(),
            wide("Siaran Layar Guru Full HD — InksLab").as_ptr(),
            0x00CF_0000 | 0x1000_0000, // WS_OVERLAPPEDWINDOW | WS_VISIBLE
            wx,
            wy,
            ww,
            wh,
            0,
            0,
            inst,
            0,
        );
        if hw == 0 {
            BCAST_ACTIVE.store(false, Ordering::Relaxed);
            return;
        }
        BCAST_HWND.store(hw, Ordering::Relaxed);
        ShowWindow(hw, 5);
        UpdateWindow(hw);
        SetForegroundWindow(hw);
        let mut msg = [0u64; 8];
        while GetMessageW(msg.as_mut_ptr(), 0, 0, 0) > 0 {
            TranslateMessage(msg.as_ptr());
            DispatchMessageW(msg.as_ptr());
        }
    });
}

fn stop_broadcast_viewer() {
    BCAST_ACTIVE.store(false, Ordering::Relaxed);
    let hw = BCAST_HWND.load(Ordering::Relaxed);
    if hw != 0 {
        unsafe {
            PostMessageW(hw, 0x8002, 0, 0);
        }
    }
    if let Ok(mut g) = bcast_store().lock() {
        *g = None;
    }
}

static BLOCKED_DOMAINS: OnceLock<Mutex<Vec<String>>> = OnceLock::new();
static PAC_SERVER_STARTED: AtomicBool = AtomicBool::new(false);

fn blocked_store() -> &'static Mutex<Vec<String>> {
    BLOCKED_DOMAINS.get_or_init(|| Mutex::new(Vec::new()))
}

fn blocked_domains_file() -> PathBuf {
    let base = std::env::var_os("LOCALAPPDATA")
        .or_else(|| std::env::var_os("APPDATA"))
        .map(PathBuf::from)
        .unwrap_or_else(std::env::temp_dir);
    let dir = base.join("InksLab");
    let _ = fs::create_dir_all(&dir);
    dir.join("blocked_domains.txt")
}

fn ensure_pac_server_running() {
    if PAC_SERVER_STARTED.swap(true, Ordering::SeqCst) {
        return;
    }
    thread::spawn(|| {
        let Ok(listener) = std::net::TcpListener::bind("127.0.0.1:47829") else {
            return;
        };
        for mut stream in listener.incoming().flatten() {
            let _ = stream.set_read_timeout(Some(Duration::from_millis(500)));
            let mut req_buf = [0u8; 512];
            let _ = stream.read(&mut req_buf);
            let doms = blocked_store()
                .lock()
                .ok()
                .map(|g| g.clone())
                .unwrap_or_default();
            let mut checks = String::new();
            for d in &doms {
                let clean = d.replace(['"', '\\', '\'', '\r', '\n'], "");
                if !clean.is_empty() {
                    checks.push_str(&format!(
                        "if (h === \"{clean}\" || dnsDomainIs(h, \".{clean}\")) return \"PROXY 127.0.0.1:1\";\n"
                    ));
                }
            }
            let pac = format!(
                "function FindProxyForURL(url, host) {{\nvar h = host.toLowerCase();\n{checks}return \"DIRECT\";\n}}\n"
            );
            let resp = format!(
                "HTTP/1.1 200 OK\r\nContent-Type: application/x-ns-proxy-autoconfig\r\nCache-Control: no-store\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{pac}",
                pac.len()
            );
            let _ = stream.write_all(resp.as_bytes());
            let _ = stream.flush();
        }
    });
}

fn set_wininet_pac(enable: bool) {
    let sub = wide(r"Software\Microsoft\Windows\CurrentVersion\Internet Settings");
    let val_name = wide("AutoConfigURL");
    unsafe {
        if enable {
            let url = format!("http://127.0.0.1:47829/block.pac?v={}", now());
            let w_url = wide(&url);
            let _ = RegSetKeyValueW(
                HKEY_CURRENT_USER,
                sub.as_ptr(),
                val_name.as_ptr(),
                REG_SZ,
                w_url.as_ptr() as *const u8,
                (w_url.len() * 2) as u32,
            );
        } else {
            let _ = RegDeleteKeyValueW(HKEY_CURRENT_USER, sub.as_ptr(), val_name.as_ptr());
        }
        notify_wininet_refresh();
    }
}

fn check_and_enforce_blocked_tab(app: &str, title: &str) {
    let app_l = app.to_ascii_lowercase();
    let is_browser = ["chrome", "msedge", "firefox", "opera", "brave", "vivaldi"]
        .iter()
        .any(|b| app_l.contains(b));
    if !is_browser {
        return;
    }
    let doms = blocked_store()
        .lock()
        .ok()
        .map(|g| g.clone())
        .unwrap_or_default();
    if doms.is_empty() {
        return;
    }
    let title_l = title.to_ascii_lowercase();
    let matched = doms.iter().any(|d| {
        let base = d
            .trim_start_matches("www.")
            .split('.')
            .next()
            .unwrap_or(d);
        (d.len() >= 4 && title_l.contains(d.as_str()))
            || (base.len() >= 4 && title_l.contains(base))
    });
    if matched {
        // Kirim Ctrl+W untuk menutup tab terlarang secara instan
        let send_vk = |vk: u16, up: bool| {
            let inp = WinInput {
                input_type: 1,
                _pad: 0,
                u: InputUnion {
                    ki: KeybdInput {
                        w_vk: vk,
                        w_scan: 0,
                        dw_flags: if up { 0x0002 } else { 0 },
                        time: 0,
                        _pad: 0,
                        dw_extra_info: 0,
                        _pad2: [0; 8],
                    },
                },
            };
            unsafe {
                let _ = SendInput(1, &inp, std::mem::size_of::<WinInput>() as i32);
            }
        };
        send_vk(0x11, false); // VK_CONTROL down
        send_vk(0x57, false); // 'W' down
        thread::sleep(Duration::from_millis(15));
        send_vk(0x57, true);
        send_vk(0x11, true);
    }
}

fn apply_web_blocker(domains_csv: &str, enable: bool) {
    let mut parsed: Vec<String> = Vec::new();
    if enable {
        for raw in domains_csv.split([',', ';', ' ', '\n']) {
            let dom: String = raw
                .trim()
                .trim_start_matches("http://")
                .trim_start_matches("https://")
                .split('/')
                .next()
                .unwrap_or("")
                .chars()
                .filter(|c| c.is_ascii_alphanumeric() || matches!(*c, '.' | '-'))
                .collect::<String>()
                .to_ascii_lowercase();
            if dom.contains('.') && dom.len() >= 4 && !parsed.contains(&dom) {
                parsed.push(dom);
            }
        }
    }

    // Simpan ke memori & file lokal agar bertahan saat restart
    if let Ok(mut g) = blocked_store().lock() {
        *g = parsed.clone();
    }
    let _ = fs::write(blocked_domains_file(), parsed.join(","));

    // Layer 1 (Zero-Admin): PAC Proxy Lokal di 127.0.0.1:47829 + HKCU AutoConfigURL
    if enable && !parsed.is_empty() {
        ensure_pac_server_running();
        set_wininet_pac(true);
    } else {
        set_wininet_pac(false);
    }

    // Layer 2 (Admin, opsional): Update C:\Windows\System32\drivers\etc\hosts + flushdns
    let hosts_path = PathBuf::from(r"C:\Windows\System32\drivers\etc\hosts");
    if let Ok(existing) = fs::read_to_string(&hosts_path) {
        let marker = "# InksLab-Block";
        let mut lines: Vec<String> = existing
            .lines()
            .filter(|l| !l.contains(marker))
            .map(|s| s.to_string())
            .collect();
        if enable {
            for dom in &parsed {
                lines.push(format!("0.0.0.0\t{dom}\t{marker}"));
                if !dom.starts_with("www.") {
                    lines.push(format!("0.0.0.0\twww.{dom}\t{marker}"));
                }
            }
        }
        let mut out = lines.join("\r\n");
        out.push_str("\r\n");
        if fs::write(&hosts_path, out).is_ok() {
            let _ = Command::new("ipconfig.exe")
                .args(["/flushdns"])
                .creation_flags(CREATE_NO_WINDOW)
                .spawn();
        }
    }
}

fn execute_verified_command(action: &str, payload: &str) {
    match action {
        "MSG" => {
            let text = payload.replace("\\n", "\n");
            thread::spawn(move || {
                show_msg("Pengumuman dari Admin Laboratorium (InksLab)", &text, 0x40);
            });
        }
        "LOCK" => {
            show_lock_overlay(payload);
        }
        "UNLOCK" => {
            hide_lock_overlay();
        }
        "URL" => {
            let clean = payload.trim();
            if clean.starts_with("http://") || clean.starts_with("https://") {
                unsafe {
                    let _ = ShellExecuteW(0, wide("open").as_ptr(), wide(clean).as_ptr(), 0, 0, 1);
                }
            }
        }
        "KILLAPP" => {
            let clean: String = payload
                .trim()
                .chars()
                .filter(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_'))
                .collect();
            if !clean.is_empty() {
                let proc_name = if clean.to_ascii_lowercase().ends_with(".exe") {
                    clean
                } else {
                    format!("{clean}.exe")
                };
                let low = proc_name.to_ascii_lowercase();
                let protected = matches!(
                    low.as_str(),
                    "explorer.exe"
                        | "winlogon.exe"
                        | "csrss.exe"
                        | "lsass.exe"
                        | "svchost.exe"
                        | "system"
                        | "inkslab-agent.exe"
                        | "inkslab.exe"
                );
                if !protected {
                    let _ = Command::new("taskkill.exe")
                        .args(["/F", "/IM", &proc_name])
                        .creation_flags(CREATE_NO_WINDOW)
                        .spawn();
                }
            }
        }
        "RUNAPP" => {
            let clean = payload.trim();
            if !clean.is_empty()
                && !clean.contains(['&', '|', ';', '>', '<', '\r', '\n'])
                && clean.len() <= 260
            {
                unsafe {
                    let _ = ShellExecuteW(0, wide("open").as_ptr(), wide(clean).as_ptr(), 0, 0, 1);
                }
            }
        }
        "INPUT" => {
            execute_remote_input(payload);
        }
        "BCAST_ON" => {
            show_broadcast_viewer(payload);
        }
        "BCAST_OFF" => {
            stop_broadcast_viewer();
        }
        "BLOCKWEB" => {
            apply_web_blocker(payload, true);
        }
        "UNBLOCKWEB" => {
            apply_web_blocker("", false);
        }
        "SETLAB" => {
            let new_lab = payload.trim();
            if !new_lab.is_empty() {
                let _ = fs::write(client_lab_file(), new_lab);
            }
        }
        "SHUTDOWN" => {
            let _ = Command::new("shutdown.exe")
                .args([
                    "/s",
                    "/t",
                    "60",
                    "/c",
                    "InksLab: Komputer akan dimatikan dalam 60 detik oleh Admin Laboratorium. Harap simpan pekerjaan Anda.",
                ])
                .creation_flags(CREATE_NO_WINDOW)
                .spawn();
        }
        "RESTART" => {
            let _ = Command::new("shutdown.exe")
                .args([
                    "/r",
                    "/t",
                    "60",
                    "/c",
                    "InksLab: Komputer akan direstart dalam 60 detik oleh Admin Laboratorium. Harap simpan pekerjaan Anda.",
                ])
                .creation_flags(CREATE_NO_WINDOW)
                .spawn();
        }
        "ABORT" => {
            let _ = Command::new("shutdown.exe")
                .arg("/a")
                .creation_flags(CREATE_NO_WINDOW)
                .spawn();
        }
        "SLEEP" => {
            let _ = Command::new("rundll32.exe")
                .args(["powrprof.dll,SetSuspendState", "0,1,0"])
                .creation_flags(CREATE_NO_WINDOW)
                .spawn();
        }
        "LOGOFF" => {
            let _ = Command::new("shutdown.exe")
                .arg("/l")
                .creation_flags(CREATE_NO_WINDOW)
                .spawn();
        }
        "HOSTS" => {
            // Format payload: <domain>,<ip_master> -> petakan domain lokal di file hosts Windows
            if let Some((dom_raw, ip_raw)) = payload.split_once(',') {
                let dom: String = dom_raw
                    .trim()
                    .chars()
                    .filter(|c| c.is_ascii_alphanumeric() || *c == '.' || *c == '-')
                    .collect();
                let ip: String = ip_raw
                    .trim()
                    .chars()
                    .filter(|c| c.is_ascii_digit() || *c == '.')
                    .collect();
                if !dom.is_empty() && !ip.is_empty() {
                    let hosts_path = PathBuf::from(r"C:\Windows\System32\drivers\etc\hosts");
                    if let Ok(existing) = fs::read_to_string(&hosts_path) {
                        let marker = "# InksLab-Portal";
                        let mut lines: Vec<String> = existing
                            .lines()
                            .filter(|l| !l.contains(marker))
                            .map(|s| s.to_string())
                            .collect();
                        lines.push(format!("{ip}\t{dom}\t{marker}"));
                        let mut out = lines.join("\r\n");
                        out.push_str("\r\n");
                        let _ = fs::write(&hosts_path, out);
                        let _ = Command::new("ipconfig")
                            .arg("/flushdns")
                            .creation_flags(CREATE_NO_WINDOW)
                            .spawn();
                    }
                }
            }
        }
        _ => {}
    }
}

fn capture_desktop_bgr(dst_w: i32, dst_h: i32) -> Option<Vec<u8>> {
    unsafe {
        let src_w = GetSystemMetrics(0);
        let src_h = GetSystemMetrics(1);
        if src_w <= 0 || src_h <= 0 || dst_w <= 0 || dst_h <= 0 {
            return None;
        }
        let scr_dc = GetDC(0);
        if scr_dc == 0 {
            return None;
        }
        let mem_dc = CreateCompatibleDC(scr_dc);
        let bmp = CreateCompatibleBitmap(scr_dc, dst_w, dst_h);
        if mem_dc == 0 || bmp == 0 {
            if bmp != 0 {
                DeleteObject(bmp);
            }
            if mem_dc != 0 {
                DeleteDC(mem_dc);
            }
            ReleaseDC(0, scr_dc);
            return None;
        }
        let old = SelectObject(mem_dc, bmp);
        SetStretchBltMode(mem_dc, 4); // HALFTONE
        StretchBlt(
            mem_dc,
            0,
            0,
            dst_w,
            dst_h,
            scr_dc,
            0,
            0,
            src_w,
            src_h,
            0x00CC_0020, // SRCCOPY
        );
        // PENTING: Bitmap HARUS dilepas dari DC sebelum GetDIBits sesuai spesifikasi Win32!
        SelectObject(mem_dc, old);

        let stride = ((dst_w * 3 + 3) & !3) as usize;
        let mut raw = vec![0u8; stride * dst_h as usize];
        let mut bih = BitmapInfoHeader {
            bi_size: std::mem::size_of::<BitmapInfoHeader>() as u32,
            bi_width: dst_w,
            bi_height: -dst_h, // top-down
            bi_planes: 1,
            bi_bit_count: 24,
            bi_compression: 0,
            bi_size_image: 0,
            bi_x_pels_per_meter: 0,
            bi_y_pels_per_meter: 0,
            bi_clr_used: 0,
            bi_clr_important: 0,
        };
        let got = GetDIBits(scr_dc, bmp, 0, dst_h as u32, raw.as_mut_ptr(), &mut bih, 0);
        DeleteObject(bmp);
        DeleteDC(mem_dc);
        ReleaseDC(0, scr_dc);
        if got == 0 {
            return None;
        }

        let row_bytes = (dst_w * 3) as usize;
        let mut packed = Vec::with_capacity(row_bytes * dst_h as usize);
        for y in 0..dst_h as usize {
            packed.extend_from_slice(&raw[y * stride..y * stride + row_bytes]);
        }
        Some(packed)
    }
}

static FAST_CTRL_ACTIVE: AtomicBool = AtomicBool::new(false);

fn upload_screen_snapshot(addr: SocketAddr, secret_key: String, pc_name: String, hd: bool) {
    let (w, h) = if hd { (960i32, 540i32) } else { (480i32, 270i32) };
    let Some(bgr) = capture_desktop_bgr(w, h) else {
        return;
    };
    let rle = encode_bgr_to_rle565(w as u16, h as u16, &bgr);
    let ts = now();
    let sig = sign_text(
        &secret_key,
        &format!("SCREENRLE|{ts}|{pc_name}|{w}|{h}|{}", rle.len()),
    );
    let hdr = format!("SCREENRLE|{ts}|{sig}|{pc_name}|{w}|{h}|{}\n", rle.len());
    if let Ok(mut stream) = TcpStream::connect_timeout(&addr, Duration::from_millis(1200)) {
        let _ = stream.set_write_timeout(Some(Duration::from_secs(3)));
        let _ = stream.set_read_timeout(Some(Duration::from_secs(2)));
        if stream.write_all(hdr.as_bytes()).is_ok() && stream.write_all(&rle).is_ok() {
            let _ = stream.flush();
            let mut ack = [0u8; 8];
            let _ = stream.read(&mut ack);
        }
    }
}

fn poll_fast_commands_tcp(
    addr: SocketAddr,
    secret_key: &str,
    pc_name: &str,
    seen_cmd_ids: &mut HashSet<String>,
) -> bool {
    let Ok(mut stream) = TcpStream::connect_timeout(&addr, Duration::from_millis(400)) else {
        return false;
    };
    let _ = stream.set_read_timeout(Some(Duration::from_millis(700)));
    let _ = stream.set_write_timeout(Some(Duration::from_millis(700)));
    let ts = now();
    let sig = sign_text(secret_key, &format!("POLL|{ts}|{pc_name}"));
    let req = format!("POLL|{ts}|{sig}|{pc_name}\n");
    if stream.write_all(req.as_bytes()).is_err() {
        return false;
    }
    let mut reader = BufReader::new(stream);
    let mut resp_line = String::new();
    while reader.read_line(&mut resp_line).unwrap_or(0) > 0 {
        let trimmed = resp_line.trim();
        if trimmed == "OK" || trimmed == "END" {
            break;
        }
        let parts: Vec<&str> = trimmed.splitn(6, '|').collect();
        if parts.len() == 6 && parts[0] == "CMD" {
            let cmd_id = parts[1];
            let c_ts = parts[2].parse::<u64>().unwrap_or(0);
            let c_sig = parts[3];
            let action = parts[4];
            let payload = parts[5];
            let signed_body = format!("CMD|{cmd_id}|{c_ts}|{action}|{payload}");
            if !seen_cmd_ids.contains(cmd_id) && verify_text(secret_key, &signed_body, c_sig) {
                seen_cmd_ids.insert(cmd_id.to_string());
                if seen_cmd_ids.len() > 512 {
                    seen_cmd_ids.clear();
                }
                if action == "SCREEN" {
                    SCREEN_FAST_UNTIL.store(now() + 25, Ordering::Relaxed);
                } else if action == "UPDATE" {
                    OTA_UPDATE_REQUESTED.store(true, Ordering::Relaxed);
                } else if action == "PUSHFILE" {
                    let sk = secret_key.to_string();
                    let fid = payload.trim().to_string();
                    thread::spawn(move || download_pushed_file(addr, sk, fid));
                } else {
                    execute_verified_command(action, payload);
                }
            }
        }
        resp_line.clear();
    }
    true
}

fn ensure_fast_control_loop(addr: SocketAddr, secret_key: String, pc_name: String) {
    if FAST_CTRL_ACTIVE.swap(true, Ordering::SeqCst) {
        return;
    }
    thread::spawn(move || {
        let mut seen: HashSet<String> = HashSet::new();
        let mut last_frame = std::time::Instant::now()
            .checked_sub(Duration::from_secs(1))
            .unwrap_or_else(std::time::Instant::now);
        while now() <= SCREEN_FAST_UNTIL.load(Ordering::Relaxed) {
            let _ = poll_fast_commands_tcp(addr, &secret_key, &pc_name, &mut seen);
            if last_frame.elapsed() >= Duration::from_millis(180) {
                last_frame = std::time::Instant::now();
                upload_screen_snapshot(addr, secret_key.clone(), pc_name.clone(), true);
            }
            thread::sleep(Duration::from_millis(60));
        }
        FAST_CTRL_ACTIVE.store(false, Ordering::SeqCst);
    });
}

fn try_ota_update(
    addr: SocketAddr,
    cfg: &ClientBundleConfig,
    current_exe: &Path,
    my_sha: &str,
) -> bool {
    if my_sha.is_empty() || cfg.secret_key.is_empty() {
        return false;
    }
    let Ok(mut stream) = TcpStream::connect_timeout(&addr, Duration::from_millis(1500)) else {
        return false;
    };
    let _ = stream.set_read_timeout(Some(Duration::from_secs(15)));
    let _ = stream.set_write_timeout(Some(Duration::from_secs(3)));

    let ts = now();
    let sig = sign_text(&cfg.secret_key, &format!("CHECK_UPDATE|{ts}|{my_sha}"));
    let req = format!("CHECK_UPDATE|{ts}|{sig}|{my_sha}\n");
    if stream.write_all(req.as_bytes()).is_err() {
        return false;
    }

    let mut reader = BufReader::new(stream);
    let mut hdr = String::new();
    if reader.read_line(&mut hdr).unwrap_or(0) == 0 {
        return false;
    }
    let trimmed = hdr.trim();
    if !trimmed.starts_with("UPDATE|") {
        return false;
    }
    let parts: Vec<&str> = trimmed.splitn(3, '|').collect();
    if parts.len() != 3 {
        return false;
    }
    let expected_sha = parts[1].trim();
    let byte_len = parts[2].trim().parse::<usize>().unwrap_or(0);
    if !(65_536..=12 * 1024 * 1024).contains(&byte_len) {
        return false;
    }

    let mut new_bytes = vec![0u8; byte_len];
    if reader.read_exact(&mut new_bytes).is_err() {
        return false;
    }
    if !to_hex(&sha256(&new_bytes)).eq_ignore_ascii_case(expected_sha) {
        return false;
    }

    // Sematkan ulang konfigurasi klien (LNXCFG2) agar Lab, Secret Key & Master IP tetap utuh
    append_embedded_config(&mut new_bytes, cfg);
    let new_path = current_exe.with_file_name("InksLab-Agent.new.exe");
    if fs::write(&new_path, &new_bytes).is_err() {
        return false;
    }

    let cur_s = current_exe.to_string_lossy().replace('"', "");
    let new_s = new_path.to_string_lossy().replace('"', "");
    let bat_path = std::env::temp_dir().join("inkslab_ota_apply.cmd");
    let bat_body = format!(
        "@echo off\r\n\
         for /L %%i in (1,1,12) do (\r\n\
           ping 127.0.0.1 -n 2 >nul\r\n\
           move /Y \"{new_s}\" \"{cur_s}\" >nul 2>&1\r\n\
           if not exist \"{new_s}\" goto run_it\r\n\
         )\r\n\
         :run_it\r\n\
         start \"\" \"{cur_s}\" --run-agent\r\n\
         del /f /q \"%~f0\" >nul 2>&1\r\n"
    );
    if fs::write(&bat_path, bat_body.as_bytes()).is_err() {
        return false;
    }
    if Command::new("cmd.exe")
        .args(["/C", &bat_path.to_string_lossy()])
        .creation_flags(CREATE_NO_WINDOW)
        .spawn()
        .is_ok()
    {
        std::process::exit(0);
    }
    false
}

fn download_pushed_file(addr: SocketAddr, secret_key: String, file_id: String) {
    let Ok(mut stream) = TcpStream::connect_timeout(&addr, Duration::from_millis(2000)) else {
        return;
    };
    let _ = stream.set_read_timeout(Some(Duration::from_secs(30)));
    let _ = stream.set_write_timeout(Some(Duration::from_secs(5)));

    let ts = now();
    let sig = sign_text(&secret_key, &format!("GET_FILE|{ts}|{file_id}"));
    let req = format!("GET_FILE|{ts}|{sig}|{file_id}\n");
    if stream.write_all(req.as_bytes()).is_err() {
        return;
    }

    let mut reader = BufReader::new(stream);
    let mut hdr = String::new();
    if reader.read_line(&mut hdr).unwrap_or(0) == 0 {
        return;
    }
    let trimmed = hdr.trim();
    if !trimmed.starts_with("FILE|") {
        return;
    }
    let parts: Vec<&str> = trimmed.splitn(3, '|').collect();
    if parts.len() != 3 {
        return;
    }
    let raw_name = parts[1].trim();
    let safe_name: String = raw_name
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || matches!(*c, '.' | '-' | '_' | ' ' | '(' | ')'))
        .collect();
    let safe_name = safe_name.trim().trim_matches('.').to_string();
    let byte_len = parts[2].trim().parse::<usize>().unwrap_or(0);
    if safe_name.is_empty() || byte_len == 0 || byte_len > 100 * 1024 * 1024 {
        return;
    }

    let mut buf = vec![0u8; byte_len];
    if reader.read_exact(&mut buf).is_err() {
        return;
    }

    let base_dir = std::env::var_os("USERPROFILE")
        .map(PathBuf::from)
        .map(|u| {
            let desk = u.join("Desktop");
            if desk.exists() {
                desk.join("Materi-InksLab")
            } else {
                u.join("Documents").join("Materi-InksLab")
            }
        })
        .unwrap_or_else(|| PathBuf::from(r"C:\Materi-InksLab"));
    if fs::create_dir_all(&base_dir).is_err() {
        return;
    }
    let target = base_dir.join(&safe_name);
    if fs::write(&target, &buf).is_ok() {
        show_msg(
            "Materi Baru dari Guru (InksLab)",
            &format!(
                "File baru telah diterima dari komputer Admin:\n\n• File: {safe_name}\n• Lokasi: {}",
                target.display()
            ),
            0x40,
        );
    }
}

fn send_report_http_fallback(
    host: &str,
    port: u16,
    secret_key: &str,
    tsv_line: &str,
    seen_cmd_ids: &mut HashSet<String>,
) -> bool {
    let target = format!("{host}:{port}");
    let Ok(addrs) = std::net::ToSocketAddrs::to_socket_addrs(&target) else {
        return false;
    };
    let Some(addr) = addrs.into_iter().find(|a| a.is_ipv4()) else {
        return false;
    };
    let Ok(mut stream) = TcpStream::connect_timeout(&addr, Duration::from_millis(700)) else {
        return false;
    };
    let _ = stream.set_read_timeout(Some(Duration::from_millis(1500)));
    let _ = stream.set_write_timeout(Some(Duration::from_millis(1500)));

    let ts = now();
    let sig = sign_text(secret_key, &format!("REPORT|{ts}|{tsv_line}"));
    let body = format!("REPORT|{ts}|{sig}|{tsv_line}\n");
    let req = format!(
        "POST /api/agent/report HTTP/1.1\r\n\
         Host: {host}:{port}\r\n\
         Content-Type: text/plain\r\n\
         Content-Length: {}\r\n\
         Connection: close\r\n\r\n\
         {body}",
        body.len()
    );
    if stream.write_all(req.as_bytes()).is_err() {
        return false;
    }
    let mut raw = String::new();
    let _ = stream.read_to_string(&mut raw);
    if !raw.starts_with("HTTP/1.1 200") && !raw.starts_with("HTTP/1.0 200") {
        return false;
    }
    if let Some((_, resp_body)) = raw.split_once("\r\n\r\n") {
        for line in resp_body.lines() {
            let trimmed = line.trim();
            if trimmed == "OK" || trimmed == "END" {
                break;
            }
            let parts: Vec<&str> = trimmed.splitn(6, '|').collect();
            if parts.len() == 6 && parts[0] == "CMD" {
                let cmd_id = parts[1];
                let c_ts = parts[2].parse::<u64>().unwrap_or(0);
                let c_sig = parts[3];
                let action = parts[4];
                let payload = parts[5];
                let signed_body = format!("CMD|{cmd_id}|{c_ts}|{action}|{payload}");
                if !seen_cmd_ids.contains(cmd_id) && verify_text(secret_key, &signed_body, c_sig) {
                    seen_cmd_ids.insert(cmd_id.to_string());
                    if action == "UPDATE" {
                        OTA_UPDATE_REQUESTED.store(true, Ordering::Relaxed);
                    } else if action != "SCREEN" && action != "PUSHFILE" {
                        execute_verified_command(action, payload);
                    }
                }
            }
        }
    }
    true
}

fn send_report_tcp(
    addr: SocketAddr,
    secret_key: &str,
    tsv_line: &str,
    seen_cmd_ids: &mut HashSet<String>,
) -> bool {
    let Ok(mut stream) = TcpStream::connect_timeout(&addr, Duration::from_millis(500)) else {
        return false;
    };
    let _ = stream.set_read_timeout(Some(Duration::from_millis(1200)));
    let _ = stream.set_write_timeout(Some(Duration::from_millis(1200)));

    let ts = now();
    let sig = sign_text(secret_key, &format!("REPORT|{ts}|{tsv_line}"));
    let req = format!("REPORT|{ts}|{sig}|{tsv_line}\n");
    if stream.write_all(req.as_bytes()).is_err() {
        return false;
    }

    let mut reader = BufReader::new(stream);
    let mut resp_line = String::new();
    while reader.read_line(&mut resp_line).unwrap_or(0) > 0 {
        let trimmed = resp_line.trim();
        if trimmed == "OK" || trimmed == "END" {
            break;
        }
        // Format perintah dari Master: CMD|<cmd_id>|<ts>|<hmac>|<ACTION>|<PAYLOAD>
        let parts: Vec<&str> = trimmed.splitn(6, '|').collect();
        if parts.len() == 6 && parts[0] == "CMD" {
            let cmd_id = parts[1];
            let c_ts = parts[2].parse::<u64>().unwrap_or(0);
            let c_sig = parts[3];
            let action = parts[4];
            let payload = parts[5];

            let signed_body = format!("CMD|{cmd_id}|{c_ts}|{action}|{payload}");
            if !seen_cmd_ids.contains(cmd_id) && verify_text(secret_key, &signed_body, c_sig) {
                seen_cmd_ids.insert(cmd_id.to_string());
                if seen_cmd_ids.len() > 256 {
                    seen_cmd_ids.clear();
                }
                if action == "SCREEN" {
                    let is_hd = payload.trim().eq_ignore_ascii_case("HD")
                        || payload.trim() == "1";
                    SCREEN_FAST_UNTIL.store(now() + 25, Ordering::Relaxed);
                    let pc_n = tsv_line.split('\t').next().unwrap_or("PC").to_string();
                    let sk = secret_key.to_string();
                    let pc_c = pc_n.clone();
                    let sk_c = sk.clone();
                    thread::spawn(move || upload_screen_snapshot(addr, sk, pc_n, is_hd));
                    ensure_fast_control_loop(addr, sk_c, pc_c);
                } else if action == "UPDATE" {
                    OTA_UPDATE_REQUESTED.store(true, Ordering::Relaxed);
                } else if action == "PUSHFILE" {
                    let sk = secret_key.to_string();
                    let fid = payload.trim().to_string();
                    thread::spawn(move || download_pushed_file(addr, sk, fid));
                } else {
                    execute_verified_command(action, payload);
                }
            }
        }
        resp_line.clear();
    }
    true
}

fn get_active_window_info() -> Option<(String, String)> {
    unsafe {
        let hwnd = GetForegroundWindow();
        if hwnd == 0 {
            return None;
        }
        let mut tbuf = [0u16; 256];
        let tlen = GetWindowTextW(hwnd, tbuf.as_mut_ptr(), tbuf.len() as i32);
        if tlen <= 0 {
            return None;
        }
        let title = String::from_utf16_lossy(&tbuf[..tlen as usize])
            .replace(['|', '\r', '\n', '\t'], " ")
            .trim()
            .to_string();
        if title.is_empty() || title.eq_ignore_ascii_case("Program Manager") {
            return None;
        }
        let mut pid: u32 = 0;
        let _ = GetWindowThreadProcessId(hwnd, &mut pid);
        let mut app = "Aplikasi".to_string();
        if pid != 0 {
            let hproc = OpenProcess(0x1000, 0, pid); // PROCESS_QUERY_LIMITED_INFORMATION
            if hproc != 0 {
                let mut pbuf = [0u16; 512];
                let mut sz = pbuf.len() as u32;
                if QueryFullProcessImageNameW(hproc, 0, pbuf.as_mut_ptr(), &mut sz) != 0 && sz > 0 {
                    let full = String::from_utf16_lossy(&pbuf[..sz as usize]);
                    if let Some(fname) = Path::new(&full).file_name() {
                        app = fname
                            .to_string_lossy()
                            .replace(['|', '\r', '\n', '\t'], " ")
                            .trim()
                            .to_string();
                    }
                }
                CloseHandle(hproc);
            }
        }
        let clipped_title: String = title.chars().take(140).collect();
        Some((app, clipped_title))
    }
}

fn send_activity_tcp(addr: SocketAddr, secret_key: &str, pc: &str, app: &str, title: &str) {
    let Ok(mut stream) = TcpStream::connect_timeout(&addr, Duration::from_millis(1200)) else {
        return;
    };
    let _ = stream.set_write_timeout(Some(Duration::from_millis(1500)));
    let ts = now();
    let msg = format!("ACT|{ts}|{pc}|{app}|{title}");
    let sig = sign_text(secret_key, &msg);
    let wire = format!("ACT|{ts}|{sig}|{pc}|{app}|{title}\n");
    let _ = stream.write_all(wire.as_bytes());
    let _ = stream.flush();
}

fn main() {
    unsafe {
        let _ = SetProcessDPIAware();
    }
    let raw_args: Vec<String> = std::env::args().skip(1).collect();
    let current_exe = std::env::current_exe().unwrap_or_default();

    // 1. Mode Uninstall Bersih
    if raw_args.iter().any(|a| a == "--uninstall") {
        unregister_autostart();
        let _ = Command::new("taskkill")
            .args(["/F", "/IM", "InksLab-Agent.exe"])
            .creation_flags(CREATE_NO_WINDOW)
            .status();
        show_msg(
            "InksLab Client — Uninstall",
            "Auto-start InksLab Client telah dihapus dan agen latar belakang dihentikan.",
            0x40,
        );
        return;
    }

    let once = raw_args.iter().any(|a| a == "--once");
    let run_agent_flag = raw_args.iter().any(|a| a == "--run-agent");
    let pos_args: Vec<String> = raw_args
        .into_iter()
        .filter(|a| !a.starts_with("--"))
        .collect();

    // 2. Cek apakah file ini adalah Installer Mandiri hasil generator Master (memiliki footer LNXCFG2)
    let embedded_cfg = read_embedded_config(&current_exe);

    if let Some(ref cfg) = embedded_cfg {
        let installed_path = install_target_path();
        let already_installed_location = current_exe
            .to_string_lossy()
            .eq_ignore_ascii_case(&installed_path.to_string_lossy());

        if !run_agent_flag && !once && !already_installed_location {
            run_self_installer(&current_exe, cfg);
            return;
        }
    }

    // 3. Tentukan konfigurasi aktif (dari embedded bundle ATAU dari argumen CLI manual untuk mode folder/uji)
    let cfg = if let Some(c) = embedded_cfg {
        c
    } else if pos_args.len() >= 2 {
        ClientBundleConfig {
            lab_name: pos_args[1].clone(),
            secret_key: String::new(),
            master_host: String::new(),
            shared_folder: pos_args[0].clone(),
            tcp_port: CONTROL_PORT,
        }
    } else {
        show_msg(
            "InksLab Agent v2.0",
            "Berkas ini adalah template InksLab-Agent.\n\n\
             Untuk memasang di PC siswa:\n\
             1. Buka InksLab.exe di PC Admin/Guru.\n\
             2. Klik tombol 'Buat Installer' untuk menghasilkan file 'InksLab-Client-Setup.exe' yang sudah dibundel Kunci Lab.\n\
             3. Jalankan file installer tersebut 1x di setiap PC siswa.",
            0x40,
        );
        return;
    };

    // Pastikan hanya 1 instance agen berjalan di PC ini (kecuali mode --once)
    // Beri toleransi jeda singkat jika proses lama baru saja dihentikan oleh installer
    if !once {
        let mut acquired = false;
        for _ in 0..8 {
            unsafe {
                let _mutex = CreateMutexW(0, 1, wide("Global\\InksLabClientAgentV2Mutex").as_ptr());
                if GetLastError() != 183 {
                    acquired = true;
                    break;
                }
            }
            thread::sleep(Duration::from_millis(200));
        }
        if !acquired {
            return;
        }
    }

    let pc = computer_name();
    if !valid(&pc) {
        return;
    }

    let cpu = registry(
        r"HARDWARE\DESCRIPTION\System\CentralProcessor\0",
        "ProcessorNameString",
    );
    let bios = bios_info();
    let build = registry(
        r"SOFTWARE\Microsoft\Windows NT\CurrentVersion",
        "CurrentBuildNumber",
    );
    let os_name = os_display_name(&build);
    let gpu = gpu_name();
    let board = board_model();

    let mut cpu_sampler = CpuSampler::new();
    thread::sleep(Duration::from_millis(200));

    let mut cached_master: Option<SocketAddr> = None;
    let mut seen_cmd_ids: HashSet<String> = HashSet::new();
    // Pulihkan daftar blokir situs jika sebelumnya aktif
    if let Ok(saved_blk) = fs::read_to_string(blocked_domains_file()) {
        if !saved_blk.trim().is_empty() {
            apply_web_blocker(&saved_blk, true);
        }
    }

    let mut last_auto_screen: u64 = 0;
    let mut last_ota_check: u64 = 0;
    let mut last_act_key = String::new();
    let my_base_sha = base_binary_sha256(&current_exe)
        .map(|(_, h)| h)
        .unwrap_or_default();

    loop {
        let cpu_load = cpu_sampler.sample_percent();

        let mut mem = MemoryStatusEx {
            length: std::mem::size_of::<MemoryStatusEx>() as u32,
            memory_load: 0,
            total_phys: 0,
            avail_phys: 0,
            total_page_file: 0,
            avail_page_file: 0,
            total_virtual: 0,
            avail_virtual: 0,
            avail_extended_virtual: 0,
        };
        let (ram_total_gb, ram_load_pct) =
            if unsafe { GlobalMemoryStatusEx(&mut mem) } != 0 && mem.total_phys > 0 {
                (
                    format!("{:.1}", mem.total_phys as f64 / 1_073_741_824.0),
                    mem.memory_load.min(100).to_string(),
                )
            } else {
                ("?".into(), "0".into())
            };

        let (keyboard, mouse) = devices();
        let mut free: u64 = 0;
        let mut total: u64 = 0;
        let disk_ok = unsafe {
            GetDiskFreeSpaceExW(
                wide("C:\\").as_ptr(),
                &mut free,
                &mut total,
                std::ptr::null_mut(),
            )
        } != 0;
        let disk_free_pct = if disk_ok && total > 0 {
            (free * 100 / total).to_string()
        } else {
            "?".into()
        };
        let free_gb_str = if disk_ok {
            format!("{:.1}", free as f64 / 1_073_741_824.0)
        } else {
            "?".into()
        };
        let total_gb_str = if disk_ok && total > 0 {
            format!("{:.0}", total as f64 / 1_073_741_824.0)
        } else {
            "?".into()
        };

        let net = network_adapter();
        let user = active_user();
        let res = screen_resolution();
        let stamp = now();
        let uptime_min = unsafe { GetTickCount64() } / 60_000;

        let fields = [
            pc.clone(),
            resolve_client_lab(&cfg.lab_name),
            stamp.to_string(),
            net.ip,
            net.mac,
            ram_total_gb,
            disk_free_pct,
            keyboard.into(),
            mouse.into(),
            cpu.clone(),
            bios.clone(),
            build.clone(),
            uptime_min.to_string(),
            user,
            cpu_load.to_string(),
            ram_load_pct,
            free_gb_str,
            total_gb_str,
            gpu.clone(),
            os_name.clone(),
            board.clone(),
            net.kind_desc,
            net.gateway,
            res,
        ];
        let tsv_line = fields
            .map(|s| s.replace(['\t', '\r', '\n', '|'], " ").trim().to_string())
            .join("\t");

        // A. Mode LAN Langsung (Multi-IP TCP + Multi-NIC UDP Auto-Discovery + Localhost Fallback)
        if !cfg.secret_key.is_empty() {
            let mut sent = false;
            if let Some(addr) = cached_master {
                if send_report_tcp(addr, &cfg.secret_key, &tsv_line, &mut seen_cmd_ids) {
                    sent = true;
                } else {
                    cached_master = None;
                }
            }
            if !sent && !cfg.master_host.is_empty() {
                for addr in candidate_master_addrs(&cfg.master_host, cfg.tcp_port) {
                    if send_report_tcp(addr, &cfg.secret_key, &tsv_line, &mut seen_cmd_ids) {
                        cached_master = Some(addr);
                        sent = true;
                        break;
                    }
                }
            }
            if !sent {
                if let Some(found) = discover_master_lan(&cfg.secret_key) {
                    if send_report_tcp(found, &cfg.secret_key, &tsv_line, &mut seen_cmd_ids) {
                        cached_master = Some(found);
                        sent = true;
                    }
                }
            }
            // Fallback ke 127.0.0.1 jika diuji di komputer yang sama dengan Master
            if !sent {
                let port = if cfg.tcp_port == 0 {
                    CONTROL_PORT
                } else {
                    cfg.tcp_port
                };
                if let Ok(local_addr) = format!("127.0.0.1:{port}").parse::<SocketAddr>() {
                    if send_report_tcp(local_addr, &cfg.secret_key, &tsv_line, &mut seen_cmd_ids) {
                        cached_master = Some(local_addr);
                        sent = true;
                    }
                }
            }
            // Fallback jalur HTTP Port 8080 jika port TCP 47822 terblokir router/firewall
            if !sent && !cfg.master_host.is_empty() {
                for raw in cfg.master_host.split([',', ';', ' ']) {
                    let h = raw.trim().split(':').next().unwrap_or("").trim();
                    if !h.is_empty()
                        && send_report_http_fallback(
                            h,
                            8080,
                            &cfg.secret_key,
                            &tsv_line,
                            &mut seen_cmd_ids,
                        )
                    {
                        break;
                    }
                }
            }
            // Otomatis kirim cuplikan layar setiap 20 detik (atau segera saat baru terhubung)
            if let Some(addr) = cached_master {
                let ts_now = now();
                // Kirim riwayat jendela aktif (aplikasi & tab browser) setiap kali berubah
                if let Some((app_name, win_title)) = get_active_window_info() {
                    check_and_enforce_blocked_tab(&app_name, &win_title);
                    let act_key = format!("{app_name}|{win_title}");
                    if act_key != last_act_key {
                        last_act_key = act_key;
                        let sk = cfg.secret_key.clone();
                        let pc_n = pc.clone();
                        thread::spawn(move || {
                            send_activity_tcp(addr, &sk, &pc_n, &app_name, &win_title);
                        });
                    }
                }
                if ts_now.saturating_sub(last_auto_screen) >= 8 {
                    last_auto_screen = ts_now;
                    let sk = cfg.secret_key.clone();
                    let pc_n = pc.clone();
                    thread::spawn(move || upload_screen_snapshot(addr, sk, pc_n, false));
                }
                // Auto-Update OTA otomatis setiap 60 detik atau langsung saat diminta Master
                let ota_forced = OTA_UPDATE_REQUESTED.swap(false, Ordering::Relaxed);
                if !once && (ota_forced || ts_now.saturating_sub(last_ota_check) >= 60) {
                    last_ota_check = ts_now;
                    let _ = try_ota_update(addr, &cfg, &current_exe, &my_base_sha);
                }
            }
        }

        // B. Mode Hybrid: tulis juga ke Shared Folder jika dikonfigurasi
        if !cfg.shared_folder.is_empty() {
            let dir = PathBuf::from(&cfg.shared_folder);
            if dir.exists() || fs::create_dir_all(&dir).is_ok() {
                let tmp = dir.join(format!("{pc}.tmp"));
                let target = dir.join(format!("{pc}.nexa"));
                let _ = fs::write(&tmp, &tsv_line).and_then(|_| {
                    fs::rename(&tmp, &target).or_else(|_| {
                        let res = fs::write(&target, &tsv_line);
                        let _ = fs::remove_file(&tmp);
                        res
                    })
                });
            }
        }

        if once {
            break;
        }
        let sleep_ms = if now() <= SCREEN_FAST_UNTIL.load(Ordering::Relaxed) {
            120
        } else {
            1500
        };
        thread::sleep(Duration::from_millis(sleep_ms));
    }
}

#[cfg(test)]
mod agent_tests {
    use super::*;

    #[test]
    fn desktop_capture_produces_valid_bgr_frame() {
        let frame = capture_desktop_bgr(240, 135).expect("capture_desktop_bgr returned None");
        assert_eq!(frame.len(), 240 * 135 * 3);
    }

    #[test]
    fn win_input_struct_matches_x64_abi_size() {
        assert_eq!(std::mem::size_of::<WinInput>(), 40);
    }
}
