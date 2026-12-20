use std::collections::BTreeMap;
use std::path::PathBuf;

use serde::{Deserialize, Serialize};

pub const IDS: [&str; 5] = ["month", "today", "week", "next", "pulse"];

#[derive(Serialize, Deserialize, Clone, Default)]
#[serde(default)]
pub struct WidgetPrefs {
    pub hidden: bool,
    pub compact: bool,
    pub x: Option<i32>,
    pub y: Option<i32>,
}

#[derive(Serialize, Deserialize, Clone)]
#[serde(default)]
pub struct Prefs {
    pub show_done: bool,
    pub refresh_min: u64,
    pub locked: bool,
    pub manual: bool,
    pub lang: String,
    pub theme: String,
    pub opacity: u8,
    pub layer: String,
    pub alerts: bool,
    pub size: u8,
    pub ca_path: Option<String>,
    pub widgets: BTreeMap<String, WidgetPrefs>,
    /// Which alerts to show (all need `alerts` on).
    pub alert_messages: bool,
    pub alert_plan: bool,
    pub alert_goals: bool,
    pub alert_meetings: bool,
    /// Minutes before a meeting to remind.
    pub meeting_min: i64,
    /// "No dev log today" in Inbox & log.
    pub log_reminder: bool,
    /// Where Arrange lines the widgets up: top-right, top-left, bottom-right, bottom-left.
    pub corner: String,
}

impl Default for Prefs {
    fn default() -> Self {
        Prefs { show_done: false, refresh_min: 5, locked: false, manual: false, lang: "mn".into(), theme: "Ocean".into(), opacity: 100, layer: "desktop".into(), alerts: true, size: 100, ca_path: None, widgets: BTreeMap::new(),
            alert_messages: true, alert_plan: true, alert_goals: true, alert_meetings: true, meeting_min: 10, log_reminder: true, corner: "top-right".into() }
    }
}

impl Prefs {
    fn path(dir: &PathBuf) -> PathBuf {
        dir.join("state-rs.json")
    }

    pub fn load(dir: &PathBuf) -> Prefs {
        let Ok(text) = std::fs::read_to_string(Self::path(dir)) else { return Prefs::default() };
        match serde_json::from_str(text.trim_start_matches('\u{feff}')) {
            Ok(p) => p,
            Err(_) => {
                let _ = std::fs::rename(Self::path(dir), dir.join("state-rs.bad.json"));
                Prefs::default()
            }
        }
    }

    pub fn save(&self, dir: &PathBuf) {
        let _ = std::fs::create_dir_all(dir);
        if let Ok(s) = serde_json::to_string_pretty(self) {
            let _ = std::fs::write(Self::path(dir), s);
        }
    }

    pub fn widget(&mut self, i: usize) -> &mut WidgetPrefs {
        self.widgets.entry(IDS[i].to_string()).or_default()
    }

    pub fn get(&self, i: usize) -> WidgetPrefs {
        self.widgets.get(IDS[i]).cloned().unwrap_or_default()
    }
}
