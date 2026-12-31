//! Tác vụ của Windows chạy `phimmoc-settings.exe --sign-in` lúc đăng nhập và mỗi lần mở khoá (xem `signin.rs` của
//! phimmoc-keyboard).
//!
//! Không dùng khoá `Run`: Windows hoãn các chương trình ở đó tới 15–40 giây sau khi đăng nhập, còn
//! tác vụ thì chạy ngay, kịp trước khi người dùng mở khoá.

use std::path::Path;

use phimmoc_tsf::register::ComGuard;
use windows::Win32::System::Com::{CLSCTX_INPROC_SERVER, CoCreateInstance};
use windows::Win32::System::TaskScheduler::{
    ITaskFolder, ITaskService, TASK_CREATE_OR_UPDATE, TASK_LOGON_GROUP, TaskScheduler,
};
use windows::Win32::System::Variant::VARIANT;
use windows::core::BSTR;

use crate::Result;
use crate::machine::{SETTINGS, windows_dir};

const NAME: &str = "PhimMoc";
/// Nhóm Users: ai đăng nhập cũng được.
const USERS: &str = "S-1-5-32-545";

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
    <Principal id="User"><GroupId>{USERS}</GroupId><RunLevel>LeastPrivilege</RunLevel></Principal>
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

/// Làm việc với thư mục gốc của Task Scheduler. Mọi đối tượng COM phải thả trước khi `work` trả về.
fn with_folder(work: impl FnOnce(&ITaskFolder) -> windows::core::Result<()>) -> Result<()> {
    let run = || {
        let _com = ComGuard::new()?;
        let none = VARIANT::default();
        let folder = unsafe {
            let service: ITaskService =
                CoCreateInstance(&TaskScheduler, None, CLSCTX_INPROC_SERVER)?;
            service.Connect(&none, &none, &none, &none)?;
            service.GetFolder(&BSTR::from("\\"))?
        };
        work(&folder)
    };
    run().map_err(|e: windows::core::Error| e.to_string())
}

/// `dir`: thư mục cài đặt.
pub(crate) fn add(dir: &Path) -> Result<()> {
    let (name, xml) = (BSTR::from(NAME), definition(&dir.join(SETTINGS)));
    let (users, none) = (VARIANT::from(USERS), VARIANT::default());
    let (flags, logon) = (TASK_CREATE_OR_UPDATE.0, TASK_LOGON_GROUP);
    with_folder(|folder| {
        let xml = BSTR::from(xml);
        unsafe { folder.RegisterTask(&name, &xml, flags, &users, &none, logon, &none) }.map(drop)
    })
}

/// Không có tác vụ (cài từ bản cũ, hoặc người dùng đã xoá) thì coi như xong.
pub(crate) fn remove() -> Result<()> {
    // Mỗi tác vụ là một tệp ở đây.
    let file = windows_dir().join(r"System32\Tasks").join(NAME);
    let result = with_folder(|folder| unsafe { folder.DeleteTask(&BSTR::from(NAME), 0) });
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
