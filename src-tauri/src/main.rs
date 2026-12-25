#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod category;
mod db;
mod excel;
mod autostart;
mod commands;
mod scheduler;
mod mail;
mod toast;
mod relaunch;

use rusqlite::Connection;
use std::sync::{Mutex, MutexGuard};
use tauri::menu::{Menu, MenuItem};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::{AppHandle, Emitter, Manager, WindowEvent};

pub struct Store(Mutex<Connection>);

impl Store {
    pub fn conn(&self) -> MutexGuard<'_, Connection> {
        self.0.lock().unwrap_or_else(|e| e.into_inner())
    }
}

/// The tray's quit item; its label depends on the auto relaunch setting.
pub struct QuitMenuItem(MenuItem<tauri::Wry>);

/// Syncs the Task Scheduler task and the quit label with the saved settings.
/// Calls run one at a time and read the settings after locking, so the last call matches the latest choice.
pub fn sync_relaunch_task(app: &AppHandle) -> db::AppResult<()> {
    static QUEUE: Mutex<()> = Mutex::new(());
    let _guard = QUEUE.lock().unwrap_or_else(|e| e.into_inner());
    let store = app.state::<Store>();
    let enabled = db::load_settings(&store.conn())?.auto_relaunch;
    let previous = db::get_setting(&store.conn(), "tac_vu")?;
    let current = relaunch::set(enabled, previous.as_deref())?;
    db::set_setting(&store.conn(), "tac_vu", &current)?;
    let _ = app.state::<QuitMenuItem>().0.set_text(quit_label(enabled));
    Ok(())
}

fn quit_label(auto_relaunch: bool) -> String {
    if auto_relaunch {
        format!("Thoát (tự mở lại trong {} phút)", relaunch::INTERVAL_MINUTES)
    } else {
        "Thoát (ngừng nhắc)".into()
    }
}

/// No window exists yet when the data is opened, so show errors in a Windows message box.
fn show_open_error(e: &str) {
    use windows::core::HSTRING;
    use windows::Win32::UI::WindowsAndMessaging::{MessageBoxW, MB_ICONERROR, MB_OK};
    let s = format!("Không mở được dữ liệu nên ứng dụng chưa chạy và chưa nhắc hạn.\n\n{e}");
    unsafe {
        MessageBoxW(None, &HSTRING::from(s), &HSTRING::from("Soda - Sổ theo dõi thư bảo lãnh"), MB_OK | MB_ICONERROR);
    }
}

/// Argument used when starting with Windows: run hidden in the tray.
const HIDDEN_FLAG: &str = "--an";

fn show_main_window(app: &AppHandle) {
    if let Some(w) = app.get_webview_window("main") {
        let _ = w.show();
        let _ = w.unminimize();
        let _ = w.set_focus();
    }
}

/// Id of the guarantee waiting to be opened by the UI. Kept here since the UI may still be loading when a toast is clicked.
#[derive(Default)]
pub struct PendingOpen(pub Mutex<Option<i64>>);

/// Opens a guarantee in the main window, from a toast or the reminder window. Counts as seen.
pub fn open_guarantee(app: &AppHandle, id: i64) {
    *app.state::<PendingOpen>().0.lock().unwrap_or_else(|e| e.into_inner()) = Some(id);
    let _ = db::mark_guarantee_seen(&app.state::<Store>().conn(), id);
    let _ = app.emit("data-changed", ());
    scheduler::refresh_reminder_window(app);
    // If others still need attention, move the reminder window to the corner so it does not cover the details.
    if let Some(w) = app.get_webview_window("reminder") {
        if let (Ok(Some(m)), Ok(k)) = (w.primary_monitor(), w.outer_size()) {
            let v = m.work_area();
            let _ = w.set_position(tauri::PhysicalPosition::new(
                v.position.x + v.size.width as i32 - k.width as i32,
                v.position.y + v.size.height as i32 - k.height as i32,
            ));
        }
    }
    let _ = app.emit("open-guarantee", ());
    show_main_window(app);
}

/// Opens the app according to its arguments; if they come from a toast, opens that guarantee.
fn open_from_args(app: &AppHandle, args: &[String]) {
    if args.iter().any(|a| a == HIDDEN_FLAG) {
        return;
    }
    match toast::id_to_open(args) {
        Some(id) => open_guarantee(app, id),
        None => show_main_window(app),
    }
}

fn on_window_closed(app: &AppHandle, window_label: &str) {
    let store = app.state::<Store>();
    if window_label == "reminder" {
        // Closing with X does not count as seen: remind again in 30 minutes.
        let until = (chrono::Local::now() + chrono::Duration::minutes(30))
            .format(db::DATETIME_FORMAT)
            .to_string();
        app.state::<scheduler::TestReminder>().clear();
        let c = store.conn();
        if let Ok(list) = db::visible_dialogs(&c, &db::now_text()) {
            let ids: Vec<i64> = list.iter().map(|n| n.id).collect();
            let _ = db::snooze(&c, &ids, &until);
        }
        return;
    }
    let c = store.conn();
    if db::get_setting(&c, "da_bao_thu_nho").ok().flatten().is_none() {
        let _ = db::set_setting(&c, "da_bao_thu_nho", "1");
        toast::show(None, "Ứng dụng vẫn đang chạy", "Lịch nhắc vẫn hoạt động. Mở lại từ biểu tượng ở khay hệ thống.");
    }
}

fn main() {
    tauri::Builder::default()
        .plugin(tauri_plugin_single_instance::init(|app, args, _| {
            open_from_args(app, &args);
        }))
        .plugin(tauri_plugin_dialog::init())
        .setup(|app| {
            let mut data_dir = app.path().app_data_dir()?;
            // Only development builds allow changing the data folder.
            if cfg!(debug_assertions) {
                data_dir = std::env::var("TBL_DATA_DIR").map_or(data_dir.join("dev"), Into::into);
            }
            std::fs::create_dir_all(&data_dir)?;
            let c = db::open_db(&data_dir.join("du-lieu.db")).unwrap_or_else(|e| {
                show_open_error(&e);
                std::process::exit(1)
            });
            // Written on every start so the path stays right after a reinstall or update.
            let settings = db::load_settings(&c)?;
            let _ = autostart::set(settings.start_with_windows, false);
            app.manage(Store(Mutex::new(c)));
            app.manage(PendingOpen::default());
            app.manage(scheduler::TestReminder::default());
            let waker = scheduler::start(app.handle());
            app.manage(waker);

            let open_item = MenuItem::with_id(app, "open", "Mở sổ theo dõi", true, None::<&str>)?;
            let quit_item = MenuItem::with_id(app, "quit", quit_label(settings.auto_relaunch), true, None::<&str>)?;
            TrayIconBuilder::new()
                .icon(app.default_window_icon().ok_or("thiếu biểu tượng")?.clone())
                .tooltip("Soda - Sổ theo dõi thư bảo lãnh")
                .menu(&Menu::with_items(app, &[&open_item, &quit_item])?)
                .show_menu_on_left_click(false)
                .on_menu_event(|app, e| match e.id.as_ref() {
                    "open" => show_main_window(app),
                    "quit" => app.exit(0),
                    _ => {}
                })
                .on_tray_icon_event(|tray, e| {
                    if let TrayIconEvent::Click {
                        button: MouseButton::Left,
                        button_state: MouseButtonState::Up,
                        ..
                    } = e
                    {
                        show_main_window(tray.app_handle());
                    }
                })
                .build(app)?;
            app.manage(QuitMenuItem(quit_item));
            let app_clone = app.handle().clone();
            std::thread::spawn(move || {
                if let Err(e) = sync_relaunch_task(&app_clone) {
                    eprintln!("{e}");
                }
            });

            if let Err(e) = toast::register(app.handle()) {
                eprintln!("Không đăng ký được liên kết mở từ toast: {e}");
            }
            open_from_args(app.handle(), &std::env::args().collect::<Vec<_>>());
            Ok(())
        })
        .on_window_event(|w, e| {
            if let WindowEvent::CloseRequested { api, .. } = e {
                api.prevent_close();
                let _ = w.hide();
                on_window_closed(w.app_handle(), w.label());
            }
        })
        .invoke_handler(tauri::generate_handler![
            commands::list_guarantees,
            commands::matching_ids,
            commands::get_by_ids,
            commands::suggestions,
            commands::list_categories,
            commands::add_category_value,
            commands::rename_category_value,
            commands::remove_category_value,
            commands::set_category_multiple,
            commands::save_guarantee,
            commands::delete_guarantees,
            commands::restore,
            commands::purge,
            commands::take_pending_open,
            commands::open_detail,
            commands::list_visible_reminders,
            commands::mark_seen,
            commands::snooze,
            commands::mail_errors,
            commands::resend_mails,
            commands::load_settings,
            commands::save_settings,
            commands::send_test_mail,
            commands::show_test_notification,
            commands::read_excel,
            commands::import_excel,
            commands::export_excel,
            commands::open_folder,
        ])
        .run(tauri::generate_context!())
        .expect("không khởi động được ứng dụng");
}
