use tray_icon::menu::{CheckMenuItem, Menu, MenuItem, PredefinedMenuItem, Submenu};
use tray_icon::{Icon, TrayIcon, TrayIconBuilder};

use crate::prefs::Prefs;

pub const EVERY: [u64; 4] = [2, 5, 10, 15];
pub const OPACITY: [u8; 3] = [100, 90, 75];
pub const SIZES: [u8; 3] = [85, 100, 120];
pub const LAYERS: [&str; 3] = ["desktop", "normal", "top"];

pub fn names() -> [String; 5] {
    [
        crate::tr!("Сарын зорилт", "Month goals"),
        crate::tr!("Өнөөдөр", "Today"),
        crate::tr!("Энэ долоо хоног", "This week"),
        crate::tr!("Удахгүй", "Up next"),
        crate::tr!("Мэдэгдэл ба лог", "Inbox & log"),
    ]
}

pub struct Tray {
    pub icon: TrayIcon,
    pub menu: Menu,
    pub widgets: Vec<CheckMenuItem>,
    pub every: Vec<CheckMenuItem>,
    pub themes: Vec<CheckMenuItem>,
    pub langs: Vec<CheckMenuItem>,
    pub opacity: Vec<CheckMenuItem>,
    pub layers: Vec<CheckMenuItem>,
    pub sizes: Vec<CheckMenuItem>,
    pub lock: CheckMenuItem,
    pub done: CheckMenuItem,
    pub alerts: CheckMenuItem,
    pub startup: CheckMenuItem,
    last_sig: String,
}

fn sub(title: String, items: &[CheckMenuItem]) -> Submenu {
    let s = Submenu::new(title, true);
    for i in items {
        let _ = s.append(i);
    }
    s
}

pub fn build(p: &Prefs, startup_on: bool) -> Option<Tray> {
    let menu = Menu::new();
    let names = names();
    let widgets: Vec<CheckMenuItem> = (0..5).map(|i| CheckMenuItem::with_id(format!("w:{i}"), &names[i], true, !p.get(i).hidden, None)).collect();
    let every: Vec<CheckMenuItem> = EVERY.iter().map(|m| CheckMenuItem::with_id(format!("every:{m}"), crate::tr!("{} минут", "{} minutes", m), true, p.refresh_min == *m, None)).collect();
    let themes: Vec<CheckMenuItem> = crate::themes::NAMES.iter().map(|n| CheckMenuItem::with_id(format!("theme:{n}"), *n, true, p.theme == *n, None)).collect();
    let langs = vec![
        CheckMenuItem::with_id("lang:mn", "Монгол", true, p.lang != "en", None),
        CheckMenuItem::with_id("lang:en", "English", true, p.lang == "en", None),
    ];
    let opacity: Vec<CheckMenuItem> = OPACITY.iter().map(|o| CheckMenuItem::with_id(format!("opacity:{o}"), format!("{o}%"), true, p.opacity == *o, None)).collect();
    let layer_names = [crate::tr!("Ширээний дэлгэц дээр (цонхны ард)", "On the desktop (behind windows)"), crate::tr!("Энгийн цонх", "Normal window"), crate::tr!("Үргэлж дээр", "Always on top")];
    let layers: Vec<CheckMenuItem> = LAYERS.iter().enumerate().map(|(k, l)| CheckMenuItem::with_id(format!("layer:{l}"), &layer_names[k], true, p.layer == *l, None)).collect();
    let size_names = [crate::tr!("Жижиг", "Small"), crate::tr!("Дунд", "Normal"), crate::tr!("Том", "Large")];
    let sizes: Vec<CheckMenuItem> = SIZES.iter().enumerate().map(|(k, s)| CheckMenuItem::with_id(format!("size:{s}"), &size_names[k], true, p.size == *s, None)).collect();
    let lock = CheckMenuItem::with_id("lock", crate::tr!("Байрлал түгжих", "Lock position"), true, p.locked, None);
    let done = CheckMenuItem::with_id("done", crate::tr!("Дууссан зорилт харуулах", "Show done goals"), true, p.show_done, None);
    let alerts = CheckMenuItem::with_id("alerts", crate::tr!("Мэдэгдэл гаргах", "Pop-up alerts"), true, p.alerts, None);
    let startup = CheckMenuItem::with_id("startup", crate::tr!("Windows асахад нээх", "Start with Windows"), true, startup_on, None);
    let _ = menu.append_items(&[
        &sub(crate::tr!("Виджетүүд", "Widgets"), &widgets),
        &MenuItem::with_id("small-all", crate::tr!("Бүгдийг жижигрүүлэх", "Make all small"), true, None),
        &MenuItem::with_id("expand-all", crate::tr!("Бүгдийг томруулах", "Expand all"), true, None),
        &MenuItem::with_id("arrange", crate::tr!("Виджетүүдийг цэгцлэх", "Arrange widgets"), true, None),
        &PredefinedMenuItem::separator(),
        &sub(crate::tr!("Загвар", "Theme"), &themes),
        &sub(crate::tr!("Хэмжээ", "Size"), &sizes),
        &sub(crate::tr!("Тунгалаг", "Opacity"), &opacity),
        &sub(crate::tr!("Байршил", "Layer"), &layers),
        &sub("Хэл / Language".into(), &langs),
        &PredefinedMenuItem::separator(),
        &MenuItem::with_id("refresh", crate::tr!("Одоо шинэчлэх", "Refresh now"), true, None),
        &sub(crate::tr!("Шинэчлэх давтамж", "Refresh every"), &every),
        &PredefinedMenuItem::separator(),
        &lock,
        &alerts,
        &done,
        &startup,
        &PredefinedMenuItem::separator(),
        &MenuItem::with_id("open", crate::tr!("CRM нээх", "Open CRM"), true, None),
        &MenuItem::with_id("key", crate::tr!("CRM түлхүүр…", "CRM key…"), true, None),
        &MenuItem::with_id("rename", crate::tr!("Зорилтын нэр өөрчлөх…", "Rename goals…"), true, None),
        &MenuItem::with_id("exit", crate::tr!("Гарах", "Exit"), true, None),
        &PredefinedMenuItem::separator(),
        &MenuItem::new(crate::tr!("Хувилбар {}", "Version {}", env!("CARGO_PKG_VERSION")), false, None),
    ]);
    let mut builder = TrayIconBuilder::new().with_menu(Box::new(menu.clone())).with_menu_on_left_click(false).with_tooltip(concat!("CRM ", env!("CARGO_PKG_VERSION")));
    if let Some(i) = app_icon() {
        builder = builder.with_icon(i);
    }
    let icon = builder.build().ok()?;
    Some(Tray { icon, menu, widgets, every, themes, langs, opacity, layers, sizes, lock, done, alerts, startup, last_sig: String::new() })
}

pub fn check_group(items: &[CheckMenuItem], prefix: &str, value: &str) {
    for i in items {
        i.set_checked(i.id().as_ref() == format!("{prefix}{value}"));
    }
}

#[derive(Clone, Copy, PartialEq)]
pub enum Status {
    Ok,
    Offline,
    Idle,
}

impl Tray {
    pub fn update(&mut self, done: usize, total: usize, status: Status, tip: &str, accent: u32) {
        let sig = format!("{done}/{total}/{}/{tip}/{accent}", status as u8);
        if sig == self.last_sig {
            return;
        }
        self.last_sig = sig;
        let _ = self.icon.set_tooltip(Some(tip));
    }
}

/// The app's icon (assets/app.ico, built into the exe as resource 1).
fn app_icon() -> Option<Icon> {
    Icon::from_resource(1, Some((32, 32))).ok()
}
