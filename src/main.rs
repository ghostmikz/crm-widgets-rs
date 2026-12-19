#![windows_subsystem = "windows"]

mod crm;
mod data;
mod meetings;
mod views;
#[cfg(windows)]
mod win;

use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;
use std::time::Duration;

use chrono::{Local, NaiveDateTime};
use slint::{ComponentHandle, SharedString};

slint::include_modules!();

struct State {
    data: data::Data,
    emp_id: Option<String>,
    last_ok: Option<NaiveDateTime>,
    error: Option<String>,
    failed: HashMap<&'static str, String>,
    loading: bool,
    show_done: bool,
}

struct Widgets {
    month: MonthWidget,
    today: TodayWidget,
    week: WeekWidget,
    next: NextWidget,
    pulse: PulseWidget,
}

const KEYS: [&[&str]; 5] = [&["items"], &["goals"], &["goals", "plan"], &["plan", "plannext"], &["inbox", "notes", "logweek", "logtoday"]];

enum Msg {
    Loading,
    Done(Result<data::Outcome, String>),
}

thread_local! {
    static STATE: RefCell<State> = RefCell::new(State {
        data: data::Data::default(),
        emp_id: None,
        last_ok: None,
        error: None,
        failed: HashMap::new(),
        loading: false,
        show_done: false,
    });
    static WIDGETS: RefCell<Option<Rc<Widgets>>> = const { RefCell::new(None) };
    static USER_MOVED: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

macro_rules! each {
    ($w:expr, |$x:ident| $body:expr) => {{
        { let $x = &$w.month; $body; }
        { let $x = &$w.today; $body; }
        { let $x = &$w.week; $body; }
        { let $x = &$w.next; $body; }
        { let $x = &$w.pulse; $body; }
    }};
}

fn error_text(e: &crm::CrmError) -> String {
    match e {
        crm::CrmError::Key => "CRM түлхүүрийг хүлээж авсангүй.".into(),
        crm::CrmError::Net(_) => "CRM-д холбогдож чадсангүй. Сүлжээ эсвэл VPN-ээ шалгана уу.".into(),
        crm::CrmError::Other(m) => m.clone(),
    }
}

fn render(w: &Widgets) {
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
        views::month(&w.month, &s.data, s.show_done);
        views::today(&w.today, &s.data);
        views::week(&w.week, &s.data, s.emp_id.as_deref());
        views::next(&w.next, &s.data, s.emp_id.as_deref());
        views::pulse(&w.pulse, &s.data);
    });
}

fn render_all() {
    WIDGETS.with(|w| {
        if let Some(w) = w.borrow().as_ref() {
            render(w);
        }
    });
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
    #[cfg(windows)]
    {
        slint::Timer::single_shot(Duration::from_millis(300), || {
            if !USER_MOVED.with(|m| m.get()) {
                WIDGETS.with(|w| {
                    if let Some(w) = w.borrow().as_ref() {
                        arrange(w);
                    }
                });
            }
            win::trim_memory();
        });
    }
}

fn open_crm(path: &str) {
    if path == "toggle-done" {
        STATE.with(|s| {
            let mut s = s.borrow_mut();
            s.show_done = !s.show_done;
        });
        render_all();
        return;
    }
    let url = format!("{}{}", crm::CRM_BASE, path);
    let _ = std::process::Command::new("explorer").arg(url).spawn();
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let settings = crm::Settings::load();
    let widgets = Rc::new(Widgets {
        month: MonthWidget::new()?,
        today: TodayWidget::new()?,
        week: WeekWidget::new()?,
        next: NextWidget::new()?,
        pulse: PulseWidget::new()?,
    });
    WIDGETS.with(|w| *w.borrow_mut() = Some(widgets.clone()));
    STATE.with(|s| s.borrow_mut().emp_id = settings.emp_id.clone());

    #[cfg(windows)]
    let key = win::read_key(&settings.data_dir.join("key.dat"));
    #[cfg(not(windows))]
    let key: Option<String> = std::env::var("CRMW_KEY").ok();

    let (tx, rx) = std::sync::mpsc::channel::<()>();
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
            let _ = rx.recv_timeout(Duration::from_secs(300));
            while rx.try_recv().is_ok() {}
        }
    });

    let tx = Rc::new(tx);
    each!(widgets, |x| {
        let b = x.global::<Bridge>();
        b.on_open(|p| open_crm(&p));
        let t = tx.clone();
        b.on_refresh(move || {
            let _ = t.send(());
        });
    });

    let tick = slint::Timer::default();
    tick.start(slint::TimerMode::Repeated, Duration::from_secs(30), render_all);

    render(&widgets);
    each!(widgets, |x| x.show()?);

    #[cfg(windows)]
    let desk: Rc<RefCell<Option<slint::Timer>>> = Rc::new(RefCell::new(None));
    #[cfg(windows)]
    {
        let desk = desk.clone();
        let widgets = widgets.clone();
        slint::Timer::single_shot(Duration::from_millis(150), move || {
            *desk.borrow_mut() = setup_desktop(&widgets);
        });
    }

    slint::run_event_loop()?;
    Ok(())
}

#[cfg(windows)]
fn hwnd_of(window: &slint::Window) -> Option<windows::Win32::Foundation::HWND> {
    use raw_window_handle::{HasWindowHandle, RawWindowHandle};
    let handle = window.window_handle();
    match handle.window_handle().ok()?.as_raw() {
        RawWindowHandle::Win32(h) => Some(windows::Win32::Foundation::HWND(h.hwnd.get() as _)),
        _ => None,
    }
}

#[cfg(windows)]
fn windows_of(w: &Widgets) -> [&slint::Window; 5] {
    [w.month.window(), w.today.window(), w.week.window(), w.next.window(), w.pulse.window()]
}

#[cfg(windows)]
fn arrange(w: &Widgets) {
    let wa = win::work_area();
    let gap = (8.0 * w.month.window().scale_factor()).round() as i32;
    let (mut x, mut y, mut col_w) = (wa.right - gap, wa.top + gap, 0);
    for win in windows_of(w) {
        let size = win.size();
        let (cw, ch) = (size.width as i32, size.height as i32);
        if y + ch > wa.bottom - gap && y > wa.top + gap {
            x -= col_w + gap;
            y = wa.top + gap;
            col_w = 0;
        }
        win.set_position(slint::PhysicalPosition::new(x - cw, y));
        y += ch + gap;
        col_w = col_w.max(cw);
    }
}

#[cfg(windows)]
fn setup_desktop(w: &Rc<Widgets>) -> Option<slint::Timer> {
    use slint::winit_030::winit::platform::windows::WindowExtWindows;
    use slint::winit_030::WinitWindowAccessor;
    use windows::Win32::Foundation::HWND;
    let mut hwnds: Vec<HWND> = Vec::new();
    for win in windows_of(w) {
        win.with_winit_window(|ww| ww.set_skip_taskbar(true));
        if let Some(h) = hwnd_of(win) {
            win::setup_widget(h);
            hwnds.push(h);
        }
    }
    arrange(w);
    let targets = hwnds.clone();
    each!(w, |c| {
        let targets = targets.clone();
        c.global::<Bridge>().on_drag(move |idx| {
            if let Some(h) = targets.get(idx as usize) {
                USER_MOVED.with(|m| m.set(true));
                win::start_drag(*h);
            }
        });
    });

    let last = std::cell::Cell::new(HWND::default());
    let on_desk = std::cell::Cell::new(false);
    let timer = slint::Timer::default();
    timer.start(slint::TimerMode::Repeated, Duration::from_millis(250), move || {
        let fg = win::foreground();
        if fg == last.get() {
            return;
        }
        last.set(fg);
        if hwnds.contains(&fg) {
            if !on_desk.get() {
                for h in &hwnds {
                    win::send_to_bottom(*h);
                }
            }
            return;
        }
        if win::is_desktop(fg) {
            on_desk.set(true);
            for h in &hwnds {
                win::place_above(*h, fg);
            }
        } else if on_desk.get() {
            on_desk.set(false);
            for h in &hwnds {
                win::send_to_bottom(*h);
            }
        }
    });
    Some(timer)
}
