//! Opening the data file, base tables, upgrades and backups.

use super::{category, err_str, AppResult};
use chrono::Local;
use rusqlite::functions::FunctionFlags;
use rusqlite::Connection;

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
