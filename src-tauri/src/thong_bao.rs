//! Toast của Windows. Bấm vào toast sẽ mở liên kết `soda-baolanh:mo/<id>`; Windows chạy ứng dụng
//! với liên kết đó, nên vẫn mở được từ Trung tâm thông báo hoặc khi ứng dụng đang tắt.

use crate::db::{loi, KetQua};
use tauri::{AppHandle, Manager};
use windows::core::HSTRING;
use windows::Data::Xml::Dom::XmlDocument;
use windows::UI::Notifications::{NotificationSetting, ToastNotification, ToastNotificationManager};
use winreg::{enums::HKEY_CURRENT_USER, RegKey};

// Bản chạy thử dùng tên riêng để không giành liên kết của bản chính. Tên bản chính có trong hooks.nsh.
const GIAO_THUC: &str = if cfg!(debug_assertions) { "soda-baolanh-dev" } else { "soda-baolanh" };
const APP_ID: &str = if cfg!(debug_assertions) { "vn.sotheodoi.thubaolanh.dev" } else { "vn.sotheodoi.thubaolanh" };

/// Đăng ký tên hiển thị của toast và liên kết `soda-baolanh:` cho người dùng hiện tại.
pub fn dang_ky(app: &AppHandle) -> KetQua<()> {
    let lop = RegKey::predef(HKEY_CURRENT_USER)
        .create_subkey(r"Software\Classes")
        .map_err(loi)?
        .0;
    let bieu_tuong = app.path().app_data_dir().map_err(loi)?.join("bieu-tuong.png");
    std::fs::write(&bieu_tuong, include_bytes!("../icons/128x128.png")).map_err(loi)?;
    let k = lop.create_subkey(format!(r"AppUserModelId\{APP_ID}")).map_err(loi)?.0;
    k.set_value("DisplayName", &"Soda - Sổ theo dõi thư bảo lãnh").map_err(loi)?;
    k.set_value("IconUri", &bieu_tuong.display().to_string()).map_err(loi)?;

    let exe = std::env::current_exe().map_err(loi)?;
    let k = lop.create_subkey(GIAO_THUC).map_err(loi)?.0;
    k.set_value("", &"URL:Soda - Sổ theo dõi thư bảo lãnh").map_err(loi)?;
    k.set_value("URL Protocol", &"").map_err(loi)?;
    k.create_subkey(r"shell\open\command")
        .map_err(loi)?
        .0
        .set_value("", &format!("\"{}\" \"%1\"", exe.display()))
        .map_err(loi)
}

/// Id bản ghi trong liên kết, nếu tham số dòng lệnh có. Liên kết có thể do chương trình khác
/// gọi nên chỉ nhận đúng dạng `mo/<số>`.
pub fn id_can_mo(ts: &[String]) -> Option<i64> {
    ts.iter().find_map(|t| {
        t.strip_prefix(GIAO_THUC)?
            .strip_prefix(':')?
            .trim_matches('/')
            .strip_prefix("mo/")?
            .parse()
            .ok()
    })
}

fn thoat(s: &str) -> String {
    s.chars()
        .filter(|c| !c.is_control())
        .collect::<String>()
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

fn xml(id: Option<i64>, tieu_de: &str, noi_dung: &str) -> String {
    let (lien_ket, goi_y) = match id {
        Some(id) => (format!("{GIAO_THUC}:mo/{id}"), "<text>Bấm để xem chi tiết</text>"),
        None => (format!("{GIAO_THUC}:mo"), ""),
    };
    format!(
        r#"<toast launch="{lien_ket}" activationType="protocol"><visual><binding template="ToastGeneric"><text>{}</text><text>{}</text>{goi_y}</binding></visual><audio silent="true"/></toast>"#,
        thoat(tieu_de),
        thoat(noi_dung)
    )
}

fn gui(id: Option<i64>, tieu_de: &str, noi_dung: &str) -> windows::core::Result<NotificationSetting> {
    let x = XmlDocument::new()?;
    x.LoadXml(&HSTRING::from(xml(id, tieu_de, noi_dung)))?;
    let n = ToastNotificationManager::CreateToastNotifierWithId(&HSTRING::from(APP_ID))?;
    n.Show(&ToastNotification::CreateToastNotification(&x)?)?;
    // Không đọc được trạng thái thì coi như đang bật.
    Ok(n.Setting().unwrap_or(NotificationSetting::Enabled))
}

/// `id`: bản ghi sẽ mở khi bấm; không có thì chỉ mở ứng dụng.
pub fn hien(id: Option<i64>, tieu_de: &str, noi_dung: &str) {
    if let Err(e) = gui(id, tieu_de, noi_dung) {
        eprintln!("Không hiện được toast: {e}");
    }
}

/// Toast thử: báo lỗi nếu Windows đang chặn thông báo của ứng dụng.
pub fn thu(tieu_de: &str, noi_dung: &str) -> KetQua<()> {
    match gui(None, tieu_de, noi_dung) {
        Ok(NotificationSetting::Enabled) => Ok(()),
        Ok(_) => Err("Windows đang tắt thông báo của ứng dụng. Bật lại trong Cài đặt > Hệ thống > Thông báo.".into()),
        Err(e) => Err(format!("Windows không hiện được toast: {e}")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn doc_lien_ket() {
        let id = |s: &str| id_can_mo(&["app.exe".into(), format!("{GIAO_THUC}{s}")]);
        assert_eq!(id(":mo/12"), Some(12));
        assert_eq!(id("://mo/12/"), Some(12));
        for s in [":mo", ":mo/", ":mo/1;2", ":xoa/1", "x:mo/1"] {
            assert_eq!(id(s), None, "{s}");
        }
        assert_eq!(id_can_mo(&["mo/1".into()]), None);
    }

    #[test]
    fn xml_hop_le() {
        let x = XmlDocument::new().unwrap();
        x.LoadXml(&HSTRING::from(xml(Some(1), "A & B <c>", "\"x\"\u{1}\n"))).unwrap();
    }
}
