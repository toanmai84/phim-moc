//! Bộ cài Phím Mộc: `phimmoc-setup.exe [--install | --uninstall [--keep-settings]] [--silent]`.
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
mod task;
mod ui;

use std::os::windows::ffi::OsStrExt;
use std::path::Path;

use phimmoc_keyboard as user;
use windows::Win32::Foundation::{CloseHandle, ERROR_CANCELLED, HWND};
use windows::Win32::System::LibraryLoader::{
    LOAD_LIBRARY_SEARCH_SYSTEM32, SetDefaultDllDirectories,
};
use windows::Win32::System::SystemInformation::IMAGE_FILE_MACHINE_AMD64;
use windows::Win32::System::Threading::{
    GetCurrentProcess, GetExitCodeProcess, INFINITE, IsWow64Process2, WaitForSingleObject,
};
use windows::Win32::UI::Shell::{
    IsUserAnAdmin, SEE_MASK_FLAG_NO_UI, SEE_MASK_NOCLOSEPROCESS, SHELLEXECUTEINFOW, ShellExecuteExW,
};
use windows::Win32::UI::WindowsAndMessaging::{
    MB_ICONERROR, MESSAGEBOX_STYLE, MessageBoxW, SW_HIDE,
};
use windows::core::{HSTRING, PCWSTR, w};

pub(crate) use phimmoc_config::Result;

const TITLE: PCWSTR = w!("Phím Mộc");
const VERSION: &str = env!("CARGO_PKG_VERSION");

pub(crate) fn wide(path: &Path) -> Vec<u16> {
    path.as_os_str().encode_wide().chain([0]).collect()
}

fn message(text: &str, style: MESSAGEBOX_STYLE) {
    unsafe { MessageBoxW(None, &HSTRING::from(text), TITLE, style) };
}

/// Bản hiện tại chỉ có DLL x64 và x86. Máy ARM64 cần DLL ARM64: không cài nửa vời.
fn supported_machine() -> bool {
    let (mut process, mut native) = Default::default();
    unsafe { IsWow64Process2(GetCurrentProcess(), &mut process, Some(&mut native)) }.is_ok()
        && native == IMAGE_FILE_MACHINE_AMD64
}

/// Chạy phần máy: ngay trong tiến trình này nếu đã có quyền, không thì qua hộp thoại UAC.
fn machine_step(uninstall: bool, silent: bool, parent: HWND) -> Result<()> {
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
        if code == 0 {
            Ok(())
        } else {
            // Tiến trình có quyền đã hiện lý do cụ thể.
            Err("Phần cần quyền quản trị không hoàn tất.".into())
        }
    }
}

const NOT_X64: &str = "Bản này chỉ dùng cho Windows 64-bit (x64), chưa hỗ trợ máy ARM.";

fn install(silent: bool, parent: HWND) -> Result<()> {
    if !supported_machine() {
        return Err(NOT_X64.into());
    }
    let was_keeping = user::stop_keeping();
    let prepared = user::prepare();
    if let Err(e) = prepared
        .clone()
        .and_then(|_| machine_step(false, silent, parent))
    {
        if prepared == Ok(true) {
            let _ = user::undo_prepare();
        }
        // Không cấp quyền quản trị thì bản cũ còn nguyên: chạy lại chương trình vừa tắt.
        if was_keeping {
            keep_choice(silent);
        }
        return Err(e);
    }
    let enabled = user::enable();
    keep_choice(silent);
    enabled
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
fn uninstall(silent: bool, keep: bool, parent: HWND) -> Result<()> {
    // Bỏ khỏi danh sách bàn phím trước, lúc DLL còn đăng ký. Lỗi ở đây không chặn việc gỡ.
    let was_keeping = user::stop_keeping();
    let user = user::disable();
    if let Err(e) = machine_step(true, silent, parent) {
        // Không cấp quyền quản trị thì bộ gõ còn nguyên: đưa bàn phím trở lại, không để người
        // dùng mất bộ gõ (và mất bảng gõ tắt) trong khi bộ cài báo là chưa thay đổi gì.
        if !user::find_problems().contains(&user::Problem::NotInstalled) {
            let _ = user::enable();
            if was_keeping {
                keep_choice(silent);
            }
        }
        return Err(e);
    }
    user.and(user::forget(keep))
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
        if let Err(e) = result {
            if !silent {
                message(&e, MB_ICONERROR);
            }
            std::process::exit(1);
        }
        return;
    }

    let removing = has("--uninstall");
    let result = if !silent {
        if removing || supported_machine() {
            ui::run(removing)
        } else {
            Err(NOT_X64.into())
        }
    } else if removing {
        uninstall(true, has("--keep-settings"), HWND::default())
    } else {
        install(true, HWND::default())
    };
    if let Err(e) = result {
        if !silent {
            message(&e, MB_ICONERROR);
        }
        eprintln!("{e}");
        std::process::exit(1);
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
