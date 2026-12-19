#![windows_subsystem = "windows"]

mod crm;
mod meetings;
#[cfg(windows)]
mod win;

use std::cell::RefCell;
use std::rc::Rc;
use std::time::Duration;

use chrono::Local;
use serde_json::json;
use slint::{Color, ComponentHandle, ModelRc, SharedString, VecModel};

slint::include_modules!();

enum Fetched {
    Ok(Vec<meetings::Meeting>),
    Err(String),
}

fn fetch(client: &mut crm::Client, emp_id: Option<&str>) -> Fetched {
    let today = Local::now().date_naive();
    let next_week = meetings::week_start(today) + chrono::Duration::days(7);
    let this = client.call("get_planning_context", json!({}));
    let next = client.call("get_planning_context", json!({ "week": next_week.format("%Y-%m-%d").to_string() }));
    match (this, next) {
        (Ok(a), Ok(b)) => Fetched::Ok(meetings::from_plans(&[&a, &b], emp_id)),
        (Ok(a), Err(_)) => Fetched::Ok(meetings::from_plans(&[&a], emp_id)),
        (Err(e), _) => Fetched::Err(match e {
            crm::CrmError::NoKey => "CRM түлхүүр алга.".into(),
            crm::CrmError::Key => "CRM түлхүүрийг хүлээж авсангүй.".into(),
            crm::CrmError::Net(_) => "CRM-д холбогдож чадсангүй. Сүлжээ эсвэл VPN-ээ шалгана уу.".into(),
            crm::CrmError::Other(m) => m,
        }),
    }
}

struct State {
    meetings: Vec<meetings::Meeting>,
    last_ok: Option<chrono::NaiveDateTime>,
    error: Option<String>,
}

fn render(ui: &NextWidget, st: &State) {
    match (&st.error, &st.last_ok) {
        (Some(_), Some(t)) => ui.set_stale(format!("Холболтгүй · {}-ны мэдээлэл", t.format("%H:%M")).into()),
        _ => ui.set_stale(SharedString::new()),
    }
    ui.set_live_ok(st.error.is_none());
    if st.last_ok.is_none() {
        ui.set_message(st.error.clone().unwrap_or_else(|| "CRM-ээс уншиж байна…".into()).into());
        return;
    }
    match meetings::view(&st.meetings) {
        None => ui.set_message("Ойрын хурал алга.".into()),
        Some(v) => {
            ui.set_message(SharedString::new());
            ui.set_meeting_title(v.title.into());
            ui.set_when_text(v.when.into());
            ui.set_countdown(v.countdown.into());
            ui.set_countdown_sub(v.countdown_sub.into());
            ui.set_countdown_color(Color::from_rgb_u8((v.color >> 16) as u8, (v.color >> 8) as u8, v.color as u8));
            let rows: Vec<Row> = v.later.into_iter().map(|(t, w)| Row { title: t.into(), when: w.into() }).collect();
            ui.set_later(ModelRc::new(VecModel::from(rows)));
        }
    }
}

thread_local! {
    static STATE: RefCell<State> = RefCell::new(State { meetings: Vec::new(), last_ok: None, error: None });
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let settings = crm::Settings::load();
    let ui = NextWidget::new()?;

    #[cfg(windows)]
    let key = win::read_key(&settings.data_dir.join("key.dat"));
    #[cfg(not(windows))]
    let key: Option<String> = std::env::var("CRMW_KEY").ok();

    let (tx, rx) = std::sync::mpsc::channel::<()>();
    let weak = ui.as_weak();
    let emp_id = settings.emp_id.clone();
    let ca = settings.ca_path.clone();
    std::thread::spawn(move || {
        let mut client = match key.as_deref().map(|k| crm::Client::new(&ca, k)) {
            Some(Ok(c)) => Some(c),
            Some(Err(crm::CrmError::Other(m))) => {
                let _ = weak.upgrade_in_event_loop(move |ui| apply(&ui, Fetched::Err(m)));
                None
            }
            _ => None,
        };
        loop {
            let result = match client.as_mut() {
                Some(c) => fetch(c, emp_id.as_deref()),
                None => Fetched::Err("CRM түлхүүр алга.".into()),
            };
            let _ = weak.upgrade_in_event_loop(move |ui| apply(&ui, result));
            let _ = rx.recv_timeout(Duration::from_secs(300));
        }
    });

    let refresh = Rc::new(tx);
    ui.on_refresh({
        let refresh = refresh.clone();
        move || {
            let _ = refresh.send(());
        }
    });

    let tick = slint::Timer::default();
    let weak = ui.as_weak();
    tick.start(slint::TimerMode::Repeated, Duration::from_secs(30), move || {
        if let Some(ui) = weak.upgrade() {
            STATE.with(|s| render(&ui, &s.borrow()));
        }
    });

    ui.show()?;

    #[cfg(windows)]
    let desk: Rc<RefCell<Option<slint::Timer>>> = Rc::new(RefCell::new(None));
    #[cfg(windows)]
    {
        let weak = ui.as_weak();
        let desk = desk.clone();
        slint::Timer::single_shot(Duration::from_millis(150), move || {
            let Some(ui) = weak.upgrade() else { return };
            use slint::winit_030::WinitWindowAccessor;
            use slint::winit_030::winit::platform::windows::WindowExtWindows;
            ui.window().with_winit_window(|w| w.set_skip_taskbar(true));
            let wa = win::work_area();
            let size = ui.window().size();
            let gap = (12.0 * ui.window().scale_factor()).round() as i32;
            ui.window().set_position(slint::PhysicalPosition::new(wa.right - size.width as i32 - gap, wa.top + gap));
            *desk.borrow_mut() = setup_desktop(&ui);
        });
    }

    slint::run_event_loop()?;
    Ok(())
}

fn apply(ui: &NextWidget, f: Fetched) {
    STATE.with(|s| {
        let mut s = s.borrow_mut();
        match f {
            Fetched::Ok(m) => {
                s.meetings = m;
                s.last_ok = Some(Local::now().naive_local());
                s.error = None;
            }
            Fetched::Err(e) => s.error = Some(e),
        }
        render(ui, &s);
    });
    #[cfg(windows)]
    win::trim_memory();
}

#[cfg(windows)]
fn hwnd_of(ui: &NextWidget) -> Option<windows::Win32::Foundation::HWND> {
    use raw_window_handle::{HasWindowHandle, RawWindowHandle};
    let handle = ui.window().window_handle();
    match handle.window_handle().ok()?.as_raw() {
        RawWindowHandle::Win32(h) => Some(windows::Win32::Foundation::HWND(h.hwnd.get() as _)),
        _ => None,
    }
}

#[cfg(windows)]
fn setup_desktop(ui: &NextWidget) -> Option<slint::Timer> {
    let hwnd = hwnd_of(ui)?;
    win::setup_widget(hwnd);
    ui.on_start_drag(move || win::start_drag(hwnd));

    let last = std::cell::Cell::new(windows::Win32::Foundation::HWND::default());
    let on_desk = std::cell::Cell::new(false);
    let timer = slint::Timer::default();
    timer.start(slint::TimerMode::Repeated, Duration::from_millis(250), move || {
        let fg = win::foreground();
        if fg == last.get() {
            return;
        }
        last.set(fg);
        if fg == hwnd {
            if !on_desk.get() {
                win::send_to_bottom(hwnd);
            }
            return;
        }
        if win::is_desktop(fg) {
            on_desk.set(true);
            win::place_above(hwnd, fg);
        } else if on_desk.get() {
            on_desk.set(false);
            win::send_to_bottom(hwnd);
        }
    });
    Some(timer)
}
