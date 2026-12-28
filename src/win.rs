use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};

static DESKTOP_MODE: AtomicBool = AtomicBool::new(true);
static ALLOW_Z: AtomicBool = AtomicBool::new(false);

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
use windows::Win32::Graphics::Dwm::{DwmSetWindowAttribute, DWMWA_WINDOW_CORNER_PREFERENCE, DWMWCP_DONOTROUND};
use windows::Win32::Security::Cryptography::{CryptUnprotectData, CRYPT_INTEGER_BLOB};
use windows::Win32::System::Threading::{GetCurrentProcess, SetProcessWorkingSetSize};
use windows::Win32::UI::Input::KeyboardAndMouse::{ReleaseCapture, SetCapture};
use windows::Win32::UI::WindowsAndMessaging::*;

/// Encrypts for this Windows user (DPAPI): only they can read it back, on this PC.
pub fn protect(data: &[u8]) -> Option<Vec<u8>> {
    use windows::Win32::Security::Cryptography::CryptProtectData;
    let input = CRYPT_INTEGER_BLOB { cbData: data.len() as u32, pbData: data.as_ptr() as *mut u8 };
    let mut output = CRYPT_INTEGER_BLOB::default();
    unsafe {
        CryptProtectData(&input, PCWSTR::null(), None, None, None, 0, &mut output).ok()?;
        Some(take_blob(output))
    }
}

pub fn unprotect(data: &[u8]) -> Option<Vec<u8>> {
    let input = CRYPT_INTEGER_BLOB { cbData: data.len() as u32, pbData: data.as_ptr() as *mut u8 };
    let mut output = CRYPT_INTEGER_BLOB::default();
    unsafe {
        CryptUnprotectData(&input, None, None, None, None, 0, &mut output).ok()?;
        Some(take_blob(output))
    }
}

/// Copies what Windows returned and frees it.
unsafe fn take_blob(b: CRYPT_INTEGER_BLOB) -> Vec<u8> {
    unsafe {
        let v = if b.pbData.is_null() { Vec::new() } else { std::slice::from_raw_parts(b.pbData, b.cbData as usize).to_vec() };
        let _ = LocalFree(Some(HLOCAL(b.pbData as _)));
        v
    }
}

pub fn read_key(path: &Path) -> Option<String> {
    let raw = std::fs::read_to_string(path).ok()?;
    let hex: Vec<u8> = raw.bytes().filter(|b| b.is_ascii_hexdigit()).collect();
    let bytes: Vec<u8> = hex.chunks_exact(2).filter_map(|c| u8::from_str_radix(std::str::from_utf8(c).ok()?, 16).ok()).collect();
    if bytes.is_empty() {
        return None;
    }
    let wide: Vec<u16> = unprotect(&bytes)?.chunks_exact(2).map(|c| u16::from_le_bytes([c[0], c[1]])).collect();
    Some(String::from_utf16_lossy(&wide).trim().to_string())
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

/// Lets the copy we start next take the foreground (its welcome window gets the keyboard).
pub fn allow_any_foreground() {
    unsafe { let _ = AllowSetForegroundWindow(ASFW_ANY); }
}

/// Small icon size for menus at the current DPI (16 at 100%, 20 at 125%).
pub fn small_icon_size() -> u32 {
    unsafe { GetSystemMetrics(SM_CXSMICON).max(16) as u32 }
}

pub fn to_front(h: HWND) {
    unsafe { let _ = SetForegroundWindow(h); }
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
        // The widgets draw their own rounded corners.
        let pref = DWMWCP_DONOTROUND;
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
    static DRAG: std::cell::Cell<Option<(isize, i32, i32, i32, i32)>> = const { std::cell::Cell::new(None) };
    static ON_DROP: std::cell::RefCell<Option<Box<dyn Fn(HWND)>>> = const { std::cell::RefCell::new(None) };
}

/// Called after a drag that actually moved the window.
pub fn on_drop(f: impl Fn(HWND) + 'static) {
    ON_DROP.with(|d| *d.borrow_mut() = Some(Box::new(f)));
}

fn end_drag(h: HWND, sx: i32, sy: i32) {
    DRAG.set(None);
    unsafe { let _ = ReleaseCapture(); }
    let mut r = RECT::default();
    let moved = unsafe { GetWindowRect(h, &mut r).is_ok() } && (r.left, r.top) != (sx, sy);
    if moved {
        ON_DROP.with(|d| {
            if let Some(f) = d.borrow().as_ref() {
                f(h);
            }
        });
    }
}

pub fn start_drag(h: HWND) {
    unsafe {
        let mut pt = Default::default();
        let mut r = RECT::default();
        if GetCursorPos(&mut pt).is_err() || GetWindowRect(h, &mut r).is_err() {
            return;
        }
        DRAG.set(Some((h.0 as isize, pt.x - r.left, pt.y - r.top, r.left, r.top)));
        SetCapture(h);
    }
}

fn drag_step(h: HWND, msg: u32, wp: WPARAM, lp: LPARAM) {
    let Some((dh, dx, dy, sx, sy)) = DRAG.get() else { return };
    if dh != h.0 as isize {
        return;
    }
    // MK_LBUTTON is the logical left button, so this also works with swapped mouse buttons.
    let held = wp.0 & 0x0001 != 0;
    match msg {
        WM_MOUSEMOVE if held => unsafe {
            let mut pt = Default::default();
            if GetCursorPos(&mut pt).is_ok() {
                let _ = SetWindowPos(h, None, pt.x - dx, pt.y - dy, 0, 0, SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE);
            }
        },
        WM_MOUSEMOVE | WM_LBUTTONUP => end_drag(h, sx, sy),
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
    let wide: Vec<u8> = key.trim().encode_utf16().flat_map(|c| c.to_le_bytes()).collect();
    let Some(bytes) = protect(&wide) else { return false };
    let hex: String = bytes.iter().map(|b| format!("{b:02x}")).collect();
    if let Some(dir) = path.parent() {
        let _ = std::fs::create_dir_all(dir);
    }
    std::fs::write(path, hex).is_ok()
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

pub fn system_scale() -> f32 {
    use windows::Win32::UI::HiDpi::{GetDpiForSystem, SetProcessDpiAwarenessContext, DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2};
    unsafe {
        let _ = SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        GetDpiForSystem() as f32 / 96.0
    }
}

/// The window still exists (Explorer restarting takes windows owned by the desktop with it).
pub fn is_window(h: HWND) -> bool {
    !h.0.is_null() && unsafe { IsWindow(Some(h)).as_bool() }
}

/// Windows' scaling for the monitor this window is on (1.0 = 100%).
pub fn window_scale(h: HWND) -> f32 {
    use windows::Win32::UI::HiDpi::GetDpiForWindow;
    match unsafe { GetDpiForWindow(h) } {
        0 => system_scale(),
        dpi => dpi as f32 / 96.0,
    }
}

/// The work area (screen minus taskbar) of the monitor this window is on.
pub fn work_area_of(h: HWND) -> RECT {
    use windows::Win32::Graphics::Gdi::{GetMonitorInfoW, MonitorFromWindow, MONITORINFO, MONITOR_DEFAULTTONEAREST};
    unsafe {
        let mon = MonitorFromWindow(h, MONITOR_DEFAULTTONEAREST);
        let mut info = MONITORINFO { cbSize: std::mem::size_of::<MONITORINFO>() as u32, ..Default::default() };
        if GetMonitorInfoW(mon, &mut info).as_bool() { info.rcWork } else { work_area() }
    }
}

/// Some part of this rectangle is on a monitor that is connected now.
pub fn on_a_monitor(x: i32, y: i32, w: i32, h: i32) -> bool {
    use windows::Win32::Graphics::Gdi::{MonitorFromRect, MONITOR_DEFAULTTONULL};
    let r = RECT { left: x, top: y, right: x + w.max(1), bottom: y + h.max(1) };
    unsafe { !MonitorFromRect(&r, MONITOR_DEFAULTTONULL).is_invalid() }
}

/// Opens a link (or file) the way Windows does by default, without searching the app's folder
/// for a program to run.
pub fn open(target: &str) {
    use windows::Win32::UI::Shell::ShellExecuteW;
    use windows::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;
    let target = windows::core::HSTRING::from(target);
    unsafe {
        ShellExecuteW(None, w!("open"), &target, PCWSTR::null(), PCWSTR::null(), SW_SHOWNORMAL);
    }
}

/// Opens a text file in Notepad from the Windows folder (never a notepad.exe next to the app).
pub fn open_in_notepad(path: &Path) {
    let windir = std::env::var_os("SystemRoot").map(std::path::PathBuf::from).unwrap_or_else(|| "C:\\Windows".into());
    let _ = std::process::Command::new(windir.join("System32").join("notepad.exe")).arg(path).spawn();
}

unsafe extern "system" fn no_frame_proc(h: HWND, msg: u32, wp: WPARAM, lp: LPARAM, _id: usize, _data: usize) -> windows::Win32::Foundation::LRESULT {
    use windows::Win32::Foundation::LRESULT;
    let desktop = DESKTOP_MODE.load(Ordering::Relaxed);
    if matches!(msg, WM_MOUSEMOVE | WM_LBUTTONUP | WM_CAPTURECHANGED) {
        drag_step(h, msg, wp, lp);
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

/// With `wait_ms`, waits for a closing copy (a restart for a new size) to let go.
fn instance_name(dir: &Path, suffix: &str) -> Vec<u16> {
    format!("Local\\CrmWidgetsRs-{:x}{suffix}", dir.display().to_string().bytes().fold(5381u64, |h, b| h.wrapping_mul(33) ^ b as u64))
        .encode_utf16()
        .chain([0])
        .collect()
}

fn quit_event(dir: &Path) -> Option<windows::Win32::Foundation::HANDLE> {
    use windows::Win32::System::Threading::CreateEventW;
    let name = instance_name(dir, "-quit");
    unsafe { CreateEventW(None, true, false, PCWSTR(name.as_ptr())).ok() }
}

/// Asks the copy that is running (same data folder) to save and quit, e.g. for an update.
pub fn ask_running_copy_to_quit(dir: &Path) {
    use windows::Win32::System::Threading::SetEvent;
    if let Some(e) = quit_event(dir) {
        // The handle stays open until this (short-lived) process ends.
        unsafe { let _ = SetEvent(e); }
    }
}

/// For the running copy: true once another copy asked it to quit. The first call also
/// clears a request left over from before this copy started.
pub fn quit_requested(dir: &Path) -> bool {
    use windows::Win32::System::Threading::{ResetEvent, WaitForSingleObject};
    use windows::Win32::Foundation::WAIT_OBJECT_0;
    thread_local! {
        static EVENT: std::cell::Cell<Option<isize>> = const { std::cell::Cell::new(None) };
    }
    let e = match EVENT.get() {
        Some(e) => windows::Win32::Foundation::HANDLE(e as _),
        None => {
            let Some(e) = quit_event(dir) else { return false };
            unsafe { let _ = ResetEvent(e); }
            EVENT.set(Some(e.0 as isize));
            return false;
        }
    };
    unsafe { WaitForSingleObject(e, 0) == WAIT_OBJECT_0 }
}

pub fn single_instance(dir: &Path, wait_ms: u64) -> bool {
    use windows::Win32::Foundation::{GetLastError, ERROR_ALREADY_EXISTS};
    use windows::Win32::System::Threading::CreateMutexW;
    let name = instance_name(dir, "");
    let start = std::time::Instant::now();
    loop {
        unsafe {
            match CreateMutexW(None, true, PCWSTR(name.as_ptr())) {
                // The handle stays open for the life of the process.
                Ok(_) if GetLastError() != ERROR_ALREADY_EXISTS => return true,
                Ok(h) => { let _ = windows::Win32::Foundation::CloseHandle(h); }
                Err(_) => return true,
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

/// Owned by the current desktop window (after Explorer restarts there is a new one).
pub fn owned_by_desktop(h: HWND) -> bool {
    let p = progman();
    !p.0.is_null() && unsafe { GetWindow(h, GW_OWNER) }.map(|o| o == p).unwrap_or(false)
}

pub fn is_layered(h: HWND) -> bool {
    unsafe { GetWindowLongPtrW(h, GWL_EXSTYLE) & WS_EX_LAYERED.0 as isize != 0 }
}

pub fn is_topmost(h: HWND) -> bool {
    unsafe { GetWindowLongPtrW(h, GWL_EXSTYLE) & WS_EX_TOPMOST.0 as isize != 0 }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_token_survives_being_saved() {
        let path = std::env::temp_dir().join(format!("crmw-key-test-{}.dat", std::process::id()));
        assert!(write_key(&path, " rlc_Тест123 \n"));
        assert_eq!(read_key(&path).as_deref(), Some("rlc_Тест123"));
        std::fs::remove_file(&path).unwrap();
    }
}
