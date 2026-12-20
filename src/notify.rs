//! Alerts as real Windows notifications (toasts): Windows' own look and animation, the
//! notification center, Do Not Disturb and the per-app switch in Settings all apply.
//!
//! An unpackaged app needs an AppUserModelID that Windows knows: `register` writes it with
//! a display name and icon under HKCU (no admin). Buttons and a click on the toast open the
//! CRM page through protocol activation, so no COM activator is needed.

use std::path::Path;

use windows::core::{HSTRING, PCWSTR};
use windows::Data::Xml::Dom::XmlDocument;
use windows::UI::Notifications::{ToastNotification, ToastNotificationManager};

pub const APP_ID: &str = "CrmWidgets.App";
const ICON: &[u8] = include_bytes!("../assets/icon-64.png");

/// Registers the app id (name and icon) for notifications. Safe to run on every start.
pub fn register(data_dir: &Path, display_name: &str) {
    use windows::Win32::System::Registry::{RegSetKeyValueW, HKEY_CURRENT_USER, REG_SZ};
    use windows::Win32::UI::Shell::SetCurrentProcessExplicitAppUserModelID;
    let icon = data_dir.join("icon.png");
    if std::fs::read(&icon).map(|b| b != ICON).unwrap_or(true) {
        let _ = std::fs::create_dir_all(data_dir);
        let _ = std::fs::write(&icon, ICON);
    }
    let key = HSTRING::from(format!("Software\\Classes\\AppUserModelId\\{APP_ID}"));
    let set = |name: &str, value: &str| {
        let name = HSTRING::from(name);
        let v: Vec<u16> = value.encode_utf16().chain([0]).collect();
        unsafe {
            let _ = RegSetKeyValueW(HKEY_CURRENT_USER, PCWSTR(key.as_ptr()), PCWSTR(name.as_ptr()), REG_SZ.0, Some(v.as_ptr() as _), (v.len() * 2) as u32);
        }
    };
    set("DisplayName", display_name);
    set("IconUri", &icon.display().to_string());
    unsafe {
        let _ = windows::Win32::System::WinRT::RoInitialize(windows::Win32::System::WinRT::RO_INIT_SINGLETHREADED);
        let _ = SetCurrentProcessExplicitAppUserModelID(&HSTRING::from(APP_ID));
    }
}

fn esc(s: &str) -> String {
    s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;")
}

/// Shows a notification. `open` is the page a click (and the button, if `button` is set)
/// opens; empty: the button only closes it. `reminder` keeps it on screen until dismissed.
pub fn show(title: &str, body: &str, button: &str, open: &str, reminder: bool) -> windows::core::Result<()> {
    let launch = if open.is_empty() { String::new() } else { format!(r#" activationType="protocol" launch="{}""#, esc(open)) };
    let scenario = if reminder { r#" scenario="reminder""# } else { "" };
    let action = match (button.is_empty(), open.is_empty()) {
        (true, _) => String::new(),
        (false, false) => format!(r#"<actions><action content="{}" activationType="protocol" arguments="{}"/></actions>"#, esc(button), esc(open)),
        (false, true) => format!(r#"<actions><action content="{}" activationType="system" arguments="dismiss"/></actions>"#, esc(button)),
    };
    // A toast has room for a title and two more texts: the first line, then the rest.
    let mut parts = body.lines().filter(|l| !l.trim().is_empty());
    let first = parts.next().map(|l| format!("<text>{}</text>", esc(l))).unwrap_or_default();
    let rest: Vec<&str> = parts.collect();
    let rest = if rest.is_empty() { String::new() } else { format!("<text>{}</text>", esc(&rest.join("\n"))) };
    let lines = first + &rest;
    let xml = format!(r#"<toast{launch}{scenario}><visual><binding template="ToastGeneric"><text>{}</text>{lines}</binding></visual>{action}</toast>"#, esc(title));
    let doc = XmlDocument::new()?;
    doc.LoadXml(&HSTRING::from(xml))?;
    let toast = ToastNotification::CreateToastNotification(&doc)?;
    ToastNotificationManager::CreateToastNotifierWithId(&HSTRING::from(APP_ID))?.Show(&toast)
}
