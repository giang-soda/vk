//! SQLite storage. All SQL of the app is in this folder:
//! - `schema`: opening the file, base tables, upgrades and backups
//! - `guarantee`: reading, saving, deleting and restoring guarantees
//! - `list`: filters, sorting, paging and totals of the list
//! - `reminder`: reminder schedule, status of emails and of the reminder window
//! - `settings`: settings
//! - `category`: categories and the values selected on guarantees
//!
//! Table and column names and status codes are Vietnamese because files of released versions use
//! them. Main tables: `bao_lanh` guarantees, `luu_tru` deleted guarantees, `nhac` reminders,
//! `cai_dat` settings, `danh_muc` categories.

pub mod category;
mod guarantee;
mod list;
mod reminder;
mod schema;
mod settings;
#[cfg(test)]
pub mod tests;

pub use guarantee::*;
pub use list::*;
pub use reminder::*;
pub use schema::*;
pub use settings::*;

use chrono::{Local, NaiveDate};
use serde::{Deserialize, Serialize};

pub type AppResult<T> = Result<T, String>;

pub fn err_str(e: impl std::fmt::Display) -> String {
    e.to_string()
}

pub const DATETIME_FORMAT: &str = "%Y-%m-%dT%H:%M";

/// Current local time. Strings in this format sort chronologically.
pub fn now_text() -> String {
    Local::now().format(DATETIME_FORMAT).to_string()
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Guarantee {
    pub id: i64,
    pub contract_no: String,
    pub customer: String,
    pub project: String,
    /// Selected values by category key, for example "loai_bao_lanh".
    pub categories: category::GuaranteeCategories,
    pub bank: String,
    pub guarantee_no: String,
    pub issue_date: Option<String>,
    pub amount: i64,
    /// In percent: 10.0 is 10%.
    pub deposit_rate: f64,
    pub expiry_date: String,
    pub needs_renewal: bool,
    /// Date and time shown as "Ngày nhắc gia hạn": computed from the reminders when reading, ignored when saving.
    pub next_reminder_at: Option<String>,
    pub note: String,
    pub emails: Vec<String>,
    pub reminders: Vec<Reminder>,
    /// Only set on deleted guarantees.
    pub deleted_at: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Reminder {
    pub id: i64,
    // Aliases: keys of the JSON stored in the `luu_tru.nhac` column.
    #[serde(alias = "thoi_diem")]
    pub remind_at: String,
    #[serde(alias = "mail_tt")]
    pub mail_status: String,
    #[serde(alias = "mail_loi")]
    pub mail_error: Option<String>,
    #[serde(alias = "dialog_tt")]
    pub dialog_status: String,
}

/// A reminder together with its guarantee.
#[derive(Debug, Clone, Serialize)]
pub struct DueReminder {
    pub id: i64,
    pub attempts: i64,
    pub days_left: i64,
    pub guarantee: Guarantee,
}

pub fn parse_date(s: &str) -> AppResult<NaiveDate> {
    NaiveDate::parse_from_str(s, "%Y-%m-%d").map_err(|_| format!("Ngày không hợp lệ: {s}"))
}
