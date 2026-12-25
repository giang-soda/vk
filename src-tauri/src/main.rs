#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod danh_muc;
mod db;
mod excel;
mod khoi_dong;
mod lenh;
mod lich;
mod mail;
mod thong_bao;
mod tu_mo_lai;

use rusqlite::Connection;
use std::sync::{Mutex, MutexGuard};
use tauri::menu::{Menu, MenuItem};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::{AppHandle, Emitter, Manager, WindowEvent};

pub struct Kho(Mutex<Connection>);

impl Kho {
    pub fn khoa(&self) -> MutexGuard<'_, Connection> {
        self.0.lock().unwrap_or_else(|e| e.into_inner())
    }
}

/// Mục "Thoát" ở khay; nhãn đổi theo tùy chọn tự mở lại.
pub struct MucThoat(MenuItem<tauri::Wry>);

/// Đồng bộ tác vụ Task Scheduler và nhãn "Thoát" với cấu hình đã lưu.
/// Chạy lần lượt và đọc cấu hình sau khi có khóa, để lần gọi cuối luôn khớp lựa chọn mới nhất.
pub fn dat_tu_mo_lai(app: &AppHandle) -> db::KetQua<()> {
    static LAN_LUOT: Mutex<()> = Mutex::new(());
    let _giu = LAN_LUOT.lock().unwrap_or_else(|e| e.into_inner());
    let kho = app.state::<Kho>();
    let bat = db::doc_cau_hinh(&kho.khoa())?.tu_mo_lai;
    let cu = db::doc_khoa(&kho.khoa(), "tac_vu")?;
    let moi = tu_mo_lai::dat(bat, cu.as_deref())?;
    db::ghi_khoa(&kho.khoa(), "tac_vu", &moi)?;
    let _ = app.state::<MucThoat>().0.set_text(nhan_thoat(bat));
    Ok(())
}

fn nhan_thoat(tu_mo_lai: bool) -> String {
    if tu_mo_lai {
        format!("Thoát (tự mở lại trong {} phút)", tu_mo_lai::PHUT)
    } else {
        "Thoát (ngừng nhắc)".into()
    }
}

/// Chưa có cửa sổ nào khi mở dữ liệu, nên báo lỗi bằng hộp thoại của Windows.
fn bao_loi_mo(e: &str) {
    use windows::core::HSTRING;
    use windows::Win32::UI::WindowsAndMessaging::{MessageBoxW, MB_ICONERROR, MB_OK};
    let s = format!("Không mở được dữ liệu nên ứng dụng chưa chạy và chưa nhắc hạn.\n\n{e}");
    unsafe {
        MessageBoxW(None, &HSTRING::from(s), &HSTRING::from("Soda - Sổ theo dõi thư bảo lãnh"), MB_OK | MB_ICONERROR);
    }
}

/// Tham số khi khởi động cùng Windows: chạy ẩn dưới khay hệ thống.
const CO_AN: &str = "--an";

fn mo_cua_so_chinh(app: &AppHandle) {
    if let Some(w) = app.get_webview_window("main") {
        let _ = w.show();
        let _ = w.unminimize();
        let _ = w.set_focus();
    }
}

/// Id bản ghi đang chờ giao diện mở. Giữ ở đây vì lúc bấm toast giao diện có thể chưa tải xong.
#[derive(Default)]
pub struct CanMo(pub Mutex<Option<i64>>);

/// Mở chi tiết một thư ở cửa sổ chính, từ toast hoặc cửa sổ nhắc. Tính là đã xem.
pub fn mo_ban_ghi(app: &AppHandle, id: i64) {
    *app.state::<CanMo>().0.lock().unwrap_or_else(|e| e.into_inner()) = Some(id);
    let _ = db::da_xem_ban_ghi(&app.state::<Kho>().khoa(), id);
    let _ = app.emit("du-lieu-doi", ());
    lich::hien_cua_so_nhac(app);
    // Còn thư khác cần xem thì dời cửa sổ nhắc vào góc để không che chi tiết vừa mở.
    if let Some(w) = app.get_webview_window("nhac") {
        if let (Ok(Some(m)), Ok(k)) = (w.primary_monitor(), w.outer_size()) {
            let v = m.work_area();
            let _ = w.set_position(tauri::PhysicalPosition::new(
                v.position.x + v.size.width as i32 - k.width as i32,
                v.position.y + v.size.height as i32 - k.height as i32,
            ));
        }
    }
    let _ = app.emit("mo-ban-ghi", ());
    mo_cua_so_chinh(app);
}

/// Mở ứng dụng theo tham số dòng lệnh; nếu đến từ toast thì mở luôn bản ghi.
fn mo_theo_tham_so(app: &AppHandle, ts: &[String]) {
    if ts.iter().any(|a| a == CO_AN) {
        return;
    }
    match thong_bao::id_can_mo(ts) {
        Some(id) => mo_ban_ghi(app, id),
        None => mo_cua_so_chinh(app),
    }
}

fn khi_dong_cua_so(app: &AppHandle, nhan: &str) {
    let kho = app.state::<Kho>();
    if nhan == "nhac" {
        // Đóng bằng nút X không tính là đã xem: nhắc lại sau 30 phút.
        let luc = (chrono::Local::now() + chrono::Duration::minutes(30))
            .format(db::DINH_DANG_GIO)
            .to_string();
        app.state::<lich::NhacThu>().tat();
        let c = kho.khoa();
        if let Ok(ds) = db::dialog_dang_hien(&c, &db::bay_gio()) {
            let ids: Vec<i64> = ds.iter().map(|n| n.id).collect();
            let _ = db::nhac_lai(&c, &ids, &luc);
        }
        return;
    }
    let c = kho.khoa();
    if db::doc_khoa(&c, "da_bao_thu_nho").ok().flatten().is_none() {
        let _ = db::ghi_khoa(&c, "da_bao_thu_nho", "1");
        thong_bao::hien(None, "Ứng dụng vẫn đang chạy", "Lịch nhắc vẫn hoạt động. Mở lại từ biểu tượng ở khay hệ thống.");
    }
}

fn main() {
    tauri::Builder::default()
        .plugin(tauri_plugin_single_instance::init(|app, args, _| {
            mo_theo_tham_so(app, &args);
        }))
        .plugin(tauri_plugin_dialog::init())
        .setup(|app| {
            let mut thu_muc = app.path().app_data_dir()?;
            // Chỉ bản chạy thử mới cho đổi thư mục dữ liệu.
            if cfg!(debug_assertions) {
                thu_muc = std::env::var("TBL_DATA_DIR").map_or(thu_muc.join("dev"), Into::into);
            }
            std::fs::create_dir_all(&thu_muc)?;
            let c = db::mo(&thu_muc.join("du-lieu.db")).unwrap_or_else(|e| {
                bao_loi_mo(&e);
                std::process::exit(1)
            });
            // Ghi lại mỗi lần chạy để đường dẫn luôn đúng sau khi cài lại hoặc cập nhật.
            let cau_hinh = db::doc_cau_hinh(&c)?;
            let _ = khoi_dong::dat(cau_hinh.tu_khoi_dong, false);
            app.manage(Kho(Mutex::new(c)));
            app.manage(CanMo::default());
            app.manage(lich::NhacThu::default());
            let danh_thuc = lich::bat_dau(app.handle());
            app.manage(danh_thuc);

            let mo = MenuItem::with_id(app, "mo", "Mở sổ theo dõi", true, None::<&str>)?;
            let thoat = MenuItem::with_id(app, "thoat", nhan_thoat(cau_hinh.tu_mo_lai), true, None::<&str>)?;
            TrayIconBuilder::new()
                .icon(app.default_window_icon().ok_or("thiếu biểu tượng")?.clone())
                .tooltip("Soda - Sổ theo dõi thư bảo lãnh")
                .menu(&Menu::with_items(app, &[&mo, &thoat])?)
                .show_menu_on_left_click(false)
                .on_menu_event(|app, e| match e.id.as_ref() {
                    "mo" => mo_cua_so_chinh(app),
                    "thoat" => app.exit(0),
                    _ => {}
                })
                .on_tray_icon_event(|tray, e| {
                    if let TrayIconEvent::Click {
                        button: MouseButton::Left,
                        button_state: MouseButtonState::Up,
                        ..
                    } = e
                    {
                        mo_cua_so_chinh(tray.app_handle());
                    }
                })
                .build(app)?;
            app.manage(MucThoat(thoat));
            let tay = app.handle().clone();
            std::thread::spawn(move || {
                if let Err(e) = dat_tu_mo_lai(&tay) {
                    eprintln!("{e}");
                }
            });

            if let Err(e) = thong_bao::dang_ky(app.handle()) {
                eprintln!("Không đăng ký được liên kết mở từ toast: {e}");
            }
            mo_theo_tham_so(app.handle(), &std::env::args().collect::<Vec<_>>());
            Ok(())
        })
        .on_window_event(|w, e| {
            if let WindowEvent::CloseRequested { api, .. } = e {
                api.prevent_close();
                let _ = w.hide();
                khi_dong_cua_so(w.app_handle(), w.label());
            }
        })
        .invoke_handler(tauri::generate_handler![
            lenh::danh_sach,
            lenh::loc_ids,
            lenh::theo_ids,
            lenh::goi_y,
            lenh::ds_danh_muc,
            lenh::them_gia_tri,
            lenh::doi_ten_gia_tri,
            lenh::xoa_gia_tri,
            lenh::dat_kieu_danh_muc,
            lenh::luu_bao_lanh,
            lenh::xoa_bao_lanh,
            lenh::khoi_phuc,
            lenh::xoa_vinh_vien,
            lenh::lay_can_mo,
            lenh::mo_chi_tiet,
            lenh::nhac_dang_hien,
            lenh::da_xem,
            lenh::nhac_lai,
            lenh::mail_loi,
            lenh::gui_lai_mail,
            lenh::doc_cau_hinh,
            lenh::luu_cau_hinh,
            lenh::gui_mail_thu,
            lenh::thong_bao_thu,
            lenh::doc_excel,
            lenh::nhap_excel,
            lenh::xuat_excel,
            lenh::mo_thu_muc,
        ])
        .run(tauri::generate_context!())
        .expect("không khởi động được ứng dụng");
}
