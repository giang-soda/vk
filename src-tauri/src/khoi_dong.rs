//! Tự khởi động cùng Windows qua khóa Run của người dùng hiện tại.

use crate::db::{loi, KetQua};
use winreg::{enums::*, RegKey};

const RUN: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";
const DUYET: &str = r"Software\Microsoft\Windows\CurrentVersion\Explorer\StartupApproved\Run";
const TEN: &str = "SoTheoDoiThuBaoLanh";

/// Người dùng có thể tắt ứng dụng trong Task Manager > Startup; khi đó byte đầu là số lẻ.
pub fn bi_task_manager_tat() -> bool {
    RegKey::predef(HKEY_CURRENT_USER)
        .open_subkey(DUYET)
        .and_then(|k| k.get_raw_value(TEN))
        .is_ok_and(|v| v.bytes.first().is_some_and(|b| b % 2 == 1))
}

/// `chu_dong`: người dùng vừa bấm bật trong ứng dụng, nên gỡ cả trạng thái tắt của Task Manager.
pub fn dat(bat: bool, chu_dong: bool) -> KetQua<()> {
    // Bản chạy thử không ghi vào registry.
    if cfg!(debug_assertions) {
        return Ok(());
    }
    let hkcu = RegKey::predef(HKEY_CURRENT_USER);
    let (run, _) = hkcu.create_subkey(RUN).map_err(loi)?;
    if !bat {
        return match run.delete_value(TEN) {
            Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(loi(e)),
            _ => Ok(()),
        };
    }
    let exe = std::env::current_exe().map_err(loi)?;
    run.set_value(TEN, &format!("\"{}\" --an", exe.display())).map_err(loi)?;
    if chu_dong {
        if let Ok(k) = hkcu.open_subkey_with_flags(DUYET, KEY_SET_VALUE) {
            let _ = k.delete_value(TEN);
        }
    }
    Ok(())
}
