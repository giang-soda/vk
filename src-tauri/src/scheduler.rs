//! Two background threads scan SQLite every 30 seconds: one for the reminder window and toasts, one for email.
//! They are separate so that a slow network does not delay on-screen notifications.

use crate::db::{self, now_text, Guarantee, AppResult, DueReminder};
use crate::{mail, toast, Store};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{channel, Receiver, Sender};
use std::time::Duration;
use tauri::{AppHandle, Emitter, Manager, UserAttentionType};

const SCAN_INTERVAL: Duration = Duration::from_secs(30);

/// Wakes both loops now instead of waiting out the 30 seconds.
pub struct Waker(Sender<()>, Sender<()>);

impl Waker {
    pub fn wake(&self) {
        let _ = self.0.send(());
        let _ = self.1.send(());
    }
}

pub fn start(app: &AppHandle) -> Waker {
    let (d, m) = (channel(), channel());
    run_loop(app.clone(), d.1, scan_dialogs);
    run_loop(app.clone(), m.1, scan_mails);
    // Show notifications left unseen from the previous run.
    let app = app.clone();
    std::thread::spawn(move || {
        std::thread::sleep(Duration::from_secs(2));
        refresh_reminder_window(&app);
    });
    Waker(d.0, m.0)
}

fn run_loop(app: AppHandle, rx: Receiver<()>, task: fn(&AppHandle) -> AppResult<()>) {
    std::thread::spawn(move || {
        // Let the UI get ready the first time.
        std::thread::sleep(Duration::from_secs(2));
        loop {
            // A failed scan must not stop reminders.
            match std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| task(&app))) {
                Ok(Err(e)) => eprintln!("Lỗi khi quét lịch: {e}"),
                Err(_) => eprintln!("Vòng quét lịch bị lỗi, sẽ thử lại"),
                _ => {}
            }
            let _ = rx.recv_timeout(SCAN_INTERVAL);
            while rx.try_recv().is_ok() {}
        }
    });
}

fn scan_dialogs(app: &AppHandle) -> AppResult<()> {
    let (fresh, cleaned) = {
        let store = app.state::<Store>();
        let c = store.conn();
        (db::new_dialogs(&c, &now_text())?, db::clean_archive(&c, &now_text())?)
    };
    if cleaned > 0 {
        let _ = app.emit("data-changed", ());
    }
    if fresh.is_empty() {
        return Ok(());
    }
    if fresh.len() <= 3 {
        for n in &fresh {
            toast::show(
                Some(n.guarantee.id),
                &toast_title(n),
                &mail::short_name(&n.guarantee),
            );
        }
    } else {
        toast::show(None, "Nhắc hạn thư bảo lãnh", &format!("Có {} thư bảo lãnh cần chú ý", fresh.len()));
    }
    let _ = app.emit("data-changed", ());
    refresh_reminder_window(app);
    Ok(())
}

/// A test notification from the settings page is showing. Only in memory, never saved.
#[derive(Default)]
pub struct TestReminder(AtomicBool);

impl TestReminder {
    /// Never used by a real reminder.
    pub const ID: i64 = 0;

    pub fn clear(&self) {
        self.0.store(false, Ordering::Relaxed);
    }
}

fn sample_reminder() -> DueReminder {
    let expiry = chrono::Local::now().date_naive() + chrono::Duration::days(12);
    DueReminder {
        id: TestReminder::ID,
        attempts: 0,
        days_left: 12,
        guarantee: Guarantee {
            customer: "Thông báo thử".into(),
            contract_no: "HD-THU".into(),
            guarantee_no: "BL-THU".into(),
            expiry_date: expiry.to_string(),
            note: "Đây là thông báo thử từ trang Cấu hình, không phải thư bảo lãnh thật.".into(),
            ..Default::default()
        },
    }
}

/// Shows the reminder window and toast exactly as when due, with a sample guarantee.
pub fn show_test_notification(app: &AppHandle) -> AppResult<()> {
    app.state::<TestReminder>().0.store(true, Ordering::Relaxed);
    let _ = app.emit("data-changed", ());
    refresh_reminder_window(app);
    let n = sample_reminder();
    toast::show_test(&toast_title(&n), &mail::short_name(&n.guarantee))
}

fn toast_title(n: &DueReminder) -> String {
    format!("Thư bảo lãnh {}", mail::days_left_text(n.days_left))
}

/// Reminders the reminder window must show, including the test notification.
pub fn visible_reminders(app: &AppHandle) -> AppResult<Vec<DueReminder>> {
    let mut list = db::visible_dialogs(&app.state::<Store>().conn(), &now_text())?;
    if app.state::<TestReminder>().0.load(Ordering::Relaxed) {
        list.insert(0, sample_reminder());
    }
    Ok(list)
}

/// Shows the reminder window if anything is unseen, hides it otherwise.
pub fn refresh_reminder_window(app: &AppHandle) {
    let has_visible = visible_reminders(app).is_ok_and(|d| !d.is_empty());
    let Some(w) = app.get_webview_window("reminder") else { return };
    if has_visible {
        if !w.is_visible().unwrap_or(false) {
            let _ = w.center();
        }
        let _ = w.show();
        let _ = w.set_always_on_top(true);
        let _ = w.request_user_attention(Some(UserAttentionType::Critical));
    } else {
        let _ = w.hide();
    }
}

fn scan_mails(app: &AppHandle) -> AppResult<()> {
    let store = app.state::<Store>();
    let (h, list) = {
        let c = store.conn();
        (db::load_settings(&c)?, db::due_mails(&c, &now_text())?)
    };
    for (recipients, group) in mail::group_emails(&h, &list) {
        // Do not hold the database lock while sending.
        let (subject, text, html) = match group[..] {
            [n] => mail::compose(n),
            _ => mail::compose_digest(&group),
        };
        let result = mail::send(&h, &recipients, &subject, text, html);
        let c = store.conn();
        // The group shares one email, so record the result for all of them together.
        let t = c.unchecked_transaction().map_err(db::err_str)?;
        for n in group {
            match &result {
                Ok(()) => db::mail_sent(&t, n.id)?,
                Err(e) => db::mail_failed(&t, n, e, &now_text())?,
            }
        }
        t.commit().map_err(db::err_str)?;
    }
    if !list.is_empty() {
        let _ = app.emit("data-changed", ());
    }
    Ok(())
}
