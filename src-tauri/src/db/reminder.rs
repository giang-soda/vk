//! Reminders (`nhac`): schedule, status of emails and of the reminder window.

use super::guarantee::{read_row, COLUMNS, COLUMN_COUNT};
use super::{err_str, now_text, parse_date, AppResult, DueReminder, Guarantee, Reminder, DATETIME_FORMAT};
use chrono::{Duration, NaiveDateTime};
use rusqlite::{params, Connection};
use serde::Serialize;

/// Attaches the reminders and the next reminder time to each guarantee.
pub(super) fn attach_reminders(c: &Connection, mut list: Vec<Guarantee>) -> AppResult<Vec<Guarantee>> {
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

/// Time of the next reminder, or of the last one if all have passed. `list` is in ascending order.
pub(super) fn next_reminder(list: &[Reminder], now_text: &str) -> Option<String> {
    list.iter()
        .find(|n| n.remind_at.as_str() > now_text)
        .or(list.last())
        .map(|n| n.remind_at.clone())
}

/// The 3 default reminders at 9:00, 12, 11 and 10 days before. Keep in sync with `defaultReminders` in api.ts.
pub fn default_reminders(expiry_date: &str) -> AppResult<Vec<Reminder>> {
    reminders_before(expiry_date, &[12, 11, 10])
}

pub(super) fn reminders_before(expiry_date: &str, days_before: &[i64]) -> AppResult<Vec<Reminder>> {
    let d = parse_date(expiry_date)?;
    Ok(days_before
        .iter()
        .map(|n| Reminder {
            remind_at: format!("{}T09:00", d - Duration::days(*n)),
            ..Default::default()
        })
        .collect())
}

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
pub(super) const MAX_MAIL_ATTEMPTS: i64 = 4 + 7 * 24;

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

/// Records the result of one email for all the reminders it covers, all or nothing.
pub fn record_mail_result(c: &Connection, group: &[&DueReminder], result: &AppResult<()>, now_text: &str) -> AppResult<()> {
    let t = c.unchecked_transaction().map_err(err_str)?;
    for n in group {
        match result {
            Ok(()) => mail_sent(&t, n.id)?,
            Err(e) => mail_failed(&t, n, e, now_text)?,
        }
    }
    t.commit().map_err(err_str)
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
