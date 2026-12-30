//! Giao diện bộ cài: các trang của một hộp thoại TaskDialog (có sẵn trong Windows, tự theo DPI,
//! đọc được bằng trình đọc màn hình).
//!
//! Trang đầu → đang làm → kết quả. Việc nặng chạy ở luồng riêng; hộp thoại hỏi kết quả theo nhịp
//! đồng hồ của nó.

use std::sync::mpsc::{Receiver, TryRecvError, channel};

use windows::Win32::Foundation::{HINSTANCE, HWND, LPARAM, S_FALSE, S_OK, WPARAM};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::Controls::*;
use windows::Win32::UI::Shell::ShellExecuteW;
use windows::Win32::UI::WindowsAndMessaging::{IDCANCEL, SW_SHOWNORMAL, SendMessageW};
use windows::core::{BOOL, HRESULT, HSTRING, PCWSTR, w};

use crate::machine::{self, Age};
use crate::{Note, Result, VERSION, install, uninstall};

const GO_INSTALL: i32 = 101;
const ASK_REMOVE: i32 = 102;
const GO_REMOVE: i32 = 103;
const OPEN_SETTINGS: i32 = 104;
const GO_REMOVE_KEEP: i32 = 105;
/// Các nút cần quyền quản trị: có hình khiên.
const ELEVATED: [i32; 3] = [GO_INSTALL, GO_REMOVE, GO_REMOVE_KEEP];

const ABOUT: &str = "Tác giả: Mai Mỹ Toàn, phát triển cùng Claude (Anthropic). Mã nguồn mở theo giấy phép MIT hoặc Apache-2.0.";

/// Chỗ chứa chữ của một trang. TaskDialog giữ con trỏ tới chữ nên trang sống tới khi thoát
/// chương trình (chỉ vài trang, vài trăm byte).
#[derive(Default)]
struct Page {
    head: String,
    body: String,
    more: String,
    footer: &'static str,
    /// Nút dạng dòng lớn: mã nút, "tên\nlời giải thích".
    links: Vec<(i32, String)>,
    busy: bool,
    icon: Option<PCWSTR>,
    /// Ô đánh dấu dưới các nút, lúc đầu để trống.
    ask: &'static str,
}

#[derive(Default)]
struct Dialog {
    working: Option<Receiver<Result<Note>>>,
    removing: bool,
    /// Người dùng đánh dấu ẩn bàn phím Telex, VNI của Windows.
    hide: bool,
    /// Nút có hình khiên của trang đang hiện. Chỉ gửi thông điệp cho nút có thật.
    shields: Vec<i32>,
}

fn leak(text: &str) -> PCWSTR {
    if text.is_empty() {
        return PCWSTR::null();
    }
    PCWSTR(Box::leak(Box::new(HSTRING::from(text))).as_ptr())
}

impl Page {
    fn config(self, dialog: *mut Dialog) -> &'static TASKDIALOGCONFIG {
        let buttons: Vec<TASKDIALOG_BUTTON> = self
            .links
            .iter()
            .map(|(id, text)| TASKDIALOG_BUTTON {
                nButtonID: *id,
                pszButtonText: leak(text),
            })
            .collect();
        // SAFETY: xem `start`.
        unsafe {
            (*dialog).shields = ELEVATED
                .into_iter()
                .filter(|id| self.links.iter().any(|(link, _)| link == id))
                .collect();
        }
        let buttons: &'static [TASKDIALOG_BUTTON] = buttons.leak();
        let mut flags = TDF_ALLOW_DIALOG_CANCELLATION | TDF_CALLBACK_TIMER | TDF_SIZE_TO_CONTENT;
        if !buttons.is_empty() {
            flags |= TDF_USE_COMMAND_LINKS;
        }
        if self.busy {
            flags |= TDF_SHOW_MARQUEE_PROGRESS_BAR;
        }
        let instance = unsafe { GetModuleHandleW(None) }.unwrap_or_default();
        Box::leak(Box::new(TASKDIALOGCONFIG {
            cbSize: size_of::<TASKDIALOGCONFIG>() as u32,
            hInstance: HINSTANCE(instance.0),
            dwFlags: flags,
            // Còn việc đang làm thì chỉ có nút Huỷ (bị khoá); xong thì là nút Đóng.
            dwCommonButtons: if self.busy || !buttons.is_empty() && self.icon.is_none() {
                TDCBF_CANCEL_BUTTON
            } else {
                TDCBF_CLOSE_BUTTON
            },
            pszWindowTitle: w!("Cài đặt bộ gõ Phím Mộc"),
            Anonymous1: TASKDIALOGCONFIG_0 {
                // Biểu tượng số 1 của chính bộ cài.
                pszMainIcon: self.icon.unwrap_or(PCWSTR(std::ptr::without_provenance(1))),
            },
            pszMainInstruction: leak(&self.head),
            pszContent: leak(&self.body),
            cButtons: buttons.len() as u32,
            pButtons: buttons.as_ptr(),
            nDefaultButton: buttons.first().map_or(0, |b| b.nButtonID),
            pszExpandedInformation: leak(&self.more),
            pszExpandedControlText: w!("Ẩn chi tiết"),
            pszCollapsedControlText: w!("Bộ cài sẽ làm gì?"),
            pszFooter: leak(self.footer),
            pszVerificationText: leak(self.ask),
            pfCallback: Some(callback),
            lpCallbackData: dialog as isize,
            ..Default::default()
        }))
    }
}

const ASK_HIDE: &str = "Ẩn bàn phím Telex, VNI có sẵn của Windows, để khi chọn VIE luôn là Phím Mộc. Gỡ Phím Mộc thì chúng được trả lại.";

/// `ask_hide`: người dùng đang có bàn phím Telex hay VNI của Windows.
fn first_page(installed: Option<&str>, ask_hide: bool) -> Page {
    let install = |title: String, note: &str| (GO_INSTALL, format!("{title}\n{note}"));
    let (body, first) = match installed {
        None => (
            "Bộ gõ tiếng Việt cho Windows 10 và 11: Telex, VNI, gõ tắt, chuyển mã, nhớ V/E từng ứng dụng.".to_string(),
            install("Cài đặt".into(), "Mất vài giây. Windows sẽ hỏi quyền quản trị một lần."),
        ),
        Some(old) => {
            let title = match machine::compare(old, VERSION) {
                Age::Older => format!("Nâng cấp lên {VERSION}"),
                Age::Same => "Cài lại".to_string(),
                Age::Newer => format!("Thay bằng bản cũ hơn ({VERSION})"),
            };
            (
                format!("Máy này đang có Phím Mộc {old}."),
                install(title, "Giữ nguyên bảng gõ tắt và cài đặt. Ứng dụng đang mở dùng bản mới khi mở lại."),
            )
        }
    };
    let mut links = vec![first];
    if installed.is_some() {
        links.push((
            ASK_REMOVE,
            "Gỡ Phím Mộc\nTrả cài đặt bàn phím của Windows như cũ.".into(),
        ));
    }
    Page {
        head: format!("Phím Mộc {VERSION}"),
        body,
        more: String::from(
            "Bộ cài sẽ:\n\
             • Chép bộ gõ (64-bit và 32-bit) vào Program Files\\PhimMoc và đăng ký với Windows.\n\
             • Thêm Phím Mộc vào ngôn ngữ Tiếng Việt, làm bàn phím mặc định của Tiếng Việt.\n\
             • Tắt phím nóng Ctrl+Shift đổi bàn phím của Windows, vì Phím Mộc dùng phím này để đổi V/E.\n\
             • Thêm một tác vụ của Windows: khi bạn đăng nhập hay mở khoá màn hình, một chương trình nhỏ chọn lại Phím Mộc (Windows hay tự đổi sang ENG lúc đó), canh khoảng một phút rồi thoát. Nó không đọc chữ bạn gõ, không ghi lại bạn dùng bàn phím nào.\n\
             • Thêm hai mục vào menu Start: cửa sổ cài đặt và ô gõ nhanh (Ctrl+Alt+G).",
        ),
        footer: ABOUT,
        links,
        ask: if ask_hide { ASK_HIDE } else { "" },
        ..Default::default()
    }
}

fn remove_page() -> Page {
    Page {
        head: "Gỡ Phím Mộc khỏi máy?".into(),
        body: "Bàn phím và phím nóng Ctrl+Shift của Windows được trả lại như trước khi cài.".into(),
        links: vec![
            (
                GO_REMOVE_KEEP,
                "Gỡ, giữ lại gõ tắt và cài đặt\nCài lại sau này là dùng tiếp được ngay.".into(),
            ),
            (
                GO_REMOVE,
                "Gỡ sạch\nXoá luôn bảng gõ tắt, kiểu gõ và chế độ V/E đã nhớ.".into(),
            ),
        ],
        ..Default::default()
    }
}

fn busy_page(removing: bool) -> Page {
    Page {
        head: if removing {
            "Đang gỡ Phím Mộc…"
        } else {
            "Đang cài Phím Mộc…"
        }
        .into(),
        body: "Bấm Yes (Có) nếu Windows hỏi quyền quản trị.".into(),
        busy: true,
        ..Default::default()
    }
}

fn done_page(removing: bool, result: &Result<Note>) -> Page {
    let mut page = finished(removing, result);
    if let Ok(Some(note)) = result {
        page.body = format!("{}\n\n{note}", page.body);
    }
    page
}

fn finished(removing: bool, result: &Result<Note>) -> Page {
    match result {
        Err(e) => Page {
            head: if removing { "Chưa gỡ xong" } else { "Chưa cài xong" }.into(),
            body: e.clone(),
            icon: Some(TD_ERROR_ICON),
            ..Default::default()
        },
        Ok(_) if removing => Page {
            head: "Đã gỡ Phím Mộc".into(),
            body: "Ứng dụng đang mở còn giữ bộ gõ tới khi đóng; vài file cũ được dọn ở lần khởi động máy sau.".into(),
            ..Default::default()
        },
        Ok(_) => Page {
            head: "Đã cài xong Phím Mộc".into(),
            body: "• Alt+Shift hoặc Win+Space: chọn Phím Mộc.\n\
                   • Ctrl+Shift: đổi Việt / Anh.\n\
                   • Chuột phải vào nút V/E trên thanh tác vụ: kiểu gõ, gõ tắt, cài đặt.\n\n\
                   Ứng dụng đang mở cần mở lại để dùng bản mới."
                .into(),
            links: vec![(OPEN_SETTINGS, "Mở cài đặt\nChọn Telex hay VNI, thêm chữ gõ tắt.".into())],
            ..Default::default()
        },
    }
}

fn tell(window: HWND, msg: TASKDIALOG_MESSAGES, w: usize, l: isize) {
    unsafe { SendMessageW(window, msg.0 as u32, Some(WPARAM(w)), Some(LPARAM(l))) };
}

fn show(window: HWND, page: Page, dialog: *mut Dialog) {
    let config: *const TASKDIALOGCONFIG = page.config(dialog);
    tell(window, TDM_NAVIGATE_PAGE, 0, config as isize);
}

fn start(window: HWND, dialog: *mut Dialog, removing: bool, keep: bool) {
    let (tx, rx) = channel();
    // SAFETY: `dialog` trỏ tới biến trong `run`, còn sống suốt thời gian hộp thoại mở; mọi lời gọi
    // đều ở luồng của hộp thoại và không giữ tham chiếu qua lần gọi khác.
    unsafe {
        (*dialog).working = Some(rx);
        (*dialog).removing = removing;
    }
    show(window, busy_page(removing), dialog);
    let parent = window.0 as isize;
    // SAFETY: như trên.
    let hide = unsafe { (*dialog).hide };
    std::thread::spawn(move || {
        let work = || {
            if removing {
                uninstall(false, keep, HWND(parent as _))
            } else {
                install(false, hide, HWND(parent as _))
            }
        };
        let _ = tx.send(work());
    });
}

/// Luồng làm việc đã xong chưa; xong thì chuyển sang trang kết quả.
fn poll(window: HWND, dialog: *mut Dialog) {
    // SAFETY: xem `start`.
    let state = unsafe { &mut *dialog };
    let Some(working) = &state.working else {
        return;
    };
    let result = match working.try_recv() {
        Err(TryRecvError::Empty) => return,
        Err(TryRecvError::Disconnected) => Err("Bộ cài gặp lỗi bất ngờ. Hãy chạy lại.".into()),
        Ok(result) => result,
    };
    state.working = None;
    let page = done_page(state.removing, &result);
    show(window, page, dialog);
}

unsafe extern "system" fn callback(
    window: HWND,
    msg: u32,
    w: WPARAM,
    l: LPARAM,
    data: isize,
) -> HRESULT {
    let dialog = data as *mut Dialog;
    // SAFETY: xem `start`.
    let busy = unsafe { (*dialog).working.is_some() };
    match TASKDIALOG_NOTIFICATIONS(msg as i32) {
        TDN_CREATED | TDN_NAVIGATED => {
            if busy {
                tell(window, TDM_SET_PROGRESS_BAR_MARQUEE, 1, 0);
                tell(window, TDM_ENABLE_BUTTON, IDCANCEL.0 as usize, 0);
            } else {
                // SAFETY: xem `start`.
                for id in unsafe { std::mem::take(&mut (*dialog).shields) } {
                    let shield = TDM_SET_BUTTON_ELEVATION_REQUIRED_STATE;
                    tell(window, shield, id as usize, 1);
                }
            }
        }
        TDN_TIMER => poll(window, dialog),
        // SAFETY: xem `start`.
        TDN_VERIFICATION_CLICKED => unsafe { (*dialog).hide = w.0 != 0 },
        // Đang làm dở thì không cho đóng.
        TDN_BUTTON_CLICKED if busy => return S_FALSE,
        TDN_BUTTON_CLICKED => match w.0 as i32 {
            GO_INSTALL => start(window, dialog, false, false),
            ASK_REMOVE => show(window, remove_page(), dialog),
            GO_REMOVE => start(window, dialog, true, false),
            GO_REMOVE_KEEP => start(window, dialog, true, true),
            OPEN_SETTINGS => {
                open_settings();
                return S_OK;
            }
            _ => return S_OK,
        },
        _ => {
            let _ = l;
        }
    }
    // Với TDN_BUTTON_CLICKED: S_FALSE giữ hộp thoại mở để sang trang khác.
    if msg == TDN_BUTTON_CLICKED.0 as u32 {
        S_FALSE
    } else {
        S_OK
    }
}

fn open_settings() {
    if let Ok(exe) = machine::settings_path() {
        let exe = HSTRING::from(exe.as_os_str());
        unsafe { ShellExecuteW(None, w!("open"), &exe, None, None, SW_SHOWNORMAL) };
    }
}

/// Hiện bộ cài; trả về khi người dùng đóng.
pub(crate) fn run(removing: bool) -> Result<()> {
    let mut dialog = Dialog::default();
    let page = if removing {
        remove_page()
    } else {
        first_page(
            machine::installed_version().as_deref(),
            phimmoc_keyboard::has_windows_keyboards(),
        )
    };
    let config = page.config(&raw mut dialog);
    // Không đưa chỗ nhận kết quả thì Windows hiện ô đánh dấu nhưng khoá nó, không ai bấm được.
    let mut ticked = BOOL::default();
    unsafe { TaskDialogIndirect(config, None, None, Some(&mut ticked)) }.map_err(|e| e.to_string())
}
