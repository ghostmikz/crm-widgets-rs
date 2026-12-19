use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};

static DESKTOP_MODE: AtomicBool = AtomicBool::new(true);
static ALLOW_Z: AtomicBool = AtomicBool::new(false);
pub static MSG_LOG: std::sync::OnceLock<std::path::PathBuf> = std::sync::OnceLock::new();

fn msg_log(line: String) {
    if let Some(p) = MSG_LOG.get() {
        use std::io::Write;
        if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(p) {
            let _ = writeln!(f, "{} {}", chrono::Local::now().format("%H:%M:%S%.3f"), line);
        }
    }
}

pub fn set_desktop_mode(on: bool) {
    DESKTOP_MODE.store(on, Ordering::Relaxed);
}

fn z_order(h: HWND, after: HWND) {
    ALLOW_Z.store(true, Ordering::Relaxed);
    unsafe { let _ = SetWindowPos(h, Some(after), 0, 0, 0, 0, NO_MOVE); }
    ALLOW_Z.store(false, Ordering::Relaxed);
}

use windows::core::{w, PCWSTR};
use windows::Win32::Foundation::{HLOCAL, HWND, LPARAM, LocalFree, RECT, WPARAM};
use windows::Win32::Graphics::Dwm::{DwmSetWindowAttribute, DWMWA_WINDOW_CORNER_PREFERENCE, DWMWCP_ROUND};
use windows::Win32::Security::Cryptography::{CryptUnprotectData, CRYPT_INTEGER_BLOB};
use windows::Win32::System::Threading::{GetCurrentProcess, SetProcessWorkingSetSize};
use windows::Win32::UI::Input::KeyboardAndMouse::{GetAsyncKeyState, ReleaseCapture, SetCapture, VK_LBUTTON};
use windows::Win32::UI::WindowsAndMessaging::*;

pub fn read_key(path: &Path) -> Option<String> {
    let raw = std::fs::read_to_string(path).ok()?;
    let hex: Vec<u8> = raw.bytes().filter(|b| b.is_ascii_hexdigit()).collect();
    let bytes: Vec<u8> = hex.chunks_exact(2).filter_map(|c| u8::from_str_radix(std::str::from_utf8(c).ok()?, 16).ok()).collect();
    if bytes.is_empty() {
        return None;
    }
    let input = CRYPT_INTEGER_BLOB { cbData: bytes.len() as u32, pbData: bytes.as_ptr() as *mut u8 };
    let mut output = CRYPT_INTEGER_BLOB::default();
    unsafe {
        CryptUnprotectData(&input, None, None, None, None, 0, &mut output).ok()?;
        let wide = std::slice::from_raw_parts(output.pbData as *const u16, output.cbData as usize / 2);
        let s = String::from_utf16_lossy(wide);
        let _ = LocalFree(Some(HLOCAL(output.pbData as _)));
        Some(s.trim().to_string())
    }
}

pub fn class_of(h: HWND) -> String {
    let mut buf = [0u16; 128];
    let n = unsafe { GetClassNameW(h, &mut buf) };
    String::from_utf16_lossy(&buf[..n.max(0) as usize])
}

fn progman() -> HWND {
    unsafe { FindWindowW(w!("Progman"), PCWSTR::null()).unwrap_or_default() }
}

fn process_of(h: HWND) -> u32 {
    let mut pid = 0u32;
    unsafe { GetWindowThreadProcessId(h, Some(&mut pid)) };
    pid
}

pub fn is_desktop(h: HWND) -> bool {
    if h.0.is_null() {
        return false;
    }
    match class_of(h).as_str() {
        "Progman" => true,
        "WorkerW" => {
            let p = progman();
            !p.0.is_null() && process_of(p) == process_of(h)
        }
        _ => false,
    }
}

pub fn foreground() -> HWND {
    unsafe { GetForegroundWindow() }
}

const NO_MOVE: SET_WINDOW_POS_FLAGS = SET_WINDOW_POS_FLAGS(SWP_NOMOVE.0 | SWP_NOSIZE.0 | SWP_NOACTIVATE.0);

pub fn send_to_bottom(h: HWND) {
    z_order(h, HWND_BOTTOM);
}

pub fn place_above(h: HWND, desk: HWND) {
    unsafe {
        let prev = GetWindow(desk, GW_HWNDPREV).unwrap_or_default();
        if prev == h {
            return;
        }
        let after = if prev.0.is_null() { HWND_TOP } else { prev };
        z_order(h, after);
    }
}

pub fn work_area() -> RECT {
    let mut wa = RECT::default();
    unsafe { let _ = SystemParametersInfoW(SPI_GETWORKAREA, 0, Some(&mut wa as *mut _ as _), SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0)); }
    wa
}

pub fn setup_widget(h: HWND) {
    unsafe {
        let pref = DWMWCP_ROUND;
        let _ = DwmSetWindowAttribute(h, DWMWA_WINDOW_CORNER_PREFERENCE, &pref as *const _ as _, std::mem::size_of_val(&pref) as u32);
        let p = progman();
        if !p.0.is_null() {
            SetWindowLongPtrW(h, GWLP_HWNDPARENT, p.0 as isize);
        }
        let style = GetWindowLongPtrW(h, GWL_STYLE);
        let strip = (WS_CAPTION.0 | WS_THICKFRAME.0 | WS_SYSMENU.0 | WS_MINIMIZEBOX.0 | WS_MAXIMIZEBOX.0) as isize;
        SetWindowLongPtrW(h, GWL_STYLE, (style & !strip) | WS_POPUP.0 as isize);
        let _ = SetWindowPos(h, None, 0, 0, 0, 0, SET_WINDOW_POS_FLAGS(NO_MOVE.0 | SWP_NOZORDER.0 | SWP_FRAMECHANGED.0));
        let _ = windows::Win32::UI::Shell::SetWindowSubclass(h, Some(no_frame_proc), 1, 0);
    }
    send_to_bottom(h);
}

thread_local! {
    static DRAG: std::cell::Cell<Option<(isize, i32, i32)>> = const { std::cell::Cell::new(None) };
    static ON_DROP: std::cell::RefCell<Option<Box<dyn Fn(HWND)>>> = const { std::cell::RefCell::new(None) };
}

pub fn on_drop(f: impl Fn(HWND) + 'static) {
    ON_DROP.with(|d| *d.borrow_mut() = Some(Box::new(f)));
}

fn end_drag(h: HWND) {
    DRAG.set(None);
    unsafe { let _ = ReleaseCapture(); }
    ON_DROP.with(|d| {
        if let Some(f) = d.borrow().as_ref() {
            f(h);
        }
    });
}

pub fn start_drag(h: HWND) {
    unsafe {
        let mut pt = Default::default();
        let mut r = RECT::default();
        if GetCursorPos(&mut pt).is_err() || GetWindowRect(h, &mut r).is_err() {
            return;
        }
        DRAG.set(Some((h.0 as isize, pt.x - r.left, pt.y - r.top)));
        SetCapture(h);
    }
}

fn drag_step(h: HWND, msg: u32, lp: LPARAM) {
    let Some((dh, dx, dy)) = DRAG.get() else { return };
    if dh != h.0 as isize {
        return;
    }
    let held = unsafe { GetAsyncKeyState(VK_LBUTTON.0 as i32) } as u16 & 0x8000 != 0;
    match msg {
        WM_MOUSEMOVE if held => unsafe {
            let mut pt = Default::default();
            if GetCursorPos(&mut pt).is_ok() {
                let _ = SetWindowPos(h, None, pt.x - dx, pt.y - dy, 0, 0, SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE);
            }
        },
        WM_MOUSEMOVE | WM_LBUTTONUP => end_drag(h),
        WM_CAPTURECHANGED if lp.0 != h.0 as isize => DRAG.set(None),
        _ => {}
    }
}

pub fn trim_memory() {
    unsafe { let _ = SetProcessWorkingSetSize(GetCurrentProcess(), usize::MAX, usize::MAX); }
}

const RUN_KEY: PCWSTR = w!("Software\\Microsoft\\Windows\\CurrentVersion\\Run");
const RUN_NAME: PCWSTR = w!("CRM widgets");

pub fn startup_enabled() -> bool {
    use windows::Win32::System::Registry::*;
    unsafe { RegGetValueW(HKEY_CURRENT_USER, RUN_KEY, RUN_NAME, RRF_RT_REG_SZ, None, None, None).is_ok() }
}

pub fn set_startup(on: bool) {
    use windows::Win32::System::Registry::*;
    unsafe {
        if on {
            let exe = std::env::current_exe().unwrap_or_default();
            let v: Vec<u16> = format!("\"{}\"", exe.display()).encode_utf16().chain([0]).collect();
            let _ = RegSetKeyValueW(HKEY_CURRENT_USER, RUN_KEY, RUN_NAME, REG_SZ.0, Some(v.as_ptr() as _), (v.len() * 2) as u32);
        } else {
            let _ = RegDeleteKeyValueW(HKEY_CURRENT_USER, RUN_KEY, RUN_NAME);
        }
    }
}

pub fn bring_to_front(h: HWND) {
    z_order(h, HWND_TOP);
}

pub fn virtual_screen() -> (i32, i32, i32, i32) {
    unsafe {
        (
            GetSystemMetrics(SM_XVIRTUALSCREEN),
            GetSystemMetrics(SM_YVIRTUALSCREEN),
            GetSystemMetrics(SM_CXVIRTUALSCREEN),
            GetSystemMetrics(SM_CYVIRTUALSCREEN),
        )
    }
}

pub fn write_key(path: &Path, key: &str) -> bool {
    use windows::Win32::Security::Cryptography::CryptProtectData;
    let wide: Vec<u8> = key.trim().encode_utf16().flat_map(|c| c.to_le_bytes()).collect();
    let input = CRYPT_INTEGER_BLOB { cbData: wide.len() as u32, pbData: wide.as_ptr() as *mut u8 };
    let mut output = CRYPT_INTEGER_BLOB::default();
    unsafe {
        if CryptProtectData(&input, PCWSTR::null(), None, None, None, 0, &mut output).is_err() {
            return false;
        }
        let bytes = std::slice::from_raw_parts(output.pbData, output.cbData as usize);
        let hex: String = bytes.iter().map(|b| format!("{b:02x}")).collect();
        let _ = LocalFree(Some(HLOCAL(output.pbData as _)));
        if let Some(dir) = path.parent() {
            let _ = std::fs::create_dir_all(dir);
        }
        std::fs::write(path, hex).is_ok()
    }
}

pub fn set_opacity(h: HWND, pct: u8) {
    use windows::Win32::Foundation::COLORREF;
    unsafe {
        let ex = GetWindowLongPtrW(h, GWL_EXSTYLE);
        if pct >= 100 {
            SetWindowLongPtrW(h, GWL_EXSTYLE, ex & !(WS_EX_LAYERED.0 as isize));
        } else {
            SetWindowLongPtrW(h, GWL_EXSTYLE, ex | WS_EX_LAYERED.0 as isize);
            let _ = SetLayeredWindowAttributes(h, COLORREF(0), (pct as u32 * 255 / 100) as u8, LWA_ALPHA);
        }
    }
}

pub fn set_topmost(h: HWND, on: bool) {
    z_order(h, if on { HWND_TOPMOST } else { HWND_NOTOPMOST });
}

pub fn add_shadow(h: HWND) {
    use windows::Win32::Graphics::Dwm::{DwmExtendFrameIntoClientArea, DWMNCRP_ENABLED, DWMWA_NCRENDERING_POLICY};
    use windows::Win32::UI::Controls::MARGINS;
    unsafe {
        let policy = DWMNCRP_ENABLED;
        let _ = DwmSetWindowAttribute(h, DWMWA_NCRENDERING_POLICY, &policy as *const _ as _, std::mem::size_of_val(&policy) as u32);
        let m = MARGINS { cxLeftWidth: 1, cxRightWidth: 1, cyTopHeight: 1, cyBottomHeight: 1 };
        let _ = DwmExtendFrameIntoClientArea(h, &m);
    }
}

pub fn system_scale() -> f32 {
    use windows::Win32::UI::HiDpi::{GetDpiForSystem, SetProcessDpiAwarenessContext, DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2};
    unsafe {
        let _ = SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        GetDpiForSystem() as f32 / 96.0
    }
}

pub fn round_corners(h: HWND, w: i32, ht: i32, radius: i32) {
    use windows::Win32::Graphics::Gdi::{CreateRoundRectRgn, SetWindowRgn};
    unsafe {
        let rgn = CreateRoundRectRgn(0, 0, w + 1, ht + 1, radius * 2, radius * 2);
        let _ = SetWindowRgn(h, Some(rgn), true);
    }
}

pub fn style_info(h: HWND) -> String {
    unsafe { format!("style={:#x} ex={:#x}", GetWindowLongPtrW(h, GWL_STYLE), GetWindowLongPtrW(h, GWL_EXSTYLE)) }
}

unsafe extern "system" fn no_frame_proc(h: HWND, msg: u32, wp: WPARAM, lp: LPARAM, _id: usize, _data: usize) -> windows::Win32::Foundation::LRESULT {
    use windows::Win32::Foundation::LRESULT;
    let desktop = DESKTOP_MODE.load(Ordering::Relaxed);
    if matches!(msg, WM_MOUSEMOVE | WM_LBUTTONUP | WM_CAPTURECHANGED) {
        drag_step(h, msg, lp);
    }
    if MSG_LOG.get().is_some() {
        match msg {
            WM_WINDOWPOSCHANGING => {
                let pos = lp.0 as *const WINDOWPOS;
                if !pos.is_null() {
                    let p = unsafe { &*pos };
                    if p.flags.0 & SWP_NOZORDER.0 == 0 {
                        msg_log(format!("{:?} WINDOWPOSCHANGING after={:?} flags={:#x} allowed={}", h.0, p.hwndInsertAfter.0, p.flags.0, ALLOW_Z.load(Ordering::Relaxed)));
                    }
                }
            }
            WM_MOUSEACTIVATE => msg_log(format!("{:?} MOUSEACTIVATE", h.0)),
            WM_ACTIVATE => msg_log(format!("{:?} ACTIVATE wp={}", h.0, wp.0)),
            WM_NCACTIVATE => msg_log(format!("{:?} NCACTIVATE wp={}", h.0, wp.0)),
            WM_SETFOCUS => msg_log(format!("{:?} SETFOCUS", h.0)),
            WM_ACTIVATEAPP => msg_log(format!("{:?} ACTIVATEAPP wp={}", h.0, wp.0)),
            WM_LBUTTONDOWN => msg_log(format!("{:?} LBUTTONDOWN", h.0)),
            WM_POINTERDOWN => msg_log(format!("{:?} POINTERDOWN", h.0)),
            _ => {}
        }
    }
    match msg {
        WM_NCACTIVATE => LRESULT(1),
        WM_NCPAINT => LRESULT(0),
        WM_MOUSEACTIVATE if desktop => LRESULT(MA_NOACTIVATE as isize),
        WM_WINDOWPOSCHANGING if desktop && !ALLOW_Z.load(Ordering::Relaxed) => {
            let pos = lp.0 as *mut WINDOWPOS;
            if !pos.is_null() {
                unsafe { (*pos).flags |= SWP_NOZORDER };
            }
            unsafe { windows::Win32::UI::Shell::DefSubclassProc(h, msg, wp, lp) }
        }
        _ => unsafe { windows::Win32::UI::Shell::DefSubclassProc(h, msg, wp, lp) },
    }
}

pub fn single_instance(dir: &Path, wait_ms: u64) -> bool {
    use windows::Win32::Foundation::{GetLastError, ERROR_ALREADY_EXISTS};
    use windows::Win32::System::Threading::CreateMutexW;
    let name: Vec<u16> = format!("Local\\CrmWidgetsRs-{:x}", dir.display().to_string().bytes().fold(5381u64, |h, b| h.wrapping_mul(33) ^ b as u64))
        .encode_utf16()
        .chain([0])
        .collect();
    let start = std::time::Instant::now();
    loop {
        unsafe {
            if let Ok(h) = CreateMutexW(None, true, PCWSTR(name.as_ptr())) {
                if GetLastError() != ERROR_ALREADY_EXISTS {
                    std::mem::forget(h);
                    return true;
                }
                let _ = windows::Win32::Foundation::CloseHandle(h);
            }
        }
        if start.elapsed().as_millis() as u64 >= wait_ms {
            return false;
        }
        std::thread::sleep(std::time::Duration::from_millis(200));
    }
}

pub fn set_desktop_owner(h: HWND, on: bool) {
    unsafe {
        let owner = if on { progman().0 as isize } else { 0 };
        SetWindowLongPtrW(h, GWLP_HWNDPARENT, owner);
    }
}

pub fn is_topmost(h: HWND) -> bool {
    unsafe { GetWindowLongPtrW(h, GWL_EXSTYLE) & WS_EX_TOPMOST.0 as isize != 0 }
}
