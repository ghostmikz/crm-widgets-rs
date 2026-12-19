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
    pub widgets: BTreeMap<String, WidgetPrefs>,
}

impl Default for Prefs {
    fn default() -> Self {
        Prefs { show_done: false, refresh_min: 5, locked: false, manual: false, widgets: BTreeMap::new() }
    }
}

impl Prefs {
    fn path(dir: &PathBuf) -> PathBuf {
        dir.join("state-rs.json")
    }

    pub fn load(dir: &PathBuf) -> Prefs {
        std::fs::read_to_string(Self::path(dir)).ok().and_then(|s| serde_json::from_str(&s).ok()).unwrap_or_default()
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
