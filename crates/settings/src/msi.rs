//! Những việc Windows Installer không tự làm được khi cài, gỡ bằng bộ cài MSI (`crates/msi`): đăng ký bộ gõ với TSF,
//! tác vụ của Windows, danh sách bàn phím của người dùng. Windows Installer chép tệp xong thì gọi
//! `phimmoc-settings.exe --msi <bước>`, mỗi bước một tiến trình.
//!
//! - Chạy bằng tài khoản hệ thống: `add`, `remove`, `keep-hotkey`, `give-hotkey-back`.
//! - Chạy bằng tài khoản đang dùng máy: `prepare`, `unprepare`, `welcome`, `enable`, `leave`, `come-back`, `forget`.
//!
//! Thêm `ask` thì được hiện hộp thoại; cài im lặng thì không có.

use std::process::Command;

use phimmoc_keyboard::{self as user, task};
use phimmoc_tsf::register;
use windows::Win32::Foundation::{HINSTANCE, HWND, LPARAM, S_OK, WPARAM};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::Controls::{
    TASKDIALOG_BUTTON, TASKDIALOG_COMMON_BUTTON_FLAGS, TASKDIALOGCONFIG, TASKDIALOGCONFIG_0,
    TD_WARNING_ICON, TDCBF_CLOSE_BUTTON, TDF_ALLOW_DIALOG_CANCELLATION, TDF_SIZE_TO_CONTENT,
    TDF_USE_COMMAND_LINKS, TDN_CREATED, TaskDialogIndirect,
};
use windows::Win32::UI::Shell::IsUserAnAdmin;
use windows::Win32::UI::WindowsAndMessaging::{
    ASFW_ANY, AllowSetForegroundWindow, HWND_NOTOPMOST, HWND_TOPMOST, SWP_NOMOVE, SWP_NOSIZE,
    SetForegroundWindow, SetWindowPos,
};
use windows::core::{BOOL, HRESULT, HSTRING, PCWSTR, w};

use crate::{config::Result, hotkey};

const OPEN_SETTINGS: i32 = 101;
const KEEP: i32 = 102;
const ERASE: i32 = 103;

const DONE: &str = "• Alt+Shift hoặc Win+Space: chọn Phím Mộc.\n\
                    • Ctrl+Shift: đổi Việt / Anh.\n\
                    • Chuột phải vào nút V/E trên thanh tác vụ: kiểu gõ, gõ tắt, cài đặt.\n\n\
                    Ứng dụng đang mở cần mở lại để dùng bản mới.";
const WHAT_WAS_DONE: &str = "Bộ cài đã:\n\
     • Chép bộ gõ (64-bit và 32-bit) vào Program Files\\PhimMoc và đăng ký với Windows.\n\
     • Thêm Phím Mộc vào ngôn ngữ Tiếng Việt, làm bàn phím mặc định của Tiếng Việt.\n\
     • Tắt phím nóng Ctrl+Shift đổi bàn phím của Windows, vì Phím Mộc dùng phím này để đổi V/E.\n\
     • Thêm một tác vụ của Windows: khi bạn đăng nhập hay mở khoá màn hình, một chương trình nhỏ chọn lại Phím Mộc (Windows hay tự đổi sang ENG lúc đó), canh khoảng một phút rồi thoát. Nó không đọc chữ bạn gõ, không ghi lại bạn dùng bàn phím nào.\n\
     • Thêm hai mục vào menu Start: cửa sổ cài đặt và ô gõ nhanh (Ctrl+Alt+G).\n\n\
     Gỡ trong Settings → Apps → Installed apps thì mọi thứ trên được trả lại như cũ.";
const ASK_HIDE: &str = "Ẩn bàn phím Telex, VNI có sẵn của Windows, để khi chọn VIE luôn là Phím Mộc. Gỡ Phím Mộc thì chúng được trả lại.";

/// Windows Installer mở chương trình này từ phía sau: không đưa lên thì hộp thoại nằm khuất dưới cửa sổ khác.
unsafe extern "system" fn bring_up(
    dialog: HWND,
    message: u32,
    _: WPARAM,
    _: LPARAM,
    _: isize,
) -> HRESULT {
    if message == TDN_CREATED.0 as u32 {
        // Lên trên cùng rồi thôi ghim ở đó, để người dùng vẫn đưa cửa sổ khác lên trước nó được.
        for place in [HWND_TOPMOST, HWND_NOTOPMOST] {
            let _ =
                unsafe { SetWindowPos(dialog, Some(place), 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE) };
        }
        let _ = unsafe { SetForegroundWindow(dialog) };
    }
    S_OK
}

/// Một trang hộp thoại. Trả về nút đã bấm, và ô dưới cùng có được đánh dấu không.
struct Page<'a> {
    head: &'a str,
    body: &'a str,
    more: &'a str,
    check: &'a str,
    links: &'a [(i32, &'a str)],
    warning: bool,
    close: bool,
}

impl Page<'_> {
    fn show(&self) -> (i32, bool) {
        let wide = |text: &str| HSTRING::from(text);
        // Chuỗi rỗng phải là con trỏ rỗng, không thì hộp thoại chừa chỗ trống cho nó.
        let point = |text: &HSTRING| match text.is_empty() {
            true => PCWSTR::null(),
            false => PCWSTR(text.as_ptr()),
        };
        let texts = [self.head, self.body, self.more, self.check].map(wide);
        let names: Vec<HSTRING> = self.links.iter().map(|(_, text)| wide(text)).collect();
        let buttons: Vec<TASKDIALOG_BUTTON> = (self.links.iter().zip(&names))
            .map(|((id, _), name)| TASKDIALOG_BUTTON {
                nButtonID: *id,
                pszButtonText: PCWSTR(name.as_ptr()),
            })
            .collect();
        let instance = unsafe { GetModuleHandleW(None) }.unwrap_or_default();
        let config = TASKDIALOGCONFIG {
            cbSize: size_of::<TASKDIALOGCONFIG>() as u32,
            hInstance: HINSTANCE(instance.0),
            dwFlags: TDF_ALLOW_DIALOG_CANCELLATION | TDF_SIZE_TO_CONTENT | TDF_USE_COMMAND_LINKS,
            dwCommonButtons: if self.close {
                TDCBF_CLOSE_BUTTON
            } else {
                TASKDIALOG_COMMON_BUTTON_FLAGS(0)
            },
            pszWindowTitle: w!("Cài đặt bộ gõ Phím Mộc"),
            Anonymous1: TASKDIALOGCONFIG_0 {
                // Biểu tượng số 1 của chính chương trình này.
                pszMainIcon: if self.warning {
                    TD_WARNING_ICON
                } else {
                    PCWSTR(std::ptr::without_provenance(1))
                },
            },
            pszMainInstruction: point(&texts[0]),
            pszContent: point(&texts[1]),
            cButtons: buttons.len() as u32,
            pButtons: buttons.as_ptr(),
            pszExpandedInformation: point(&texts[2]),
            pszExpandedControlText: w!("Ẩn chi tiết"),
            pszCollapsedControlText: w!("Bộ cài đã làm gì?"),
            pszVerificationText: point(&texts[3]),
            pfCallback: Some(bring_up),
            ..Default::default()
        };
        let (mut pressed, mut ticked) = (0, BOOL::default());
        let shown =
            unsafe { TaskDialogIndirect(&config, Some(&mut pressed), None, Some(&mut ticked)) };
        (if shown.is_ok() { pressed } else { 0 }, ticked.as_bool())
    }
}

fn say(head: &str, body: &str) {
    Page {
        head,
        body,
        more: "",
        check: "",
        links: &[],
        warning: true,
        close: true,
    }
    .show();
}

/// Việc của máy, sau khi Windows Installer đã chép tệp và ghi khoá của hai DLL.
fn add() -> Result<()> {
    register::register_profile()
        .map_err(|e| format!("Windows không đăng ký được Phím Mộc: {e}"))?;
    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    // Máy tắt Task Scheduler thì vẫn gõ được, chỉ là đăng nhập xong phải tự chọn Phím Mộc.
    let _ = task::add(&exe);
    Ok(())
}

fn remove() -> Result<()> {
    let profile = register::unregister_profile();
    task::remove().and(profile.map_err(|e| e.to_string()))
}

/// Việc của người dùng, khi máy đã cài xong.
fn enable(ask: bool, hide: bool) -> Result<()> {
    let result = user::enable();
    // Bộ cài có quyền quản trị thì thôi: không để chương trình này canh bàn phím với quyền đó.
    if ask && !unsafe { IsUserAnAdmin() }.as_bool() {
        let exe = std::env::current_exe().map_err(|e| e.to_string())?;
        let _ = Command::new(exe).arg(user::KEEP_ARG).spawn();
    }
    if !ask {
        // Phím Mộc chưa vào được danh sách thì đừng ẩn bàn phím Tiếng Việt đang dùng được.
        return result.and_then(|()| {
            if hide {
                user::hide_windows_keyboards()
            } else {
                Ok(())
            }
        });
    }
    let mut body = DONE.to_string();
    if task::is_missing() {
        body = format!("{body}\n\n{}", task::NOT_ADDED);
    }
    if let Err(e) = &result {
        body = format!("{e}\n\n{body}");
    }
    let (pressed, hide) = Page {
        head: if result.is_ok() {
            "Đã cài xong Phím Mộc"
        } else {
            "Đã cài Phím Mộc, nhưng chưa thêm được vào danh sách bàn phím"
        },
        body: &body,
        more: WHAT_WAS_DONE,
        check: if result.is_ok() && user::has_windows_keyboards() {
            ASK_HIDE
        } else {
            ""
        },
        links: &[(
            OPEN_SETTINGS,
            "Mở cài đặt\nChọn Telex hay VNI, thêm chữ gõ tắt.",
        )],
        warning: result.is_err(),
        close: true,
    }
    .show();
    if hide && let Err(e) = user::hide_windows_keyboards() {
        say("Chưa ẩn được bàn phím Telex, VNI của Windows", &e);
    }
    if pressed == OPEN_SETTINGS {
        let exe = std::env::current_exe().map_err(|e| e.to_string())?;
        let _ = Command::new(exe).spawn();
    }
    result
}

/// Mở `enable ask` trong một tiến trình khác rồi về ngay, để cửa sổ của Windows Installer đóng lại.
fn welcome() -> Result<()> {
    // Nhường quyền lên trước cho tiến trình sắp mở.
    let _ = unsafe { AllowSetForegroundWindow(ASFW_ANY) };
    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    let opened = Command::new(exe).args(["--msi", "enable", "ask"]).spawn();
    opened.map(drop).map_err(|e| e.to_string())
}

/// `keep`: giữ gõ tắt và cài đặt. Đóng hộp thoại mà không chọn thì giữ.
fn forget(ask: bool, keep: bool) -> Result<()> {
    let keep = if ask {
        let links = [
            (
                KEEP,
                "Giữ lại gõ tắt và cài đặt\nCài lại sau này là dùng tiếp được ngay.",
            ),
            (
                ERASE,
                "Xoá sạch\nXoá luôn bảng gõ tắt, kiểu gõ và chế độ V/E đã nhớ.",
            ),
        ];
        let page = Page {
            head: "Giữ lại bảng gõ tắt và cài đặt của bạn?",
            body: "Bàn phím và phím nóng Ctrl+Shift của Windows đã được trả lại như trước khi cài.",
            more: "",
            check: "",
            links: &links,
            warning: false,
            close: false,
        };
        page.show().0 != ERASE
    } else {
        keep
    };
    user::forget_after_leaving(keep)
}

/// `None`: không phải một bước của bộ cài.
pub(crate) fn run(args: &[&str]) -> Option<Result<()>> {
    let ["--msi", step, options @ ..] = args else {
        return None;
    };
    let has = |name| options.contains(&name);
    Some(match *step {
        "prepare" => {
            user::stop_keeping();
            user::prepare().map(drop)
        }
        "unprepare" => user::undo_prepare(),
        "add" => add(),
        "remove" => remove(),
        "keep-hotkey" => hotkey::keep(),
        "give-hotkey-back" => hotkey::give_back(),
        "welcome" => welcome(),
        "enable" => enable(has("ask"), has("hide")),
        "leave" => {
            user::stop_keeping();
            user::leave()
        }
        "come-back" => user::come_back(),
        "forget" => forget(has("ask"), has("keep")),
        _ => Err(format!("Không có bước {step}")),
    })
}
