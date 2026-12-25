use super::*;
use rusqlite::{params, Connection};

/// Empty in-memory database, also used by the tests of other modules.
pub fn test_db() -> Connection {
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
