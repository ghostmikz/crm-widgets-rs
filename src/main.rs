#![windows_subsystem = "windows"]

mod crm;
mod data;
mod meetings;
mod prefs;
mod tray;
mod views;
mod win;

use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;
use std::time::Duration;

use chrono::{Local, NaiveDateTime};
use slint::{ComponentHandle, PhysicalPosition, SharedString};
use windows::Win32::Foundation::HWND;

use prefs::Prefs;

slint::include_modules!();

struct State {
    data: data::Data,
    emp_id: Option<String>,
    last_ok: Option<NaiveDateTime>,
    error: Option<String>,
    failed: HashMap<&'static str, String>,
    loading: bool,
}

struct Widgets {
    month: MonthWidget,
    today: TodayWidget,
    week: WeekWidget,
    next: NextWidget,
    pulse: PulseWidget,
}

impl Widgets {
    fn window(&self, i: usize) -> &slint::Window {
        match i {
            0 => self.month.window(),
            1 => self.today.window(),
            2 => self.week.window(),
            3 => self.next.window(),
            _ => self.pulse.window(),
        }
    }

    fn set_compact(&self, i: usize, c: bool) {
        match i {
            0 => self.month.set_compact(c),
            1 => self.today.set_compact(c),
            2 => self.week.set_compact(c),
            3 => self.next.set_compact(c),
            _ => self.pulse.set_compact(c),
        }
    }

    fn bridges(&self) -> [Bridge<'_>; 5] {
        [self.month.global::<Bridge>(), self.today.global::<Bridge>(), self.week.global::<Bridge>(), self.next.global::<Bridge>(), self.pulse.global::<Bridge>()]
    }
}

const KEYS: [&[&str]; 5] = [&["items"], &["goals"], &["goals", "plan"], &["plan", "plannext"], &["inbox", "notes", "logweek", "logtoday"]];

enum Msg {
    Loading,
    Done(Result<data::Outcome, String>),
}

struct Ui {
    w: Widgets,
    hwnds: RefCell<Vec<HWND>>,
    tray: RefCell<Option<tray::Tray>>,
    prefs: RefCell<Prefs>,
    dir: PathBuf,
    refresh_tx: std::sync::mpsc::Sender<()>,
    every: Arc<AtomicU64>,
    placed: Cell<bool>,
    last_pos: RefCell<[PhysicalPosition; 5]>,
    last_h: RefCell<[u32; 5]>,
    dirty: Cell<bool>,
}

thread_local! {
    static STATE: RefCell<State> = RefCell::new(State {
        data: data::Data::default(),
        emp_id: None,
        last_ok: None,
        error: None,
        failed: HashMap::new(),
        loading: false,
    });
    static UI: RefCell<Option<Rc<Ui>>> = const { RefCell::new(None) };
}

fn ui() -> Option<Rc<Ui>> {
    UI.with(|u| u.borrow().clone())
}

fn error_text(e: &crm::CrmError) -> String {
    match e {
        crm::CrmError::Key => "CRM түлхүүрийг хүлээж авсангүй.".into(),
        crm::CrmError::Net(_) => "CRM-д холбогдож чадсангүй. Сүлжээ эсвэл VPN-ээ шалгана уу.".into(),
        crm::CrmError::Other(m) => m.clone(),
    }
}

fn render(u: &Ui) {
    let w = &u.w;
    let show_done = u.prefs.borrow().show_done;
    STATE.with(|s| {
        let s = s.borrow();
        let stale_for = |i: usize| -> SharedString {
            if s.error.is_some() {
                return match s.last_ok {
                    Some(t) => format!("Холболтгүй · {}-ны мэдээлэл", t.format("%H:%M")).into(),
                    None => SharedString::new(),
                };
            }
            if KEYS[i].iter().any(|k| s.failed.contains_key(k)) {
                return "Бүрэн шинэчлэгдээгүй".into();
            }
            SharedString::new()
        };
        let msg: SharedString = match (&s.error, s.last_ok) {
            (Some(e), None) => e.clone().into(),
            _ => "CRM-ээс уншиж байна…".into(),
        };
        let live = s.error.is_none();
        macro_rules! common {
            ($x:expr, $i:expr) => {{
                $x.set_live_ok(live);
                $x.set_loading(s.loading);
                $x.set_stale(stale_for($i));
                $x.set_message(msg.clone());
            }};
        }
        common!(w.month, 0);
        common!(w.today, 1);
        common!(w.week, 2);
        common!(w.next, 3);
        common!(w.pulse, 4);
        views::month(&w.month, &s.data, show_done);
        views::today(&w.today, &s.data);
        views::week(&w.week, &s.data, s.emp_id.as_deref());
        views::next(&w.next, &s.data, s.emp_id.as_deref());
        views::pulse(&w.pulse, &s.data);

        if let Some(t) = u.tray.borrow_mut().as_mut() {
            let items: Vec<&serde_json::Value> = s.data.get("items").and_then(|v| v["items"].as_array()).map(|a| a.iter().collect()).unwrap_or_default();
            let done = items.iter().filter(|i| i["progress"].as_f64().unwrap_or(0.0) >= 100.0 || i["devStatus"] == "Дууссан").count();
            let status = if s.error.is_some() { tray::Status::Offline } else if s.last_ok.is_some() { tray::Status::Ok } else { tray::Status::Idle };
            let mut tip = String::from("CRM");
            if !items.is_empty() {
                tip += &format!(" · {}/{} дууссан", done, items.len());
            }
            match (&s.error, s.last_ok) {
                (Some(_), _) => tip += " · холболтгүй",
                (None, Some(t)) => tip += &format!(" · {}", t.format("%H:%M")),
                _ => {}
            }
            t.update(done, items.len(), status, &tip);
        }
    });
}

fn render_all() {
    if let Some(u) = ui() {
        render(&u);
    }
}

fn on_msg(m: Msg) {
    STATE.with(|s| {
        let mut s = s.borrow_mut();
        match m {
            Msg::Loading => s.loading = true,
            Msg::Done(Ok(o)) => {
                s.loading = false;
                for (k, v) in o.data {
                    s.data.values.insert(k, v);
                }
                s.failed = o.failed;
                s.emp_id = o.emp_id;
                s.last_ok = Some(Local::now().naive_local());
                s.error = None;
            }
            Msg::Done(Err(e)) => {
                s.loading = false;
                s.error = Some(e);
            }
        }
    });
    render_all();
    slint::Timer::single_shot(Duration::from_millis(300), win::trim_memory);
}

fn save(u: &Ui) {
    let mut p = u.prefs.borrow_mut();
    for i in 0..5 {
        let pos = u.w.window(i).position();
        if !p.get(i).hidden {
            let wp = p.widget(i);
            wp.x = Some(pos.x);
            wp.y = Some(pos.y);
        }
    }
    p.save(&u.dir);
}

fn visible(u: &Ui, i: usize) -> bool {
    !u.prefs.borrow().get(i).hidden
}

fn arrange(u: &Ui, all: bool) {
    let wa = win::work_area();
    let gap = (8.0 * u.w.window(0).scale_factor()).round() as i32;
    let (mut x, mut y, mut col_w) = (wa.right - gap, wa.top + gap, 0);
    for i in 0..5 {
        if !visible(u, i) {
            continue;
        }
        let win = u.w.window(i);
        let saved = u.prefs.borrow().get(i);
        let size = win.size();
        let (cw, ch) = (size.width as i32, size.height as i32);
        if y + ch > wa.bottom - gap && y > wa.top + gap {
            x -= col_w + gap;
            y = wa.top + gap;
            col_w = 0;
        }
        let pos = PhysicalPosition::new(x - cw, y);
        y += ch + gap;
        col_w = col_w.max(cw);
        if !all && saved.x.is_some() && on_screen(saved.x.unwrap(), saved.y.unwrap_or(0)) {
            continue;
        }
        win.set_position(pos);
        u.last_pos.borrow_mut()[i] = pos;
        u.last_h.borrow_mut()[i] = size.height;
    }
    save(u);
}

fn on_screen(x: i32, y: i32) -> bool {
    let (l, t, w, h) = win::virtual_screen();
    x >= l - 20 && x < l + w - 60 && y >= t - 20 && y < t + h - 40
}

fn toggle_compact(u: &Ui, i: usize, value: Option<bool>) {
    let c = value.unwrap_or(!u.prefs.borrow().get(i).compact);
    u.prefs.borrow_mut().widget(i).compact = c;
    u.w.set_compact(i, c);
    u.dirty.set(true);
}

fn set_visible(u: &Ui, i: usize, on: bool) {
    u.prefs.borrow_mut().widget(i).hidden = !on;
    let win = u.w.window(i);
    if on {
        let _ = win.show();
        let p = u.prefs.borrow().get(i);
        let manual = u.prefs.borrow().manual;
        match (p.x, p.y) {
            (Some(x), Some(y)) if manual && on_screen(x, y) => win.set_position(PhysicalPosition::new(x, y)),
            _ => arrange(u, !manual),
        }
        if let Some(h) = u.hwnds.borrow().get(i) {
            win::send_to_bottom(*h);
        }
    } else {
        let _ = win.hide();
        if !u.prefs.borrow().manual {
            arrange(u, true);
        }
    }
    if let Some(t) = u.tray.borrow().as_ref() {
        t.widgets[i].set_checked(on);
    }
    u.dirty.set(true);
}

fn on_menu(u: &Rc<Ui>, id: &str) {
    match id {
        "small-all" | "expand-all" => {
            for i in 0..5 {
                if visible(u, i) {
                    toggle_compact(u, i, Some(id == "small-all"));
                }
            }
        }
        "arrange" => {
            u.prefs.borrow_mut().manual = false;
            arrange(u, true);
        }
        "refresh" => {
            let _ = u.refresh_tx.send(());
        }
        "lock" => {
            let v = !u.prefs.borrow().locked;
            u.prefs.borrow_mut().locked = v;
            u.dirty.set(true);
        }
        "done" => {
            let v = !u.prefs.borrow().show_done;
            u.prefs.borrow_mut().show_done = v;
            u.dirty.set(true);
            render(u);
        }
        "startup" => {
            let on = !win::startup_enabled();
            win::set_startup(on);
            if let Some(t) = u.tray.borrow().as_ref() {
                t.startup.set_checked(win::startup_enabled());
            }
        }
        "open" => open_crm("/daily"),
        "exit" => {
            save(u);
            let _ = slint::quit_event_loop();
        }
        _ => {
            if let Some(i) = id.strip_prefix("w:").and_then(|s| s.parse::<usize>().ok()) {
                let on = !visible(u, i);
                set_visible(u, i, on);
            } else if let Some(m) = id.strip_prefix("every:").and_then(|s| s.parse::<u64>().ok()) {
                u.prefs.borrow_mut().refresh_min = m;
                u.every.store(m, Ordering::Relaxed);
                if let Some(t) = u.tray.borrow().as_ref() {
                    for (k, e) in t.every.iter().enumerate() {
                        e.set_checked(tray::EVERY[k] == m);
                    }
                }
                u.dirty.set(true);
            }
        }
    }
    if let Some(t) = u.tray.borrow().as_ref() {
        let p = u.prefs.borrow();
        t.lock.set_checked(p.locked);
        t.done.set_checked(p.show_done);
    }
}

fn open_crm(path: &str) {
    if path == "toggle-done" {
        if let Some(u) = ui() {
            on_menu(&u, "done");
        }
        return;
    }
    let url = format!("{}{}", crm::CRM_BASE, path);
    let _ = std::process::Command::new("explorer").arg(url).spawn();
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let settings = crm::Settings::load();
    let prefs = Prefs::load(&settings.data_dir);
    let every = Arc::new(AtomicU64::new(prefs.refresh_min.max(1)));
    let (tx, rx) = std::sync::mpsc::channel::<()>();

    let u = Rc::new(Ui {
        w: Widgets { month: MonthWidget::new()?, today: TodayWidget::new()?, week: WeekWidget::new()?, next: NextWidget::new()?, pulse: PulseWidget::new()? },
        hwnds: RefCell::new(Vec::new()),
        tray: RefCell::new(None),
        prefs: RefCell::new(prefs),
        dir: settings.data_dir.clone(),
        refresh_tx: tx,
        every: every.clone(),
        placed: Cell::new(false),
        last_pos: RefCell::new([PhysicalPosition::default(); 5]),
        last_h: RefCell::new([0; 5]),
        dirty: Cell::new(false),
    });
    UI.with(|x| *x.borrow_mut() = Some(u.clone()));
    STATE.with(|s| s.borrow_mut().emp_id = settings.emp_id.clone());

    let key = win::read_key(&settings.data_dir.join("key.dat"));
    let ca = settings.ca_path.clone();
    let mut emp_id = settings.emp_id.clone();
    std::thread::spawn(move || {
        let send = |m: Msg| {
            let _ = slint::invoke_from_event_loop(move || on_msg(m));
        };
        let mut client = match key.as_deref().map(|k| crm::Client::new(&ca, k)) {
            Some(Ok(c)) => Some(c),
            Some(Err(e)) => {
                send(Msg::Done(Err(error_text(&e))));
                None
            }
            None => {
                send(Msg::Done(Err("CRM түлхүүр алга.".into())));
                None
            }
        };
        loop {
            if let Some(c) = client.as_mut() {
                send(Msg::Loading);
                let r = data::fetch_all(c, emp_id.clone()).map_err(|e| error_text(&e));
                if let Ok(o) = &r {
                    emp_id = o.emp_id.clone();
                }
                send(Msg::Done(r));
            }
            let _ = rx.recv_timeout(Duration::from_secs(every.load(Ordering::Relaxed) * 60));
            while rx.try_recv().is_ok() {}
        }
    });

    for (i, b) in u.w.bridges().iter().enumerate() {
        b.on_open(|p| open_crm(&p));
        let t = u.refresh_tx.clone();
        b.on_refresh(move || {
            let _ = t.send(());
        });
        b.on_compact(move |_| {
            if let Some(u) = ui() {
                toggle_compact(&u, i, None);
            }
        });
        b.on_drag(move |_| {
            if let Some(u) = ui() {
                if !u.prefs.borrow().locked {
                    u.prefs.borrow_mut().manual = true;
                    if let Some(h) = u.hwnds.borrow().get(i) {
                        win::start_drag(*h);
                    }
                }
            }
        });
        b.on_menu(move |_| {
            if let Some(u) = ui() {
                let h = u.hwnds.borrow().get(i).copied();
                if let (Some(h), Some(t)) = (h, u.tray.borrow().as_ref()) {
                    use tray_icon::menu::ContextMenu;
                    unsafe {
                        t.menu.show_context_menu_for_hwnd(h.0 as isize, None);
                    }
                }
            }
        });
    }

    let tick = slint::Timer::default();
    tick.start(slint::TimerMode::Repeated, Duration::from_secs(30), render_all);

    for i in 0..5 {
        let p = u.prefs.borrow().get(i);
        u.w.set_compact(i, p.compact);
    }
    render(&u);
    for i in 0..5 {
        let p = u.prefs.borrow().get(i);
        if p.hidden {
            continue;
        }
        let win = u.w.window(i);
        if let (Some(x), Some(y)) = (p.x, p.y) {
            if on_screen(x, y) {
                win.set_position(PhysicalPosition::new(x, y));
            }
        }
        win.show()?;
    }

    let setup = slint::Timer::default();
    let desk: Rc<RefCell<Option<slint::Timer>>> = Rc::new(RefCell::new(None));
    {
        let desk = desk.clone();
        setup.start(slint::TimerMode::SingleShot, Duration::from_millis(150), move || {
            if let Some(u) = ui() {
                *desk.borrow_mut() = Some(setup_desktop(&u));
            }
        });
    }

    slint::run_event_loop_until_quit()?;
    Ok(())
}

fn hwnd_of(window: &slint::Window) -> Option<HWND> {
    use raw_window_handle::{HasWindowHandle, RawWindowHandle};
    let handle = window.window_handle();
    match handle.window_handle().ok()?.as_raw() {
        RawWindowHandle::Win32(h) => Some(HWND(h.hwnd.get() as _)),
        _ => None,
    }
}

fn setup_desktop(u: &Rc<Ui>) -> slint::Timer {
    use slint::winit_030::winit::platform::windows::WindowExtWindows;
    use slint::winit_030::WinitWindowAccessor;

    let mut hwnds = Vec::new();
    for i in 0..5 {
        let win = u.w.window(i);
        win.with_winit_window(|ww| ww.set_skip_taskbar(true));
        let h = hwnd_of(win).unwrap_or_default();
        win::setup_widget(h);
        hwnds.push(h);
        u.last_pos.borrow_mut()[i] = win.position();
        u.last_h.borrow_mut()[i] = win.size().height;
    }
    *u.hwnds.borrow_mut() = hwnds;
    if !u.prefs.borrow().manual {
        arrange(u, true);
    }
    u.placed.set(true);
    *u.tray.borrow_mut() = tray::build(&u.prefs.borrow(), win::startup_enabled());
    render(u);

    let last = Cell::new(HWND::default());
    let on_desk = Cell::new(false);
    let ticks = Cell::new(0u32);
    let timer = slint::Timer::default();
    let u = u.clone();
    timer.start(slint::TimerMode::Repeated, Duration::from_millis(250), move || {
        while let Ok(ev) = tray_icon::menu::MenuEvent::receiver().try_recv() {
            on_menu(&u, ev.id.as_ref());
        }
        while let Ok(ev) = tray_icon::TrayIconEvent::receiver().try_recv() {
            match ev {
                tray_icon::TrayIconEvent::Click { button: tray_icon::MouseButton::Left, button_state: tray_icon::MouseButtonState::Up, .. } => {
                    for h in u.hwnds.borrow().iter() {
                        win::bring_to_front(*h);
                    }
                }
                tray_icon::TrayIconEvent::DoubleClick { .. } => {
                    let _ = u.refresh_tx.send(());
                }
                _ => {}
            }
        }

        track_moves(&u);
        ticks.set(ticks.get() + 1);
        if u.dirty.get() && ticks.get() % 4 == 0 {
            u.dirty.set(false);
            save(&u);
        }

        let hwnds = u.hwnds.borrow();
        let fg = win::foreground();
        if fg == last.get() {
            return;
        }
        last.set(fg);
        if hwnds.contains(&fg) {
            if !on_desk.get() {
                for h in hwnds.iter() {
                    win::send_to_bottom(*h);
                }
            }
            return;
        }
        if win::is_desktop(fg) {
            on_desk.set(true);
            for h in hwnds.iter() {
                win::place_above(*h, fg);
            }
        } else if on_desk.get() {
            on_desk.set(false);
            for h in hwnds.iter() {
                win::send_to_bottom(*h);
            }
        }
    });
    timer
}

fn track_moves(u: &Ui) {
    if !u.placed.get() {
        for i in 0..5 {
            u.last_pos.borrow_mut()[i] = u.w.window(i).position();
            u.last_h.borrow_mut()[i] = u.w.window(i).size().height;
        }
        return;
    }
    let gap = (8.0 * u.w.window(0).scale_factor()).round() as i32;
    let tol = (6.0 * u.w.window(0).scale_factor()).round() as i32;
    if !u.prefs.borrow().manual {
        let changed = (0..5).any(|i| visible(u, i) && u.w.window(i).size().height != u.last_h.borrow()[i]);
        if changed {
            arrange(u, true);
        }
        return;
    }
    for i in 0..5 {
        if !visible(u, i) {
            continue;
        }
        let win = u.w.window(i);
        let pos = win.position();
        let size = win.size();
        let old_pos = u.last_pos.borrow()[i];
        let old_h = u.last_h.borrow()[i];
        if pos != old_pos {
            u.last_pos.borrow_mut()[i] = pos;
            u.dirty.set(true);
        }
        if size.height != old_h && old_h != 0 {
            u.last_h.borrow_mut()[i] = size.height;
            let delta = size.height as i32 - old_h as i32;
            let mut edge = pos.y + old_h as i32;
            let (left, right) = (pos.x, pos.x + size.width as i32);
            let mut seen = [false; 5];
            seen[i] = true;
            loop {
                let mut next = None;
                for j in 0..5 {
                    if seen[j] || !visible(u, j) {
                        continue;
                    }
                    let q = u.w.window(j).position();
                    let qw = u.w.window(j).size().width as i32;
                    if q.x < right && q.x + qw > left && (q.y - (edge + gap)).abs() <= tol {
                        next = Some(j);
                        break;
                    }
                }
                let Some(j) = next else { break };
                seen[j] = true;
                let wj = u.w.window(j);
                let q = wj.position();
                edge = q.y + u.last_h.borrow()[j] as i32;
                let np = PhysicalPosition::new(q.x, q.y + delta);
                wj.set_position(np);
                u.last_pos.borrow_mut()[j] = np;
            }
            u.dirty.set(true);
        } else if old_h == 0 {
            u.last_h.borrow_mut()[i] = size.height;
        }
    }
}
