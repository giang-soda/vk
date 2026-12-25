//! Starts the app with Windows through the current user's Run key.

use crate::db::{err_str, AppResult};
use winreg::{enums::*, RegKey};

const RUN: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";
const APPROVED: &str = r"Software\Microsoft\Windows\CurrentVersion\Explorer\StartupApproved\Run";
const VALUE_NAME: &str = "SoTheoDoiThuBaoLanh";

/// Users can disable the app in Task Manager > Startup; the first byte is then odd.
pub fn disabled_by_task_manager() -> bool {
    RegKey::predef(HKEY_CURRENT_USER)
        .open_subkey(APPROVED)
        .and_then(|k| k.get_raw_value(VALUE_NAME))
        .is_ok_and(|v| v.bytes.first().is_some_and(|b| b % 2 == 1))
}

/// `by_user`: the user has just turned it on in the app, so clear Task Manager's disabled state too.
pub fn set(enabled: bool, by_user: bool) -> AppResult<()> {
    // Development builds never write to the registry.
    if cfg!(debug_assertions) {
        return Ok(());
    }
    let hkcu = RegKey::predef(HKEY_CURRENT_USER);
    let (run, _) = hkcu.create_subkey(RUN).map_err(err_str)?;
    if !enabled {
        return match run.delete_value(VALUE_NAME) {
            Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(err_str(e)),
            _ => Ok(()),
        };
    }
    let exe = std::env::current_exe().map_err(err_str)?;
    run.set_value(VALUE_NAME, &format!("\"{}\" --an", exe.display())).map_err(err_str)?;
    if by_user {
        if let Ok(k) = hkcu.open_subkey_with_flags(APPROVED, KEY_SET_VALUE) {
            let _ = k.delete_value(VALUE_NAME);
        }
    }
    Ok(())
}
