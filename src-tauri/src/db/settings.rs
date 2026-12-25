//! Settings (`cai_dat`).

use super::{err_str, AppResult};
use rusqlite::{params, Connection, OptionalExtension};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Settings {
    pub smtp_host: String,
    pub smtp_port: u16,
    pub sender_email: String,
    pub sender_name: String,
    pub recipients: Vec<String>,
    /// "dmy", "mdy" or "ymd".
    pub date_format: String,
    pub start_with_windows: bool,
    /// Task Scheduler reopens the app if it is closed. Settings saved by old releases do not have this.
    #[serde(default = "default_true")]
    pub auto_relaunch: bool,
    /// Only tells the UI whether a password is saved; the password itself is never returned.
    #[serde(default)]
    pub has_password: bool,
}

fn default_true() -> bool {
    true
}

pub fn get_setting(c: &Connection, key: &str) -> AppResult<Option<String>> {
    c.query_row("SELECT gia_tri FROM cai_dat WHERE khoa=?1", [key], |r| {
        r.get(0)
    })
    .optional()
    .map_err(err_str)
}

pub fn set_setting(c: &Connection, key: &str, value: &str) -> AppResult<()> {
    c.execute(
        "INSERT INTO cai_dat VALUES (?1,?2)
         ON CONFLICT (khoa) DO UPDATE SET gia_tri=excluded.gia_tri",
        params![key, value],
    )
    .map(|_| ())
    .map_err(err_str)
}

/// Settings are stored with the key names of the first releases, so files stay readable both ways:
/// (stored key, field name).
const STORED_SETTINGS_KEYS: [(&str, &str); 7] = [
    ("email_gui", "sender_email"),
    ("ten_gui", "sender_name"),
    ("email_nhan", "recipients"),
    ("dinh_dang_ngay", "date_format"),
    ("tu_khoi_dong", "start_with_windows"),
    ("tu_mo_lai", "auto_relaunch"),
    ("co_mat_khau", "has_password"),
];

fn rename_key(v: &mut serde_json::Value, from: &str, to: &str) {
    if let Some(o) = v.as_object_mut() {
        if let Some(x) = o.remove(from) {
            o.insert(to.into(), x);
        }
    }
}

pub fn load_settings(c: &Connection) -> AppResult<Settings> {
    if let Some(s) = get_setting(c, "cau_hinh")? {
        let mut v: serde_json::Value = serde_json::from_str(&s).map_err(err_str)?;
        for (stored, field) in STORED_SETTINGS_KEYS {
            rename_key(&mut v, stored, field);
        }
        return serde_json::from_value(v).map_err(err_str);
    }
    Ok(Settings {
        smtp_host: "smtp.gmail.com".into(),
        smtp_port: 587,
        sender_email: String::new(),
        sender_name: "Nhắc hạn thư bảo lãnh".into(),
        recipients: vec![],
        date_format: "dmy".into(),
        start_with_windows: true,
        auto_relaunch: true,
        has_password: false,
    })
}

pub fn store_settings(c: &Connection, h: &Settings) -> AppResult<()> {
    let mut v = serde_json::to_value(h).map_err(err_str)?;
    for (stored, field) in STORED_SETTINGS_KEYS {
        rename_key(&mut v, field, stored);
    }
    set_setting(c, "cau_hinh", &v.to_string())
}
