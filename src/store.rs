//! The last data read from the CRM, kept on disk so the widgets have something to show when the
//! app starts and the CRM can't be reached. Encrypted for this Windows user, like the token.

use std::collections::HashMap;
use std::path::Path;

use chrono::{DateTime, NaiveDateTime};
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::data::{Data, NAMES};
use crate::win;

const FILE: &str = "last-data.dat";

#[derive(Serialize, Deserialize)]
struct Saved {
    /// Which token read this (see `key_id`): another person's data is never shown.
    key_id: String,
    emp_id: Option<String>,
    at: i64,
    /// Name -> when it was read, and the CRM's answer. Times are local, in seconds.
    values: HashMap<String, (i64, Value)>,
}

fn seconds(t: NaiveDateTime) -> i64 {
    t.and_utc().timestamp()
}

fn time(s: i64) -> NaiveDateTime {
    DateTime::from_timestamp(s, 0).unwrap_or_default().naive_utc()
}

pub struct Loaded {
    pub data: Data,
    pub emp_id: Option<String>,
    pub at: NaiveDateTime,
}

/// A short stand-in for a token, to tell two apart without keeping the token itself.
pub fn key_id(key: &str) -> String {
    let h = key.trim().trim_start_matches("Bearer ").trim().bytes().fold(0xcbf29ce484222325u64, |h, b| (h ^ b as u64).wrapping_mul(0x100000001b3));
    format!("{h:016x}")
}

pub fn save(dir: &Path, key_id: &str, emp_id: Option<&str>, data: &Data, at: NaiveDateTime) -> bool {
    let values = data.values.iter().map(|(k, v)| (k.to_string(), (seconds(data.at.get(k).copied().unwrap_or(at)), v.clone()))).collect();
    let saved = Saved { key_id: key_id.into(), emp_id: emp_id.map(str::to_string), at: seconds(at), values };
    let Some(bytes) = serde_json::to_vec(&saved).ok().and_then(|j| win::protect(&j)) else { return false };
    // A new file swapped in, so a crash mid-write can't leave half a file.
    let tmp = dir.join(format!("{FILE}.tmp"));
    std::fs::write(&tmp, bytes).is_ok() && std::fs::rename(&tmp, dir.join(FILE)).is_ok()
}

/// What was saved with this token, without the parts that are out of date by `now`.
pub fn load(dir: &Path, key_id: &str, now: NaiveDateTime) -> Option<Loaded> {
    let bytes = win::unprotect(&std::fs::read(dir.join(FILE)).ok()?)?;
    let mut saved: Saved = serde_json::from_slice(&bytes).ok()?;
    if saved.key_id != key_id {
        return None;
    }
    let mut data = Data::default();
    for name in NAMES {
        if let Some((at, v)) = saved.values.remove(name) {
            data.insert(name, v, time(at));
        }
    }
    data.drop_old(now);
    if data.values.is_empty() {
        return None;
    }
    Some(Loaded { data, emp_id: saved.emp_id, at: time(saved.at) })
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn t(s: &str) -> NaiveDateTime {
        NaiveDateTime::parse_from_str(s, "%Y-%m-%d %H:%M").unwrap()
    }

    #[test]
    fn saved_data_comes_back_only_for_the_same_token() {
        let dir = std::env::temp_dir().join(format!("crmw-store-test-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let mut d = Data::default();
        d.insert("items", json!({ "items": [{ "description": "Нууц зорилт" }] }), t("2026-12-28 09:00"));
        assert!(save(&dir, &key_id("rlc_one"), Some("7"), &d, t("2026-12-28 09:00")));

        // Not readable as plain text on disk.
        let raw = std::fs::read(dir.join(FILE)).unwrap();
        assert!(!String::from_utf8_lossy(&raw).contains("items"));

        let got = load(&dir, &key_id("Bearer rlc_one "), t("2026-12-28 10:00")).expect("same token");
        assert_eq!(got.data.get("items"), d.get("items"));
        assert_eq!((got.emp_id.as_deref(), got.at), (Some("7"), t("2026-12-28 09:00")));
        assert!(load(&dir, &key_id("rlc_two"), t("2026-12-28 10:00")).is_none(), "another token");
        assert!(load(&dir, &key_id("rlc_one"), t("2027-01-10 10:00")).is_none(), "too old");

        std::fs::write(dir.join(FILE), b"broken").unwrap();
        assert!(load(&dir, &key_id("rlc_one"), t("2026-12-28 10:00")).is_none(), "damaged file");
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
