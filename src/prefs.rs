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

    /// Reads the settings. A value that can't be read only loses that value (it falls back to
    /// its default); a file that isn't JSON at all is kept as state-rs.bad.json.
    pub fn load(dir: &PathBuf) -> Prefs {
        let Ok(text) = std::fs::read_to_string(Self::path(dir)) else { return Prefs::default() };
        let mut p = match serde_json::from_str::<serde_json::Value>(text.trim_start_matches('\u{feff}')) {
            Ok(serde_json::Value::Object(map)) => match serde_json::from_value::<Prefs>(serde_json::Value::Object(map.clone())) {
                Ok(p) => p,
                Err(_) => {
                    let good: serde_json::Map<String, serde_json::Value> = map
                        .into_iter()
                        .filter(|(k, v)| serde_json::from_value::<Prefs>(serde_json::json!({ k.as_str(): v })).is_ok())
                        .collect();
                    serde_json::from_value(serde_json::Value::Object(good)).unwrap_or_default()
                }
            },
            _ => {
                let _ = std::fs::rename(Self::path(dir), dir.join("state-rs.bad.json"));
                Prefs::default()
            }
        };
        p.tidy();
        p
    }

    /// Brings hand-edited or old values back to ones the app offers.
    fn tidy(&mut self) {
        fn nearest<T: Copy + Into<i64>>(v: T, allowed: &[T]) -> T {
            *allowed.iter().min_by_key(|a| ((**a).into() - v.into()).abs()).unwrap()
        }
        self.size = nearest(self.size, &[85, 100, 120]);
        self.opacity = nearest(self.opacity, &[100, 90, 75]);
        self.meeting_min = nearest(self.meeting_min, &[5, 10, 15]);
        self.refresh_min = nearest(self.refresh_min.min(60) as i64, &[2, 5, 10, 15]) as u64;
        if !["desktop", "normal", "top"].contains(&self.layer.as_str()) {
            self.layer = "desktop".into();
        }
        if !["top-right", "top-left", "bottom-right", "bottom-left"].contains(&self.corner.as_str()) {
            self.corner = "top-right".into();
        }
        if !crate::themes::NAMES.contains(&self.theme.as_str()) {
            self.theme = "Ocean".into();
        }
        if self.lang != "en" {
            self.lang = "mn".into();
        }
    }

    /// Writes a new file and swaps it in, so a crash or power cut mid-write can't leave a
    /// half-written settings file.
    pub fn save(&self, dir: &PathBuf) {
        let _ = std::fs::create_dir_all(dir);
        if let Ok(s) = serde_json::to_string_pretty(self) {
            let tmp = dir.join("state-rs.json.tmp");
            if std::fs::write(&tmp, s).is_ok() {
                let _ = std::fs::rename(&tmp, Self::path(dir));
            }
        }
    }

    pub fn widget(&mut self, i: usize) -> &mut WidgetPrefs {
        self.widgets.entry(IDS[i].to_string()).or_default()
    }

    pub fn get(&self, i: usize) -> WidgetPrefs {
        self.widgets.get(IDS[i]).cloned().unwrap_or_default()
    }
}
