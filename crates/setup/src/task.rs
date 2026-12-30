//! Tác vụ của Windows chạy `phimmoc-settings.exe --sign-in` lúc đăng nhập và mỗi lần mở khoá (xem `signin.rs` của
//! phimmoc-keyboard).
//!
//! Không dùng khoá `Run`: Windows hoãn các chương trình ở đó tới 15–40 giây sau khi đăng nhập, còn
//! tác vụ thì chạy ngay, kịp trước khi người dùng mở khoá.

use std::fs;
use std::os::windows::process::CommandExt;
use std::path::Path;
use std::process::Command;

use windows::Win32::System::Threading::CREATE_NO_WINDOW;

use crate::Result;
use crate::machine::{SETTINGS, windows_dir};

const NAME: &str = "PhimMoc";

/// Hai việc này hỏng thì bộ gõ vẫn cài được, gỡ được: chỉ báo cho người dùng biết.
pub(crate) const NOT_ADDED: &str = "Chưa tạo được tác vụ PhimMoc trong Task Scheduler của Windows. Bộ gõ vẫn dùng bình thường, chỉ là sau khi đăng nhập hay mở khoá màn hình, nếu thấy ENG thì bạn bấm Win+Space để chọn lại Phím Mộc. Chạy lại bộ cài để thử tạo lần nữa.";
pub(crate) const NOT_REMOVED: &str = "Chưa xoá được tác vụ PhimMoc trong Task Scheduler của Windows. Chương trình của nó đã gỡ nên nó không chạy được gì nữa. Muốn xoá hẳn thì mở Task Scheduler, bấm chuột phải vào PhimMoc rồi chọn Delete.";

fn escape(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
}

/// Chạy bằng chính tài khoản vừa đăng nhập, quyền thường. `Priority` 5: mặc định của tác vụ là dưới
/// mức thường, máy bận lúc khởi động thì tới lượt rất trễ.
fn definition(exe: &Path) -> String {
    format!(
        r#"<?xml version="1.0" encoding="UTF-16"?>
<Task version="1.2" xmlns="http://schemas.microsoft.com/windows/2004/02/mit/task">
  <RegistrationInfo>
    <Author>Mai Mỹ Toàn</Author>
    <Description>Chọn lại Phím Mộc sau khi đăng nhập, mở khoá màn hình, rồi thoát.</Description>
  </RegistrationInfo>
  <Triggers>
    <LogonTrigger><Enabled>true</Enabled></LogonTrigger>
    <SessionStateChangeTrigger><Enabled>true</Enabled><StateChange>SessionUnlock</StateChange></SessionStateChangeTrigger>
  </Triggers>
  <Principals>
    <Principal id="User"><GroupId>S-1-5-32-545</GroupId><RunLevel>LeastPrivilege</RunLevel></Principal>
  </Principals>
  <Settings>
    <MultipleInstancesPolicy>Parallel</MultipleInstancesPolicy>
    <DisallowStartIfOnBatteries>false</DisallowStartIfOnBatteries>
    <StopIfGoingOnBatteries>false</StopIfGoingOnBatteries>
    <ExecutionTimeLimit>PT0S</ExecutionTimeLimit>
    <Priority>5</Priority>
  </Settings>
  <Actions Context="User">
    <Exec><Command>"{}"</Command><Arguments>{}</Arguments></Exec>
  </Actions>
</Task>
"#,
        escape(&exe.to_string_lossy()),
        phimmoc_keyboard::SIGN_IN_ARG
    )
}

fn schtasks(args: &[&str]) -> Result<()> {
    let output = Command::new(windows_dir().join("System32").join("schtasks.exe"))
        .args(args)
        .creation_flags(CREATE_NO_WINDOW.0)
        .output()
        .map_err(|e| e.to_string())?;
    if output.status.success() {
        Ok(())
    } else {
        Err(String::from_utf8_lossy(&output.stderr).into_owned())
    }
}

/// `dir`: thư mục cài đặt. File tạm nằm trong đó vì chỉ quản trị viên ghi được, không ai tráo được.
pub(crate) fn add(dir: &Path) -> Result<()> {
    let file = dir.join("task.xml");
    let bytes: Vec<u8> = std::iter::once(0xfeff)
        .chain(definition(&dir.join(SETTINGS)).encode_utf16())
        .flat_map(u16::to_le_bytes)
        .collect();
    fs::write(&file, bytes).map_err(|e| e.to_string())?;
    let result = schtasks(&[
        "/Create",
        "/F",
        "/TN",
        NAME,
        "/XML",
        &file.to_string_lossy(),
    ]);
    let _ = fs::remove_file(&file);
    result
}

/// Không có tác vụ (cài từ bản cũ, hoặc người dùng đã xoá) thì coi như xong.
pub(crate) fn remove() -> Result<()> {
    // Mỗi tác vụ là một tệp ở đây. Lời báo lỗi của schtasks theo ngôn ngữ của Windows, không phân biệt được.
    let file = windows_dir().join(r"System32\Tasks").join(NAME);
    let result = schtasks(&["/Delete", "/F", "/TN", NAME]);
    if file.exists() { result } else { Ok(()) }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_path_is_quoted_and_escaped() {
        let xml = definition(Path::new(r"C:\Program Files\A & B\x.exe"));
        assert!(xml.contains(r#"<Command>"C:\Program Files\A &amp; B\x.exe"</Command>"#));
        assert!(xml.contains("<Arguments>--sign-in</Arguments>"));
    }
}
