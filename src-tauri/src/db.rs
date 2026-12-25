//! SQLite storage: guarantees, reminders and settings.
//!
//! Table and column names and status codes are Vietnamese because files of released versions use
//! them. Main tables: `bao_lanh` guarantees, `luu_tru` deleted guarantees, `nhac` reminders,
//! `cai_dat` settings, `danh_muc` categories.

use crate::category;
use chrono::{Duration, Local, NaiveDate, NaiveDateTime};
use rusqlite::functions::FunctionFlags;
use rusqlite::types::Value;
use rusqlite::{params, params_from_iter, Connection, OptionalExtension, Row};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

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

/// Schema version, stored in the file's `user_version`. To change the schema, increase it and add a
/// step to `migrate`; each file goes through each step only once.
const SCHEMA_VERSION: i64 = 1;

pub fn open_db(path: &std::path::Path) -> AppResult<Connection> {
    let c = Connection::open(path).map_err(err_str)?;
    let v = schema_version(&c)?;
    let has_data: bool =
        c.query_row("SELECT EXISTS (SELECT 1 FROM sqlite_master WHERE name='bao_lanh')", [], |r| r.get(0)).map_err(err_str)?;
    if v < SCHEMA_VERSION && has_data {
        // Do not overwrite the backup of a previous upgrade.
        let file_name = format!("du-lieu-truoc-nang-cap-{}.db", Local::now().format("%Y%m%d-%H%M%S"));
        let backup = path.with_file_name(file_name);
        c.execute("VACUUM INTO ?1", [backup.to_string_lossy()])
            .map_err(|e| format!("Không sao lưu được dữ liệu trước khi nâng cấp: {e}"))?;
    }
    init_schema(&c)?;
    Ok(c)
}

fn schema_version(c: &Connection) -> AppResult<i64> {
    c.query_row("PRAGMA user_version", [], |r| r.get(0)).map_err(err_str)
}

/// Prepares the connection and upgrades old files if needed.
pub fn init_schema(c: &Connection) -> AppResult<()> {
    c.create_scalar_function(
        "bo_dau",
        1,
        FunctionFlags::SQLITE_UTF8 | FunctionFlags::SQLITE_DETERMINISTIC,
        |x| Ok(crate::excel::simplify(&x.get::<Option<String>>(0)?.unwrap_or_default())),
    )
    .map_err(err_str)?;
    c.execute_batch("PRAGMA foreign_keys = ON;").map_err(err_str)?;
    migrate(c)?;
    category::seed_new_categories(c)
}

/// The whole upgrade is one transaction: if it fails halfway the file is left unchanged.
fn migrate(c: &Connection) -> AppResult<()> {
    let v = schema_version(c)?;
    if v > SCHEMA_VERSION {
        return Err("Dữ liệu được tạo bởi phiên bản ứng dụng mới hơn. Hãy cài bản mới nhất.".into());
    }
    if v == SCHEMA_VERSION {
        return Ok(());
    }
    let tx = c.unchecked_transaction().map_err(err_str)?;
    if v < 1 {
        create_base_tables(&tx)?;
        category::migrate_v1(&tx)?;
    }
    tx.pragma_update(None, "user_version", SCHEMA_VERSION).map_err(err_str)?;
    tx.commit().map_err(err_str)
}

/// Schema from before versioning. Kept as is so that new and old files follow the same path.
pub fn create_base_tables(c: &Connection) -> AppResult<()> {
    // mail_tt:   cho | da_gui | loi | that_bai | gop | bo_qua
    // dialog_tt: cho | dang_hien | nhac_lai | da_xem | gop | bo_qua
    c.execute_batch(
        "         CREATE TABLE IF NOT EXISTS bao_lanh (
            id INTEGER PRIMARY KEY AUTOINCREMENT,
            so_hd TEXT NOT NULL, khach_hang TEXT NOT NULL, du_an TEXT NOT NULL,
            loai_bao_lanh TEXT NOT NULL, ngan_hang TEXT NOT NULL, so_thu TEXT NOT NULL,
            ngay_phat_hanh TEXT, gia_tri INTEGER NOT NULL, ty_le_ky_quy REAL NOT NULL,
            ngay_het_han TEXT NOT NULL, can_gia_han INTEGER NOT NULL, ngay_nhac_gia_han TEXT,
            ghi_chu TEXT NOT NULL, emails TEXT NOT NULL);
         CREATE TABLE IF NOT EXISTS nhac (
            id INTEGER PRIMARY KEY AUTOINCREMENT,
            bao_lanh_id INTEGER NOT NULL REFERENCES bao_lanh(id) ON DELETE CASCADE,
            thoi_diem TEXT NOT NULL,
            nguon TEXT NOT NULL,
            mail_tt TEXT NOT NULL DEFAULT 'cho',
            mail_lan_thu INTEGER NOT NULL DEFAULT 0,
            mail_lai_luc TEXT, mail_loi TEXT,
            dialog_tt TEXT NOT NULL DEFAULT 'cho',
            dialog_lai_luc TEXT,
            UNIQUE (bao_lanh_id, thoi_diem));
         CREATE INDEX IF NOT EXISTS bao_lanh_het_han ON bao_lanh(ngay_het_han);
         DROP INDEX IF EXISTS nhac_thoi_diem;
         CREATE INDEX IF NOT EXISTS nhac_mail ON nhac(mail_tt, thoi_diem);
         CREATE INDEX IF NOT EXISTS nhac_dialog ON nhac(dialog_tt, thoi_diem);
         -- Deleted guarantees, separate from the main table. nhac is JSON so the schedule can be restored.
         CREATE TABLE IF NOT EXISTS luu_tru (
            id INTEGER PRIMARY KEY,
            so_hd TEXT NOT NULL, khach_hang TEXT NOT NULL, du_an TEXT NOT NULL,
            loai_bao_lanh TEXT NOT NULL, ngan_hang TEXT NOT NULL, so_thu TEXT NOT NULL,
            ngay_phat_hanh TEXT, gia_tri INTEGER NOT NULL, ty_le_ky_quy REAL NOT NULL,
            ngay_het_han TEXT NOT NULL, can_gia_han INTEGER NOT NULL,
            ghi_chu TEXT NOT NULL, emails TEXT NOT NULL,
            xoa_luc TEXT NOT NULL, nhac TEXT NOT NULL);
         CREATE INDEX IF NOT EXISTS luu_tru_xoa_luc ON luu_tru(xoa_luc);
         CREATE TABLE IF NOT EXISTS cai_dat (khoa TEXT PRIMARY KEY, gia_tri TEXT NOT NULL);",
    )
    .map_err(err_str)
}

// ---------- Guarantees ----------

const COLUMNS: &str = const_format::concatcp!(
    "b.id, b.so_hd, b.khach_hang, b.du_an, ", category::SELECTED_COLUMN, ", b.ngan_hang, b.so_thu,
    b.ngay_phat_hanh, b.gia_tri, b.ty_le_ky_quy, b.ngay_het_han, b.can_gia_han,
    b.ghi_chu, b.emails"
);
const COLUMN_COUNT: usize = 14;

fn read_row(r: &Row) -> rusqlite::Result<Guarantee> {
    let emails: String = r.get(13)?;
    Ok(Guarantee {
        id: r.get(0)?,
        contract_no: r.get(1)?,
        customer: r.get(2)?,
        project: r.get(3)?,
        categories: category::parse_selected(&r.get::<_, String>(4)?),
        bank: r.get(5)?,
        guarantee_no: r.get(6)?,
        issue_date: r.get(7)?,
        amount: r.get(8)?,
        deposit_rate: r.get(9)?,
        expiry_date: r.get(10)?,
        needs_renewal: r.get(11)?,
        next_reminder_at: None,
        note: r.get(12)?,
        emails: serde_json::from_str(&emails).unwrap_or_default(),
        reminders: vec![],
        deleted_at: None,
    })
}

/// Read after `COLUMNS` for table `luu_tru`.
const DELETED_COLUMNS: &str = ", b.xoa_luc, b.nhac";

fn read_deleted_row(r: &Row, now_text: &str) -> rusqlite::Result<Guarantee> {
    let mut b = read_row(r)?;
    b.deleted_at = r.get(COLUMN_COUNT)?;
    b.reminders = serde_json::from_str(&r.get::<_, String>(COLUMN_COUNT + 1)?).unwrap_or_default();
    b.next_reminder_at = next_reminder(&b.reminders, now_text);
    Ok(b)
}

/// Attaches the reminders and the next reminder time to each guarantee.
fn attach_reminders(c: &Connection, mut list: Vec<Guarantee>) -> AppResult<Vec<Guarantee>> {
    let now = now_text();
    let mut st = c
        .prepare(
            "SELECT id, thoi_diem, mail_tt, mail_loi, dialog_tt
             FROM nhac WHERE bao_lanh_id=?1 ORDER BY thoi_diem",
        )
        .map_err(err_str)?;
    for b in &mut list {
        b.reminders = st
            .query_map([b.id], |r| {
                Ok(Reminder {
                    id: r.get(0)?,
                    remind_at: r.get(1)?,
                    mail_status: r.get(2)?,
                    mail_error: r.get(3)?,
                    dialog_status: r.get(4)?,
                })
            })
            .map_err(err_str)?
            .collect::<Result<_, _>>()
            .map_err(err_str)?;
        b.next_reminder_at = next_reminder(&b.reminders, &now);
    }
    Ok(list)
}

/// Nearest expiry first.
const DEFAULT_ORDER: &str = "ORDER BY b.ngay_het_han, b.id DESC";

/// The whole list, for Excel import and export. The UI uses `list_page`.
pub fn all_guarantees(c: &Connection) -> AppResult<Vec<Guarantee>> {
    // One read transaction for everything, otherwise SQLite locks and unlocks the file for each guarantee.
    let c = &c.unchecked_transaction().map_err(err_str)?;
    let list = c
        .prepare(&format!("SELECT {COLUMNS} FROM bao_lanh b {DEFAULT_ORDER}"))
        .map_err(err_str)?
        .query_map([], read_row)
        .map_err(err_str)?
        .collect::<Result<Vec<_>, _>>()
        .map_err(err_str)?;
    attach_reminders(c, list)
}

pub fn get_by_ids(c: &Connection, ids: &[i64], is_deleted: bool) -> AppResult<Vec<Guarantee>> {
    let (table, extra) = if is_deleted { ("luu_tru", DELETED_COLUMNS) } else { ("bao_lanh", "") };
    let now = now_text();
    let mut st = c
        .prepare(&format!("SELECT {COLUMNS}{extra} FROM {table} b WHERE b.id=?1"))
        .map_err(err_str)?;
    let mut list = vec![];
    for id in ids {
        let b = st.query_row([id], |r| if is_deleted { read_deleted_row(r, &now) } else { read_row(r) });
        list.extend(b.optional().map_err(err_str)?);
    }
    if is_deleted { Ok(list) } else { attach_reminders(c, list) }
}

#[derive(Debug, Default, Deserialize)]
#[serde(default)]
pub struct ColumnFilter {
    pub text: String,
    pub from: String,
    pub to: String,
    /// Ids of the ticked category values, 0 for guarantees without a value. None means no filter.
    pub selected: Option<Vec<i64>>,
}

#[derive(Debug, Default, Deserialize)]
#[serde(default)]
pub struct ListQuery {
    /// "active", "expired" or "deleted".
    pub tab: String,
    /// Sort column; empty for the tab's default order.
    pub sort: String,
    pub desc: bool,
    pub filters: BTreeMap<String, ColumnFilter>,
    pub page: i64,
    pub page_size: i64,
}

#[derive(Debug, Serialize)]
pub struct GuaranteePage {
    pub rows: Vec<Guarantee>,
    /// Actual page, which can be lower than requested when there is less data.
    pub page: i64,
    pub total: i64,
    /// Totals of every guarantee matching the tab and filters, not just this page.
    pub total_amount: f64,
    pub total_deposit: f64,
    pub active: i64,
    pub expired: i64,
    pub deleted: i64,
}

impl ListQuery {
    fn table(&self) -> &'static str {
        if self.tab == "deleted" { "luu_tru" } else { "bao_lanh" }
    }

    /// The next reminder, or the last one if all have passed; same rule as `next_reminder`.
    fn next_reminder_expr(&self, now_text: &str) -> String {
        let source = if self.tab == "deleted" {
            "(SELECT json_extract(value,'$.thoi_diem') AS thoi_diem FROM json_each(b.nhac)) WHERE 1"
        } else {
            "nhac WHERE bao_lanh_id=b.id"
        };
        format!(
            "COALESCE((SELECT MIN(thoi_diem) FROM {source} AND thoi_diem>'{now_text}'),
             (SELECT MAX(thoi_diem) FROM {source}))"
        )
    }

    fn order_by(&self, now_text: &str) -> AppResult<String> {
        let text = |column: &str| format!("NULLIF(bo_dau(b.{column}),'')");
        let expr = match self.sort.as_str() {
            "" if self.tab == "deleted" => return Ok("ORDER BY b.xoa_luc DESC, b.id DESC".into()),
            // Expired tab: most recently expired first.
            "" if self.tab == "expired" => return Ok("ORDER BY b.ngay_het_han DESC, b.id DESC".into()),
            "" => return Ok(DEFAULT_ORDER.into()),
            "contract_no" => text("so_hd"),
            "customer" => text("khach_hang"),
            "project" => text("du_an"),
            "bank" => text("ngan_hang"),
            "guarantee_no" => text("so_thu"),
            "note" => text("ghi_chu"),
            "guarantee_type" => format!("NULLIF(bo_dau({}),'')", category::names_expr(category::GUARANTEE_TYPE)?),
            "issue_date" => "b.ngay_phat_hanh".into(),
            "amount" => "b.gia_tri".into(),
            "deposit_rate" => "b.ty_le_ky_quy".into(),
            "deposit" => DEPOSIT_EXPR.into(),
            "expiry_date" => "b.ngay_het_han".into(),
            "needs_renewal" => "b.can_gia_han".into(),
            "next_reminder" => self.next_reminder_expr(now_text),
            "deleted_at" if self.tab == "deleted" => "b.xoa_luc".into(),
            k => return Err(format!("Cột sắp xếp không hợp lệ: {k}")),
        };
        let direction = if self.desc { "DESC" } else { "ASC" };
        // Blanks always come last.
        Ok(format!("ORDER BY {expr} {direction} NULLS LAST, b.id DESC"))
    }
}

const DEPOSIT_EXPR: &str = "round(b.gia_tri*b.ty_le_ky_quy/100)";

/// WHERE clause and arguments for the tab and the column filters.
fn where_clause(q: &ListQuery, now_text: &str) -> AppResult<(String, Vec<Value>)> {
    let today: Value = now_text[..10].to_string().into();
    let (cond, mut args) = match q.tab.as_str() {
        "active" => ("b.ngay_het_han>=?", vec![today]),
        "expired" => ("b.ngay_het_han<?", vec![today]),
        "deleted" => ("1", vec![]),
        k => return Err(format!("Tab không hợp lệ: {k}")),
    };
    let mut cond = cond.to_string();
    for (k, l) in &q.filters {
        let text = |column: &str, cond: &mut String, args: &mut Vec<Value>| {
            let v = crate::excel::simplify(&l.text);
            if !v.is_empty() {
                cond.push_str(&format!(" AND instr(bo_dau({column}), ?)>0"));
                args.push(v.into());
            }
        };
        let range = |expr: &str, numeric: bool, cond: &mut String, args: &mut Vec<Value>| -> AppResult<()> {
            for (v, op) in [(&l.from, ">="), (&l.to, "<=")] {
                if v.is_empty() {
                    continue;
                }
                cond.push_str(&format!(" AND {expr}{op}?"));
                args.push(if numeric {
                    v.parse::<f64>().map_err(|_| format!("Số lọc không hợp lệ: {v}"))?.into()
                } else {
                    v.clone().into()
                });
            }
            Ok(())
        };
        match k.as_str() {
            "contract_no" => text("b.so_hd", &mut cond, &mut args),
            "customer" => text("b.khach_hang", &mut cond, &mut args),
            "project" => text("b.du_an", &mut cond, &mut args),
            "guarantee_type" => {
                if let Some(ids) = &l.selected {
                    cond.push_str(&format!(" AND {}", category::filter_condition(category::GUARANTEE_TYPE, ids)?));
                }
            }
            "bank" => text("b.ngan_hang", &mut cond, &mut args),
            "guarantee_no" => text("b.so_thu", &mut cond, &mut args),
            "note" => text("b.ghi_chu", &mut cond, &mut args),
            "needs_renewal" => match l.text.as_str() {
                "yes" => cond.push_str(" AND b.can_gia_han=1"),
                "no" => cond.push_str(" AND b.can_gia_han=0"),
                _ => {}
            },
            "issue_date" => range("b.ngay_phat_hanh", false, &mut cond, &mut args)?,
            "expiry_date" => range("b.ngay_het_han", false, &mut cond, &mut args)?,
            "amount" => range("b.gia_tri", true, &mut cond, &mut args)?,
            "deposit_rate" => range("b.ty_le_ky_quy", true, &mut cond, &mut args)?,
            "deposit" => range(DEPOSIT_EXPR, true, &mut cond, &mut args)?,
            "next_reminder" => range(&format!("substr({},1,10)", q.next_reminder_expr(now_text)), false, &mut cond, &mut args)?,
            "deleted_at" if q.tab == "deleted" => range("substr(b.xoa_luc,1,10)", false, &mut cond, &mut args)?,
            _ => return Err(format!("Cột lọc không hợp lệ: {k}")),
        }
    }
    Ok((cond, args))
}

/// Runs `task`, aborting with an error once `is_stale` returns true. For reads only.
pub fn run_cancellable<T>(
    c: &Connection,
    is_stale: impl Fn() -> bool + Send + 'static,
    task: impl FnOnce() -> AppResult<T>,
) -> AppResult<T> {
    if is_stale() {
        return Err("Đã có lần đọc mới hơn".into());
    }
    // Clear it even if `task` panics, or later statements on this connection would be aborted too.
    struct ClearHandler<'a>(&'a Connection);
    impl Drop for ClearHandler<'_> {
        fn drop(&mut self) {
            self.0.progress_handler(0, None::<fn() -> bool>);
        }
    }
    let _clear = ClearHandler(c);
    c.progress_handler(10_000, Some(is_stale));
    task()
}

/// Source table for the condition from `where_clause`. With filters, scan the whole table: following
/// the expiry index jumps to each row separately, over 10 times slower with 1 million guarantees.
fn source(q: &ListQuery, cond: &str) -> String {
    // The tab's own condition has no AND; only filters add one.
    format!("{} b{}", q.table(), if cond.contains(" AND ") { " NOT INDEXED" } else { "" })
}

pub fn list_page(c: &Connection, q: &ListQuery, now_text: &str) -> AppResult<GuaranteePage> {
    let today = &now_text[..10];
    let count_rows = |table: &str, cond: &str, args: Vec<Value>| -> AppResult<i64> {
        c.query_row(&format!("SELECT COUNT(*) FROM {table} WHERE {cond}"), params_from_iter(args), |r| r.get(0))
            .map_err(err_str)
    };
    let active = count_rows("bao_lanh b", "b.ngay_het_han>=?", vec![today.to_string().into()])?;
    let expired = count_rows("bao_lanh b", "b.ngay_het_han<?", vec![today.to_string().into()])?;
    let deleted = count_rows("luu_tru", "1", vec![])?;
    let (cond, mut args) = where_clause(q, now_text)?;
    let source = source(q, &cond);
    // Every row must be read for the totals, so always scan the table. TOTAL, because SUM fails on integer overflow.
    let (total, total_amount, total_deposit): (i64, f64, f64) = c
        .query_row(
            &format!("SELECT COUNT(*), TOTAL(b.gia_tri), TOTAL({DEPOSIT_EXPR}) FROM {} b NOT INDEXED WHERE {cond}", q.table()),
            params_from_iter(args.clone()),
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
        )
        .map_err(err_str)?;
    let page_size = q.page_size.clamp(1, 1000);
    let page = q.page.clamp(1, ((total + page_size - 1) / page_size).max(1));
    args.push(page_size.into());
    args.push(((page - 1) * page_size).into());
    let is_deleted = q.tab == "deleted";
    let extra = if is_deleted { DELETED_COLUMNS } else { "" };
    let order_by = q.order_by(now_text)?;
    // Find the ids of the page first, then read all columns, to avoid joining categories for every match.
    let rows = c
        .prepare(&format!(
            "SELECT {COLUMNS}{extra} FROM {} b NOT INDEXED
             WHERE b.id IN (SELECT b.id FROM {source} WHERE {cond} {order_by} LIMIT ? OFFSET ?) {order_by}",
            q.table()
        ))
        .map_err(err_str)?
        .query_map(params_from_iter(args), |r| if is_deleted { read_deleted_row(r, now_text) } else { read_row(r) })
        .map_err(err_str)?
        .collect::<Result<Vec<_>, _>>()
        .map_err(err_str)?;
    let rows = if is_deleted { rows } else { attach_reminders(c, rows)? };
    Ok(GuaranteePage { rows, page, total, total_amount, total_deposit, active, expired, deleted })
}

/// Ids of all guarantees matching the tab and filters, for the "select all" button.
pub fn matching_ids(c: &Connection, q: &ListQuery, now_text: &str) -> AppResult<Vec<i64>> {
    let (cond, args) = where_clause(q, now_text)?;
    c.prepare(&format!("SELECT b.id FROM {} WHERE {cond}", source(q, &cond)))
        .map_err(err_str)?
        .query_map(params_from_iter(args), |r| r.get(0))
        .map_err(err_str)?
        .collect::<Result<_, _>>()
        .map_err(err_str)
}

/// Most used values of each column, as input suggestions.
pub fn suggestions(c: &Connection) -> AppResult<BTreeMap<&'static str, Vec<String>>> {
    [("customer", "khach_hang"), ("project", "du_an"), ("bank", "ngan_hang")]
        .into_iter()
        .map(|(key, column)| {
            let list = c
                .prepare(&format!(
                    "SELECT {column} FROM bao_lanh WHERE {column}<>'' GROUP BY {column} ORDER BY COUNT(*) DESC LIMIT 200"
                ))
                .map_err(err_str)?
                .query_map([], |r| r.get(0))
                .map_err(err_str)?
                .collect::<Result<_, _>>()
                .map_err(err_str)?;
            Ok((key, list))
        })
        .collect()
}

/// Time of the next reminder, or of the last one if all have passed. `list` is in ascending order.
fn next_reminder(list: &[Reminder], now_text: &str) -> Option<String> {
    list.iter()
        .find(|n| n.remind_at.as_str() > now_text)
        .or(list.last())
        .map(|n| n.remind_at.clone())
}

pub fn parse_date(s: &str) -> AppResult<NaiveDate> {
    NaiveDate::parse_from_str(s, "%Y-%m-%d").map_err(|_| format!("Ngày không hợp lệ: {s}"))
}

/// The 3 default reminders at 9:00, 12, 11 and 10 days before. Keep in sync with `defaultReminders` in api.ts.
pub fn default_reminders(expiry_date: &str) -> AppResult<Vec<Reminder>> {
    reminders_before(expiry_date, &[12, 11, 10])
}

fn reminders_before(expiry_date: &str, days_before: &[i64]) -> AppResult<Vec<Reminder>> {
    let d = parse_date(expiry_date)?;
    Ok(days_before
        .iter()
        .map(|n| Reminder {
            remind_at: format!("{}T09:00", d - Duration::days(*n)),
            ..Default::default()
        })
        .collect())
}

/// Keep in sync with MAX_NOTE_CHARS in GuaranteeForm.tsx.
const MAX_NOTE_CHARS: usize = 1000;

pub fn validate_note(s: &str) -> AppResult<()> {
    match s.trim().chars().count() {
        n if n > MAX_NOTE_CHARS => Err(format!("Ghi chú dài {n} ký tự, tối đa {MAX_NOTE_CHARS}")),
        _ => Ok(()),
    }
}

fn validate(b: &Guarantee) -> AppResult<()> {
    validate_note(&b.note)?;
    parse_date(&b.expiry_date).map_err(|_| "Chưa nhập ngày hết hạn hợp lệ".to_string())?;
    if let Some(d) = &b.issue_date {
        parse_date(d)?;
    }
    if b.amount < 0 {
        return Err("Giá trị không được âm".into());
    }
    if !(0.0..=100.0).contains(&b.deposit_rate) {
        return Err("Tỷ lệ ký quỹ phải từ 0 đến 100%".into());
    }
    for e in &b.emails {
        crate::mail::validate_email(e)?;
    }
    Ok(())
}

/// Inserts (id = 0) or updates a guarantee and syncs its reminders.
pub fn save(c: &mut Connection, b: &Guarantee, now_text: &str) -> AppResult<i64> {
    let tx = c.transaction().map_err(err_str)?;
    let id = save_in(&tx, b, now_text)?;
    tx.commit().map_err(err_str)?;
    Ok(id)
}

/// Import from Excel; missing category values are added.
pub fn save_many(c: &mut Connection, list: &[Guarantee], now_text: &str) -> AppResult<usize> {
    let tx = c.transaction().map_err(err_str)?;
    category::add_from_excel(&tx, list)?;
    for b in list {
        save_in(&tx, b, now_text)?;
    }
    tx.commit().map_err(err_str)?;
    Ok(list.len())
}

fn save_in(c: &Connection, b: &Guarantee, now_text: &str) -> AppResult<i64> {
    validate(b)?;
    let emails = serde_json::to_string(&b.emails).map_err(err_str)?;
    let p = params![
        b.contract_no.trim(),
        b.customer.trim(),
        b.project.trim(),
        b.bank.trim(),
        b.guarantee_no.trim(),
        b.issue_date,
        b.amount,
        b.deposit_rate,
        b.expiry_date,
        b.needs_renewal,
        b.note.trim(),
        emails,
        b.id
    ];
    let id = if b.id == 0 {
        c.execute(
            "INSERT INTO bao_lanh (so_hd, khach_hang, du_an, ngan_hang, so_thu,
                ngay_phat_hanh, gia_tri, ty_le_ky_quy, ngay_het_han, can_gia_han,
                ghi_chu, emails)
             SELECT ?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12 WHERE ?13 = 0",
            p,
        )
        .map_err(err_str)?;
        c.last_insert_rowid()
    } else {
        let n = c
            .execute(
                "UPDATE bao_lanh SET so_hd=?1, khach_hang=?2, du_an=?3,
                    ngan_hang=?4, so_thu=?5, ngay_phat_hanh=?6, gia_tri=?7, ty_le_ky_quy=?8,
                    ngay_het_han=?9, can_gia_han=?10, ghi_chu=?11,
                    emails=?12 WHERE id=?13",
                p,
            )
            .map_err(err_str)?;
        if n == 0 {
            return Err("Bản ghi không còn tồn tại".into());
        }
        b.id
    };

    category::save(c, id, b)?;

    // Wanted schedule, at most one reminder per point in time.
    let mut wanted: BTreeSet<String> = BTreeSet::new();
    for n in &b.reminders {
        NaiveDateTime::parse_from_str(&n.remind_at, DATETIME_FORMAT)
            .map_err(|_| format!("Thời gian nhắc không hợp lệ: {}", n.remind_at))?;
        wanted.insert(n.remind_at.clone());
    }

    let existing: Vec<String> = c
        .prepare("SELECT thoi_diem FROM nhac WHERE bao_lanh_id=?1")
        .map_err(err_str)?
        .query_map([id], |r| r.get(0))
        .map_err(err_str)?
        .collect::<Result<_, _>>()
        .map_err(err_str)?;
    for t in existing.iter().filter(|t| !wanted.contains(*t)) {
        c.execute(
            "DELETE FROM nhac WHERE bao_lanh_id=?1 AND thoi_diem=?2",
            params![id, t],
        )
        .map_err(err_str)?;
    }
    for t in &wanted {
        // Times already past when created are skipped. Existing ones keep their status to avoid repeats.
        let status = if t.as_str() <= now_text { "bo_qua" } else { "cho" };
        c.execute(
            "INSERT INTO nhac (bao_lanh_id, thoi_diem, nguon, mail_tt, dialog_tt)
             VALUES (?1,?2,'lich',?3,?3)
             ON CONFLICT (bao_lanh_id, thoi_diem) DO NOTHING",
            params![id, t, status],
        )
        .map_err(err_str)?;
    }
    Ok(id)
}

const SHARED_COLUMNS: &str = "id, so_hd, khach_hang, du_an, ngan_hang, so_thu,
    ngay_phat_hanh, gia_tri, ty_le_ky_quy, ngay_het_han, can_gia_han, ghi_chu, emails";

/// Deleted guarantees are kept this many days before being removed for good.
pub const RETENTION_DAYS: i64 = 30;

/// Runs the statements for each id in one transaction: all or nothing.
/// Returns the number of rows affected by the last statement.
fn for_each_id(c: &mut Connection, ids: &[i64], statements: &[String]) -> AppResult<usize> {
    let tx = c.transaction().map_err(err_str)?;
    let mut n = 0;
    {
        let mut st = statements.iter().map(|l| tx.prepare(l)).collect::<Result<Vec<_>, _>>().map_err(err_str)?;
        for id in ids {
            let mut k = 0;
            for s in &mut st {
                k = s.execute([id]).map_err(err_str)?;
            }
            n += k;
        }
    }
    tx.commit().map_err(err_str)?;
    Ok(n)
}

/// Moves guarantees and their reminders to the archive table; they no longer trigger reminders.
pub fn archive(c: &mut Connection, ids: &[i64], now_text: &str) -> AppResult<usize> {
    for_each_id(
        c,
        ids,
        &[
            format!(
                "INSERT INTO luu_tru ({SHARED_COLUMNS}, xoa_luc, nhac)
                 SELECT {SHARED_COLUMNS}, '{now_text}', (SELECT json_group_array(json_object(
                    'thoi_diem', thoi_diem, 'mail_tt', mail_tt, 'mail_loi', mail_loi, 'dialog_tt', dialog_tt))
                    FROM (SELECT * FROM nhac WHERE bao_lanh_id=bao_lanh.id ORDER BY thoi_diem))
                 FROM bao_lanh WHERE id=?1"
            ),
            "DELETE FROM bao_lanh WHERE id=?1".into(),
        ],
    )
}

/// Moves them back to the main table. Reminders that passed while deleted are skipped, not caught up.
pub fn restore(c: &mut Connection, ids: &[i64], now_text: &str) -> AppResult<usize> {
    let status = |column: &str, finished: &str| {
        format!(
            "CASE WHEN json_extract(value,'$.{column}') IN ({finished}) THEN json_extract(value,'$.{column}')
             WHEN json_extract(value,'$.thoi_diem')<='{now_text}' THEN 'bo_qua' ELSE 'cho' END"
        )
    };
    for_each_id(
        c,
        ids,
        &[
            format!("INSERT INTO bao_lanh ({SHARED_COLUMNS}) SELECT {SHARED_COLUMNS} FROM luu_tru WHERE id=?1"),
            format!(
                "INSERT INTO nhac (bao_lanh_id, thoi_diem, nguon, mail_tt, dialog_tt)
                 SELECT l.id, json_extract(value,'$.thoi_diem'), 'lich', {}, {}
                 FROM luu_tru l, json_each(l.nhac) WHERE l.id=?1",
                status("mail_tt", "'da_gui','that_bai','gop','bo_qua'"),
                status("dialog_tt", "'da_xem','gop','bo_qua'")
            ),
            "DELETE FROM luu_tru WHERE id=?1".into(),
        ],
    )
}

pub fn purge(c: &mut Connection, ids: &[i64]) -> AppResult<usize> {
    for_each_id(c, ids, &["DELETE FROM luu_tru WHERE id=?1".into()])
}

/// Permanently removes guarantees that have been archived long enough.
pub fn clean_archive(c: &Connection, now_text: &str) -> AppResult<usize> {
    let cutoff = NaiveDateTime::parse_from_str(now_text, DATETIME_FORMAT).map_err(err_str)? - Duration::days(RETENTION_DAYS);
    c.execute("DELETE FROM luu_tru WHERE xoa_luc<=?1", [cutoff.format(DATETIME_FORMAT).to_string()])
        .map_err(err_str)
}

// ---------- Reminders ----------

/// If several reminders of a guarantee are due at once (say the machine was off for days), keep only
/// the latest. `channel` is "mail" or "dialog".
fn merge_missed(c: &Connection, channel: &str, open_states: &str, now_text: &str) -> AppResult<()> {
    c.execute(
        &format!(
            "UPDATE nhac SET {channel}_tt='gop'
             WHERE {channel}_tt IN ({open_states}) AND thoi_diem<=?1 AND EXISTS (
                SELECT 1 FROM nhac m WHERE m.bao_lanh_id=nhac.bao_lanh_id
                  AND m.thoi_diem<=?1 AND m.thoi_diem>nhac.thoi_diem AND m.{channel}_tt<>'bo_qua')"
        ),
        [now_text],
    )
    .map(|_| ())
    .map_err(err_str)
}

fn due_reminders(c: &Connection, where_clause: &str, now_text: &str) -> AppResult<Vec<DueReminder>> {
    let today_date = parse_date(&now_text[..10])?;
    let mut st = c
        .prepare(&format!(
            "SELECT {COLUMNS}, n.id, n.mail_lan_thu FROM nhac n JOIN bao_lanh b ON b.id=n.bao_lanh_id
             WHERE {where_clause} AND n.thoi_diem<=?1 ORDER BY b.ngay_het_han, n.id"
        ))
        .map_err(err_str)?;
    let list = st
        .query_map([now_text], |r| {
            Ok((read_row(r)?, r.get(COLUMN_COUNT)?, r.get(COLUMN_COUNT + 1)?))
        })
        .map_err(err_str)?
        .collect::<Result<Vec<_>, _>>()
        .map_err(err_str)?;
    list.into_iter()
        .map(|(b, id, attempts)| {
            Ok(DueReminder {
                id,
                attempts,
                days_left: (parse_date(&b.expiry_date)? - today_date).num_days(),
                guarantee: b,
            })
        })
        .collect()
}

/// Reminders now due for the reminder window; also marks them as "dang_hien" (showing).
pub fn new_dialogs(c: &Connection, now_text: &str) -> AppResult<Vec<DueReminder>> {
    merge_missed(c, "dialog", "'cho','dang_hien','nhac_lai'", now_text)?;
    let list = due_reminders(
        c,
        "(n.dialog_tt='cho' OR (n.dialog_tt='nhac_lai' AND n.dialog_lai_luc<=?1))",
        now_text,
    )?;
    for n in &list {
        c.execute("UPDATE nhac SET dialog_tt='dang_hien' WHERE id=?1", [n.id])
            .map_err(err_str)?;
    }
    Ok(list)
}

pub fn visible_dialogs(c: &Connection, now_text: &str) -> AppResult<Vec<DueReminder>> {
    due_reminders(c, "n.dialog_tt='dang_hien'", now_text)
}

pub fn mark_seen(c: &Connection, ids: &[i64]) -> AppResult<()> {
    for id in ids {
        c.execute(
            "UPDATE nhac SET dialog_tt='da_xem' WHERE id=?1 AND dialog_tt='dang_hien'",
            [id],
        )
        .map_err(err_str)?;
    }
    Ok(())
}

/// Opening the details from a toast also counts as having seen the visible reminder.
pub fn mark_guarantee_seen(c: &Connection, guarantee_id: i64) -> AppResult<()> {
    c.execute(
        "UPDATE nhac SET dialog_tt='da_xem' WHERE bao_lanh_id=?1 AND dialog_tt IN ('dang_hien','nhac_lai')",
        [guarantee_id],
    )
    .map(|_| ())
    .map_err(err_str)
}

pub fn snooze(c: &Connection, ids: &[i64], until: &str) -> AppResult<()> {
    NaiveDateTime::parse_from_str(until, DATETIME_FORMAT).map_err(err_str)?;
    for id in ids {
        c.execute(
            "UPDATE nhac SET dialog_tt='nhac_lai', dialog_lai_luc=?2
             WHERE id=?1 AND dialog_tt='dang_hien'",
            params![id, until],
        )
        .map_err(err_str)?;
    }
    Ok(())
}

/// Attempts to send one email, about 7 days of the app running continuously.
/// Counts attempts rather than days, so time with the machine off does not lose emails.
const MAX_MAIL_ATTEMPTS: i64 = 4 + 7 * 24;

pub fn due_mails(c: &Connection, now_text: &str) -> AppResult<Vec<DueReminder>> {
    merge_missed(c, "mail", "'cho','loi'", now_text)?;
    c.execute(
        "UPDATE nhac SET mail_tt='that_bai' WHERE mail_tt='loi' AND mail_lan_thu>=?1",
        [MAX_MAIL_ATTEMPTS],
    )
    .map_err(err_str)?;
    due_reminders(
        c,
        "n.mail_tt IN ('cho','loi') AND (n.mail_lai_luc IS NULL OR n.mail_lai_luc<=?1)",
        now_text,
    )
}

pub fn mail_sent(c: &Connection, id: i64) -> AppResult<()> {
    c.execute(
        "UPDATE nhac SET mail_tt='da_gui', mail_loi=NULL, mail_lai_luc=NULL WHERE id=?1",
        [id],
    )
    .map(|_| ())
    .map_err(err_str)
}

/// Records a mail error and schedules a retry after 1, 5, 15, 30, then 60 minutes.
pub fn mail_failed(c: &Connection, n: &DueReminder, reason: &str, now_text: &str) -> AppResult<()> {
    let delay = [1, 5, 15, 30]
        .get(n.attempts as usize)
        .copied()
        .unwrap_or(60);
    let retry_at = NaiveDateTime::parse_from_str(now_text, DATETIME_FORMAT).map_err(err_str)?
        + Duration::minutes(delay);
    c.execute(
        "UPDATE nhac SET mail_tt='loi', mail_lan_thu=mail_lan_thu+1, mail_loi=?2, mail_lai_luc=?3
         WHERE id=?1",
        params![n.id, reason, retry_at.format(DATETIME_FORMAT).to_string()],
    )
    .map(|_| ())
    .map_err(err_str)
}

/// Clears the wait so the next scan resends immediately.
pub fn retry_mails_now(c: &Connection) -> AppResult<()> {
    c.execute(
        "UPDATE nhac SET mail_lan_thu=0, mail_lai_luc=NULL WHERE mail_tt='loi'",
        [],
    )
    .map(|_| ())
    .map_err(err_str)
}

#[derive(Serialize)]
pub struct MailErrors {
    pub count: i64,
    pub reason: Option<String>,
}

pub fn mail_errors(c: &Connection) -> AppResult<MailErrors> {
    c.query_row(
        "SELECT COUNT(*), MAX(mail_loi) FROM nhac WHERE mail_tt='loi'",
        [],
        |r| {
            Ok(MailErrors {
                count: r.get(0)?,
                reason: r.get(1)?,
            })
        },
    )
    .map_err(err_str)
}

// ---------- Settings ----------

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

#[cfg(test)]
mod tests {
    use super::*;

    fn test_db() -> Connection {
        let c = Connection::open_in_memory().unwrap();
        init_schema(&c).unwrap();
        c
    }

    fn sample() -> Guarantee {
        Guarantee {
            guarantee_no: "MD1".into(),
            expiry_date: "2027-01-20".into(),
            reminders: reminders_before("2027-01-20", &[3, 1, 0]).unwrap(),
            ..Default::default()
        }
    }

    #[test]
    fn defaults_are_three_reminders_at_9() {
        let t: Vec<_> = default_reminders("2027-01-20").unwrap().into_iter().map(|n| n.remind_at).collect();
        assert_eq!(t, ["2027-01-08T09:00", "2027-01-09T09:00", "2027-01-10T09:00"]);
    }

    #[test]
    fn reminds_on_time_without_repeats() {
        let mut c = test_db();
        save(&mut c, &sample(), "2027-01-01T08:00").unwrap();
        assert!(new_dialogs(&c, "2027-01-17T08:59").unwrap().is_empty());
        let list = new_dialogs(&c, "2027-01-17T09:00").unwrap();
        assert_eq!((list.len(), list[0].days_left), (1, 3));
        assert!(new_dialogs(&c, "2027-01-17T09:01").unwrap().is_empty());
        assert_eq!(visible_dialogs(&c, "2027-01-17T09:01").unwrap().len(), 1);
        mark_seen(&c, &[list[0].id]).unwrap();
        assert!(visible_dialogs(&c, "2027-01-17T09:01").unwrap().is_empty());
    }

    #[test]
    fn failed_mail_only_retries_mail() {
        let mut c = test_db();
        save(&mut c, &sample(), "2027-01-01T08:00").unwrap();
        let t = "2027-01-17T09:00";
        let d = new_dialogs(&c, t).unwrap();
        mark_seen(&c, &[d[0].id]).unwrap();
        let m = due_mails(&c, t).unwrap();
        mail_failed(&c, &m[0], "mất mạng", t).unwrap();
        assert!(due_mails(&c, t).unwrap().is_empty());
        assert_eq!(mail_errors(&c).unwrap().count, 1);
        let m = due_mails(&c, "2027-01-17T09:01").unwrap();
        assert_eq!(m.len(), 1);
        assert!(new_dialogs(&c, "2027-01-17T09:01").unwrap().is_empty());
        mail_sent(&c, m[0].id).unwrap();
        assert!(due_mails(&c, "2027-01-17T10:00").unwrap().is_empty());
    }

    #[test]
    fn reminds_once_after_days_off() {
        let mut c = test_db();
        save(&mut c, &sample(), "2027-01-01T08:00").unwrap();
        let t = "2027-01-22T10:00";
        let d = new_dialogs(&c, t).unwrap();
        assert_eq!((d.len(), d[0].days_left), (1, -2));
        assert_eq!(due_mails(&c, t).unwrap().len(), 1);
    }

    #[test]
    fn catches_up_after_long_off_without_network() {
        let mut c = test_db();
        save(&mut c, &sample(), "2027-01-01T08:00").unwrap();
        // Turned on after 12 days; the first attempt fails because there is no network yet.
        let t = "2027-02-01T08:00";
        let m = due_mails(&c, t).unwrap();
        assert_eq!(m.len(), 1);
        mail_failed(&c, &m[0], "mất mạng", t).unwrap();
        assert_eq!(due_mails(&c, "2027-02-01T08:01").unwrap().len(), 1);
        // Off for 10 more days with the mail still failing: it is still sent afterwards.
        let t = "2027-02-11T08:00";
        let m = due_mails(&c, t).unwrap();
        assert_eq!(m.len(), 1);
        // Only gives up after too many failures.
        c.execute("UPDATE nhac SET mail_lan_thu=?1 WHERE id=?2", params![MAX_MAIL_ATTEMPTS, m[0].id]).unwrap();
        assert!(due_mails(&c, t).unwrap().is_empty());
    }

    #[test]
    fn next_reminder_is_the_upcoming_one() {
        let list = sample().reminders;
        assert_eq!(next_reminder(&list, "2027-01-17T09:00").unwrap(), "2027-01-19T09:00");
        assert_eq!(next_reminder(&list, "2027-02-01T09:00").unwrap(), "2027-01-20T09:00");
        assert!(next_reminder(&[], "2027-02-01T09:00").is_none());
    }

    #[test]
    fn reads_and_writes_settings_of_old_releases() {
        let c = test_db();
        // As written by 1.0.x; the oldest ones have no "tu_mo_lai".
        let old = r#"{"smtp_host":"smtp.x.vn","smtp_port":465,"email_gui":"a@b.vn","ten_gui":"Lan","email_nhan":["c@d.vn"],"dinh_dang_ngay":"ymd","tu_khoi_dong":false,"tu_mo_lai":false,"co_mat_khau":true}"#;
        set_setting(&c, "cau_hinh", old).unwrap();
        let h = load_settings(&c).unwrap();
        assert_eq!((h.smtp_host.as_str(), h.smtp_port, h.sender_email.as_str(), h.sender_name.as_str()), ("smtp.x.vn", 465, "a@b.vn", "Lan"));
        assert_eq!((h.recipients.clone(), h.date_format.as_str()), (vec!["c@d.vn".to_string()], "ymd"));
        assert_eq!((h.start_with_windows, h.auto_relaunch, h.has_password), (false, false, true));

        store_settings(&c, &h).unwrap();
        let mut stored: serde_json::Value = serde_json::from_str(&get_setting(&c, "cau_hinh").unwrap().unwrap()).unwrap();
        assert_eq!(stored, serde_json::from_str::<serde_json::Value>(old).unwrap());
        stored.as_object_mut().unwrap().remove("tu_mo_lai");
        set_setting(&c, "cau_hinh", &stored.to_string()).unwrap();
        assert!(load_settings(&c).unwrap().auto_relaunch);
    }

    #[test]
    fn restores_guarantee_deleted_by_old_release() {
        let mut c = test_db();
        c.execute_batch(
            r#"INSERT INTO luu_tru (id, so_hd, khach_hang, du_an, ngan_hang, so_thu, gia_tri, ty_le_ky_quy, ngay_het_han,
                can_gia_han, ghi_chu, emails, xoa_luc, nhac)
             VALUES (5,'HD5','','','','',0,0,'2027-01-20',0,'','[]','2027-01-02T08:00',
                '[{"thoi_diem":"2027-01-10T09:00","mail_tt":"da_gui","mail_loi":"x","dialog_tt":"da_xem"}]')"#,
        )
        .unwrap();
        let n = get_by_ids(&c, &[5], true).unwrap()[0].reminders[0].clone();
        assert_eq!(
            (n.remind_at.as_str(), n.mail_status.as_str(), n.mail_error.as_deref(), n.dialog_status.as_str()),
            ("2027-01-10T09:00", "da_gui", Some("x"), "da_xem")
        );
        restore(&mut c, &[5], "2027-01-11T08:00").unwrap();
        assert_eq!(all_guarantees(&c).unwrap()[0].reminders[0].mail_status, "da_gui");
    }

    #[test]
    fn filter_and_paginate() {
        let mut c = test_db();
        for i in 0..25 {
            let b = Guarantee {
                guarantee_no: format!("T{i}"),
                customer: if i % 2 == 0 { "Hòa Bình" } else { "Đông Á" }.into(),
                amount: i * 100,
                deposit_rate: 10.0,
                needs_renewal: i < 5,
                ..sample()
            };
            save(&mut c, &b, "2027-01-01T08:00").unwrap();
        }
        let q = |tab: &str, page, filters: &[(&str, &str, &str, &str)]| ListQuery {
            tab: tab.into(),
            sort: String::new(),
            desc: false,
            page,
            page_size: 10,
            filters: filters
                .iter()
                .map(|(k, text, from, to)| {
                    (k.to_string(), ColumnFilter { text: text.to_string(), from: from.to_string(), to: to.to_string(), selected: None })
                })
                .collect(),
        };
        let view = |q: ListQuery, t: &str| list_page(&c, &q, t).unwrap();
        let t = "2027-01-18T10:00";
        let r = view(q("active", 99, &[]), t);
        assert_eq!((r.total, r.page, r.rows.len(), r.active, r.expired), (25, 3, 5, 25, 0));
        assert_eq!(r.rows[0].reminders.len(), 3);
        // Totals cover the whole tab, not just the 5 rows of this page, and follow the filters.
        assert_eq!((r.total_amount, r.total_deposit), (30000.0, 3000.0));
        let r = view(q("active", 1, &[("amount", "", "500", "700")]), t);
        assert_eq!((r.total_amount, r.total_deposit), (1800.0, 180.0));
        let r = view(q("expired", 1, &[]), t);
        assert_eq!((r.total_amount, r.total_deposit), (0.0, 0.0));
        // Still active on the expiry date itself, expired the day after.
        assert_eq!(view(q("active", 1, &[]), "2027-01-20T23:59").total, 25);
        assert_eq!(view(q("expired", 1, &[]), "2027-01-21T00:00").total, 25);
        assert_eq!(view(q("active", 1, &[("customer", "dong a", "", "")]), t).total, 12);
        assert_eq!(view(q("active", 1, &[("amount", "", "500", "700"), ("customer", "HOA", "", "")]), t).total, 1);
        assert_eq!(view(q("active", 1, &[("deposit", "", "", "20")]), t).total, 3);
        assert_eq!(view(q("active", 1, &[("needs_renewal", "yes", "", "")]), t).total, 5);
        assert_eq!(view(q("active", 1, &[("next_reminder", "", "2027-01-19", "2027-01-19")]), t).total, 25);
        assert_eq!(view(q("active", 1, &[("next_reminder", "", "2027-01-20", "")]), t).total, 0);
        assert_eq!(view(q("active", 1, &[("guarantee_no", "%' OR 1=1", "", "")]), t).total, 0);
        let sort = |sort: &str, desc| {
            let r = view(ListQuery { sort: sort.into(), desc, ..q("active", 1, &[]) }, t);
            (r.rows[0].customer.clone(), r.rows[0].amount)
        };
        assert_eq!(sort("amount", false).1, 0);
        assert_eq!(sort("amount", true).1, 2400);
        assert_eq!(sort("customer", false).0, "Đông Á");
        assert_eq!(sort("customer", true).0, "Hòa Bình");
        let keys = ["contract_no", "customer", "project", "guarantee_type", "bank", "guarantee_no", "issue_date", "amount", "deposit_rate", "deposit", "expiry_date", "needs_renewal", "next_reminder", "note"];
        for k in keys {
            for tab in ["active", "expired", "deleted"] {
                list_page(&c, &ListQuery { sort: k.into(), ..q(tab, 1, &[]) }, t).unwrap();
            }
        }
        assert!(list_page(&c, &ListQuery { sort: "id; DROP".into(), ..q("active", 1, &[]) }, t).is_err());
        assert_eq!(matching_ids(&c, &q("active", 1, &[]), t).unwrap().len(), 25);
        assert_eq!(suggestions(&c).unwrap()["customer"], ["Hòa Bình", "Đông Á"]);
    }

    #[test]
    fn cancelled_query_leaves_connection_usable() {
        use std::sync::atomic::{AtomicBool, Ordering};
        use std::sync::Arc;
        let c = test_db();
        let slow_query = || {
            c.query_row(
                "WITH RECURSIVE t(n) AS (SELECT 1 UNION ALL SELECT n+1 FROM t WHERE n<300000) SELECT COUNT(*) FROM t",
                [],
                |r| r.get::<_, i64>(0),
            )
            .map_err(err_str)
        };
        let is_stale = Arc::new(AtomicBool::new(false));
        let flag = is_stale.clone();
        let r = run_cancellable(&c, move || flag.load(Ordering::Relaxed), || {
            is_stale.store(true, Ordering::Relaxed);
            slow_query()
        });
        assert!(r.is_err());
        assert!(run_cancellable(&c, || true, || -> AppResult<()> { panic!("không được chạy") }).is_err());
        // The connection works normally once the handler is cleared.
        assert_eq!(slow_query().unwrap(), 300000);
        assert_eq!(run_cancellable(&c, || false, slow_query).unwrap(), 300000);
    }

    #[test]
    fn note_is_limited_to_1000_chars() {
        let mut c = test_db();
        let mut save_long = |n: usize| {
            let b = Guarantee { note: format!(" {}\n", "ữ".repeat(n)), ..sample() };
            save(&mut c, &b, "2027-01-01T08:00")
        };
        assert!(save_long(1000).is_ok());
        assert!(save_long(1001).unwrap_err().contains("1001"));
    }

    #[test]
    fn nearest_expiry_comes_first() {
        let mut c = test_db();
        for d in ["2027-03-01", "2027-01-05", "2027-01-20", "2026-12-01", "2027-01-10"] {
            let b = Guarantee { expiry_date: d.into(), reminders: vec![], ..sample() };
            save(&mut c, &b, "2026-11-01T08:00").unwrap();
        }
        let view = |tab: &str| -> Vec<String> {
            let q = ListQuery { tab: tab.into(), page_size: 10, ..Default::default() };
            let r = list_page(&c, &q, "2027-01-10T08:00").unwrap();
            r.rows.into_iter().map(|b| b.expiry_date).collect()
        };
        assert_eq!(view("active"), ["2027-01-10", "2027-01-20", "2027-03-01"]);
        assert_eq!(view("expired"), ["2027-01-05", "2026-12-01"]);
    }

    #[test]
    fn delete_restore_and_clean_up() {
        let mut c = test_db();
        let mut b = sample();
        b.note = "giữ nguyên".into();
        b.emails = vec!["a@b.vn".into()];
        let id = save(&mut c, &b, "2027-01-01T08:00").unwrap();
        let d = new_dialogs(&c, "2027-01-17T09:00").unwrap();
        mark_seen(&c, &[d[0].id]).unwrap();
        let before = all_guarantees(&c).unwrap();

        assert_eq!(archive(&mut c, &[id], "2027-01-17T10:00").unwrap(), 1);
        assert!(all_guarantees(&c).unwrap().is_empty());
        // No reminders once deleted.
        assert!(new_dialogs(&c, "2027-01-19T09:00").unwrap().is_empty());
        assert!(due_mails(&c, "2027-01-19T09:00").unwrap().is_empty());
        let q = ListQuery { tab: "deleted".into(), page: 1, page_size: 10, ..Default::default() };
        let r = list_page(&c, &q, "2027-01-19T09:00").unwrap();
        assert_eq!((r.total, r.deleted, r.rows[0].reminders.len()), (1, 1, 3));
        assert_eq!((r.total_amount, r.total_deposit), (0.0, 0.0));
        assert_eq!(r.rows[0].deleted_at.as_deref(), Some("2027-01-17T10:00"));
        assert_eq!(r.rows[0].next_reminder_at.as_deref(), Some("2027-01-20T09:00"));
        // Details of a deleted guarantee include its reminders.
        let detail = &get_by_ids(&c, &[id], true).unwrap()[0];
        assert_eq!((detail.reminders.len(), detail.deleted_at.is_some(), detail.note.as_str()), (3, true, "giữ nguyên"));

        assert_eq!(restore(&mut c, &[id], "2027-01-19T10:00").unwrap(), 1);
        let after = all_guarantees(&c).unwrap();
        assert_eq!((after[0].id, &after[0].note, &after[0].emails), (before[0].id, &before[0].note, &before[0].emails));
        let status: Vec<_> = after[0].reminders.iter().map(|n| n.dialog_status.as_str()).collect();
        assert_eq!(status, ["da_xem", "bo_qua", "cho"]);
        assert_eq!(new_dialogs(&c, "2027-01-20T09:00").unwrap().len(), 1);

        archive(&mut c, &[id], "2027-02-01T10:00").unwrap();
        assert_eq!(clean_archive(&c, "2027-03-03T09:59").unwrap(), 0);
        assert_eq!(clean_archive(&c, "2027-03-03T10:00").unwrap(), 1);
        let id = save(&mut c, &b, "2027-01-01T08:00").unwrap();
        archive(&mut c, &[id], "2027-01-02T08:00").unwrap();
        assert_eq!(purge(&mut c, &[id]).unwrap(), 1);
        assert_eq!(restore(&mut c, &[id], "2027-01-02T08:00").unwrap(), 0);
    }

    #[test]
    fn snooze_brings_reminder_back() {
        let mut c = test_db();
        save(&mut c, &sample(), "2027-01-01T08:00").unwrap();
        let d = new_dialogs(&c, "2027-01-17T09:00").unwrap();
        snooze(&c, &[d[0].id], "2027-01-17T09:30").unwrap();
        assert!(new_dialogs(&c, "2027-01-17T09:29").unwrap().is_empty());
        assert_eq!(new_dialogs(&c, "2027-01-17T09:30").unwrap().len(), 1);
    }

    #[test]
    fn editing_keeps_status_and_replaces_schedule() {
        let mut c = test_db();
        let mut b = sample();
        b.reminders.push(Reminder { remind_at: "2027-01-11T09:00".into(), ..Default::default() });
        b.id = save(&mut c, &b, "2027-01-12T08:00").unwrap();
        let list = all_guarantees(&c).unwrap();
        assert_eq!(list[0].reminders.len(), 4);
        assert_eq!(list[0].reminders[0].dialog_status, "bo_qua"); // already past when created
        let d = new_dialogs(&c, "2027-01-17T09:00").unwrap();
        mark_seen(&c, &[d[0].id]).unwrap();
        // Saving without changing the schedule does not repeat a seen reminder.
        save(&mut c, &b, "2027-01-17T09:05").unwrap();
        assert!(new_dialogs(&c, "2027-01-17T09:06").unwrap().is_empty());
        // Renewal: the old schedule is fully replaced.
        b.expiry_date = "2027-06-20".into();
        b.reminders = default_reminders(&b.expiry_date).unwrap();
        save(&mut c, &b, "2027-01-17T09:10").unwrap();
        assert!(new_dialogs(&c, "2027-01-20T09:00").unwrap().is_empty());
        assert_eq!(all_guarantees(&c).unwrap()[0].reminders.len(), 3);
        assert_eq!(archive(&mut c, &[b.id, 999], "2027-01-17T09:20").unwrap(), 1);
        let n: i64 = c.query_row("SELECT COUNT(*) FROM nhac", [], |r| r.get(0)).unwrap();
        assert_eq!(n, 0);
    }
}
