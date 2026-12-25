//! Task Scheduler task that reopens the app (hidden) if it is closed.
//! If the app is already running, the instance started by the task exits thanks to the single-instance plugin.

use crate::db::{err_str, AppResult};
use std::os::windows::process::CommandExt;
use std::process::Command;

pub const INTERVAL_MINUTES: u32 = 15;
const TASK_NAME: &str = "SoTheoDoiThuBaoLanh";
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

fn schtasks(args: &[&str]) -> AppResult<bool> {
    Command::new("schtasks.exe")
        .args(args)
        .creation_flags(CREATE_NO_WINDOW)
        .output()
        .map(|o| o.status.success())
        .map_err(err_str)
}

/// By default Task Scheduler does not run on battery, stops when unplugged and stops after 3 days;
/// the entries in Settings lift those limits.
fn xml(exe: &str) -> String {
    let exe = exe.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;");
    format!(
        r#"<?xml version="1.0" encoding="UTF-16"?>
<Task version="1.2" xmlns="http://schemas.microsoft.com/windows/2004/02/mit/task">
  <RegistrationInfo><Description>Mở lại Soda - Sổ theo dõi thư bảo lãnh nếu ứng dụng đang tắt.</Description></RegistrationInfo>
  <Triggers><TimeTrigger>
    <Repetition><Interval>PT{INTERVAL_MINUTES}M</Interval><StopAtDurationEnd>false</StopAtDurationEnd></Repetition>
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

/// `previous_exe`: the path registered last time. Returns the path now registered.
pub fn set(enabled: bool, previous_exe: Option<&str>) -> AppResult<String> {
    // Development builds do not create the task.
    if cfg!(debug_assertions) {
        return Ok(String::new());
    }
    let exists = schtasks(&["/Query", "/TN", TASK_NAME])?;
    if !enabled {
        if exists && !schtasks(&["/Delete", "/TN", TASK_NAME, "/F"])? {
            return Err("Không xóa được tác vụ tự mở lại trong Task Scheduler".into());
        }
        return Ok(String::new());
    }
    let exe = std::env::current_exe().map_err(err_str)?.display().to_string();
    if exists && previous_exe == Some(exe.as_str()) {
        return Ok(exe);
    }
    let file = std::env::temp_dir().join(format!("soda-task-{}.xml", std::process::id()));
    let utf16: Vec<u8> = std::iter::once(0xFEFF)
        .chain(xml(&exe).encode_utf16())
        .flat_map(u16::to_le_bytes)
        .collect();
    std::fs::write(&file, utf16).map_err(err_str)?;
    let result = schtasks(&["/Create", "/TN", TASK_NAME, "/XML", &file.display().to_string(), "/F"]);
    let _ = std::fs::remove_file(&file);
    if result? {
        Ok(exe)
    } else {
        Err("Không tạo được tác vụ tự mở lại trong Task Scheduler".into())
    }
}
