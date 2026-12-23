//! Tác vụ Task Scheduler mở lại ứng dụng (chạy ẩn) nếu nó đang tắt.
//! Khi ứng dụng đang chạy, bản do tác vụ mở sẽ tự thoát nhờ cơ chế một bản duy nhất.

use crate::db::{loi, KetQua};
use std::os::windows::process::CommandExt;
use std::process::Command;

pub const PHUT: u32 = 15;
const TEN: &str = "SoTheoDoiThuBaoLanh";
const KHONG_CUA_SO: u32 = 0x0800_0000;

fn schtasks(ts: &[&str]) -> KetQua<bool> {
    Command::new("schtasks.exe")
        .args(ts)
        .creation_flags(KHONG_CUA_SO)
        .output()
        .map(|o| o.status.success())
        .map_err(loi)
}

/// Mặc định của Task Scheduler là không chạy khi dùng pin, tắt khi rút sạc và tắt sau 3 ngày;
/// các mục trong Settings gỡ những giới hạn đó.
fn xml(exe: &str) -> String {
    let exe = exe.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;");
    format!(
        r#"<?xml version="1.0" encoding="UTF-16"?>
<Task version="1.2" xmlns="http://schemas.microsoft.com/windows/2004/02/mit/task">
  <RegistrationInfo><Description>Mở lại Soda - Sổ theo dõi thư bảo lãnh nếu ứng dụng đang tắt.</Description></RegistrationInfo>
  <Triggers><TimeTrigger>
    <Repetition><Interval>PT{PHUT}M</Interval><StopAtDurationEnd>false</StopAtDurationEnd></Repetition>
    <StartBoundary>2026-01-01T00:00:00</StartBoundary><Enabled>true</Enabled>
  </TimeTrigger></Triggers>
  <Principals><Principal id="Author"><LogonType>InteractiveToken</LogonType><RunLevel>LeastPrivilege</RunLevel></Principal></Principals>
  <Settings>
    <MultipleInstancesPolicy>IgnoreNew</MultipleInstancesPolicy>
    <DisallowStartIfOnBatteries>false</DisallowStartIfOnBatteries>
    <StopIfGoingOnBatteries>false</StopIfGoingOnBatteries>
    <StartWhenAvailable>true</StartWhenAvailable>
    <ExecutionTimeLimit>PT0S</ExecutionTimeLimit>
    <Priority>5</Priority>
  </Settings>
  <Actions Context="Author"><Exec><Command>{exe}</Command><Arguments>--an</Arguments></Exec></Actions>
</Task>"#
    )
}

/// `exe_cu`: đường dẫn đã đăng ký lần trước. Trả về đường dẫn đang đăng ký.
pub fn dat(bat: bool, exe_cu: Option<&str>) -> KetQua<String> {
    // Bản chạy thử không tạo tác vụ.
    if cfg!(debug_assertions) {
        return Ok(String::new());
    }
    let da_co = schtasks(&["/Query", "/TN", TEN])?;
    if !bat {
        if da_co && !schtasks(&["/Delete", "/TN", TEN, "/F"])? {
            return Err("Không xóa được tác vụ tự mở lại trong Task Scheduler".into());
        }
        return Ok(String::new());
    }
    let exe = std::env::current_exe().map_err(loi)?.display().to_string();
    if da_co && exe_cu == Some(exe.as_str()) {
        return Ok(exe);
    }
    let file = std::env::temp_dir().join(format!("soda-tac-vu-{}.xml", std::process::id()));
    let utf16: Vec<u8> = std::iter::once(0xFEFF)
        .chain(xml(&exe).encode_utf16())
        .flat_map(u16::to_le_bytes)
        .collect();
    std::fs::write(&file, utf16).map_err(loi)?;
    let kq = schtasks(&["/Create", "/TN", TEN, "/XML", &file.display().to_string(), "/F"]);
    let _ = std::fs::remove_file(&file);
    if kq? {
        Ok(exe)
    } else {
        Err("Không tạo được tác vụ tự mở lại trong Task Scheduler".into())
    }
}
