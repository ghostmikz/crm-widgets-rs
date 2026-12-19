use tray_icon::menu::{CheckMenuItem, Menu, MenuItem, PredefinedMenuItem, Submenu};
use tray_icon::{Icon, TrayIcon, TrayIconBuilder};

use crate::prefs::Prefs;

pub const NAMES: [&str; 5] = ["Сарын зорилт", "Өнөөдөр", "Энэ долоо хоног", "Удахгүй", "Мэдэгдэл ба лог"];
pub const EVERY: [u64; 4] = [2, 5, 10, 15];

pub struct Tray {
    pub icon: TrayIcon,
    pub menu: Menu,
    pub widgets: Vec<CheckMenuItem>,
    pub every: Vec<CheckMenuItem>,
    pub lock: CheckMenuItem,
    pub done: CheckMenuItem,
    pub startup: CheckMenuItem,
    last_sig: String,
}

pub fn build(p: &Prefs, startup_on: bool) -> Option<Tray> {
    let menu = Menu::new();
    let widgets: Vec<CheckMenuItem> = (0..5).map(|i| CheckMenuItem::with_id(format!("w:{i}"), NAMES[i], true, !p.get(i).hidden, None)).collect();
    let wsub = Submenu::new("Виджетүүд", true);
    for w in &widgets {
        let _ = wsub.append(w);
    }
    let every: Vec<CheckMenuItem> = EVERY.iter().map(|m| CheckMenuItem::with_id(format!("every:{m}"), format!("{m} минут"), true, p.refresh_min == *m, None)).collect();
    let esub = Submenu::new("Шинэчлэх давтамж", true);
    for e in &every {
        let _ = esub.append(e);
    }
    let lock = CheckMenuItem::with_id("lock", "Байрлал түгжих", true, p.locked, None);
    let done = CheckMenuItem::with_id("done", "Дууссан зорилт харуулах", true, p.show_done, None);
    let startup = CheckMenuItem::with_id("startup", "Windows асахад нээх", true, startup_on, None);
    let _ = menu.append_items(&[
        &wsub,
        &MenuItem::with_id("small-all", "Бүгдийг жижигрүүлэх", true, None),
        &MenuItem::with_id("expand-all", "Бүгдийг томруулах", true, None),
        &MenuItem::with_id("arrange", "Виджетүүдийг цэгцлэх", true, None),
        &PredefinedMenuItem::separator(),
        &MenuItem::with_id("refresh", "Одоо шинэчлэх", true, None),
        &esub,
        &PredefinedMenuItem::separator(),
        &lock,
        &done,
        &startup,
        &PredefinedMenuItem::separator(),
        &MenuItem::with_id("open", "CRM нээх", true, None),
        &MenuItem::with_id("exit", "Гарах", true, None),
    ]);
    let icon = TrayIconBuilder::new()
        .with_menu(Box::new(menu.clone()))
        .with_menu_on_left_click(false)
        .with_tooltip("CRM")
        .with_icon(draw(0, 0, Status::Idle))
        .build()
        .ok()?;
    Some(Tray { icon, menu, widgets, every, lock, done, startup, last_sig: String::new() })
}

#[derive(Clone, Copy, PartialEq)]
pub enum Status {
    Ok,
    Offline,
    Idle,
}

impl Tray {
    pub fn update(&mut self, done: usize, total: usize, status: Status, tip: &str) {
        let sig = format!("{done}/{total}/{}/{tip}", status as u8);
        if sig == self.last_sig {
            return;
        }
        self.last_sig = sig;
        let _ = self.icon.set_icon(Some(draw(done, total, status)));
        let _ = self.icon.set_tooltip(Some(tip));
    }
}

fn draw(done: usize, total: usize, status: Status) -> Icon {
    const N: usize = 32;
    let mut px = vec![0u8; N * N * 4];
    let frac = if total > 0 { done as f64 / total as f64 } else { 0.0 };
    let dot = match status {
        Status::Ok => [61, 214, 140],
        Status::Offline => [255, 107, 107],
        Status::Idle => [180, 180, 180],
    };
    for y in 0..N {
        for x in 0..N {
            let (dx, dy) = (x as f64 + 0.5 - 16.0, y as f64 + 0.5 - 16.0);
            let r = (dx * dx + dy * dy).sqrt();
            let mut c = [0u8, 0, 0, 0];
            if r <= 15.0 {
                c = [0x1F, 0x5F, 0xD6, 255];
            }
            if (r - 9.0).abs() <= 2.0 {
                let ang = (dx.atan2(-dy) / (2.0 * std::f64::consts::PI) + 1.0) % 1.0;
                c = if ang < frac { [255, 255, 255, 255] } else { [0x8F, 0xAF, 0xEA, 255] };
            }
            if r <= 3.0 {
                c = [dot[0], dot[1], dot[2], 255];
            }
            let i = (y * N + x) * 4;
            px[i..i + 4].copy_from_slice(&c);
        }
    }
    Icon::from_rgba(px, N as u32, N as u32).expect("icon")
}
