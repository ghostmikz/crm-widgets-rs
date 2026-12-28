use std::collections::HashMap;

use chrono::{Duration, Local, NaiveDateTime};
use serde_json::{json, Value};

use crate::crm::{Client, CrmError};
use crate::meetings::week_start;

/// Everything read from the CRM, by the name used in `fetch_all`.
pub const NAMES: [&str; 8] = ["goals", "plan", "plannext", "inbox", "notes", "logweek", "logtoday", "items"];

#[derive(Default, Clone)]
pub struct Data {
    pub values: HashMap<&'static str, Value>,
    /// When each value was read.
    pub at: HashMap<&'static str, NaiveDateTime>,
}

impl Data {
    pub fn get(&self, key: &str) -> Option<&Value> {
        self.values.get(key).filter(|v| !v.is_null())
    }

    pub fn insert(&mut self, key: &'static str, v: Value, at: NaiveDateTime) {
        self.values.insert(key, v);
        self.at.insert(key, at);
    }

    /// Drops what is no longer true by `now` (while the CRM can't be reached, or after a restart):
    /// today's log on a new day, this week's numbers in a new week, anything after a week.
    pub fn drop_old(&mut self, now: NaiveDateTime) {
        let at = &self.at;
        self.values.retain(|key, _| {
            let Some(t) = at.get(key) else { return true };
            let same_week = week_start(t.date()) == week_start(now.date());
            now - *t <= Duration::days(7)
                && match *key {
                    "logtoday" => t.date() == now.date(),
                    "goals" | "plan" | "logweek" => same_week,
                    _ => true,
                }
        });
        // How much of the month had gone that day; without it the widget works it out itself.
        if at.get("inbox").is_some_and(|t| t.date() != now.date()) {
            if let Some(m) = self.values.get_mut("inbox").and_then(|i| i.get_mut("monthElapsed")) {
                *m = Value::Null;
            }
        }
        let values = &self.values;
        self.at.retain(|k, _| values.contains_key(k));
    }

    fn line_mut(&mut self, date: &str, line: &str) -> Option<&mut Value> {
        let days = self.values.get_mut("goals")?["days"].as_array_mut()?;
        days.iter_mut()
            .filter(|d| d["date"].as_str() == Some(date))
            .flat_map(|d| d["lines"].as_array_mut().into_iter().flatten())
            .find(|l| id_str(&l["id"]).as_deref() == Some(line))
    }
}

/// Status changes shown right away but not yet accepted by the CRM. If the CRM never takes one,
/// the widget goes back to the status the CRM has.
#[derive(Default)]
pub struct Unsaved {
    changes: HashMap<String, Change>,
}

struct Change {
    date: String,
    /// The CRM's status, and the one shown.
    saved: String,
    shown: String,
    /// Writes still on their way (the same line can be changed again meanwhile).
    waiting: u32,
}

impl Unsaved {
    pub fn is_empty(&self) -> bool {
        self.changes.is_empty()
    }

    /// Shows a new status and remembers the CRM's own one.
    pub fn start(&mut self, data: &mut Data, date: &str, line: &str, code: &str) {
        let Some(l) = data.line_mut(date, line) else { return };
        let before = l["status"].as_str().unwrap_or("").to_string();
        l["status"] = code.into();
        let c = self.changes.entry(line.to_string()).or_insert(Change { date: date.into(), saved: before, shown: String::new(), waiting: 0 });
        c.shown = code.into();
        c.waiting += 1;
    }

    /// One write ended. `accepted`: the status the CRM took, or None if it did not.
    pub fn finish(&mut self, data: &mut Data, line: &str, accepted: Option<&str>) {
        let Some(c) = self.changes.get_mut(line) else { return };
        c.waiting = c.waiting.saturating_sub(1);
        if let Some(code) = accepted {
            c.saved = code.into();
        }
        if c.waiting > 0 {
            return;
        }
        if let Some(c) = self.changes.remove(line) {
            if c.saved != c.shown {
                if let Some(l) = data.line_mut(&c.date, line) {
                    l["status"] = c.saved.into();
                }
            }
        }
    }

    /// Fresh goals came in while writes are on their way: they hold the CRM's statuses.
    pub fn refreshed(&mut self, data: &mut Data) {
        for (line, c) in &mut self.changes {
            if let Some(l) = data.line_mut(&c.date, line) {
                c.saved = l["status"].as_str().unwrap_or("").to_string();
                l["status"] = c.shown.as_str().into();
            }
        }
    }
}

/// Seconds until the next refresh. After `fails` tries in a row that could not reach the CRM it
/// tries again sooner: 30 s, 1, 2, 4 minutes, but never less often than the usual refresh.
pub fn next_try(every: u64, fails: u32) -> u64 {
    match fails {
        0 => every,
        n => every.min(30 << (n - 1).min(10)),
    }
}

pub struct Outcome {
    pub data: HashMap<&'static str, Value>,
    pub failed: HashMap<&'static str, String>,
    pub emp_id: Option<String>,
    /// The CRM stopped answering partway through.
    pub cut_off: bool,
}

fn id_str(v: &Value) -> Option<String> {
    match v {
        Value::String(s) => Some(s.clone()),
        Value::Number(n) => Some(n.to_string()),
        _ => None,
    }
}

pub fn fetch_all(client: &mut Client, emp_id: Option<String>) -> Result<Outcome, CrmError> {
    let now = Local::now().date_naive();
    let ws = week_start(now);
    let iso = |d: chrono::NaiveDate| d.format("%Y-%m-%d").to_string();
    let mut calls: Vec<(&'static str, &'static str, Value)> = vec![
        ("goals", "get_daily_goals", json!({ "date": iso(ws), "to": iso(ws + Duration::days(6)) })),
        ("plan", "get_planning_context", json!({})),
        ("plannext", "get_planning_context", json!({ "week": iso(ws + Duration::days(7)) })),
        ("inbox", "get_my_inbox", json!({})),
        ("notes", "list_notifications", json!({ "box": "inbox", "limit": 20 })),
        ("logweek", "get_dev_log_summary", json!({ "weekStart": iso(ws) })),
        ("logtoday", "list_dev_log", json!({ "from": iso(now), "to": iso(now), "take": 50 })),
    ];
    let mut out = Outcome { data: HashMap::new(), failed: HashMap::new(), emp_id, cut_off: false };
    let mut first_err = None;
    let mut fatal = false;
    let mut run = |calls: Vec<(&'static str, &'static str, Value)>, out: &mut Outcome| {
        for (key, tool, args) in calls {
            if fatal {
                out.failed.insert(key, "skipped".into());
                continue;
            }
            match client.call(tool, args) {
                Ok(v) => {
                    out.data.insert(key, v);
                }
                Err(e) => {
                    out.failed.insert(key, format!("{e:?}"));
                    out.cut_off |= matches!(e, CrmError::Net(_));
                    if matches!(e, CrmError::Net(_) | CrmError::Key | CrmError::Cert) {
                        fatal = true;
                    }
                    if first_err.is_none() {
                        first_err = Some(e);
                    }
                }
            }
        }
    };
    if let Some(id) = out.emp_id.clone() {
        calls.push(("items", "search_work_items", json!({ "developerEmployeeId": id, "limit": 100 })));
    }
    run(calls, &mut out);
    if out.emp_id.is_none() {
        if let Some(id) = out.data.get("goals").and_then(|g| id_str(&g["employee"]["id"])) {
            out.emp_id = Some(id.clone());
            run(vec![("items", "search_work_items", json!({ "developerEmployeeId": id, "limit": 100 }))], &mut out);
        }
    }
    if out.emp_id.is_none() {
        // Without the employee there is no goal list to read; say so instead of loading forever.
        out.failed.insert("items", "no employee id".into());
    }
    if out.data.is_empty() {
        return Err(first_err.unwrap_or(CrmError::Other("no data".into())));
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn t(s: &str) -> NaiveDateTime {
        NaiveDateTime::parse_from_str(s, "%Y-%m-%d %H:%M").unwrap()
    }

    fn all(at: &str) -> Data {
        let mut d = Data::default();
        for n in NAMES {
            d.insert(n, json!({ "monthElapsed": 0.5 }), t(at));
        }
        d
    }

    fn left(at: &str, now: &str) -> Vec<&'static str> {
        let mut d = all(at);
        d.drop_old(t(now));
        assert_eq!(d.values.len(), d.at.len());
        NAMES.into_iter().filter(|n| d.values.contains_key(n)).collect()
    }

    #[test]
    fn old_data_is_dropped_when_it_stops_being_true() {
        // 2026-12-28 is a Monday.
        assert_eq!(left("2026-12-28 09:00", "2026-12-28 23:00"), NAMES.to_vec());
        assert_eq!(left("2026-12-28 09:00", "2026-12-29 09:00"), ["goals", "plan", "plannext", "inbox", "notes", "logweek", "items"]);
        // Friday's data on Monday: next week's plan still has this week's meetings.
        assert_eq!(left("2026-12-25 17:00", "2026-12-28 09:00"), ["plannext", "inbox", "notes", "items"]);
        assert!(left("2026-12-20 09:00", "2026-12-28 09:00").is_empty());
    }

    #[test]
    fn share_of_the_month_gone_is_only_kept_for_the_same_day() {
        let mut d = all("2026-12-28 09:00");
        d.drop_old(t("2026-12-28 18:00"));
        assert_eq!(d.get("inbox").unwrap()["monthElapsed"], 0.5);
        d.drop_old(t("2026-12-29 09:00"));
        assert!(d.get("inbox").unwrap()["monthElapsed"].is_null());
    }

    fn goals(status: &str) -> Value {
        json!({ "days": [{ "date": "2026-12-28", "lines": [{ "id": 5, "status": status }, { "id": 6, "status": "N" }] }] })
    }

    fn with_goals(status: &str) -> Data {
        let mut d = Data::default();
        d.insert("goals", goals(status), t("2026-12-28 09:00"));
        d
    }

    fn status(d: &mut Data) -> String {
        d.line_mut("2026-12-28", "5").unwrap()["status"].as_str().unwrap().to_string()
    }

    #[test]
    fn a_status_the_crm_did_not_take_is_undone() {
        let (mut d, mut u) = (with_goals("N"), Unsaved::default());
        u.start(&mut d, "2026-12-28", "5", "D");
        assert_eq!((status(&mut d).as_str(), u.is_empty()), ("D", false));
        u.finish(&mut d, "5", None);
        assert_eq!((status(&mut d).as_str(), u.is_empty()), ("N", true));

        u.start(&mut d, "2026-12-28", "5", "D");
        u.finish(&mut d, "5", Some("D"));
        assert_eq!((status(&mut d).as_str(), u.is_empty()), ("D", true));
    }

    #[test]
    fn two_quick_changes_end_on_the_last_one_the_crm_took() {
        for (first, second, end) in [(None, None, "N"), (Some("D"), None, "D"), (None, Some("P"), "P"), (Some("D"), Some("P"), "P")] {
            let (mut d, mut u) = (with_goals("N"), Unsaved::default());
            u.start(&mut d, "2026-12-28", "5", "D");
            u.start(&mut d, "2026-12-28", "5", "P");
            u.finish(&mut d, "5", first);
            assert_eq!(status(&mut d), "P", "still waiting for the second");
            u.finish(&mut d, "5", second);
            assert_eq!(status(&mut d), end);
        }
    }

    #[test]
    fn a_refresh_meanwhile_keeps_the_new_status_and_learns_the_crms() {
        let (mut d, mut u) = (with_goals("N"), Unsaved::default());
        u.start(&mut d, "2026-12-28", "5", "D");
        d.insert("goals", goals("X"), t("2026-12-28 09:05"));
        u.refreshed(&mut d);
        assert_eq!(status(&mut d), "D");
        u.finish(&mut d, "5", None);
        assert_eq!(status(&mut d), "X");
    }

    #[test]
    fn retries_come_sooner_but_never_later_than_usual() {
        assert_eq!([0, 1, 2, 3, 4, 5, 60].map(|n| next_try(300, n)), [300, 30, 60, 120, 240, 300, 300]);
        assert_eq!([0, 1, 2, 3, 4].map(|n| next_try(120, n)), [120, 30, 60, 120, 120]);
    }
}
