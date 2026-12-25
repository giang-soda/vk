//! Commands called by the UI.

use crate::db::{self, now_text, Guarantee, Settings, AppResult, MailErrors, DueReminder, GuaranteePage, ListQuery};
use crate::db::category::{self, Category};
use crate::{excel, autostart, scheduler, mail, Store};
use std::collections::{BTreeMap, HashSet};
use std::sync::atomic::{AtomicI64, Ordering};
use tauri::{AppHandle, Emitter, Manager, State};

/// Tells the UI to reload and the scheduler to scan now.
fn notify_changed(app: &AppHandle) {
    let _ = app.emit("data-changed", ());
    app.state::<scheduler::Waker>().wake();
    scheduler::refresh_reminder_window(app);
}

/// `seq` increases with every call. A newer call stops older ones at once, even mid-query, so that
/// typing in a filter on a large file does not have to wait for each query in turn.
#[tauri::command(async)]
pub fn list_guarantees(store: State<Store>, q: ListQuery, seq: i64) -> AppResult<GuaranteePage> {
    static LATEST: AtomicI64 = AtomicI64::new(0);
    LATEST.fetch_max(seq, Ordering::Relaxed);
    let c = store.conn();
    db::run_cancellable(&c, move || seq < LATEST.load(Ordering::Relaxed), || db::list_page(&c, &q, &now_text()))
}

#[tauri::command(async)]
pub fn matching_ids(store: State<Store>, q: ListQuery) -> AppResult<Vec<i64>> {
    db::matching_ids(&store.conn(), &q, &now_text())
}

#[tauri::command(async)]
pub fn get_by_ids(store: State<Store>, ids: Vec<i64>, deleted: bool) -> AppResult<Vec<Guarantee>> {
    db::get_by_ids(&store.conn(), &ids, deleted)
}

#[tauri::command(async)]
pub fn suggestions(store: State<Store>) -> AppResult<BTreeMap<&'static str, Vec<String>>> {
    db::suggestions(&store.conn())
}

/// `with_counts`: also count the guarantees using each value; only the category page needs it.
#[tauri::command(async)]
pub fn list_categories(store: State<Store>, with_counts: bool) -> AppResult<Vec<Category>> {
    category::all_categories(&store.conn(), with_counts)
}

#[tauri::command(async)]
pub fn add_category_value(app: AppHandle, store: State<Store>, key: String, name: String) -> AppResult<i64> {
    let id = category::add(&store.conn(), &key, &name)?;
    notify_changed(&app);
    Ok(id)
}

#[tauri::command(async)]
pub fn rename_category_value(app: AppHandle, store: State<Store>, id: i64, name: String) -> AppResult<()> {
    category::rename(&store.conn(), id, &name)?;
    notify_changed(&app);
    Ok(())
}

#[tauri::command(async)]
pub fn remove_category_value(app: AppHandle, store: State<Store>, id: i64) -> AppResult<()> {
    category::remove(&store.conn(), id)?;
    notify_changed(&app);
    Ok(())
}

#[tauri::command(async)]
pub fn set_category_multiple(app: AppHandle, store: State<Store>, key: String, multiple: bool) -> AppResult<()> {
    category::set_multiple(&store.conn(), &key, multiple)?;
    notify_changed(&app);
    Ok(())
}

#[tauri::command(async)]
pub fn save_guarantee(app: AppHandle, store: State<Store>, b: Guarantee) -> AppResult<i64> {
    let id = db::save(&mut store.conn(), &b, &now_text())?;
    notify_changed(&app);
    Ok(id)
}

#[tauri::command(async)]
pub fn delete_guarantees(app: AppHandle, store: State<Store>, ids: Vec<i64>) -> AppResult<usize> {
    let n = db::archive(&mut store.conn(), &ids, &now_text())?;
    notify_changed(&app);
    Ok(n)
}

#[tauri::command(async)]
pub fn restore(app: AppHandle, store: State<Store>, ids: Vec<i64>) -> AppResult<usize> {
    let n = db::restore(&mut store.conn(), &ids, &now_text())?;
    notify_changed(&app);
    Ok(n)
}

#[tauri::command(async)]
pub fn purge(app: AppHandle, store: State<Store>, ids: Vec<i64>) -> AppResult<usize> {
    let n = db::purge(&mut store.conn(), &ids)?;
    notify_changed(&app);
    Ok(n)
}

/// The guarantee to open after a toast click; each click is returned only once.
#[tauri::command(async)]
pub fn take_pending_open(pending: State<crate::PendingOpen>) -> Option<i64> {
    pending.0.lock().unwrap_or_else(|e| e.into_inner()).take()
}

#[tauri::command(async)]
pub fn open_detail(app: AppHandle, id: i64) {
    crate::open_guarantee(&app, id);
}

#[tauri::command(async)]
pub fn list_visible_reminders(app: AppHandle) -> AppResult<Vec<DueReminder>> {
    scheduler::visible_reminders(&app)
}

fn clear_test_reminder(app: &AppHandle, ids: &[i64]) {
    if ids.contains(&scheduler::TestReminder::ID) {
        app.state::<scheduler::TestReminder>().clear();
    }
}

#[tauri::command(async)]
pub fn mark_seen(app: AppHandle, store: State<Store>, ids: Vec<i64>) -> AppResult<()> {
    db::mark_seen(&store.conn(), &ids)?;
    clear_test_reminder(&app, &ids);
    notify_changed(&app);
    Ok(())
}

#[tauri::command(async)]
pub fn snooze(app: AppHandle, store: State<Store>, ids: Vec<i64>, until: String) -> AppResult<()> {
    db::snooze(&store.conn(), &ids, &until)?;
    clear_test_reminder(&app, &ids);
    notify_changed(&app);
    Ok(())
}

#[tauri::command(async)]
pub fn mail_errors(store: State<Store>) -> AppResult<MailErrors> {
    db::mail_errors(&store.conn())
}

#[tauri::command(async)]
pub fn resend_mails(app: AppHandle, store: State<Store>) -> AppResult<()> {
    db::retry_mails_now(&store.conn())?;
    notify_changed(&app);
    Ok(())
}

#[tauri::command(async)]
pub fn load_settings(store: State<Store>) -> AppResult<Settings> {
    let mut h = db::load_settings(&store.conn())?;
    h.has_password = mail::has_password();
    h.start_with_windows = h.start_with_windows && !autostart::disabled_by_task_manager();
    Ok(h)
}

/// An empty `password` keeps the saved one.
#[tauri::command(async)]
pub fn save_settings(app: AppHandle, store: State<Store>, mut h: Settings, password: String) -> AppResult<()> {
    h.smtp_host = h.smtp_host.trim().into();
    h.sender_email = h.sender_email.trim().into();
    if h.smtp_host.is_empty() {
        return Err("Chưa nhập máy chủ SMTP".into());
    }
    if !h.sender_email.is_empty() {
        mail::validate_email(&h.sender_email)?;
    }
    for e in &h.recipients {
        mail::validate_email(e)?;
    }
    if !password.trim().is_empty() {
        mail::save_password(&password)?;
    }
    autostart::set(h.start_with_windows, true)?;
    {
        let c = store.conn();
        db::store_settings(&c, &h)?;
        db::retry_mails_now(&c)?;
    }
    notify_changed(&app);
    crate::sync_relaunch_task(&app)
}

#[tauri::command(async)]
pub fn send_test_mail(store: State<Store>) -> AppResult<String> {
    let h = db::load_settings(&store.conn())?;
    let text = "Đây là email thử. Cấu hình gửi mail của Soda - Sổ theo dõi thư bảo lãnh đang hoạt động.";
    mail::send(&h, &h.recipients, "[Nhắc bảo lãnh] Email thử", text.into(), format!("<p>{text}</p>"))?;
    Ok(h.recipients.join(", "))
}

#[tauri::command(async)]
pub fn show_test_notification(app: AppHandle) -> AppResult<()> {
    scheduler::show_test_notification(&app)
}

#[tauri::command(async)]
pub fn read_excel(store: State<Store>, path: String) -> AppResult<excel::ImportPreview> {
    let (existing, date_format, catalog) = {
        let c = store.conn();
        (db::all_guarantees(&c)?, db::load_settings(&c)?.date_format, category::all_categories(&c, false)?)
    };
    excel::read(&path, &existing, &date_format, &catalog)
}

#[tauri::command(async)]
pub fn import_excel(app: AppHandle, store: State<Store>, mut list: Vec<Guarantee>, add_defaults: bool) -> AppResult<usize> {
    for b in &mut list {
        b.id = 0;
        if add_defaults {
            b.reminders.extend(db::default_reminders(&b.expiry_date)?);
        }
    }
    let n = db::save_many(&mut store.conn(), &list, &now_text())?;
    notify_changed(&app);
    Ok(n)
}

/// `scope`: "all", "active", "expired" or "selected" (only the guarantees in `ids`).
#[tauri::command(async)]
pub fn export_excel(store: State<Store>, path: String, scope: String, ids: Vec<i64>) -> AppResult<usize> {
    let (mut list, date_format) = {
        let c = store.conn();
        (db::all_guarantees(&c)?, db::load_settings(&c)?.date_format)
    };
    let ids: HashSet<i64> = ids.into_iter().collect();
    let today = now_text()[..10].to_string();
    list.retain(|b| match scope.as_str() {
        "all" => true,
        "active" => b.expiry_date >= today,
        "expired" => b.expiry_date < today,
        _ => ids.contains(&b.id),
    });
    // Same order as the UI: active ones first, then the most recently expired.
    let (mut list, mut expired): (Vec<_>, Vec<_>) = list.into_iter().partition(|b| b.expiry_date >= today);
    expired.sort_by(|a, b| b.expiry_date.cmp(&a.expiry_date));
    list.extend(expired);
    excel::export(&path, &list, &date_format)?;
    Ok(list.len())
}

/// Opens the folder of the exported file with the file selected.
#[tauri::command(async)]
pub fn open_folder(path: String) -> AppResult<()> {
    use std::os::windows::process::CommandExt;
    // Explorer reports no error for a missing file, it just opens another folder.
    if !std::path::Path::new(&path).is_file() {
        return Err("Không tìm thấy file. Có thể file đã bị xóa, đổi tên hoặc chuyển đi nơi khác.".into());
    }
    // Explorer only understands quotes around the path itself, hence raw_arg.
    std::process::Command::new("explorer.exe")
        .raw_arg(format!("/select,\"{path}\""))
        .spawn()
        .map_err(|e| format!("Không mở được thư mục: {e}"))?;
    Ok(())
}
