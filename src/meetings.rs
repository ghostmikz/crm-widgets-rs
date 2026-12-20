use chrono::{Datelike, Duration, Local, NaiveDate, NaiveDateTime, NaiveTime};
use serde_json::Value;

const DAY_FULL: [&str; 7] = ["Ням", "Даваа", "Мягмар", "Лхагва", "Пүрэв", "Баасан", "Бямба"];
const DAY_EN: [&str; 7] = ["Sun", "Mon", "Tue", "Wed", "Thu", "Fri", "Sat"];

#[derive(Clone, Debug)]
pub struct Meeting {
    pub title: String,
    pub start: NaiveDateTime,
    pub end: NaiveDateTime,
    pub hours: f64,
}

pub fn week_start(d: NaiveDate) -> NaiveDate {
    d - Duration::days(d.weekday().num_days_from_monday() as i64)
}

fn employee<'a>(plan: &'a Value, emp_id: Option<&str>) -> Option<&'a Value> {
    let emps = plan["employees"].as_array()?;
    match emp_id {
        // A known id that is not in the list: show nobody's meetings rather than someone else's.
        Some(id) => emps.iter().find(|e| id_str(&e["id"]).as_deref() == Some(id)),
        None => emps.first(),
    }
}

fn id_str(v: &Value) -> Option<String> {
    match v {
        Value::String(s) => Some(s.clone()),
        Value::Number(n) => Some(n.to_string()),
        _ => None,
    }
}

pub fn from_plans(plans: &[&Value], emp_id: Option<&str>) -> Vec<Meeting> {
    let mut seen = std::collections::HashSet::new();
    let mut out = Vec::new();
    for plan in plans {
        let Some(emp) = employee(plan, emp_id) else { continue };
        let Some(list) = emp["recurringThisWeek"].as_array() else { continue };
        for m in list {
            let (Some(date), title) = (m["date"].as_str(), m["title"].as_str().unwrap_or("")) else { continue };
            let st = m["startTime"].as_str().unwrap_or("09:00");
            if !seen.insert(format!("{date}|{st}|{title}")) {
                continue;
            }
            let (Ok(d), Ok(t)) = (NaiveDate::parse_from_str(date, "%Y-%m-%d"), NaiveTime::parse_from_str(st, "%H:%M")) else { continue };
            let hours = match &m["hours"] {
                Value::Number(n) => n.as_f64().unwrap_or(0.0),
                Value::String(s) => s.trim().parse().unwrap_or(0.0),
                _ => 0.0,
            };
            // No length given: count it as 15 minutes so it shows as "Now" instead of vanishing.
            let hours = if hours > 0.0 { hours } else { 0.25 };
            let start = d.and_time(t);
            out.push(Meeting { title: title.to_string(), start, end: start + Duration::minutes((hours * 60.0).round() as i64), hours });
        }
    }
    out.sort_by_key(|m| m.start);
    out
}

pub fn format_when(t: NaiveDateTime, now: NaiveDateTime) -> String {
    let hm = t.format("%H:%M");
    if t.date() == now.date() {
        crate::tr!("Өнөөдөр {}", "Today {}", hm)
    } else if t.date() == now.date() + Duration::days(1) {
        crate::tr!("Маргааш {}", "Tomorrow {}", hm)
    } else {
        let d = t.weekday().num_days_from_sunday() as usize;
        crate::tr!("{} {}", "{} {}", if crate::i18n::en() { DAY_EN[d] } else { DAY_FULL[d] }, hm)
    }
}

pub fn format_span(s: Duration) -> String {
    let m = (s.num_seconds() as f64 / 60.0).ceil() as i64;
    let (um, uh, ud) = if crate::i18n::en() { ("min", "h", "d") } else { ("мин", "ц", "хоног") };
    if m < 60 {
        return format!("{m} {um}");
    }
    let (h, r) = (m / 60, m % 60);
    if h < 24 {
        return if r == 0 { format!("{h} {uh}") } else { format!("{h} {uh} {r} {um}") };
    }
    format!("{} {ud} {} {uh}", h / 24, h % 24)
}

pub fn format_hours(h: f64) -> String {
    let s = format!("{h:.1}");
    crate::tr!("{} ц", "{}h", s.trim_end_matches(".0"))
}

pub struct View {
    pub title: String,
    pub when: String,
    pub countdown: String,
    pub countdown_sub: String,
    pub color: u32,
    pub later: Vec<(String, String)>,
}

pub fn view(meetings: &[Meeting], remind_min: i64) -> Option<View> {
    let now = Local::now().naive_local();
    let upcoming: Vec<&Meeting> = meetings.iter().filter(|m| m.end > now).collect();
    let m = upcoming.first()?;
    let when = format!("{} – {}, {}", format_when(m.start, now), m.end.format("%H:%M"), format_hours(m.hours));
    let (countdown, sub, color);
    if m.start <= now {
        countdown = crate::tr!("Одоо", "Now");
        sub = crate::tr!("{}-н дараа дуусна", "ends in {}", format_span(m.end - now));
        color = 0x2E9E5B;
    } else {
        let span = m.start - now;
        if span.num_hours() >= 24 {
            countdown = format_when(m.start, now);
            sub = crate::tr!("дараагийн хурал", "next meeting");
        } else {
            countdown = crate::tr!("{}-н дараа", "in {}", format_span(span));
            sub = crate::tr!("{} эхэлнэ", "starts {}", format_when(m.start, now));
        }
        color = if span.num_minutes() <= remind_min { 0xE08A1E } else { 0x1F5FD6 };
    }
    let later = upcoming.iter().skip(1).take(4).map(|x| (x.title.clone(), format_when(x.start, now))).collect();
    Some(View { title: m.title.clone(), when, countdown, countdown_sub: sub, color, later })
}
