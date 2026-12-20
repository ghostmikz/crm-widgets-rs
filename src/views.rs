use chrono::{Datelike, Duration, Local, NaiveDate, Timelike};
use serde_json::Value;
use slint::{Color, ModelRc, SharedString, VecModel};

use crate::data::Data;
use crate::meetings;
use crate::{DayCol, ListRow, MonthWidget, NextWidget, PulseWidget, TodayWidget, WeekWidget};

const DAY_FULL: [&str; 7] = ["Ням", "Даваа", "Мягмар", "Лхагва", "Пүрэв", "Баасан", "Бямба"];
const DAY_SHORT: [&str; 7] = ["Ня", "Да", "Мя", "Лх", "Пү", "Ба", "Бя"];
const DAY_EN: [&str; 7] = ["Sun", "Mon", "Tue", "Wed", "Thu", "Fri", "Sat"];
const MONTH_EN: [&str; 12] = ["January", "February", "March", "April", "May", "June", "July", "August", "September", "October", "November", "December"];
const MON_EN: [&str; 12] = ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"];

pub fn rgb(hex: u32) -> Color {
    let hex = PAL.with(|c| {
        let p = c.get();
        match hex {
            TEXT => p[0],
            SUB => p[1],
            ACCENT => p[2],
            GOOD => p[3],
            WARN => p[4],
            BAD => p[5],
            IDLE => IDLE_C.with(|i| i.get()),
            other => other,
        }
    });
    Color::from_rgb_u8((hex >> 16) as u8, (hex >> 8) as u8, hex as u8)
}
pub const TEXT: u32 = 0x14213D;
pub const SUB: u32 = 0x6B7689;
pub const ACCENT: u32 = 0x1F5FD6;
pub const GOOD: u32 = 0x2E9E5B;
pub const WARN: u32 = 0xE08A1E;
pub const BAD: u32 = 0xD64545;
pub const IDLE: u32 = 0xC3CCD9;

fn model<T: Clone + 'static>(v: Vec<T>) -> ModelRc<T> {
    ModelRc::new(VecModel::from(v))
}

fn row(dot: u32, name: &str, right: &str, right_color: u32, name_color: u32, link: &str) -> ListRow {
    ListRow {
        dot: rgb(dot),
        name: name.into(),
        right: right.into(),
        right_color: rgb(right_color),
        name_color: rgb(name_color),
        tip: SharedString::new(),
        link: link.into(),
        key: SharedString::new(),
        hollow: false,
        strong: false,
        full: SharedString::new(),
        detail: SharedString::new(),
        open: false,
    }
}

thread_local! {
    /// Goal rows the user opened, by link, so a refresh keeps them open.
    pub static OPEN_ROWS: std::cell::RefCell<std::collections::HashSet<String>> = std::cell::RefCell::new(std::collections::HashSet::new());
}

pub fn set_row_open(link: &str, open: bool) {
    OPEN_ROWS.with(|o| {
        let mut o = o.borrow_mut();
        if open {
            o.insert(link.to_string());
        } else {
            o.remove(link);
        }
    });
}

fn num(v: &Value) -> f64 {
    match v {
        Value::Number(n) => n.as_f64().unwrap_or(0.0),
        Value::String(s) => s.parse().unwrap_or(0.0),
        _ => 0.0,
    }
}

fn s(v: &Value) -> String {
    match v {
        Value::String(s) => s.clone(),
        Value::Null => String::new(),
        other => other.to_string(),
    }
}

pub fn fmt_num(h: f64) -> String {
    let t = format!("{h:.1}");
    t.trim_end_matches(".0").to_string()
}

pub fn fmt_hours(h: f64) -> String {
    crate::tr!("{} ц", "{}h", fmt_num(h))
}

pub fn short_name(text: &str) -> String {
    let t = text.trim();
    if let Some(i) = t.find(" — ") {
        return t[..i].trim().to_string();
    }
    let parts: Vec<&str> = t.split(" - ").collect();
    if parts.len() >= 4 {
        return parts[2].trim().to_string();
    }
    t.to_string()
}

fn md(iso: &str) -> String {
    NaiveDate::parse_from_str(iso, "%Y-%m-%d")
        .map(|d| if crate::i18n::en() { format!("{} {}", MON_EN[d.month0() as usize], d.day()) } else { format!("{}.{:02}", d.month(), d.day()) })
        .unwrap_or_else(|_| iso.to_string())
}

fn item_state(it: &Value) -> u8 {
    let st = s(&it["devStatus"]);
    let p = num(&it["progress"]);
    if p >= 100.0 || st == "Дууссан" {
        2
    } else if p > 0.0 || (!st.is_empty() && st != "Эхлээгүй") {
        1
    } else {
        0
    }
}

fn arc(frac: f64) -> String {
    if frac <= 0.0 {
        return String::new();
    }
    let (c, r) = (40.0, 35.5);
    if frac >= 0.9999 {
        return "M 40 4.5 A 35.5 35.5 0 1 1 39.99 4.5".into();
    }
    let a = 2.0 * std::f64::consts::PI * frac - std::f64::consts::PI / 2.0;
    let (x, y) = (c + r * a.cos(), c + r * a.sin());
    let large = if frac > 0.5 { 1 } else { 0 };
    format!("M 40 4.5 A 35.5 35.5 0 {large} 1 {x:.3} {y:.3}")
}

fn work_days_left(data: &Data, today: NaiveDate) -> i32 {
    let mut off = std::collections::HashSet::new();
    if let Some(days) = data.get("goals").and_then(|g| g["days"].as_array()) {
        for d in days {
            let kind = s(&d["dayKind"]);
            if !kind.is_empty() && kind != "work" {
                off.insert(s(&d["date"]));
            }
        }
    }
    let first_next = if today.month() == 12 { NaiveDate::from_ymd_opt(today.year() + 1, 1, 1) } else { NaiveDate::from_ymd_opt(today.year(), today.month() + 1, 1) }.unwrap();
    let mut n = 0;
    let mut d = today;
    while d < first_next {
        let wd = d.weekday().num_days_from_monday();
        if wd < 5 && !off.contains(&d.format("%Y-%m-%d").to_string()) {
            n += 1;
        }
        d += Duration::days(1);
    }
    n
}

pub fn month(ui: &MonthWidget, data: &Data, show_done: bool, items_failed: bool) {
    let now = Local::now();
    let today = now.date_naive();
    let title = crate::tr!("{}-р сарын зорилт", "{} goals", if crate::i18n::en() { MONTH_EN[today.month0() as usize].to_string() } else { today.month().to_string() });
    ui.set_head_title(title.clone().into());
    let left = work_days_left(data, today);
    ui.set_head_sub(crate::tr!("Ажлын {} өдөр үлдсэн", "{} work days left", left).into());
    ui.set_compact_title(title.into());
    ui.set_compact_sub(SharedString::new());
    let items: Vec<&Value> = data.get("items").and_then(|v| v["items"].as_array()).map(|a| a.iter().collect()).unwrap_or_default();
    if items.is_empty() {
        if data.get("items").is_some() {
            ui.set_message(crate::tr!("Энэ сард зорилт алга.", "No goals this month.").into());
        } else if items_failed {
            ui.set_message(crate::tr!("Зорилтын жагсаалтыг CRM-ээс уншиж чадсангүй.", "Couldn't read your goals from the CRM.").into());
        }
        return;
    }
    ui.set_message(SharedString::new());
    let done: Vec<&Value> = items.iter().copied().filter(|i| item_state(i) == 2).collect();
    let prog: Vec<&Value> = items.iter().copied().filter(|i| item_state(i) == 1).collect();
    let todo: Vec<&Value> = items.iter().copied().filter(|i| item_state(i) == 0).collect();
    let (n, d) = (items.len() as f64, done.len() as f64);
    let goal = d / n;
    let days_in_month = (NaiveDate::from_ymd_opt(today.year(), today.month() % 12 + 1, 1).unwrap_or(NaiveDate::from_ymd_opt(today.year() + 1, 1, 1).unwrap()) - Duration::days(1)).day() as f64;
    let mut month_frac = today.day() as f64 / days_in_month;
    if let Some(m) = data.get("inbox").map(|i| &i["monthElapsed"]).filter(|m| !m.is_null()) {
        month_frac = num(m);
    }
    ui.set_ring_text(format!("{}/{}", done.len(), items.len()).into());
    ui.set_compact_sub(format!("{} / {}", done.len(), items.len()).into());
    ui.set_ring_arc(arc(goal).into());
    ui.set_ring_arc_soft(arc((d + prog.len() as f64) / n).into());
    ui.set_month_frac(month_frac as f32);
    ui.set_goal_frac(goal as f32);
    ui.set_goal_text(crate::tr!("Зорилт {:.0}% биелсэн", "Goals {:.0}% done", goal * 100.0).into());
    ui.set_month_text(crate::tr!("Сарын {:.0}% өнгөрсөн", "{:.0}% of the month gone", month_frac * 100.0).into());
    if goal + 0.05 >= month_frac {
        ui.set_pace_text(crate::tr!("Хэвийн явцтай", "On pace").into());
        ui.set_pace_color(rgb(GOOD));
    } else {
        ui.set_pace_text(crate::tr!("Хоцорч байна", "Behind pace").into());
        ui.set_pace_color(rgb(WARN));
    }
    let soon = (today + Duration::days(7)).format("%Y-%m-%d").to_string();
    let open: Vec<ListRow> = prog
        .iter()
        .chain(todo.iter())
        .map(|it| {
            let dot = if item_state(it) == 1 { WARN } else { IDLE };
            let due = s(&it["devDue"]);
            let (right, rc) = if it["flags"]["overdue"].as_bool() == Some(true) {
                (crate::tr!("Хугацаа хэтэрсэн", "Overdue"), BAD)
            } else if !due.is_empty() {
                (md(&due), if due <= soon { WARN } else { SUB })
            } else {
                (s(&it["system"]), SUB)
            };
            let mut r = row(dot, &alias(&s(&it["id"]), &s(&it["description"])), &right, rc, TEXT, &format!("/items?item={}", s(&it["id"])));
            r.hollow = item_state(it) == 0;
            item_detail(&mut r, it);
            r
        })
        .collect();
    ui.set_open_title(crate::tr!("Хийгдээгүй", "Open").into());
    ui.set_open_count(open.len().to_string().into());
    ui.set_open_rows(model(open));
    let done_word = crate::tr!("Дууссан", "Done");
    let done_rows: Vec<ListRow> = done
        .iter()
        .map(|it| {
            let mut r = row(GOOD, &alias(&s(&it["id"]), &s(&it["description"])), &done_word, GOOD, SUB, &format!("/items?item={}", s(&it["id"])));
            item_detail(&mut r, it);
            r
        })
        .collect();
    ui.set_done_title(crate::tr!("Дууссан", "Done").into());
    ui.set_done_count(done_rows.len().to_string().into());
    ui.set_show_done(show_done);
    ui.set_done_link(if done_rows.is_empty() { String::new() } else if show_done { crate::tr!("Дууссаныг нуух", "Hide done goals") } else { crate::tr!("Дууссан {} зорилтыг харах", "Show {} done goals", done_rows.len()) }.into());
    ui.set_done_rows(model(done_rows));
}

/// What a goal row shows when clicked open: its full name (if the row shows a shorter one)
/// and one line of facts.
fn item_detail(r: &mut ListRow, it: &Value) {
    r.open = OPEN_ROWS.with(|o| o.borrow().contains(r.link.as_str()));
    let full = s(&it["description"]).trim().to_string();
    if full != r.name.as_str() {
        r.full = full.into();
    }
    let mut parts = Vec::new();
    let system = s(&it["system"]);
    if !system.is_empty() {
        parts.push(system);
    }
    let due = s(&it["devDue"]);
    let due = if due.is_empty() { s(&it["projectDue"]) } else { due };
    if !due.is_empty() {
        parts.push(crate::tr!("хугацаа {}", "due {}", md(&due)));
    }
    let st = s(&it["devStatus"]);
    if !st.is_empty() {
        parts.push(status_text(&st));
    }
    let p = num(&it["progress"]);
    if p > 0.0 && p < 100.0 {
        parts.push(format!("{p:.0}%"));
    }
    r.detail = if parts.is_empty() { crate::tr!("Дэлгэрэнгүй мэдээлэл алга", "No more details") } else { parts.join(", ") }.into();
}

pub fn today(ui: &TodayWidget, data: &Data) {
    let now = Local::now().date_naive();
    let wd = now.weekday().num_days_from_sunday() as usize;
    ui.set_head_sub(if crate::i18n::en() { format!("{}, {} {}", DAY_EN[wd], MON_EN[now.month0() as usize], now.day()) } else { format!("{}, {}-р сарын {}", DAY_FULL[wd], now.month(), now.day()) }.into());
    ui.set_compact_title(crate::tr!("Өнөөдөр", "Today").into());
    ui.set_compact_sub(crate::tr!("зорилт алга", "no goals").into());
    let Some(goals) = data.get("goals") else { return };
    let iso = now.format("%Y-%m-%d").to_string();
    let day = goals["days"].as_array().and_then(|a| a.iter().find(|d| s(&d["date"]) == iso));
    let lines: Vec<&Value> = day.and_then(|d| d["lines"].as_array()).map(|a| a.iter().collect()).unwrap_or_default();
    if lines.is_empty() {
        let kind = day.map(|d| s(&d["dayKind"])).unwrap_or_default();
        ui.set_message(if !kind.is_empty() && kind != "work" { crate::tr!("Амралтын өдөр.", "Day off. Enjoy it.") } else { crate::tr!("Өнөөдрийн зорилт хараахан алга.", "No goals for today yet.") }.into());
        return;
    }
    ui.set_message(SharedString::new());
    let day = day.unwrap();
    let (planned, actual) = (num(&day["plannedHours"]), num(&day["actualHours"]));
    let done_n = lines.iter().filter(|l| s(&l["status"]) == "D").count();
    ui.set_actual(fmt_num(actual).into());
    ui.set_of_planned(crate::tr!("/ {} цаг", "of {} h", fmt_num(planned)).into());
    ui.set_done_text(if crate::i18n::en() { format!("{done_n} of {} done", lines.len()) } else { format!("{}-аас {done_n} нь дууссан", lines.len()) }.into());
    ui.set_compact_sub(format!("{} / {}", fmt_num(actual), fmt_hours(planned)).into());
    let frac = if planned > 0.0 { actual / planned } else { 0.0 };
    ui.set_frac(frac as f32);
    ui.set_bar_color(rgb(if frac >= 1.0 { GOOD } else { ACCENT }));
    let rows = lines
        .iter()
        .map(|l| {
            let st = s(&l["status"]);
            let dot = match st.as_str() {
                "D" => GOOD,
                "X" => BAD,
                "N" | "" => IDLE,
                _ => WARN,
            };
            let right = if s(&l["source"]) == "Unplanned" {
                format!("+{}", fmt_hours(num(&l["actualHours"])))
            } else if !l["actualHours"].is_null() {
                format!("{}/{}", fmt_num(num(&l["actualHours"])), fmt_hours(num(&l["plannedHours"])))
            } else {
                fmt_hours(num(&l["plannedHours"]))
            };
            let mut r = row(dot, &alias(&s(&l["workItemId"]), &s(&l["title"])), &right, SUB, if st == "D" { SUB } else { TEXT }, "/daily");
            r.key = s(&l["id"]).into();
            r.hollow = st == "N" || st.is_empty();
            r
        })
        .collect();
    ui.set_rows(model(rows));
}

fn employee<'a>(plan: &'a Value, emp_id: Option<&str>) -> Option<&'a Value> {
    let emps = plan["employees"].as_array()?;
    match emp_id {
        Some(id) => emps.iter().find(|e| s(&e["id"]) == id),
        None => emps.first(),
    }
}

pub fn week(ui: &WeekWidget, data: &Data, emp_id: Option<&str>) {
    let now = Local::now().date_naive();
    let ws = meetings::week_start(now);
    ui.set_head_sub(format!("{} – {}", md(&ws.format("%Y-%m-%d").to_string()), md(&(ws + Duration::days(4)).format("%Y-%m-%d").to_string())).into());
    ui.set_compact_title(crate::tr!("Энэ долоо хоног", "This week").into());
    ui.set_compact_sub(SharedString::new());
    if data.get("goals").is_none() && data.get("plan").is_none() {
        return;
    }
    ui.set_message(SharedString::new());
    let emp = data.get("plan").and_then(|p| employee(p, emp_id));
    let days: Vec<&Value> = data.get("goals").and_then(|g| g["days"].as_array()).map(|a| a.iter().collect()).unwrap_or_default();
    let by_date = |iso: &str| days.iter().copied().find(|d| s(&d["date"]) == iso);
    let mut status = emp.map(|e| s(&e["planStatus"])).unwrap_or_default();
    if status.is_empty() {
        status = by_date(&now.format("%Y-%m-%d").to_string()).map(|d| s(&d["planStatus"])).unwrap_or_default();
    }
    let (label, hint, color) = plan_status(&status);
    ui.set_chip_text(label.clone().into());
    ui.set_chip_color(rgb(color));
    // "Илгээсэн, батлагдахыг хүлээж байна": the hint follows the status after a comma.
    let mut hint = hint.trim_end_matches('.').to_string();
    if let Some(first) = hint.chars().next() {
        hint = first.to_lowercase().collect::<String>() + &hint[first.len_utf8()..];
    }
    ui.set_hint(hint.into());
    let (mut tp, mut ta) = (0.0, 0.0);
    let cols: Vec<DayCol> = (0..5)
        .map(|i| {
            let date = ws + Duration::days(i);
            let x = by_date(&date.format("%Y-%m-%d").to_string());
            let (p, a) = x.map(|x| (num(&x["plannedHours"]), num(&x["actualHours"]))).unwrap_or((0.0, 0.0));
            let off = x.map(|x| { let k = s(&x["dayKind"]); !k.is_empty() && k != "work" }).unwrap_or(false);
            tp += p;
            ta += a;
            DayCol {
                planned: p as f32,
                logged: a as f32,
                dow: if crate::i18n::en() { DAY_EN[date.weekday().num_days_from_sunday() as usize] } else { DAY_SHORT[date.weekday().num_days_from_sunday() as usize] }.into(),
                label: if off { crate::tr!("Амралт", "Off") } else { format!("{}/{}", fmt_num(a), fmt_num(p)) }.into(),
                today: date == now,
            }
        })
        .collect();
    ui.set_days(model(cols));
    let cap = emp.map(|e| num(&e["capacityHours"])).filter(|c| *c > 0.0).unwrap_or(40.0);
    ui.set_planned_text(crate::tr!("Төлөвлөсөн {} / {}", "Planned {} / {}", fmt_num(tp), fmt_hours(cap)).into());
    ui.set_logged_text(crate::tr!("Хийсэн {}", "Done {}", fmt_hours(ta)).into());
    ui.set_compact_sub(label.into());
}

pub fn next(ui: &NextWidget, data: &Data, emp_id: Option<&str>, remind_min: i64) {
    ui.set_compact_title(crate::tr!("Удахгүй", "Up next").into());
    ui.set_compact_sub(crate::tr!("хурал алга", "no meetings").into());
    let plans: Vec<&Value> = ["plan", "plannext"].iter().filter_map(|k| data.get(k)).collect();
    if plans.is_empty() {
        return;
    }
    let ms = meetings::from_plans(&plans, emp_id);
    match meetings::view(&ms, remind_min) {
        None => {
            ui.set_message(crate::tr!("Ойрын хурал алга.", "No meetings coming up.").into());
            ui.set_countdown_sub(SharedString::new());
            ui.set_later(model(Vec::new()));
        }
        Some(v) => {
            ui.set_message(SharedString::new());
            ui.set_compact_sub(v.countdown.clone().into());
            ui.set_meeting_title(v.title.into());
            ui.set_when_text(v.when.into());
            ui.set_countdown(v.countdown.into());
            ui.set_countdown_sub(v.countdown_sub.into());
            ui.set_countdown_color(rgb(v.color));
            ui.set_later(model(v.later.iter().map(|(t, w)| row(IDLE, t, w, SUB, TEXT, "")).collect()));
        }
    }
}

pub fn pulse(ui: &PulseWidget, data: &Data, log_reminder: bool) {
    if data.get("inbox").is_none() && data.get("notes").is_none() && data.get("logweek").is_none() {
        return;
    }
    ui.set_message(SharedString::new());
    let inbox = data.get("inbox");
    let inbox_n = inbox.map(|i| num(&i["total"]) as i64).unwrap_or(0);
    let overdue = inbox.map(|i| num(&i["overdueTotal"]) as i64).unwrap_or(0);
    let unread = data.get("notes").map(|n| num(&n["unread"]) as i64).unwrap_or(0);
    let log_w = data.get("logweek").map(|l| num(&l["total"]) as i64).unwrap_or(0);
    let log_t = data.get("logtoday").map(|l| num(&l["count"]) as i64).unwrap_or(0);
    let waiting = inbox_n + unread + overdue;
    ui.set_compact_title(crate::tr!("Мэдэгдэл ба лог", "Inbox & log").into());
    ui.set_compact_sub(if waiting > 0 { crate::tr!("{} хүлээгдэж буй", "{} waiting", waiting) } else { crate::tr!("цэвэр", "all clear") }.into());
    ui.set_compact_hot(waiting > 0);
    ui.set_head_sub(if waiting > 0 { crate::tr!("{} зүйл таныг хүлээж байна", "{} things are waiting on you", waiting) } else { crate::tr!("Юу ч хүлээгдээгүй", "Nothing waiting on you") }.into());
    ui.set_all_clear(waiting == 0);
    let count = |dot: u32, name: String, n: i64, color: u32, link: &str| {
        let mut r = row(dot, &name, &n.to_string(), color, TEXT, link);
        r.strong = true;
        r
    };
    let mut items = Vec::new();
    if inbox_n > 0 {
        items.push(count(ACCENT, crate::tr!("Шийдвэр хүлээж буй", "Need your decision"), inbox_n, TEXT, "/notifications"));
    }
    if unread > 0 {
        items.push(count(ACCENT, crate::tr!("Уншаагүй мэдэгдэл", "Unread messages"), unread, TEXT, "/notifications"));
    }
    if overdue > 0 {
        items.push(count(BAD, crate::tr!("Хугацаа хэтэрсэн ажил", "Overdue work"), overdue, BAD, "/items?mine=1&overdue=1"));
    }
    let mut logs = row(if log_w > 0 { GOOD } else { IDLE }, &crate::tr!("Энэ 7 хоногийн лог", "Dev logs this week"), &log_w.to_string(), SUB, TEXT, "/devlog");
    logs.hollow = log_w == 0;
    items.push(logs);
    ui.set_items(model(items));
    let now = Local::now();
    let work = now.weekday().num_days_from_monday() < 5;
    ui.set_warning(if log_reminder && work && log_t == 0 && now.hour() >= 14 { crate::tr!("Өнөөдөр лог бичээгүй байна", "No dev log today yet") } else { String::new() }.into());
    let notes: Vec<ListRow> = data
        .get("notes")
        .and_then(|n| n["notifications"].as_array())
        .map(|a| {
            a.iter()
                .take(3)
                .map(|nt| {
                    let mut txt = s(&nt["title"]);
                    if txt.is_empty() { txt = s(&nt["text"]); }
                    if txt.is_empty() { txt = s(&nt["message"]); }
                    let unread = nt["isRead"] == Value::Bool(false) || nt["read"] == Value::Bool(false) || nt["unread"] == Value::Bool(true);
                    row(if unread { ACCENT } else { IDLE }, &txt, "", SUB, TEXT, "/notifications")
                })
                .collect()
        })
        .unwrap_or_default();
    ui.set_notes(model(notes));
}

/// A work item's development status as the CRM writes it (Mongolian), in the chosen language.
pub fn status_text(st: &str) -> String {
    if !crate::i18n::en() {
        return st.to_string();
    }
    match st {
        "Дууссан" => "Done",
        "Эхлээгүй" => "Not started",
        "Хийгдэж буй" | "Хийгдэж байгаа" | "Хийгдэж байна" => "In progress",
        "Шинэ" => "New",
        "Хүлээгдэж буй" => "Waiting",
        "Тест" | "Тестлэж буй" => "Testing",
        other => other,
    }
    .to_string()
}

pub fn plan_status(code: &str) -> (String, String, u32) {
    let (mn, mh, en, eh, c) = match code {
        "D" => ("Ноорог", "Илгээгээгүй. Батлуулахаар илгээнэ үү.", "Draft", "Not sent yet. Send it for approval.", WARN),
        "S" => ("Илгээсэн", "Батлагдахыг хүлээж байна.", "Sent", "Waiting for approval.", ACCENT),
        "A" => ("Батлагдсан", "Энэ долоо хоног бэлэн.", "Approved", "All set for this week.", GOOD),
        "R" => ("Буцаагдсан", "Засаад дахин илгээнэ үү.", "Returned", "Fix it and send it again.", BAD),
        _ => ("Төлөвлөгөөгүй", "Энэ долоо хоногт төлөвлөгөө алга.", "No plan", "No plan for this week yet.", BAD),
    };
    if crate::i18n::en() { (en.into(), eh.into(), c) } else { (mn.into(), mh.into(), c) }
}

thread_local! {
    pub static ALIASES: std::cell::RefCell<std::collections::HashMap<String, String>> = std::cell::RefCell::new(std::collections::HashMap::new());
}

pub fn alias(id: &str, text: &str) -> String {
    ALIASES.with(|a| a.borrow().get(id).filter(|v| !v.is_empty()).cloned()).unwrap_or_else(|| short_name(text))
}

pub fn id_text(v: &Value) -> String {
    s(v)
}

thread_local! {
    static PAL: std::cell::Cell<[u32; 6]> = const { std::cell::Cell::new([TEXT, SUB, ACCENT, GOOD, WARN, BAD]) };
    static IDLE_C: std::cell::Cell<u32> = const { std::cell::Cell::new(IDLE) };
}

pub fn set_palette(p: &crate::themes::Palette) {
    PAL.with(|c| c.set([p.text & 0xFFFFFF, p.sub & 0xFFFFFF, p.accent & 0xFFFFFF, p.good & 0xFFFFFF, p.warn & 0xFFFFFF, p.bad & 0xFFFFFF]));
    IDLE_C.with(|c| c.set(p.idle & 0xFFFFFF));
}
