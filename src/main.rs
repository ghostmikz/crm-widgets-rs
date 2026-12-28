#![windows_subsystem = "windows"]

mod crm;
mod data;
mod i18n;
mod meetings;
mod notify;
mod prefs;
mod store;
mod themes;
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

use chrono::{Datelike, Local, NaiveDateTime};
use slint::{ComponentHandle, PhysicalPosition, SharedString};
use windows::Win32::Foundation::HWND;

use prefs::Prefs;

slint::include_modules!();

struct State {
    data: data::Data,
    unsaved: data::Unsaved,
    /// Showing what was saved on disk: nothing read from the CRM yet since the app started.
    from_disk: bool,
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

    fn pref_h(&self, i: usize) -> f32 {
        match i {
            0 => self.month.get_pref_h(),
            1 => self.today.get_pref_h(),
            2 => self.week.get_pref_h(),
            3 => self.next.get_pref_h(),
            _ => self.pulse.get_pref_h(),
        }
    }

    fn set_shown(&self, i: usize, v: bool) {
        match i {
            0 => self.month.set_shown(v),
            1 => self.today.set_shown(v),
            2 => self.week.set_shown(v),
            3 => self.next.set_shown(v),
            _ => self.pulse.set_shown(v),
        }
    }

    fn set_on_top(&self, v: bool) {
        self.month.set_on_top(v);
        self.today.set_on_top(v);
        self.week.set_on_top(v);
        self.next.set_on_top(v);
        self.pulse.set_on_top(v);
    }

    /// How far a widget is shrunk: 0 open, 1 a bar, in between while it animates.
    fn fold(&self, i: usize) -> f32 {
        match i {
            0 => self.month.get_fold(),
            1 => self.today.get_fold(),
            2 => self.week.get_fold(),
            3 => self.next.get_fold(),
            _ => self.pulse.get_fold(),
        }
    }

    fn set_fold(&self, i: usize, f: f32) {
        match i {
            0 => self.month.set_fold(f),
            1 => self.today.set_fold(f),
            2 => self.week.set_fold(f),
            3 => self.next.set_fold(f),
            _ => self.pulse.set_fold(f),
        }
    }

    fn set_compact(&self, i: usize, c: bool) {
        self.set_fold(i, if c { 1.0 } else { 0.0 });
    }

    fn bridges(&self) -> [Bridge<'_>; 5] {
        [self.month.global::<Bridge>(), self.today.global::<Bridge>(), self.week.global::<Bridge>(), self.next.global::<Bridge>(), self.pulse.global::<Bridge>()]
    }
}

const KEYS: [&[&str]; 5] = [&["items"], &["goals"], &["goals", "plan"], &["plan", "plannext"], &["inbox", "notes", "logweek", "logtoday"]];

pub enum Cmd {
    Refresh,
    Key(String, PathBuf),
    /// date, daily goal line id, status (done / partial / notdone / notstarted)
    SetStatus(String, String, String),
}

enum Msg {
    Loading,
    /// The data, and which token read it (store::key_id).
    Done(Result<(data::Outcome, String), String>),
    /// A status change ended: line id, status name, the error if the CRM did not take it.
    Written(String, String, Option<String>),
    /// Another token was entered: maybe another person's.
    NewToken,
}

const STATUSES: [(&str, &str); 4] = [("done", "D"), ("partial", "P"), ("notdone", "X"), ("notstarted", "N")];

fn status_name(code: &str) -> String {
    match code {
        "D" => tr!("Дууссан", "Done"),
        "P" => tr!("Хагас", "Partly done"),
        "X" => tr!("Хийгдээгүй", "Not done"),
        _ => tr!("Эхлээгүй", "Not started"),
    }
}

/// The CRM's one-letter code for a status name.
fn status_code(name: &str) -> Option<&'static str> {
    STATUSES.iter().find(|(n, _)| *n == name).map(|(_, c)| *c)
}

/// Today's goal line by id: (date, current status code).
fn today_line(line: &str) -> Option<(String, String)> {
    let iso = Local::now().format("%Y-%m-%d").to_string();
    STATE.with(|s| {
        let s = s.borrow();
        let day = s.data.get("goals")?["days"].as_array()?.iter().find(|d| d["date"].as_str() == Some(&iso))?.clone();
        let l = day["lines"].as_array()?.iter().find(|l| views::id_text(&l["id"]) == line)?.clone();
        Some((iso, l["status"].as_str().unwrap_or("").to_string()))
    })
}

fn status_menu(u: &Ui, i: usize, line: &str) {
    use tray_icon::menu::{CheckMenuItem, ContextMenu, Menu, MenuItem, PredefinedMenuItem};
    let Some((_, current)) = today_line(line) else { return };
    let Some(h) = u.hwnds.borrow().get(i).copied() else { return };
    let menu = Menu::new();
    for (name, code) in STATUSES {
        let _ = menu.append(&CheckMenuItem::with_id(format!("st:{line}:{name}"), status_name(code), true, current == code, None));
    }
    let _ = menu.append(&PredefinedMenuItem::separator());
    let _ = menu.append(&MenuItem::with_id("open", tr!("CRM-д нээх", "Open in CRM"), true, None));
    unsafe {
        menu.show_context_menu_for_hwnd(h.0 as isize, None);
    }
}

fn set_status(u: &Ui, line: &str, name: &str) {
    let Some(code) = status_code(name) else { return };
    let Some((date, current)) = today_line(line) else { return };
    if current == code {
        return;
    }
    // Show it right away; the refresh after the write brings the CRM's own numbers.
    STATE.with(|s| {
        let State { data, unsaved, .. } = &mut *s.borrow_mut();
        unsaved.start(data, &date, line, code);
    });
    render_all();
    let _ = u.refresh_tx.send(Cmd::SetStatus(date, line.to_string(), name.to_string()));
}

struct Ui {
    w: Widgets,
    hwnds: RefCell<Vec<HWND>>,
    tray: RefCell<Option<tray::Tray>>,
    prefs: RefCell<Prefs>,
    dir: PathBuf,
    refresh_tx: std::sync::mpsc::Sender<Cmd>,
    toast: Toast,
    dialog: KeyDialog,
    welcome: Welcome,
    settings: SettingsWindow,
    prev: RefCell<Option<Snapshot>>,
    meeting_alerts: RefCell<HashMap<String, NaiveDateTime>>,
    toast_gen: Cell<u32>,
    toast_link: RefCell<String>,
    every: Arc<AtomicU64>,
    placed: Cell<bool>,
    last_pos: RefCell<[PhysicalPosition; 5]>,
    last_h: RefCell<[u32; 5]>,
    dirty: Cell<bool>,
    anims: RefCell<Vec<Option<slint::Timer>>>,
    work_area: Cell<(i32, i32, i32, i32)>,
    last_tick: Cell<Option<std::time::SystemTime>>,
    day: Cell<u32>,
}

thread_local! {
    static STATE: RefCell<State> = RefCell::new(State {
        data: data::Data::default(),
        unsaved: data::Unsaved::default(),
        from_disk: false,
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
        crm::CrmError::Key => tr!("CRM түлхүүрийг хүлээж авсангүй. Цэс > CRM түлхүүр.", "The CRM rejected the key. Menu > CRM key."),
        crm::CrmError::Cert => tr!("CRM-ийн сертификатыг шалгаж чадсангүй. Цэс > CRM түлхүүр дээр .pem файлаа шалгана уу.", "Can't verify the CRM's certificate. Check the .pem file under Menu > CRM key."),
        crm::CrmError::Net(_) => tr!("CRM-д холбогдож чадсангүй. Сүлжээ эсвэл VPN-ээ шалгана уу.", "Can't reach the CRM. Check the network or VPN."),
        crm::CrmError::Other(m) => m.clone(),
    }
}

/// When data was read: the time, with the date if it was not today.
fn read_time(t: NaiveDateTime) -> String {
    let hm = t.format("%H:%M");
    if t.date() == Local::now().date_naive() { hm.to_string() } else { format!("{} {hm}", views::md(&t.format("%Y-%m-%d").to_string())) }
}

fn render(u: &Ui) {
    let w = &u.w;
    let show_done = u.prefs.borrow().show_done;
    STATE.with(|s| {
        let s = s.borrow();
        let stale_for = |i: usize| -> SharedString {
            if s.error.is_some() || s.from_disk {
                return match s.last_ok {
                    // A widget with nothing to show says why in its body instead.
                    Some(t) if KEYS[i].iter().any(|k| s.data.get(k).is_some()) => match s.error {
                        Some(_) => tr!("Холболтгүй, {}-ны мэдээлэл", "Offline, data from {}", read_time(t)),
                        None => tr!("{}-ны мэдээлэл", "Data from {}", read_time(t)),
                    }
                    .into(),
                    _ => SharedString::new(),
                };
            }
            if KEYS[i].iter().any(|k| s.failed.contains_key(k)) {
                return tr!("Бүрэн шинэчлэгдээгүй", "Not fully updated").into();
            }
            SharedString::new()
        };
        let msg: SharedString = match &s.error {
            Some(e) => e.clone().into(),
            None => tr!("CRM-ээс уншиж байна…", "Loading from the CRM…").into(),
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
        views::month(&w.month, &s.data, show_done, s.failed.contains_key("items"));
        views::today(&w.today, &s.data);
        views::week(&w.week, &s.data, s.emp_id.as_deref());
        views::next(&w.next, &s.data, s.emp_id.as_deref(), u.prefs.borrow().meeting_min);
        views::pulse(&w.pulse, &s.data, u.prefs.borrow().log_reminder);

        if let Some(t) = u.tray.borrow_mut().as_mut() {
            let items: Vec<&serde_json::Value> = s.data.get("items").and_then(|v| v["items"].as_array()).map(|a| a.iter().collect()).unwrap_or_default();
            let done = items.iter().filter(|i| i["progress"].as_f64().unwrap_or(0.0) >= 100.0 || i["devStatus"] == "Дууссан").count();
            let status = if s.error.is_some() { tray::Status::Offline } else if s.last_ok.is_some() { tray::Status::Ok } else { tray::Status::Idle };
            let mut tip = String::from("CRM");
            if !items.is_empty() {
                tip += &tr!(" · {}/{} дууссан", " · {}/{} done", done, items.len());
            }
            match (&s.error, s.last_ok) {
                (Some(_), _) => tip += &tr!(" · холболтгүй", " · offline"),
                (None, Some(t)) => tip += &format!(" · {}", read_time(t)),
                _ => {}
            }
            t.update(done, items.len(), status, &tip, themes::get(&u.prefs.borrow().theme).header & 0xFFFFFF);
        }
    });
}

fn render_all() {
    if let Some(u) = ui() {
        render(&u);
        sync_sizes(&u);
    }
}

fn on_msg(m: Msg) {
    STATE.with(|s| {
        let mut s = s.borrow_mut();
        match m {
            Msg::Loading => {
                if std::env::var_os("CRMW_DEBUG").is_some() {
                    log("refresh start");
                }
                s.loading = true
            }
            Msg::Done(Ok((o, key_id))) => {
                let now = Local::now().naive_local();
                s.loading = false;
                let new_goals = o.data.contains_key("goals");
                for (k, v) in o.data {
                    s.data.insert(k, v, now);
                }
                s.failed = o.failed;
                s.emp_id = o.emp_id;
                s.last_ok = Some(now);
                s.from_disk = false;
                s.error = None;
                let State { data, unsaved, .. } = &mut *s;
                if new_goals {
                    unsaved.refreshed(data);
                }
                // With a change still on its way, the refresh after it saves instead.
                if s.unsaved.is_empty() {
                    if let Some(u) = ui() {
                        if !store::save(&u.dir, &key_id, s.emp_id.as_deref(), &s.data, now) {
                            log("could not save the last data");
                        }
                    }
                }
            }
            Msg::Done(Err(e)) => {
                // Retries during an outage: one line, not one per try.
                if s.error.as_ref() != Some(&e) {
                    log(&format!("refresh: {e}"));
                }
                s.loading = false;
                s.error = Some(e);
            }
            Msg::NewToken => {
                // Nothing read with the last token may be shown, or saved, as this one's.
                s.data = data::Data::default();
                s.unsaved = data::Unsaved::default();
                s.failed.clear();
                s.emp_id = None;
                s.last_ok = None;
                s.from_disk = false;
                s.error = None;
            }
            Msg::Written(line, name, error) => {
                let State { data, unsaved, .. } = &mut *s;
                unsaved.finish(data, &line, if error.is_none() { status_code(&name) } else { None });
                drop(s);
                let (Some(e), Some(u)) = (error, ui()) else { return };
                log(&format!("status change: {e}"));
                let alerts = u.prefs.borrow().alerts;
                u.prefs.borrow_mut().alerts = true;
                toast(&u, tr!("Төлөв өөрчлөгдсөнгүй", "Status not changed"), e, Alert::Error);
                u.prefs.borrow_mut().alerts = alerts;
            }
        }
    });
    if let Some(u) = ui() {
        load_aliases(&u.dir);
        if STATE.with(|s| s.borrow().error.is_none() && !s.borrow().loading) {
            check_alerts(&u);
        }
    }
    render_all();
    slint::Timer::single_shot(Duration::from_millis(300), win::trim_memory);
}

#[derive(Clone, PartialEq)]
struct Snapshot {
    plan: String,
    unread: Option<i64>,
    inbox: Option<i64>,
    /// Goal id -> (status, name shown in the widgets).
    items: HashMap<String, (String, String)>,
}

fn snapshot(s: &State) -> Snapshot {
    // A count the CRM did not give this time is unknown, not zero, so it can't look "new" later.
    let num = |k: &str, f: &str| if s.failed.contains_key(k) { None } else { s.data.get(k).and_then(|v| v[f].as_f64()).map(|n| n as i64) };
    let emp = s.data.get("plan").and_then(|p| p["employees"].as_array()).and_then(|a| match &s.emp_id {
        Some(id) => a.iter().find(|e| views::id_text(&e["id"]) == *id),
        None => a.first(),
    });
    let mut items = HashMap::new();
    if let Some(arr) = s.data.get("items").and_then(|v| v["items"].as_array()) {
        for it in arr {
            let id = views::id_text(&it["id"]);
            let name = views::alias(&id, it["description"].as_str().unwrap_or(""));
            items.insert(id, (it["devStatus"].as_str().unwrap_or("").to_string(), name));
        }
    }
    Snapshot {
        plan: emp.and_then(|e| e["planStatus"].as_str()).unwrap_or("").to_string(),
        unread: num("notes", "unread"),
        inbox: num("inbox", "total"),
        items,
    }
}

pub fn log(msg: &str) {
    if let Some(u) = ui() {
        use std::io::Write;
        let path = u.dir.join("error.log");
        if std::fs::metadata(&path).map(|m| m.len() > 512 * 1024).unwrap_or(false) {
            let _ = std::fs::rename(&path, u.dir.join("error.old.log"));
        }
        if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(path) {
            let _ = writeln!(f, "{} {}", Local::now().format("%Y-%m-%d %H:%M:%S"), msg);
        }
    }
}

/// What an alert is about: sets its dot, its button and the page the button opens.
#[derive(Clone, Copy)]
enum Alert {
    Message,
    Plan,
    Goal,
    Meeting,
    Many,
    Error,
}

impl Alert {
    fn look(self) -> (u32, String, &'static str) {
        match self {
            Alert::Message => (views::ACCENT, tr!("Мэдэгдлийг нээх", "Open messages"), "/notifications"),
            Alert::Plan => (views::ACCENT, tr!("Төлөвлөгөө нээх", "Open the plan"), "/plan"),
            Alert::Goal => (views::GOOD, tr!("Өдрийн хуудас нээх", "Open the daily page"), "/daily"),
            Alert::Meeting => (views::WARN, tr!("Хаах", "Close"), ""),
            Alert::Many => (views::ACCENT, tr!("CRM нээх", "Open CRM"), "/daily"),
            Alert::Error => (views::BAD, String::new(), ""),
        }
    }
}

fn toast(u: &Ui, head: String, body: String, kind: Alert) {
    if !u.prefs.borrow().alerts {
        log("alert skipped: alerts off");
        return;
    }
    let (dot, action, link) = kind.look();
    let url = if link.is_empty() { String::new() } else { format!("{}{}", crm::CRM_BASE, link) };
    match notify::show(&head, &body, &action, &url, matches!(kind, Alert::Meeting)) {
        Ok(()) => return,
        Err(e) => log(&format!("Windows notification failed, using the app's own: {e}")),
    }
    *u.toast_link.borrow_mut() = link.to_string();
    u.toast.set_head(head.into());
    u.toast.set_body(body.into());
    u.toast.set_dot(views::rgb(dot));
    u.toast.set_action(action.into());
    u.toast.set_when(Local::now().format("%H:%M").to_string().into());
    u.toast.set_shown(false);
    if let Err(e) = u.toast.show() {
        log(&format!("alert show failed: {e}"));
    }
    let place = u.toast.as_weak();
    slint::Timer::single_shot(Duration::from_millis(120), move || {
        if let Some(t) = place.upgrade() {
            use slint::winit_030::winit::platform::windows::WindowExtWindows;
            use slint::winit_030::WinitWindowAccessor;
            t.window().with_winit_window(|w| w.set_skip_taskbar(true));
            let wa = win::work_area();
            let size = t.window().size();
            let gap = (12.0 * t.window().scale_factor()).round() as i32;
            t.window().set_position(PhysicalPosition::new(wa.right - size.width as i32 - gap, wa.bottom - size.height as i32 - gap));
            t.set_shown(true);
        }
    });
    let generation = u.toast_gen.get().wrapping_add(1);
    u.toast_gen.set(generation);
    slint::Timer::single_shot(Duration::from_secs(8), move || {
        if let Some(u) = ui() {
            if u.toast_gen.get() == generation {
                let _ = u.toast.hide();
            }
        }
    });
}

fn toast_many(u: &Ui, list: Vec<(String, String, Alert)>) {
    match list.len() {
        0 => {}
        1 => {
            let (h, b, k) = list.into_iter().next().unwrap();
            toast(u, h, b, k);
        }
        _ => {
            let body = list.iter().map(|(h, b, _)| format!("{h}: {b}")).collect::<Vec<_>>().join("\n");
            toast(u, tr!("CRM-д {} шинэ зүйл", "{} CRM updates", list.len()), body, Alert::Many);
        }
    }
}

fn check_alerts(u: &Ui) {
    let now = STATE.with(|s| snapshot(&s.borrow()));
    let prev = u.prev.borrow().clone();
    if let Some(p) = prev {
        let mut list = Vec::new();
        let pr = u.prefs.borrow().clone();
        if pr.alert_plan && !now.plan.is_empty() && now.plan != p.plan && !p.plan.is_empty() {
            let (label, hint, _) = views::plan_status(&now.plan);
            list.push((tr!("7 хоногийн төлөвлөгөө: {}", "Week plan: {}", label), hint, Alert::Plan));
        }
        if let (true, Some(n), Some(old)) = (pr.alert_messages, now.unread, p.unread) {
            if n > old {
                list.push((tr!("Шинэ мэдэгдэл", "New message"), tr!("Уншаагүй {} мэдэгдэл байна.", "You have {} unread message(s).", n), Alert::Message));
            }
        }
        if let (true, Some(n), Some(old)) = (pr.alert_messages, now.inbox, p.inbox) {
            if n > old {
                list.push((tr!("Шийдвэр хүлээж байна", "Waiting for your decision"), tr!("{} зүйл таны шийдвэр хүлээж байна.", "{} item(s) need your decision.", n), Alert::Message));
            }
        }
        for (id, (st, name)) in now.items.iter().filter(|_| pr.alert_goals) {
            if let Some((old, _)) = p.items.get(id) {
                if old != st {
                    list.push((name.clone(), tr!("Төлөв: {}", "Status is now: {}", views::status_text(st)), Alert::Goal));
                }
            }
        }
        toast_many(u, list);
    }
    *u.prev.borrow_mut() = Some(now);
}

fn check_meetings(u: &Ui) {
    let ms = STATE.with(|s| {
        let s = s.borrow();
        let plans: Vec<&serde_json::Value> = ["plan", "plannext"].iter().filter_map(|k| s.data.get(k)).collect();
        meetings::from_plans(&plans, s.emp_id.as_deref())
    });
    let now = Local::now().naive_local();
    u.meeting_alerts.borrow_mut().retain(|_, start| *start > now - chrono::Duration::hours(12));
    for m in ms {
        let mins = (m.start - now).num_minutes();
        let key = format!("{}{}", m.title, m.start);
        let (on, before) = { let p = u.prefs.borrow(); (p.alert_meetings, p.meeting_min) };
        if on && mins >= 0 && mins <= before && u.meeting_alerts.borrow_mut().insert(key, m.start).is_none() {
            toast(u, tr!("{} {}-н дараа", "{} in {}", m.title, meetings::format_span(m.start - now)), tr!("{}-д эхэлнэ", "Starts at {}", m.start.format("%H:%M")), Alert::Meeting);
        }
    }
}

fn color(c: u32) -> slint::Color {
    slint::Color::from_argb_u8((c >> 24) as u8, (c >> 16) as u8, (c >> 8) as u8, c as u8)
}

macro_rules! apply_theme {
    ($x:expr, $p:expr, $en:expr) => {{
        let g = $x.global::<Theme>();
        let p = &$p;
        g.set_bg(color(p.bg)); g.set_header(color(p.header)); g.set_header_text(color(p.header_text)); g.set_header_sub(color(p.header_sub));
        g.set_hover(color(p.hover)); g.set_text(color(p.text)); g.set_sub(color(p.sub)); g.set_line(color(p.line)); g.set_track(color(p.track));
        g.set_accent(color(p.accent)); g.set_accent_soft(color(p.accent_soft)); g.set_good(color(p.good)); g.set_warn(color(p.warn));
        g.set_bad(color(p.bad)); g.set_idle(color(p.idle)); g.set_chip(color(p.chip)); g.set_row_hover(color(p.row_hover));
        $x.global::<Lang>().set_en($en);
    }};
}

fn apply_look(u: &Ui) {
    let (theme, en) = { let p = u.prefs.borrow(); (p.theme.clone(), p.lang == "en") };
    i18n::set_en(en);
    let p = themes::get(&theme);
    views::set_palette(&p);
    apply_theme!(u.w.month, p, en);
    apply_theme!(u.w.today, p, en);
    apply_theme!(u.w.week, p, en);
    apply_theme!(u.w.next, p, en);
    apply_theme!(u.w.pulse, p, en);
    apply_theme!(u.toast, p, en);
    apply_theme!(u.dialog, p, en);
    apply_theme!(u.welcome, p, en);
    apply_theme!(u.settings, p, en);
}

fn apply_window_prefs(u: &Ui) {
    let (opacity, layer) = { let p = u.prefs.borrow(); (p.opacity, p.layer.clone()) };
    win::set_desktop_mode(layer == "desktop");
    u.w.set_on_top(layer == "top");
    for h in u.hwnds.borrow().iter().filter(|h| !h.0.is_null()) {
        win::set_desktop_owner(*h, layer == "desktop");
        win::set_opacity(*h, opacity);
        win::set_topmost(*h, layer == "top");
        if layer == "desktop" {
            win::send_to_bottom(*h);
        }
    }
}

fn load_aliases(dir: &PathBuf) {
    let map: HashMap<String, String> = std::fs::read_to_string(dir.join("names.json"))
        .ok()
        .and_then(|s| serde_json::from_str::<serde_json::Value>(s.trim_start_matches('\u{feff}')).ok())
        .and_then(|v| v.as_object().map(|o| o.iter().filter_map(|(k, v)| v.as_str().map(|s| (k.clone(), s.to_string()))).collect()))
        .unwrap_or_default();
    views::ALIASES.with(|a| *a.borrow_mut() = map);
}

fn open_names(u: &Ui) {
    let path = u.dir.join("names.json");
    let empty = std::fs::read_to_string(&path).map(|s| s.trim().trim_start_matches('\u{feff}') == "{}" || s.trim().is_empty()).unwrap_or(true);
    if empty {
        let mut m = serde_json::Map::new();
        STATE.with(|s| {
            if let Some(arr) = s.borrow().data.get("items").and_then(|v| v["items"].as_array()) {
                for it in arr {
                    m.insert(views::id_text(&it["id"]), serde_json::Value::String(String::new()));
                }
            }
        });
        let _ = std::fs::write(&path, serde_json::to_string_pretty(&serde_json::Value::Object(m)).unwrap_or_default());
    }
    win::open_in_notepad(&path);
}

fn show_key_dialog(u: &Ui) {
    u.dialog.set_key(SharedString::new());
    u.dialog.set_has_key(u.dir.join("key.dat").is_file());
    let _ = u.dialog.show();
    let weak = u.dialog.as_weak();
    slint::Timer::single_shot(Duration::from_millis(80), move || {
        if let Some(w) = weak.upgrade() {
            let wa = win::work_area();
            let size = w.window().size();
            w.window().set_position(PhysicalPosition::new(wa.left + (wa.right - wa.left - size.width as i32) / 2, wa.top + (wa.bottom - wa.top - size.height as i32) / 3));
            if let Some(h) = hwnd_of(w.window()) {
                win::to_front(h);
            }
        }
    });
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
    let corner = u.prefs.borrow().corner.clone();
    let (left, bottom) = (corner.ends_with("left"), corner.starts_with("bottom"));
    // Columns grow away from the chosen corner; each column fills top-down (or bottom-up).
    let (mut x, mut col_w) = (if left { wa.left + gap } else { wa.right - gap }, 0);
    let start_y = if bottom { wa.bottom - gap } else { wa.top + gap };
    let mut y = start_y;
    for i in 0..5 {
        if !visible(u, i) {
            continue;
        }
        let win = u.w.window(i);
        let saved = u.prefs.borrow().get(i);
        let size = win.size();
        let (cw, ch) = (size.width as i32, size.height as i32);
        let full = if bottom { y - ch < wa.top + gap } else { y + ch > wa.bottom - gap };
        if full && y != start_y {
            x = if left { x + col_w + gap } else { x - col_w - gap };
            y = start_y;
            col_w = 0;
        }
        let pos = PhysicalPosition::new(if left { x } else { x - cw }, if bottom { y - ch } else { y });
        y = if bottom { y - ch - gap } else { y + ch + gap };
        col_w = col_w.max(cw);
        if !all && saved.x.is_some() && on_screen(saved.x.unwrap(), saved.y.unwrap_or(0)) {
            continue;
        }
        if win.position() != pos {
            win.set_position(pos);
            win.request_redraw();
        }
        u.last_pos.borrow_mut()[i] = pos;
        u.last_h.borrow_mut()[i] = size.height;
    }
    u.dirty.set(true);
}

fn on_screen(x: i32, y: i32) -> bool {
    let (l, t, w, h) = win::virtual_screen();
    x >= l - 20 && x < l + w - 60 && y >= t - 20 && y < t + h - 40
}

fn target_h(u: &Ui, i: usize) -> u32 {
    (u.w.pref_h(i) * u.w.window(i).scale_factor()).round() as u32
}

fn apply_size(u: &Ui, i: usize, h: u32) {
    let win = u.w.window(i);
    let scale = win.scale_factor();
    let w = (320.0 * scale).round() as u32;
    win.set_size(slint::PhysicalSize::new(w, h));
    if std::env::var_os("CRMW_DEBUG").is_some() {
        log(&format!("size {i} -> {h} (pref {})", u.w.pref_h(i)));
    }
}

fn animating(u: &Ui, i: usize) -> bool {
    u.anims.borrow()[i].is_some()
}

fn sync_sizes(u: &Ui) {
    for i in 0..5 {
        resize_one(u, i);
    }
}

/// Matches a widget's window to its content. Once the widgets are placed, a change of height
/// (a goal opened, the done list shown, a refresh with more rows) is animated.
fn resize_one(u: &Ui, i: usize) {
    if animating(u, i) || !visible(u, i) {
        return;
    }
    let to = target_h(u, i);
    if to == 0 {
        return;
    }
    let size = u.w.window(i).size();
    let from = size.height;
    let w = (320.0 * u.w.window(i).scale_factor()).round() as u32;
    if from == to && size.width == w {
        return;
    }
    if u.placed.get() && from.abs_diff(to) > 2 && u.w.window(i).is_visible() {
        animate_height(i, from, to, None);
    } else {
        apply_size(u, i, to);
    }
}

/// Moves a widget's height, and with `fold` (from, to) its header along with it.
fn animate_height(i: usize, from: u32, to: u32, fold: Option<(f32, f32)>) {
    let Some(u) = ui() else { return };
    let start = std::time::Instant::now();
    let timer = slint::Timer::default();
    let weak = Rc::downgrade(&u);
    timer.start(slint::TimerMode::Repeated, Duration::from_millis(12), move || {
        let Some(u) = weak.upgrade() else { return };
        let t = (start.elapsed().as_secs_f32() / 0.28).min(1.0);
        // Eases in and out gently: a steeper curve skips too many pixels per frame midway.
        let e = t * t * (3.0 - 2.0 * t);
        let h = (from as f32 + (to as f32 - from as f32) * e).round() as u32;
        if let Some((a, b)) = fold {
            u.w.set_fold(i, if t >= 1.0 { b } else { a + (b - a) * e });
        }
        apply_size(&u, i, h.max(1));
        track_moves(&u);
        if t >= 1.0 {
            let t = u.anims.borrow_mut()[i].take();
            drop(t);
            apply_size(&u, i, target_h(&u, i));
            track_moves(&u);
        }
    });
    u.anims.borrow_mut()[i] = Some(timer);
}

fn toggle_compact(u: &Ui, i: usize, value: Option<bool>) {
    let c = value.unwrap_or(!u.prefs.borrow().get(i).compact);
    if c == u.prefs.borrow().get(i).compact && value.is_some() {
        return;
    }
    u.prefs.borrow_mut().widget(i).compact = c;
    u.dirty.set(true);
    // Starts from wherever it is now, so a click halfway through turns around smoothly.
    let (from, at) = (u.w.window(i).size().height, u.w.fold(i));
    u.w.set_compact(i, c);
    let (to, end) = (target_h(u, i), u.w.fold(i));
    u.w.set_fold(i, at);
    animate_height(i, from, to, Some((at, end)));
}

fn set_visible(u: &Ui, i: usize, on: bool) {
    u.prefs.borrow_mut().widget(i).hidden = !on;
    let win = u.w.window(i);
    if on {
        u.w.set_shown(i, false);
        let _ = win.show();
        let weak = Rc::downgrade(&ui().unwrap());
        slint::Timer::single_shot(Duration::from_millis(60), move || {
            if let Some(u) = weak.upgrade() {
                // Shown again: the window may be a new one, and its size may have changed while
                // it was hidden, so set it up again.
                let now = hwnd_of(u.w.window(i));
                if u.hwnds.borrow().get(i).map(|h| h.0.is_null() || Some(*h) != now).unwrap_or(true) {
                    setup_window(&u, i);
                }
                u.last_h.borrow_mut()[i] = 0;
                u.last_pos.borrow_mut()[i] = u.w.window(i).position();
                apply_window_prefs(&u);
                sync_sizes(&u);
                u.w.set_shown(i, true);
            }
        });
        let p = u.prefs.borrow().get(i);
        let manual = u.prefs.borrow().manual;
        match (p.x, p.y) {
            (Some(x), Some(y)) if manual && on_screen(x, y) => win.set_position(PhysicalPosition::new(x, y)),
            _ => arrange(u, !manual),
        }
    } else {
        u.w.set_shown(i, false);
        let weak = Rc::downgrade(&ui().unwrap());
        slint::Timer::single_shot(Duration::from_millis(330), move || {
            if let Some(u) = weak.upgrade() {
                if !visible(&u, i) {
                    let _ = u.w.window(i).hide();
                }
            }
        });
        if !u.prefs.borrow().manual {
            arrange(u, true);
        }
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
            let _ = u.refresh_tx.send(Cmd::Refresh);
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
            sync_sizes(u);
        }
        "startup" => {
            let on = !win::startup_enabled();
            win::set_startup(on);
        }
        "settings" => show_settings(u),
        "open" => open_crm("/daily"),
        "key" => show_key_dialog(u),
        "rename" => open_names(u),
        "alert:messages" | "alert:plan" | "alert:goals" | "alert:meetings" | "logrem" => {
            {
                let mut p = u.prefs.borrow_mut();
                let v = match id {
                    "alert:messages" => &mut p.alert_messages,
                    "alert:plan" => &mut p.alert_plan,
                    "alert:goals" => &mut p.alert_goals,
                    "alert:meetings" => &mut p.alert_meetings,
                    _ => &mut p.log_reminder,
                };
                *v = !*v;
            }
            u.dirty.set(true);
            render(u);
        }
        "alerts" => {
            let v = !u.prefs.borrow().alerts;
            u.prefs.borrow_mut().alerts = v;
            u.dirty.set(true);
        }
        "exit" => {
            save(u);
            *u.tray.borrow_mut() = None;
            let _ = slint::quit_event_loop();
        }
        _ => {
            if let Some((line, name)) = id.strip_prefix("st:").and_then(|s| s.rsplit_once(':')) {
                set_status(u, line, name);
            } else if let Some(i) = id.strip_prefix("w:").and_then(|s| s.parse::<usize>().ok()) {
                let on = !visible(u, i);
                set_visible(u, i, on);
            } else if let Some(name) = id.strip_prefix("theme:") {
                u.prefs.borrow_mut().theme = name.to_string();
                apply_look(u);
                render(u);
                u.dirty.set(true);
            } else if let Some(l) = id.strip_prefix("lang:") {
                u.prefs.borrow_mut().lang = l.to_string();
                apply_look(u);
                render(u);
                *u.tray.borrow_mut() = None;
                *u.tray.borrow_mut() = tray::build();
                render(u);
                u.dirty.set(true);
            } else if let Some(o) = id.strip_prefix("opacity:").and_then(|s| s.parse::<u8>().ok()) {
                u.prefs.borrow_mut().opacity = o;
                apply_window_prefs(u);
                u.dirty.set(true);
            } else if let Some(sz) = id.strip_prefix("size:").and_then(|s| s.parse::<u8>().ok()) {
                set_size(u, sz);
            } else if let Some(l) = id.strip_prefix("layer:") {
                u.prefs.borrow_mut().layer = l.to_string();
                apply_window_prefs(u);
                u.dirty.set(true);
            } else if let Some(m) = id.strip_prefix("remind:").and_then(|s| s.parse::<i64>().ok()) {
                u.prefs.borrow_mut().meeting_min = m;
                u.dirty.set(true);
            } else if let Some(c) = id.strip_prefix("corner:") {
                u.prefs.borrow_mut().corner = c.to_string();
                u.prefs.borrow_mut().manual = false;
                arrange(u, true);
            } else if let Some(m) = id.strip_prefix("every:").and_then(|s| s.parse::<u64>().ok()) {
                u.prefs.borrow_mut().refresh_min = m;
                u.every.store(m, Ordering::Relaxed);
                // The refresh thread is waiting with the old interval: wake it so the new one counts.
                let _ = u.refresh_tx.send(Cmd::Refresh);
                u.dirty.set(true);
            }
        }
    }
    sync_sizes(u);
    sync_settings(u);
}

/// What's new in this version, from CHANGELOG.md: the coworkers' note (Mongolian) or the repo note.
fn news() -> String {
    let text = include_str!("../CHANGELOG.md");
    let head = format!("## {}", env!("CARGO_PKG_VERSION"));
    let Some(start) = text.find(&head) else { return String::new() };
    let section = &text[start..];
    let section = section[head.len()..].find("\n## ").map(|e| &section[..head.len() + e]).unwrap_or(section);
    let marker = if i18n::en() { "**Repo:**" } else { "**Хамт олонд:**" };
    let Some(m) = section.find(marker) else { return String::new() };
    section[m + marker.len()..]
        .lines()
        .skip_while(|l| l.trim().is_empty())
        .take_while(|l| l.trim_start().starts_with("- "))
        .map(|l| format!("•  {}", l.trim_start().trim_start_matches("- ").replace('`', "")))
        .collect::<Vec<_>>()
        .join("\n")
}

// The settings window's dropdowns, in the order they list their choices.
const PICK_SIZE: [&str; 3] = ["85", "100", "120"];
const PICK_OPACITY: [&str; 3] = ["100", "90", "75"];
const PICK_LAYER: [&str; 3] = ["desktop", "normal", "top"];
const PICK_EVERY: [&str; 4] = ["2", "5", "10", "15"];
const PICK_LANG: [&str; 2] = ["mn", "en"];
const PICK_REMIND: [&str; 3] = ["5", "10", "15"];
const PICK_CORNER: [&str; 4] = ["top-right", "top-left", "bottom-right", "bottom-left"];

/// A dropdown choice in the settings window, as the same action id the menus use.
fn settings_pick(kind: &str, index: i32) -> Option<String> {
    let list: &[&str] = match kind {
        "size" => &PICK_SIZE,
        "opacity" => &PICK_OPACITY,
        "layer" => &PICK_LAYER,
        "every" => &PICK_EVERY,
        "lang" => &PICK_LANG,
        "remind" => &PICK_REMIND,
        "corner" => &PICK_CORNER,
        _ => return None,
    };
    list.get(usize::try_from(index).ok()?).map(|v| format!("{kind}:{v}"))
}

fn sync_settings(u: &Ui) {
    let s = &u.settings;
    let p = u.prefs.borrow();
    let swatch = |n: &&str| {
        let t = themes::get(n);
        Swatch {
            name: (*n).into(),
            header: color(t.header),
            header_text: color(t.header_text),
            header_sub: color(t.header_sub),
            good: color(t.good),
            warn: color(t.warn),
            bg: color(t.bg),
            text: color(t.text),
            sub: color(t.sub),
            accent: color(t.accent),
            track: color(t.track),
        }
    };
    s.set_accent(color(readable_on_white(themes::get(&p.theme).accent)));
    s.set_theme(p.theme.clone().into());
    s.set_themes_a(slint::ModelRc::new(slint::VecModel::from(themes::NAMES[..3].iter().map(swatch).collect::<Vec<_>>())));
    s.set_themes_b(slint::ModelRc::new(slint::VecModel::from(themes::NAMES[3..].iter().map(swatch).collect::<Vec<_>>())));
    let pos = |list: &[&str], v: &str| list.iter().position(|x| *x == v).unwrap_or(0) as i32;
    s.set_size_index(pos(&PICK_SIZE, &p.size.to_string()));
    s.set_opacity_index(pos(&PICK_OPACITY, &p.opacity.to_string()));
    s.set_layer_index(pos(&PICK_LAYER, &p.layer));
    s.set_every_index(pos(&PICK_EVERY, &p.refresh_min.to_string()));
    s.set_lang_index(pos(&PICK_LANG, &p.lang));
    s.set_remind_index(pos(&PICK_REMIND, &p.meeting_min.to_string()));
    s.set_corner_index(pos(&PICK_CORNER, &p.corner));
    s.set_alert_messages(p.alert_messages);
    s.set_alert_plan(p.alert_plan);
    s.set_alert_goals(p.alert_goals);
    s.set_alert_meetings(p.alert_meetings);
    s.set_log_reminder(p.log_reminder);
    let names = tray::names();
    s.set_widgets(slint::ModelRc::new(slint::VecModel::from((0..5).map(|i| WidgetOn { name: names[i].clone().into(), on: !p.get(i).hidden }).collect::<Vec<_>>())));
    s.set_locked(p.locked);
    s.set_show_done(p.show_done);
    s.set_alerts(p.alerts);
    s.set_startup(win::startup_enabled());
    s.set_version(env!("CARGO_PKG_VERSION").into());
    s.set_news(news().into());
}

/// The theme's accent, darkened until white text on it (and it on white) reads well (4.5:1).
fn readable_on_white(argb: u32) -> u32 {
    let lum = |c: [f64; 3]| {
        let f = |v: f64| { let v = v / 255.0; if v <= 0.03928 { v / 12.92 } else { ((v + 0.055) / 1.055).powf(2.4) } };
        0.2126 * f(c[0]) + 0.7152 * f(c[1]) + 0.0722 * f(c[2])
    };
    let mut c = [((argb >> 16) & 255) as f64, ((argb >> 8) & 255) as f64, (argb & 255) as f64];
    for _ in 0..20 {
        if 1.05 / (lum(c) + 0.05) >= 4.5 {
            break;
        }
        c = c.map(|v| v * 0.88);
    }
    0xFF00_0000 | ((c[0] as u32) << 16) | ((c[1] as u32) << 8) | c[2] as u32
}

fn show_settings(u: &Ui) {
    sync_settings(u);
    let _ = u.settings.show();
    let weak = u.settings.as_weak();
    slint::Timer::single_shot(Duration::from_millis(80), move || {
        if let Some(w) = weak.upgrade() {
            let wa = win::work_area();
            let size = w.window().size();
            let x = wa.left + (wa.right - wa.left - size.width as i32) / 2;
            let y = wa.top + ((wa.bottom - wa.top - size.height as i32) / 2).max(0);
            w.window().set_position(PhysicalPosition::new(x, y));
            if let Some(h) = hwnd_of(w.window()) {
                win::to_front(h);
            }
        }
    });
}

fn install_dir() -> Option<PathBuf> {
    std::env::var_os("LOCALAPPDATA").map(|d| PathBuf::from(d).join("Programs").join("CrmWidgets"))
}

/// "0.4.0" -> (0, 4, 0); anything unreadable counts as 0.
fn version_of(s: &str) -> (u32, u32, u32) {
    let mut p = s.trim().split('.').map(|x| x.trim().parse::<u32>().unwrap_or(0));
    (p.next().unwrap_or(0), p.next().unwrap_or(0), p.next().unwrap_or(0))
}

/// Run from anywhere (Downloads, a share), the app installs itself to the user's own Programs
/// folder (no admin) and starts from there. A newer copy replaces the installed one, asking a
/// running copy to quit first; an older copy never overwrites a newer one and just starts it.
/// Test runs (CRMW_DATA) and CRMW_NO_INSTALL skip this. Returns true when this copy should end.
fn install_and_hand_off(data_dir: &std::path::Path) -> bool {
    if std::env::var_os("CRMW_DATA").is_some() || std::env::var_os("CRMW_NO_INSTALL").is_some() {
        return false;
    }
    let (Ok(me), Some(dir)) = (std::env::current_exe(), install_dir()) else { return false };
    let target = dir.join("CrmWidgets.exe");
    let same = |a: &std::path::Path, b: &std::path::Path| match (std::fs::canonicalize(a), std::fs::canonicalize(b)) {
        (Ok(a), Ok(b)) => a.to_string_lossy().to_lowercase() == b.to_string_lossy().to_lowercase(),
        _ => false,
    };
    if same(&me, &target) {
        return false;
    }
    let version_file = dir.join("version.txt");
    let ours = version_of(env!("CARGO_PKG_VERSION"));
    let installed = std::fs::read_to_string(&version_file).map(|s| version_of(&s)).unwrap_or((0, 0, 0));
    let differs = std::fs::read(&target).ok() != std::fs::read(&me).ok();
    let replace = !target.is_file() || ours > installed || (ours == installed && differs);
    if replace {
        // A running copy holds the exe open: ask it to quit, and wait until it has.
        if !win::single_instance(data_dir, 0) {
            win::ask_running_copy_to_quit(data_dir);
            if !win::single_instance(data_dir, 8000) {
                return true;
            }
        }
        let _ = std::fs::create_dir_all(&dir);
        let mut copied = false;
        for _ in 0..10 {
            if std::fs::copy(&me, &target).is_ok() {
                copied = true;
                break;
            }
            std::thread::sleep(Duration::from_millis(300));
        }
        if !copied {
            return false;
        }
        let _ = std::fs::write(&version_file, env!("CARGO_PKG_VERSION"));
    }
    win::allow_any_foreground();
    std::process::Command::new(&target).arg("--restarted").spawn().is_ok()
}

fn show_welcome(u: &Ui) {
    u.welcome.set_step(0);
    u.welcome.set_error(SharedString::new());
    u.welcome.set_startup(true);
    let _ = u.welcome.show();
    let weak = u.welcome.as_weak();
    slint::Timer::single_shot(Duration::from_millis(80), move || {
        if let Some(w) = weak.upgrade() {
            let wa = win::work_area();
            let size = w.window().size();
            let x = wa.left + (wa.right - wa.left - size.width as i32) / 2;
            let y = wa.top + (wa.bottom - wa.top - size.height as i32) / 3;
            w.window().set_position(PhysicalPosition::new(x, y));
            if let Some(h) = hwnd_of(w.window()) {
                win::to_front(h);
            }
        }
    });
}

/// Checks the token with one small read before saving it.
fn welcome_go() {
    let Some(u) = ui() else { return };
    let token = u.welcome.get_token().trim().to_string();
    if token.is_empty() {
        return;
    }
    u.welcome.set_error(SharedString::new());
    u.welcome.set_step(1);
    let ca = PathBuf::from(u.dialog.get_ca_path().to_string().trim());
    std::thread::spawn(move || {
        let r = crm::Client::new(&ca, &token).and_then(|mut c| c.call("list_notifications", serde_json::json!({ "box": "inbox", "limit": 1 })).map(|_| ()));
        let _ = slint::invoke_from_event_loop(move || {
            let Some(u) = ui() else { return };
            match r {
                Ok(()) => {
                    if !win::write_key(&u.dir.join("key.dat"), &token) {
                        log("could not save the key");
                        u.welcome.set_error(tr!("Токеныг хадгалж чадсангүй. Дахин оролдоно уу.", "Couldn't save the token. Please try again.").into());
                        u.welcome.set_step(0);
                        return;
                    }
                    let _ = u.refresh_tx.send(Cmd::Key(token, ca));
                    win::set_startup(u.welcome.get_startup());
                    u.welcome.set_step(2);
                }
                Err(e) => {
                    let msg = match e {
                        crm::CrmError::Key => tr!("Токеныг CRM хүлээж авсангүй. Админаасаа шалгуулаарай.", "The CRM did not accept this token. Check it with your CRM admin."),
                        e => error_text(&e),
                    };
                    u.welcome.set_error(msg.into());
                    u.welcome.set_step(0);
                }
            }
        });
    });
}

/// The widgets' scale: Windows' scale times the Size setting. Set on the widget windows only
/// (not through SLINT_SCALE_FACTOR, which Slint reads once), so a new size applies live.
fn apply_scale(u: &Ui) {
    use slint::platform::WindowEvent;
    let size = u.prefs.borrow().size;
    for i in 0..5 {
        let win = u.w.window(i);
        // Each window follows its own monitor's Windows scaling, times the Size setting.
        let hwnd = u.hwnds.borrow().get(i).copied().filter(|h| !h.0.is_null());
        let scale_factor = hwnd.map(win::window_scale).unwrap_or_else(win::system_scale) * size as f32 / 100.0;
        if (win.scale_factor() - scale_factor).abs() > 0.001 {
            let old = win.scale_factor();
            let height = win.size().height;
            win.dispatch_event(WindowEvent::ScaleFactorChanged { scale_factor });
            // Resize the window in the same step: Slint draws at the new scale, and a window
            // still at the old size makes the software renderer stop the app.
            if !animating(u, i) {
                apply_size(u, i, ((height as f32 / old * scale_factor).round() as u32).max(1));
            } else {
                let t = u.anims.borrow_mut()[i].take();
                drop(t);
                // The animation's last step (shrinking for good) won't run: apply it here.
                let compact = u.prefs.borrow().get(i).compact;
                u.w.set_compact(i, compact);
                apply_size(u, i, target_h(u, i).max(1));
            }
        }
    }
}

fn set_size(u: &Ui, size: u8) {
    u.prefs.borrow_mut().size = size;
    u.prefs.borrow_mut().manual = false;
    apply_scale(u);
    sync_sizes(u);
    arrange(u, true);
}

fn open_crm(path: &str) {
    if path == "toggle-done" {
        if let Some(u) = ui() {
            on_menu(&u, "done");
        }
        return;
    }
    win::open(&format!("{}{}", crm::CRM_BASE, path));
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut settings = crm::Settings::load();
    // A crash (panic) ends the app at once: write why to error.log first.
    {
        let path = settings.data_dir.join("error.log");
        std::panic::set_hook(Box::new(move |info| {
            use std::io::Write;
            if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(&path) {
                let _ = writeln!(f, "{} CRASH {}", Local::now().format("%Y-%m-%d %H:%M:%S"), info);
            }
        }));
    }
    let prefs = Prefs::load(&settings.data_dir);
    let restarted = std::env::args().any(|a| a == "--restarted");
    if !restarted && install_and_hand_off(&settings.data_dir) {
        return Ok(());
    }
    if !win::single_instance(&settings.data_dir, if restarted { 8000 } else { 0 }) {
        return Ok(());
    }
    let _ = win::quit_requested(&settings.data_dir);
    notify::register(&settings.data_dir, "CRM виджет");
    if let Some(p) = prefs.ca_path.as_ref().map(PathBuf::from).filter(|p| p.is_file()) {
        settings.ca_path = p;
    }
    // The scale is set per widget window (apply_scale); an inherited value would pin it.
    unsafe { std::env::remove_var("SLINT_SCALE_FACTOR") };
    let _ = win::system_scale();
    let every = Arc::new(AtomicU64::new(prefs.refresh_min.max(1)));
    let (tx, rx) = std::sync::mpsc::channel::<Cmd>();

    let u = Rc::new(Ui {
        w: Widgets { month: MonthWidget::new()?, today: TodayWidget::new()?, week: WeekWidget::new()?, next: NextWidget::new()?, pulse: PulseWidget::new()? },
        hwnds: RefCell::new(Vec::new()),
        tray: RefCell::new(None),
        prefs: RefCell::new(prefs),
        dir: settings.data_dir.clone(),
        refresh_tx: tx,
        toast: Toast::new()?,
        dialog: KeyDialog::new()?,
        welcome: Welcome::new()?,
        settings: SettingsWindow::new()?,
        prev: RefCell::new(None),
        meeting_alerts: RefCell::new(HashMap::new()),
        toast_gen: Cell::new(0),
        toast_link: RefCell::new(String::new()),
        every: every.clone(),
        placed: Cell::new(false),
        last_pos: RefCell::new([PhysicalPosition::default(); 5]),
        last_h: RefCell::new([0; 5]),
        dirty: Cell::new(false),
        anims: RefCell::new((0..5).map(|_| None).collect()),
        work_area: Cell::new((0, 0, 0, 0)),
        last_tick: Cell::new(None),
        day: Cell::new(0),
    });
    UI.with(|x| *x.borrow_mut() = Some(u.clone()));
    win::on_drop(|h| {
        slint::Timer::single_shot(std::time::Duration::ZERO, move || {
            if let Some(u) = ui() {
                let i = u.hwnds.borrow().iter().position(|x| *x == h);
                if let Some(i) = i {
                    u.prefs.borrow_mut().manual = true;
                    snap(&u, i);
                }
            }
        });
    });
    STATE.with(|s| s.borrow_mut().emp_id = settings.emp_id.clone());

    let key = win::read_key(&settings.data_dir.join("key.dat"));
    let mut key_id = store::key_id(key.as_deref().unwrap_or(""));
    // Until the CRM answers, show what it said last time.
    if key.is_some() {
        if let Some(l) = store::load(&settings.data_dir, &key_id, Local::now().naive_local()) {
            STATE.with(|s| {
                let mut s = s.borrow_mut();
                s.data = l.data;
                s.last_ok = Some(l.at);
                s.from_disk = true;
                if s.emp_id.is_none() {
                    s.emp_id = l.emp_id;
                }
            });
        }
    }
    let mut ca = settings.ca_path.clone();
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
                send(Msg::Done(Err(tr!("CRM түлхүүр алга. Цэс > CRM түлхүүр.", "No CRM key yet. Menu > CRM key."))));
                None
            }
        };
        // Refreshes in a row that could not reach the CRM.
        let mut fails = 0u32;
        loop {
            if let Some(c) = client.as_mut() {
                send(Msg::Loading);
                let r = data::fetch_all(c, emp_id.clone());
                let unreachable = match &r {
                    Ok(o) => o.cut_off,
                    Err(e) => matches!(e, crm::CrmError::Net(_)),
                };
                fails = if unreachable { fails.saturating_add(1) } else { 0 };
                if let Ok(o) = &r {
                    emp_id = o.emp_id.clone();
                }
                send(Msg::Done(r.map(|o| (o, key_id.clone())).map_err(|e| error_text(&e))));
            }
            let mut cmds = Vec::new();
            if let Ok(c) = rx.recv_timeout(Duration::from_secs(data::next_try(every.load(Ordering::Relaxed) * 60, fails))) {
                cmds.push(c);
            }
            while let Ok(c) = rx.try_recv() {
                cmds.push(c);
            }
            for c in cmds {
                match c {
                    Cmd::Key(k, new_ca) => {
                        ca = new_ca;
                        let id = store::key_id(&k);
                        if id != key_id && key_id != store::key_id("") {
                            emp_id = None;
                            send(Msg::NewToken);
                        }
                        key_id = id;
                        client = match crm::Client::new(&ca, &k) {
                            Ok(c) => Some(c),
                            Err(e) => {
                                send(Msg::Done(Err(error_text(&e))));
                                None
                            }
                        };
                    }
                    Cmd::SetStatus(date, line, status) => {
                        let r = match client.as_mut() {
                            Some(c) => c.set_daily_status(&date, &line, &status).map_err(|e| error_text(&e)),
                            None => Err(tr!("CRM түлхүүр алга. Цэс > CRM түлхүүр.", "No CRM key yet. Menu > CRM key.")),
                        };
                        send(Msg::Written(line, status, r.err()));
                    }
                    Cmd::Refresh => {}
                }
            }
        }
    });

    // Alt+F4 on a widget would hide it while Settings still shows it on: widgets are only
    // hidden from Settings, and the app only quits from Exit.
    for i in 0..5 {
        u.w.window(i).on_close_requested(|| slint::CloseRequestResponse::KeepWindowShown);
    }
    for (i, b) in u.w.bridges().iter().enumerate() {
        b.set_me(i as i32);
        b.on_open(|p| open_crm(&p));
        let t = u.refresh_tx.clone();
        b.on_refresh(move || {
            let _ = t.send(Cmd::Refresh);
        });
        b.on_compact(move |_| {
            if let Some(u) = ui() {
                toggle_compact(&u, i, None);
            }
        });
        b.on_drag(move |_| {
            if let Some(u) = ui() {
                if !u.prefs.borrow().locked {
                    if let Some(h) = u.hwnds.borrow().get(i) {
                        win::start_drag(*h);
                    }
                }
            }
        });
        b.on_pick(move |line| {
            if let Some(u) = ui() {
                status_menu(&u, i, &line);
            }
        });
        b.on_row_open(|link, open| views::set_row_open(&link, open));
        b.on_resized(move |_| {
            slint::Timer::single_shot(Duration::ZERO, move || {
                if let Some(u) = ui() {
                    resize_one(&u, i);
                }
            });
        });
        b.on_menu(move |_| {
            if let Some(u) = ui() {
                widget_menu(&u, i);
            }
        });
    }

    apply_look(&u);
    load_aliases(&u.dir);
    u.dialog.set_ca_path(settings.ca_path.display().to_string().into());
    u.dialog.on_cancel(|| {
        if let Some(u) = ui() {
            let _ = u.dialog.hide();
        }
    });
    u.dialog.on_save(|| {
        if let Some(u) = ui() {
            let key = u.dialog.get_key().to_string();
            let ca = PathBuf::from(u.dialog.get_ca_path().to_string().trim());
            u.prefs.borrow_mut().ca_path = Some(ca.display().to_string());
            u.dirty.set(true);
            if !key.trim().is_empty() {
                if !win::write_key(&u.dir.join("key.dat"), &key) {
                    log("could not save the key");
                    toast(&u, tr!("Токен хадгалагдсангүй", "Token not saved"), tr!("Токеныг хадгалж чадсангүй. Дахин оролдоно уу.", "Couldn't save the token. Please try again."), Alert::Error);
                }
            }
            if let Some(k) = win::read_key(&u.dir.join("key.dat")) {
                let _ = u.refresh_tx.send(Cmd::Key(k, ca));
            }
            let _ = u.dialog.hide();
        }
    });
    u.toast.on_dismiss(|| {
        if let Some(u) = ui() {
            let _ = u.toast.hide();
        }
    });
    u.toast.on_clicked(|| {
        if let Some(u) = ui() {
            let _ = u.toast.hide();
            let link = u.toast_link.borrow().clone();
            if !link.is_empty() {
                open_crm(&link);
            }
        }
    });
    u.settings.on_act(|id| {
        if let Some(u) = ui() {
            on_menu(&u, &id);
        }
    });
    u.settings.on_pick(|kind, index| {
        if let (Some(u), Some(id)) = (ui(), settings_pick(&kind, index)) {
            on_menu(&u, &id);
        }
    });
    u.welcome.on_go(welcome_go);
    u.welcome.on_finish(|| {
        if let Some(u) = ui() {
            let _ = u.welcome.hide();
        }
    });
    if !settings.data_dir.join("key.dat").is_file() {
        show_welcome(&u);
    }
    if std::env::var_os("CRMW_TEST_TOAST").is_some() {
        let weak = Rc::downgrade(&u);
        slint::Timer::single_shot(Duration::from_secs(3), move || {
            if let Some(u) = weak.upgrade() {
                toast(&u, tr!("Шинэ мэдэгдэл", "New message"), tr!("Уншаагүй {} мэдэгдэл байна.", "You have {} unread message(s).", 2), Alert::Message);
            }
        });
    }

    if let Ok(spec) = std::env::var("CRMW_TEST_ACTIONS") {
        for part in spec.split(';').filter(|s| !s.is_empty()) {
            let Some((ms, action)) = part.split_once(':') else { continue };
            let Ok(ms) = ms.trim().parse::<u64>() else { continue };
            let action = action.trim().to_string();
            slint::Timer::single_shot(Duration::from_millis(ms), move || {
                let Some(u) = ui() else { return };
                // A token never goes into the log.
                log(&format!("test action: {}", if action.starts_with("key=") { "key=(hidden)" } else { &action }));
                if let Some(path) = action.strip_prefix("ca=") {
                    u.dialog.set_ca_path(path.into());
                    u.dialog.invoke_save();
                } else if let Some(key) = action.strip_prefix("key=").filter(|_| cfg!(debug_assertions)) {
                    u.dialog.set_key(key.into());
                    u.dialog.invoke_save();
                } else if action == "toast2" {
                    toast_many(&u, vec![("A".into(), "first".into(), Alert::Message), ("B".into(), "second".into(), Alert::Goal)]);
                } else if let Some(n) = action.strip_prefix("popup:").and_then(|n| n.parse::<usize>().ok()) {
                    widget_menu(&u, n);
                } else if let Some(n) = action.strip_prefix("tab:").and_then(|n| n.parse::<i32>().ok()) {
                    u.settings.set_tab(n);
                } else if action == "toast" {
                    toast(&u, tr!("Компаний хурал 10 минутын дараа", "Company meeting in 10 minutes"), tr!("10:00-д эхэлнэ", "Starts at 10:00"), Alert::Meeting);
                } else {
                    on_menu(&u, &action);
                }
            });
        }
    }

    let tick = slint::Timer::default();
    tick.start(slint::TimerMode::Repeated, Duration::from_secs(30), || {
        let Some(u) = ui() else { return };
        let today = Local::now().date_naive().num_days_from_ce() as u32;
        if u.day.get() != today {
            let first = u.day.get() == 0;
            u.day.set(today);
            STATE.with(|s| s.borrow_mut().data.drop_old(Local::now().naive_local()));
            render_all();
            if !first {
                // A new day (a new week on Monday): the data is yesterday's until refreshed.
                let _ = u.refresh_tx.send(Cmd::Refresh);
            }
        } else {
            STATE.with(|s| {
                let s = s.borrow();
                views::next(&u.w.next, &s.data, s.emp_id.as_deref(), u.prefs.borrow().meeting_min);
            });
        }
        check_meetings(&u);
    });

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

/// The short menu at the cursor, owned by widget `i` (right-click, "⋯").
fn widget_menu(u: &Ui, i: usize) {
    let h = u.hwnds.borrow().get(i).copied();
    if let (Some(h), Some(t)) = (h, u.tray.borrow().as_ref()) {
        use tray_icon::menu::ContextMenu;
        unsafe {
            t.menu.show_context_menu_for_hwnd(h.0 as isize, None);
        }
    }
}

fn hwnd_of(window: &slint::Window) -> Option<HWND> {
    use raw_window_handle::{HasWindowHandle, RawWindowHandle};
    let handle = window.window_handle();
    match handle.window_handle().ok()?.as_raw() {
        RawWindowHandle::Win32(h) => Some(HWND(h.hwnd.get() as _)),
        _ => None,
    }
}

fn setup_window(u: &Ui, i: usize) {
    use slint::winit_030::winit::platform::windows::WindowExtWindows;
    use slint::winit_030::WinitWindowAccessor;
    let win = u.w.window(i);
    let Some(h) = hwnd_of(win) else { return };
    win.with_winit_window(|ww| ww.set_skip_taskbar(true));
    win::setup_widget(h);
    u.hwnds.borrow_mut()[i] = h;
    u.last_pos.borrow_mut()[i] = win.position();
    u.last_h.borrow_mut()[i] = win.size().height;
}

fn setup_desktop(u: &Rc<Ui>) -> slint::Timer {
    *u.hwnds.borrow_mut() = vec![HWND::default(); 5];
    for i in 0..5 {
        if visible(u, i) {
            setup_window(u, i);
        }
    }
    for i in 0..5 {
        u.w.set_shown(i, true);
    }
    apply_scale(u);
    sync_sizes(u);
    if !u.prefs.borrow().manual {
        arrange(u, true);
    }
    u.placed.set(true);
    if win::startup_enabled() {
        win::set_startup(true);
    }
    *u.tray.borrow_mut() = tray::build();
    apply_window_prefs(u);
    render(u);

    tray_icon::menu::MenuEvent::set_event_handler(Some(std::sync::Arc::new(|ev: tray_icon::menu::MenuEvent| {
        let _ = slint::invoke_from_event_loop(move || {
            if let Some(u) = ui() {
                on_menu(&u, ev.id.as_ref());
            }
        });
    })));
    tray_icon::TrayIconEvent::set_event_handler(Some(|ev: tray_icon::TrayIconEvent| {
        let _ = slint::invoke_from_event_loop(move || {
            let Some(u) = ui() else { return };
            match ev {
                tray_icon::TrayIconEvent::Click { button: tray_icon::MouseButton::Left, button_state: tray_icon::MouseButtonState::Up, .. } => {
                    for h in u.hwnds.borrow().iter() {
                        win::bring_to_front(*h);
                    }
                }
                tray_icon::TrayIconEvent::DoubleClick { .. } => {
                    let _ = u.refresh_tx.send(Cmd::Refresh);
                }
                _ => {}
            }
        });
    }));

    let last = Cell::new(HWND::default());
    let on_desk = Cell::new(false);
    let ticks = Cell::new(0u32);
    let timer = slint::Timer::default();
    let u = u.clone();
    timer.start(slint::TimerMode::Repeated, Duration::from_millis(250), move || {
        let now = std::time::SystemTime::now();
        if let Some(prev) = u.last_tick.get() {
            if now.duration_since(prev).map(|d| d.as_secs() > 60).unwrap_or(true) {
                log("woke up or clock jumped: refreshing");
                let _ = u.refresh_tx.send(Cmd::Refresh);
            }
        }
        u.last_tick.set(Some(now));
        let wa = win::work_area();
        let wa = (wa.left, wa.top, wa.right, wa.bottom);
        if u.work_area.get() != wa {
            let first = u.work_area.get() == (0, 0, 0, 0);
            u.work_area.set(wa);
            if !first {
                let manual = u.prefs.borrow().manual;
                let off = (0..5).any(|i| {
                    let (p, s) = (u.w.window(i).position(), u.w.window(i).size());
                    visible(&u, i) && !win::on_a_monitor(p.x, p.y, s.width as i32, s.height as i32)
                });
                if !manual || off {
                    arrange(&u, true);
                }
            }
        }
        // An update asked this copy to step aside.
        if win::quit_requested(&u.dir) {
            log("quitting for an update");
            save(&u);
            *u.tray.borrow_mut() = None;
            let _ = slint::quit_event_loop();
            return;
        }
        // Explorer restarted and took the widget windows (owned by the desktop) with it:
        // start again, which rebuilds everything.
        if (0..5).any(|i| visible(&u, i) && !u.hwnds.borrow()[i].0.is_null() && !win::is_window(u.hwnds.borrow()[i])) {
            log("widget windows are gone (Explorer restarted?): restarting");
            save(&u);
            *u.tray.borrow_mut() = None;
            if let Ok(exe) = std::env::current_exe() {
                let _ = std::process::Command::new(exe).arg("--restarted").spawn();
            }
            let _ = slint::quit_event_loop();
            return;
        }
        // Explorer restarted: the desktop window is a new one, so hang the widgets on it again
        // (that is what keeps them on the desktop through Win+D).
        if u.prefs.borrow().layer == "desktop" {
            for h in u.hwnds.borrow().iter().filter(|h| win::is_window(**h)) {
                if !win::owned_by_desktop(*h) {
                    win::set_desktop_owner(*h, true);
                }
            }
        }
        // Changing the layer makes Slint rewrite the window styles, which drops see-through.
        let opacity = u.prefs.borrow().opacity;
        if opacity < 100 {
            for h in u.hwnds.borrow().iter().filter(|h| win::is_window(**h)) {
                if !win::is_layered(*h) {
                    win::set_opacity(*h, opacity);
                }
            }
        }
        let missing: Vec<usize> = (0..5).filter(|&i| visible(&u, i) && u.hwnds.borrow()[i].0.is_null()).collect();
        if !missing.is_empty() {
            for i in missing {
                setup_window(&u, i);
            }
            apply_window_prefs(&u);
        }
        if u.prefs.borrow().layer == "top" {
            for (i, h) in u.hwnds.borrow().iter().enumerate() {
                if !h.0.is_null() && visible(&u, i) && !win::is_topmost(*h) {
                    win::set_topmost(*h, true);
                }
            }
        }
        apply_scale(&u);
        sync_sizes(&u);
        track_moves(&u);
        ticks.set(ticks.get() + 1);
        if u.dirty.get() && ticks.get() % 4 == 0 {
            u.dirty.set(false);
            save(&u);
        }

        if u.prefs.borrow().layer != "desktop" {
            return;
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

fn snap(u: &Ui, i: usize) {
    let wa = u.hwnds.borrow().get(i).copied().filter(|h| win::is_window(*h)).map(win::work_area_of).unwrap_or_else(win::work_area);
    let win = u.w.window(i);
    let s = win.scale_factor();
    let gap = (8.0 * s).round() as i32;
    let t = (16.0 * s).round() as i32;
    let (p, sz) = (win.position(), win.size());
    let (x, y, w, h) = (p.x, p.y, sz.width as i32, sz.height as i32);
    let (mut nx, mut ny) = (x, y);
    let near = |a: i32, b: i32| (a - b).abs() <= t;
    if near(x, wa.left + gap) { nx = wa.left + gap; }
    if near(x + w, wa.right - gap) { nx = wa.right - gap - w; }
    if near(y, wa.top + gap) { ny = wa.top + gap; }
    if near(y + h, wa.bottom - gap) { ny = wa.bottom - gap - h; }
    for j in 0..5 {
        if j == i || !visible(u, j) {
            continue;
        }
        let o = u.w.window(j);
        let (q, qs) = (o.position(), o.size());
        let (qx, qy, qw, qh) = (q.x, q.y, qs.width as i32, qs.height as i32);
        if y < qy + qh + t && y + h > qy - t {
            if near(x, qx + qw + gap) { nx = qx + qw + gap; }
            if near(x + w, qx - gap) { nx = qx - gap - w; }
        }
        if x < qx + qw + t && x + w > qx - t {
            if near(y, qy + qh + gap) { ny = qy + qh + gap; }
            if near(y + h, qy - gap) { ny = qy - gap - h; }
            if near(x, qx) { nx = qx; }
            if near(x + w, qx + qw) { nx = qx + qw - w; }
        }
    }
    if (nx, ny) != (x, y) {
        let np = PhysicalPosition::new(nx, ny);
        win.set_position(np);
        win.request_redraw();
        u.last_pos.borrow_mut()[i] = np;
    }
    u.dirty.set(true);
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
                    if q.x < right && q.x + qw > left && q.y >= edge - tol && q.y <= edge + gap * 3 + tol {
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
                wj.request_redraw();
                u.last_pos.borrow_mut()[j] = np;
            }
            u.dirty.set(true);
        } else if old_h == 0 {
            u.last_h.borrow_mut()[i] = size.height;
        }
    }
}
