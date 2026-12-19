use tray_icon::menu::{Icon as MenuIcon, IconMenuItem, Menu, PredefinedMenuItem};
use tray_icon::{Icon, TrayIcon, TrayIconBuilder};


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
    last_sig: String,
}

/// The short menu (right-click on a widget, "⋯", the tray icon). Everything else is in Settings.
pub fn build() -> Option<Tray> {
    let menu = Menu::new();
    // Icon resource ids from build.rs: Fluent UI System Icons (MIT), assets/menu.
    let item = |id: &str, text: String, icon: u16| {
        let size = crate::win::small_icon_size();
        IconMenuItem::with_id(id, text, true, MenuIcon::from_resource(icon, Some((size, size))).ok(), None)
    };
    let _ = menu.append_items(&[
        &item("refresh", crate::tr!("Одоо шинэчлэх", "Refresh now"), 2),
        &item("open", crate::tr!("CRM нээх", "Open CRM"), 3),
        &item("arrange", crate::tr!("Виджетүүдийг цэгцлэх", "Arrange widgets"), 4),
        &PredefinedMenuItem::separator(),
        &item("settings", crate::tr!("Тохиргоо…", "Settings…"), 5),
        &PredefinedMenuItem::separator(),
        &item("exit", crate::tr!("Гарах", "Exit"), 6),
    ]);
    let mut builder = TrayIconBuilder::new().with_menu(Box::new(menu.clone())).with_menu_on_left_click(false).with_tooltip(concat!("CRM ", env!("CARGO_PKG_VERSION")));
    if let Some(i) = app_icon() {
        builder = builder.with_icon(i);
    }
    let icon = builder.build().ok()?;
    Some(Tray { icon, menu, last_sig: String::new() })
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
