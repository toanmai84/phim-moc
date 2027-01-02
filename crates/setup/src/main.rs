//! Bộ cài Phím Mộc:
//! `phimmoc-setup.exe [--install [--hide-windows-keyboards] | --uninstall [--keep-settings]] [--silent]`.
//!
//! Chia làm hai phần vì tài khoản nâng quyền có thể khác tài khoản đang dùng máy:
//! - Phần **máy** (cần Admin, bản sao của chính chương trình này chạy qua UAC): chép DLL vào
//!   `Program Files\PhimMoc`, đăng ký với Windows, ghi mục gỡ cài đặt.
//! - Phần **người dùng** (chạy bằng chính tài khoản đang dùng máy): thêm Phím Mộc vào danh
//!   sách bàn phím, tắt phím nóng Ctrl+Shift của Windows (trùng phím đổi V/E). Gỡ thì trả lại.
//!
//! DLL bộ gõ nằm trong mọi ứng dụng đang mở nên không ghi đè hay xoá ngay được: đổi tên file
//! cũ sang tên riêng rồi hẹn Windows xoá ở lần khởi động sau. Luôn hẹn xoá theo **tên riêng**,
//! không bao giờ theo tên chính, để cài lại trước khi khởi động máy không bị mất file mới.

#![windows_subsystem = "windows"]

mod machine;
mod shortcut;
mod ui;

use std::os::windows::ffi::OsStrExt;
use std::path::Path;

use phimmoc_keyboard::{self as user, task};
use windows::Win32::Foundation::{CloseHandle, ERROR_CANCELLED, HWND};
use windows::Win32::System::LibraryLoader::{
    LOAD_LIBRARY_SEARCH_SYSTEM32, SetDefaultDllDirectories,
};
use windows::Win32::System::Threading::{GetExitCodeProcess, INFINITE, WaitForSingleObject};
use windows::Win32::UI::Shell::{
    IsUserAnAdmin, SEE_MASK_FLAG_NO_UI, SEE_MASK_NOCLOSEPROCESS, SHELLEXECUTEINFOW, ShellExecuteExW,
};
use windows::Win32::UI::WindowsAndMessaging::{
    MB_ICONERROR, MESSAGEBOX_STYLE, MessageBoxW, SW_HIDE,
};
use windows::core::{HSTRING, PCWSTR, w};

pub(crate) use phimmoc_config::Result;

/// Việc đã xong, nhưng có điều người dùng cần biết.
pub(crate) type Note = Option<String>;

/// Mã thoát khi đã xong mà có [`Note`]. Phần máy cũng báo về bằng mã này.
const DONE_WITH_NOTE: u32 = 3;

const TITLE: PCWSTR = w!("Phím Mộc");
const VERSION: &str = env!("CARGO_PKG_VERSION");

pub(crate) fn wide(path: &Path) -> Vec<u16> {
    path.as_os_str().encode_wide().chain([0]).collect()
}

fn message(text: &str, style: MESSAGEBOX_STYLE) {
    unsafe { MessageBoxW(None, &HSTRING::from(text), TITLE, style) };
}

/// Chạy phần máy: ngay trong tiến trình này nếu đã có quyền, không thì qua hộp thoại UAC.
fn machine_step(uninstall: bool, silent: bool, parent: HWND) -> Result<Note> {
    if unsafe { IsUserAnAdmin() }.as_bool() {
        return if uninstall {
            machine::uninstall()
        } else {
            machine::install()
        };
    }
    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    let exe = wide(&exe);
    let args = HSTRING::from(format!(
        "--machine-{}{}",
        if uninstall { "uninstall" } else { "install" },
        if silent { " --silent" } else { "" }
    ));
    let mut info = SHELLEXECUTEINFOW {
        cbSize: size_of::<SHELLEXECUTEINFOW>() as u32,
        // Lỗi thì bộ cài tự báo; hộp thoại của Windows chỉ làm việc gỡ đứng giữa chừng.
        fMask: SEE_MASK_NOCLOSEPROCESS | SEE_MASK_FLAG_NO_UI,
        hwnd: parent,
        lpVerb: w!("runas"),
        lpFile: PCWSTR(exe.as_ptr()),
        lpParameters: PCWSTR(args.as_ptr()),
        nShow: SW_HIDE.0,
        ..Default::default()
    };
    unsafe {
        ShellExecuteExW(&mut info).map_err(|e| {
            if e.code() == ERROR_CANCELLED.to_hresult() {
                "Chưa được cấp quyền quản trị nên chưa thay đổi gì.".to_string()
            } else {
                format!("Không xin được quyền quản trị: {e}")
            }
        })?;
        WaitForSingleObject(info.hProcess, INFINITE);
        let mut code = 1u32;
        let got = GetExitCodeProcess(info.hProcess, &mut code);
        let _ = CloseHandle(info.hProcess);
        got.map_err(|e| e.to_string())?;
        match code {
            0 => Ok(None),
            DONE_WITH_NOTE if uninstall => Ok(Some(task::NOT_REMOVED.into())),
            DONE_WITH_NOTE => Ok(Some(task::NOT_ADDED.into())),
            // Tiến trình có quyền đã hiện lý do cụ thể.
            _ => Err("Phần cần quyền quản trị không hoàn tất.".into()),
        }
    }
}

const NOT_HIDDEN: &str = "Chưa ẩn được bàn phím Telex, VNI có sẵn của Windows. Muốn ẩn thì mở Settings → Time & language → Language & region, bấm dấu ba chấm ở Tiếng Việt → Language options, rồi bỏ chúng khỏi mục Keyboards.";

/// `hide`: người dùng đồng ý ẩn bàn phím Telex, VNI có sẵn của Windows.
fn install(silent: bool, hide: bool, parent: HWND) -> Result<Note> {
    if let Some(why) = machine::unsupported() {
        return Err(why.into());
    }
    let was_keeping = user::stop_keeping();
    let prepared = user::prepare();
    let mut note = match prepared
        .clone()
        .and_then(|_| machine_step(false, silent, parent))
    {
        Ok(note) => note,
        Err(e) => {
            if prepared == Ok(true) {
                let _ = user::undo_prepare();
            }
            // Không cấp quyền quản trị thì bản cũ còn nguyên: chạy lại chương trình vừa tắt.
            if was_keeping {
                keep_choice(silent);
            }
            return Err(e);
        }
    };
    let enabled = user::enable();
    // Phím Mộc chưa vào được danh sách thì đừng ẩn bàn phím Tiếng Việt đang dùng được.
    if hide && enabled.is_ok() && user::hide_windows_keyboards().is_err() {
        note = Some(note.map_or_else(|| NOT_HIDDEN.into(), |n| format!("{n}\n\n{NOT_HIDDEN}")));
    }
    keep_choice(silent);
    finish(enabled, note)
}

/// Phần của người dùng hỏng thì vẫn nói luôn điều phần máy cần báo.
fn finish(result: Result<()>, note: Note) -> Result<Note> {
    match (result, note) {
        (Ok(()), note) => Ok(note),
        (Err(e), Some(note)) => Err(format!("{e}\n\n{note}")),
        (Err(e), None) => Err(e),
    }
}

/// Chạy chương trình nhớ bàn phím ngay, không đợi tới lần đăng nhập sau. Bộ cài đang có quyền quản trị
/// thì thôi: không để nó chạy suốt phiên với quyền đó. Cài im lặng cũng thôi: chương trình gọi bộ cài
/// có thể chờ mọi tiến trình con thoát. Lần mở khoá tới tác vụ của Windows sẽ chạy nó.
fn keep_choice(silent: bool) {
    if silent || unsafe { IsUserAnAdmin() }.as_bool() {
        return;
    }
    if let Ok(exe) = machine::settings_path() {
        let _ = std::process::Command::new(exe).arg(user::KEEP_ARG).spawn();
    }
}

/// `keep`: để lại bảng gõ tắt và cài đặt của người dùng.
fn uninstall(silent: bool, keep: bool, parent: HWND) -> Result<Note> {
    // Bỏ khỏi danh sách bàn phím trước, lúc DLL còn đăng ký. Lỗi ở đây không chặn việc gỡ.
    let was_keeping = user::stop_keeping();
    let restored = user::disable();
    let note = match machine_step(true, silent, parent) {
        Ok(note) => note,
        // Không cấp quyền quản trị thì bộ gõ còn nguyên: đưa bàn phím trở lại, không để người
        // dùng mất bộ gõ (và mất bảng gõ tắt) trong khi bộ cài báo là chưa thay đổi gì.
        Err(e) if !user::find_problems().contains(&user::Problem::NotInstalled) => {
            let _ = restored.undo();
            if was_keeping {
                keep_choice(silent);
            }
            return Err(e);
        }
        Err(e) => {
            return Err(format!(
                "{e}\n\nGõ tắt, cài đặt của bạn và những gì Phím Mộc nhớ để trả bàn phím Windows như cũ \
                 còn nguyên. Gỡ lại lần nữa để làm nốt."
            ));
        }
    };
    let forgotten = user::forget(keep, &restored);
    let result = match restored.problem() {
        Some(what) => Err(format!(
            "Đã gỡ bộ gõ, nhưng chưa trả lại được {what}.\n\nPhím Mộc còn giữ giá trị cũ của phần này: cài \
             lại rồi gỡ lần nữa thì được trả lại."
        )),
        None => forgotten,
    };
    finish(result, note)
}

/// Từ đây mọi DLL nạp theo tên chỉ được lấy từ System32, không lấy trong thư mục chứa bộ cài (thường là
/// thư mục Tải về, ai cũng thả file vào được). DLL liên kết sẵn đã theo `/DEPENDENTLOADFLAG`.
fn only_system_dlls() -> windows::core::Result<()> {
    unsafe { SetDefaultDllDirectories(LOAD_LIBRARY_SEARCH_SYSTEM32) }
}

fn main() {
    // Windows 10 trở lên luôn có hàm này. Hỏng thì vẫn cài được: đây chỉ là lớp chặn thêm.
    let _ = only_system_dlls();
    let args: Vec<String> = std::env::args_os()
        .skip(1)
        .map(|a| a.to_string_lossy().into_owned())
        .collect();
    let has = |name: &str| args.iter().any(|a| a == name);
    let silent = has("--silent");

    if has(user::MAKE_DEFAULT_ARG) {
        std::process::exit(i32::from(user::make_default().is_err()));
    }
    if has("--machine-install") || has("--machine-uninstall") {
        let result = if has("--machine-install") {
            machine::install()
        } else {
            machine::uninstall()
        };
        match result {
            Ok(None) => return,
            Ok(Some(_)) => std::process::exit(DONE_WITH_NOTE as i32),
            Err(e) => {
                if !silent {
                    message(&e, MB_ICONERROR);
                }
                std::process::exit(1);
            }
        }
    }

    let removing = has("--uninstall");
    let result = if !silent {
        match machine::unsupported().filter(|_| !removing) {
            Some(why) => Err(why.into()),
            None => ui::run(removing).map(|()| None),
        }
    } else if removing {
        uninstall(true, has("--keep-settings"), HWND::default())
    } else {
        install(true, has("--hide-windows-keyboards"), HWND::default())
    };
    match result {
        Ok(None) => {}
        Ok(Some(note)) => {
            eprintln!("{note}");
            std::process::exit(DONE_WITH_NOTE as i32);
        }
        Err(e) => {
            if !silent {
                message(&e, MB_ICONERROR);
            }
            eprintln!("{e}");
            std::process::exit(1);
        }
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use windows::Win32::System::LibraryLoader::LoadLibraryW;
    use windows::core::HSTRING;

    #[test]
    fn a_dll_planted_beside_the_installer_is_not_loaded() {
        let here = std::env::current_exe().unwrap();
        let system = std::path::PathBuf::from(std::env::var_os("SystemRoot").unwrap());
        let plant = |name: &str| {
            let path = here.with_file_name(name);
            std::fs::copy(system.join(r"System32\version.dll"), &path).unwrap();
            let loaded = unsafe { LoadLibraryW(&HSTRING::from(name)) }.is_ok();
            // Đã nạp thì chưa xoá được; lần chạy sau ghi đè lên.
            let _ = std::fs::remove_file(&path);
            loaded
        };
        let id = std::process::id();
        assert!(
            plant(&format!("phimmoc-thu-{id}-a.dll")),
            "bài thử không đo được gì"
        );
        super::only_system_dlls().unwrap();
        assert!(!plant(&format!("phimmoc-thu-{id}-b.dll")));
    }
}
