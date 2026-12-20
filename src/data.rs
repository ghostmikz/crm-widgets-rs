use std::collections::HashMap;

use chrono::{Duration, Local};
use serde_json::{json, Value};

use crate::crm::{Client, CrmError};
use crate::meetings::week_start;

#[derive(Default, Clone)]
pub struct Data {
    pub values: HashMap<&'static str, Value>,
}

impl Data {
    pub fn get(&self, key: &str) -> Option<&Value> {
        self.values.get(key).filter(|v| !v.is_null())
    }
}

pub struct Outcome {
    pub data: HashMap<&'static str, Value>,
    pub failed: HashMap<&'static str, String>,
    pub emp_id: Option<String>,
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
    let mut out = Outcome { data: HashMap::new(), failed: HashMap::new(), emp_id };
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
