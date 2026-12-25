//! Windows toasts. Clicking one opens the link `soda-baolanh:mo/<id>`; Windows starts the app with
//! that link, so it also works from the notification center or when the app is closed.

use crate::db::{err_str, AppResult};
use tauri::{AppHandle, Manager};
use windows::core::HSTRING;
use windows::Data::Xml::Dom::XmlDocument;
use windows::UI::Notifications::{NotificationSetting, ToastNotification, ToastNotificationManager};
use winreg::{enums::HKEY_CURRENT_USER, RegKey};

// Development builds use their own names so as not to take over the installed app's link. Its names are also in hooks.nsh.
const PROTOCOL: &str = if cfg!(debug_assertions) { "soda-baolanh-dev" } else { "soda-baolanh" };
const APP_ID: &str = if cfg!(debug_assertions) { "vn.sotheodoi.thubaolanh.dev" } else { "vn.sotheodoi.thubaolanh" };

/// Registers the toast display name and the `soda-baolanh:` link for the current user.
pub fn register(app: &AppHandle) -> AppResult<()> {
    let classes = RegKey::predef(HKEY_CURRENT_USER)
        .create_subkey(r"Software\Classes")
        .map_err(err_str)?
        .0;
    let icon_path = app.path().app_data_dir().map_err(err_str)?.join("bieu-tuong.png");
    std::fs::write(&icon_path, include_bytes!("../icons/128x128.png")).map_err(err_str)?;
    let k = classes.create_subkey(format!(r"AppUserModelId\{APP_ID}")).map_err(err_str)?.0;
    k.set_value("DisplayName", &"Soda - Sổ theo dõi thư bảo lãnh").map_err(err_str)?;
    k.set_value("IconUri", &icon_path.display().to_string()).map_err(err_str)?;

    let exe = std::env::current_exe().map_err(err_str)?;
    let k = classes.create_subkey(PROTOCOL).map_err(err_str)?.0;
    k.set_value("", &"URL:Soda - Sổ theo dõi thư bảo lãnh").map_err(err_str)?;
    k.set_value("URL Protocol", &"").map_err(err_str)?;
    k.create_subkey(r"shell\open\command")
        .map_err(err_str)?
        .0
        .set_value("", &format!("\"{}\" \"%1\"", exe.display()))
        .map_err(err_str)
}

/// Guarantee id in the link, if the arguments have one. Other programs can open the link too, so
/// only the exact form `mo/<number>` is accepted.
pub fn id_to_open(args: &[String]) -> Option<i64> {
    args.iter().find_map(|t| {
        t.strip_prefix(PROTOCOL)?
            .strip_prefix(':')?
            .trim_matches('/')
            .strip_prefix("mo/")?
            .parse()
            .ok()
    })
}

fn escape_xml(s: &str) -> String {
    s.chars()
        .filter(|c| !c.is_control())
        .collect::<String>()
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

fn xml(id: Option<i64>, title: &str, body: &str) -> String {
    let (link, hint) = match id {
        Some(id) => (format!("{PROTOCOL}:mo/{id}"), "<text>Bấm để xem chi tiết</text>"),
        None => (format!("{PROTOCOL}:mo"), ""),
    };
    format!(
        r#"<toast launch="{link}" activationType="protocol"><visual><binding template="ToastGeneric"><text>{}</text><text>{}</text>{hint}</binding></visual><audio silent="true"/></toast>"#,
        escape_xml(title),
        escape_xml(body)
    )
}

fn send_toast(id: Option<i64>, title: &str, body: &str) -> windows::core::Result<NotificationSetting> {
    let x = XmlDocument::new()?;
    x.LoadXml(&HSTRING::from(xml(id, title, body)))?;
    let n = ToastNotificationManager::CreateToastNotifierWithId(&HSTRING::from(APP_ID))?;
    n.Show(&ToastNotification::CreateToastNotification(&x)?)?;
    // If the state cannot be read, assume notifications are on.
    Ok(n.Setting().unwrap_or(NotificationSetting::Enabled))
}

/// `id`: guarantee to open on click; without it, just open the app.
pub fn show(id: Option<i64>, title: &str, body: &str) {
    if let Err(e) = send_toast(id, title, body) {
        eprintln!("Không hiện được toast: {e}");
    }
}

/// Test toast: fails if Windows is blocking the app's notifications.
pub fn show_test(title: &str, body: &str) -> AppResult<()> {
    match send_toast(None, title, body) {
        Ok(NotificationSetting::Enabled) => Ok(()),
        Ok(_) => Err("Windows đang tắt thông báo của ứng dụng. Bật lại trong Cài đặt > Hệ thống > Thông báo.".into()),
        Err(e) => Err(format!("Windows không hiện được toast: {e}")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_links() {
        let id = |s: &str| id_to_open(&["app.exe".into(), format!("{PROTOCOL}{s}")]);
        assert_eq!(id(":mo/12"), Some(12));
        assert_eq!(id("://mo/12/"), Some(12));
        for s in [":mo", ":mo/", ":mo/1;2", ":xoa/1", "x:mo/1"] {
            assert_eq!(id(s), None, "{s}");
        }
        assert_eq!(id_to_open(&["mo/1".into()]), None);
    }

    #[test]
    fn xml_is_valid() {
        let x = XmlDocument::new().unwrap();
        x.LoadXml(&HSTRING::from(xml(Some(1), "A & B <c>", "\"x\"\u{1}\n"))).unwrap();
    }
}
