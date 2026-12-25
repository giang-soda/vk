//! Guarantees: `bao_lanh` and, once deleted, `luu_tru`.

use super::reminder::{attach_reminders, next_reminder};
use super::{category, err_str, now_text, parse_date, AppResult, Guarantee, DATETIME_FORMAT};
use chrono::{Duration, NaiveDateTime};
use rusqlite::{params, Connection, OptionalExtension, Row};
use std::collections::{BTreeMap, BTreeSet};

pub(super) const COLUMNS: &str = const_format::concatcp!(
    "b.id, b.so_hd, b.khach_hang, b.du_an, ", category::SELECTED_COLUMN, ", b.ngan_hang, b.so_thu,
    b.ngay_phat_hanh, b.gia_tri, b.ty_le_ky_quy, b.ngay_het_han, b.can_gia_han,
    b.ghi_chu, b.emails"
);
pub(super) const COLUMN_COUNT: usize = 14;

pub(super) fn read_row(r: &Row) -> rusqlite::Result<Guarantee> {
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
pub(super) const DELETED_COLUMNS: &str = ", b.xoa_luc, b.nhac";

pub(super) fn read_deleted_row(r: &Row, now_text: &str) -> rusqlite::Result<Guarantee> {
    let mut b = read_row(r)?;
    b.deleted_at = r.get(COLUMN_COUNT)?;
    b.reminders = serde_json::from_str(&r.get::<_, String>(COLUMN_COUNT + 1)?).unwrap_or_default();
    b.next_reminder_at = next_reminder(&b.reminders, now_text);
    Ok(b)
}

/// Nearest expiry first.
pub(super) const DEFAULT_ORDER: &str = "ORDER BY b.ngay_het_han, b.id DESC";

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
