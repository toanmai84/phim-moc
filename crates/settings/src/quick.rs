//! Ô gõ nhanh (`phimmoc-settings.exe --quick`): cho game và phần mềm không nhận bộ gõ.
//!
//! Gõ tiếng Việt vào ô này, Enter thì chữ được gửi sang cửa sổ vừa dùng như phím Unicode. Mở
//! bằng lối tắt trong Start (có phím nóng, do Explorer nhận), nên không cần chương trình chạy nền.

use std::cell::{Cell, RefCell};
use std::time::{Duration, Instant};

use phimmoc_engine::{Charset, convert_charset};
use phimmoc_tsf::{CLSID_PHIMMOC, LANGID_VIETNAMESE, PROFILE_PHIMMOC};
use windows::Win32::Foundation::{E_ACCESSDENIED, HWND, LPARAM, LRESULT, RECT, WPARAM};
use windows::Win32::Graphics::Dwm::{DWMWA_CLOAKED, DwmGetWindowAttribute};
use windows::Win32::Graphics::Gdi::{
    GetMonitorInfoW, MONITOR_DEFAULTTONEAREST, MONITORINFO, MonitorFromWindow,
};
use windows::Win32::System::Com::{
    CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED, CoCreateInstance, CoInitializeEx,
};
use windows::Win32::UI::Controls::EM_SETLIMITTEXT;
use windows::Win32::UI::Input::KeyboardAndMouse::{
    GetAsyncKeyState, GetKeyboardLayout, INPUT, INPUT_0, INPUT_KEYBOARD, KEYBDINPUT,
    KEYEVENTF_KEYUP, KEYEVENTF_UNICODE, SendInput, VK_CONTROL, VK_LWIN, VK_MENU, VK_RETURN,
    VK_RWIN, VK_SHIFT,
};
use windows::Win32::UI::TextServices::{
    CLSID_TF_InputProcessorProfiles, GUID_TFCAT_TIP_KEYBOARD, ITfInputProcessorProfileMgr,
    TF_INPUTPROCESSORPROFILE, TF_IPPMF_DONTCARECURRENTINPUTLANGUAGE, TF_PROFILETYPE_INPUTPROCESSOR,
};
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::{Result, w};

use crate::layout::{Form, Item, Kind, Page, row};
use crate::window::{View, common_proc};
use crate::{ID_CLOSE, app_of, focus, item, send, set_text, text_of, warn};

const ID_SEND: i32 = IDOK.0;
const ID_LINE: i32 = 300;
const ID_NOTE: i32 = 301;
/// Bộ đếm giờ xem người dùng đang ở cửa sổ nào.
const LOOK: usize = 1;
/// Bộ đếm giờ xem lại bàn phím ngay sau khi ô lên trước (xem [`hold`]).
const HOLD: usize = 2;
/// Hỏi lại mấy lần, cách nhau bao nhiêu mili giây. Ngắn hơn thời gian người dùng kịp tự đổi bàn phím.
const HOLD_TIMES: u32 = 4;
const HOLD_EVERY: u32 = 30;
/// Ô chat của game thường ngắn hơn nhiều; đây chỉ là mức chặn.
const MAX_LINE: usize = 2000;
/// Số chữ gửi mỗi lần.
const PART: usize = 8;
/// Bị chen ngang thì giữ lại bao nhiêu đoạn vừa gửi (xem `wait_until_read`: ứng dụng quá bận thì không chờ mãi).
const KEPT: usize = 3;

pub(crate) const VIEW: View = View {
    class: w!("PhimMocQuick"),
    title: w!("Ô gõ nhanh – Phím Mộc"),
    icon: 2,
    proc: wndproc,
    form,
    // Màn hình của ứng dụng nhận chữ.
    monitor: || unsafe { MonitorFromWindow(TARGET.get(), MONITOR_DEFAULTTONEAREST) },
    dress: |_, _| {},
    ready,
};

thread_local! {
    /// Cửa sổ nhận chữ.
    static TARGET: Cell<HWND> = Cell::default();
    /// Cửa sổ ở tiền cảnh lúc nhìn lần trước.
    static SEEN: Cell<HWND> = Cell::default();
    /// Lần nhìn trước, ô này có ở tiền cảnh không.
    static FRONT: Cell<bool> = const { Cell::new(false) };
    /// Còn hỏi lại bàn phím mấy lần nữa.
    static HOLDING: Cell<u32> = const { Cell::new(0) };
    /// Bàn phím trước khi mở ô, để trả lại.
    static KEYBOARD: RefCell<Option<Keyboard>> = const { RefCell::new(None) };
}

struct Keyboard {
    profiles: ITfInputProcessorProfileMgr,
    before: TF_INPUTPROCESSORPROFILE,
}

impl Keyboard {
    /// Chuyển ô này sang Phím Mộc, khỏi bắt người dùng bấm Alt+Shift.
    fn switch() -> Result<Self> {
        unsafe {
            CoInitializeEx(None, COINIT_APARTMENTTHREADED).ok()?;
            let profiles: ITfInputProcessorProfileMgr =
                CoCreateInstance(&CLSID_TF_InputProcessorProfiles, None, CLSCTX_INPROC_SERVER)?;
            let mut before = TF_INPUTPROCESSORPROFILE::default();
            profiles.GetActiveProfile(&GUID_TFCAT_TIP_KEYBOARD, &mut before)?;
            select(&profiles)?;
            Ok(Self { profiles, before })
        }
    }

    fn is_phimmoc(&self) -> bool {
        let mut now = TF_INPUTPROCESSORPROFILE::default();
        unsafe {
            self.profiles
                .GetActiveProfile(&GUID_TFCAT_TIP_KEYBOARD, &mut now)
                .is_ok()
                && now.clsid == CLSID_PHIMMOC
        }
    }

    /// Windows mặc định dùng một ngôn ngữ cho mọi cửa sổ: không trả lại thì ứng dụng kia đổi theo.
    fn restore(self) {
        let p = &self.before;
        let _ = unsafe {
            self.profiles.ActivateProfile(
                p.dwProfileType,
                p.langid,
                &p.clsid,
                &p.guidProfile,
                p.hkl,
                TF_IPPMF_DONTCARECURRENTINPUTLANGUAGE,
            )
        };
    }
}

/// Chọn Phím Mộc cho luồng này.
fn select(profiles: &ITfInputProcessorProfileMgr) -> Result<()> {
    // Chỉ kích hoạt bộ gõ thì ô nhập nhận tiêu điểm là Windows trả lại ngôn ngữ cũ.
    phimmoc_keyboard::switch_thread_to(LANGID_VIETNAMESE)?;
    unsafe {
        profiles.ActivateProfile(
            TF_PROFILETYPE_INPUTPROCESSOR,
            LANGID_VIETNAMESE,
            &CLSID_PHIMMOC,
            &PROFILE_PHIMMOC,
            Default::default(),
            TF_IPPMF_DONTCARECURRENTINPUTLANGUAGE,
        )
    }
}

/// Ô vừa lên trước: Windows đưa bàn phím của phiên vào ô, có khi chậm vài nhịp, nên hỏi lại mấy lần.
///
/// Chỉ chờ `WM_ACTIVATE` là chưa đủ. Ô mở lúc còn nằm sau cửa sổ khác thì nhận thông điệp đó ngay khi mở;
/// tới lúc thật sự lên trước, Windows 10 đổi bàn phím mà không báo gì (đo trên Windows Server 2022).
fn start_holding(window: HWND) {
    hold();
    HOLDING.set(HOLD_TIMES);
    unsafe { SetTimer(Some(window), HOLD, HOLD_EVERY, None) };
}

/// Không còn là Phím Mộc thì chọn lại.
fn hold() {
    let Some((profiles, active)) =
        KEYBOARD.with_borrow(|k| k.as_ref().map(|k| (k.profiles.clone(), k.is_phimmoc())))
    else {
        return;
    };
    let language = unsafe { GetKeyboardLayout(0) }.0 as usize as u16;
    if !active {
        KEYBOARD.set(Keyboard::switch().ok());
    } else if language != LANGID_VIETNAMESE {
        // Giữ nguyên bàn phím phải trả lại lúc đóng ô.
        let _ = select(&profiles);
    }
}

fn class_of(window: HWND) -> String {
    let mut buf = [0u16; 128];
    let n = unsafe { GetClassNameW(window, &mut buf) }.max(0) as usize;
    String::from_utf16_lossy(buf.get(..n).unwrap_or_default())
}

/// Cửa sổ của ứng dụng, không phải thanh tác vụ, màn hình nền hay menu Start.
fn is_app(window: HWND) -> bool {
    const SHELL: [&str; 13] = [
        "",
        "Shell_TrayWnd",
        "Shell_SecondaryTrayWnd",
        "Progman",
        "WorkerW",
        "Windows.UI.Core.CoreWindow",
        // Bảng Alt+Tab, Task View và khay biểu tượng ẩn.
        "XamlExplorerHostIslandWindow",
        "MultitaskingViewFrame",
        "TaskSwitcherWnd",
        "ForegroundStaging",
        "NotifyIconOverflowWindow",
        "TopLevelWindowForOverflowXamlIsland",
        "PhimMocQuick",
    ];
    let mut cloaked = 0u32;
    unsafe {
        let _ = DwmGetWindowAttribute(window, DWMWA_CLOAKED, (&raw mut cloaked).cast(), 4);
        IsWindowVisible(window).as_bool()
            && !IsIconic(window).as_bool()
            && cloaked == 0
            && !SHELL.contains(&class_of(window).as_str())
    }
}

/// Ghi lại cửa sổ đang dùng. Phải gọi trước khi mở ô.
pub(crate) fn remember_target() {
    let mut window = unsafe { GetForegroundWindow() };
    // Mở từ menu Start thì menu đang ở trước: tìm ứng dụng ngay dưới nó.
    if !is_app(window) {
        window = unsafe { GetTopWindow(None) }.unwrap_or_default();
        // Cửa sổ không tên ở dưới thường là cửa sổ phụ vô hình của chương trình khác.
        while !window.is_invalid()
            && !(is_app(window) && unsafe { GetWindowTextLengthW(window) } > 0)
        {
            window = unsafe { GetWindow(window, GW_HWNDNEXT) }.unwrap_or_default();
        }
    }
    TARGET.set(window);
}

/// Ô còn mở mà người dùng sang cửa sổ khác rồi quay lại (bấm chuột, Alt+Tab, hay Ctrl+Alt+G: lúc
/// đó Explorer chỉ đưa ô cũ lên chứ không chạy lại chương trình): chữ phải tới cửa sổ vừa dùng.
///
/// Phải tự hỏi theo giờ: Windows không báo (`SetWinEventHook`) khi cửa sổ kia chạy quyền cao hơn.
fn follow_foreground(quick: HWND) {
    let window = unsafe { GetForegroundWindow() };
    if window == SEEN.replace(window) || window == TARGET.get() || !is_app(window) {
        return;
    }
    let mut process = 0;
    unsafe { GetWindowThreadProcessId(window, Some(&mut process)) };
    if process != std::process::id() {
        TARGET.set(window);
        set_text(item(quick, ID_NOTE), &note());
    }
}

fn note() -> String {
    let target = TARGET.get();
    let name: String = text_of(target).chars().take(60).collect();
    if target.is_invalid() {
        "Chưa có cửa sổ nào để gửi chữ tới.".into()
    } else if name.is_empty() {
        "Enter: gửi vào cửa sổ vừa dùng.  Esc: đóng.".into()
    } else {
        format!("Enter: gửi vào “{name}”.  Esc: đóng.")
    }
}

fn form() -> Form {
    Form {
        width: 560,
        pages: vec![Page {
            title: "",
            rows: vec![
                row([
                    Item::new(Kind::Edit, ID_LINE, ""),
                    Item::new(Kind::DefaultButton, ID_SEND, "&Gửi"),
                ]),
                row([Item::new(Kind::Line, ID_NOTE, &note())]).after(8),
            ],
        }],
        footer: Vec::new(),
    }
}

fn ready(window: HWND) {
    send(item(window, ID_LINE), EM_SETLIMITTEXT, MAX_LINE, 0);
    place(window);
    unsafe { SetTimer(Some(window), LOOK, 50, None) };
    match Keyboard::switch() {
        Ok(k) => KEYBOARD.set(Some(k)),
        Err(_) => warn(
            window,
            "Không bật được Phím Mộc trong ô này. Mở Cài đặt Phím Mộc rồi bấm “Kiểm tra bộ gõ…”.",
        ),
    }
    focus(window, ID_LINE);
}

/// Đặt ô ở phần dưới màn hình đang dùng, trên mọi cửa sổ khác.
fn place(window: HWND) {
    let mut own = RECT::default();
    let mut info = MONITORINFO {
        cbSize: size_of::<MONITORINFO>() as u32,
        ..Default::default()
    };
    unsafe {
        let monitor = MonitorFromWindow(TARGET.get(), MONITOR_DEFAULTTONEAREST);
        if GetWindowRect(window, &mut own).is_ok() && GetMonitorInfoW(monitor, &mut info).as_bool()
        {
            let work = info.rcWork;
            let x = work.left + (work.right - work.left - (own.right - own.left)) / 2;
            let y = work.top + (work.bottom - work.top) * 7 / 10;
            let _ = SetWindowPos(window, Some(HWND_TOPMOST), x, y, 0, 0, SWP_NOSIZE);
        }
        let _ = SetForegroundWindow(window);
    }
}

/// Chờ tới khi `done`, tối đa một giây.
fn wait(done: impl Fn() -> bool) -> bool {
    let start = Instant::now();
    while !done() {
        if start.elapsed() > Duration::from_secs(1) {
            return false;
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    true
}

/// Windows cấm chương trình thường gửi phím vào cửa sổ chạy quyền quản trị, mà `SendInput` không
/// báo lỗi: chữ mất tăm. Thử bằng một thông điệp riêng không ai hiểu, cũng bị cấm như vậy.
fn refuses_input(target: HWND) -> bool {
    unsafe {
        let probe = RegisterWindowMessageW(w!("PhimMocProbe"));
        probe != 0
            && PostMessageW(Some(target), probe, WPARAM(0), LPARAM(0))
                .is_err_and(|e| e.code() == E_ACCESSDENIED)
    }
}

/// Chờ ứng dụng đọc xong đoạn vừa gửi, tối đa 100 ms. Gửi nhanh hơn nó đọc thì phím xếp hàng; cửa
/// sổ đổi lúc đó là phím mất hoặc rơi sang cửa sổ mới.
///
/// Windows không cho hỏi hàng đợi của chương trình khác. Nhưng mỗi vòng lặp, nó trả lời thông điệp
/// được gửi thẳng rồi mới lấy một phím: hỏi đủ số lần là nó đã lấy hết.
fn wait_until_read(target: HWND, keys: usize) {
    let mut info = GUITHREADINFO {
        cbSize: size_of::<GUITHREADINFO>() as u32,
        ..Default::default()
    };
    let known = unsafe { GetGUIThreadInfo(0, &mut info) }.is_ok();
    let field = if known && !info.hwndFocus.is_invalid() {
        info.hwndFocus
    } else {
        target
    };
    let start = Instant::now();
    // Mỗi phím nhấn thành hai thông điệp (phím và chữ), phím thả một.
    for _ in 0..keys * 2 {
        let (w, l, how) = (WPARAM(0), LPARAM(0), SMTO_ABORTIFHUNG);
        let answered = unsafe { SendMessageTimeoutW(field, WM_NULL, w, l, how, 50, None) };
        if answered.0 == 0 || start.elapsed() > Duration::from_millis(100) {
            break;
        }
    }
}

/// Gửi từng đoạn: game chỉ nhận được vài phím mỗi khung hình. Người dùng chuyển sang cửa sổ khác
/// thì dừng, không gõ nhầm chỗ. Trả về phần chưa gửi, kèm mấy đoạn cuối: phím mà ứng dụng chưa kịp
/// đọc lúc mất tiền cảnh thì Windows bỏ đi, nên thà trùng vài chữ còn hơn mất.
///
/// `charset`: bảng mã của chữ trong ứng dụng kia (xem [`phimmoc_config::Output`]).
fn deliver(text: &str, target: HWND, charset: Charset) -> String {
    let chars: Vec<char> = text.chars().collect();
    let left = |done: usize| {
        let from = done.saturating_sub(KEPT) * PART;
        String::from_iter(chars.get(from..).unwrap_or_default())
    };
    let away = || unsafe { GetForegroundWindow() } != target;
    for (i, part) in chars.chunks(PART).enumerate() {
        if away() {
            return left(i);
        }
        let mut part = String::from_iter(part);
        if charset != Charset::Unicode {
            part = convert_charset(&part, Charset::Unicode, charset);
        }
        let keys = inputs(&part);
        unsafe { SendInput(&keys, size_of::<INPUT>() as i32) };
        std::thread::sleep(Duration::from_millis(15));
        wait_until_read(target, keys.len());
        if away() {
            return left(i + 1);
        }
    }
    String::new()
}

/// Phím Unicode: nhấn rồi thả từng đơn vị UTF-16 (emoji gồm hai).
fn inputs(text: &str) -> Vec<INPUT> {
    text.encode_utf16()
        .flat_map(|unit| {
            [KEYEVENTF_UNICODE, KEYEVENTF_UNICODE | KEYEVENTF_KEYUP].map(|flags| INPUT {
                r#type: INPUT_KEYBOARD,
                Anonymous: INPUT_0 {
                    ki: KEYBDINPUT {
                        wScan: unit,
                        dwFlags: flags,
                        ..Default::default()
                    },
                },
            })
        })
        .collect()
}

fn submit(window: HWND) {
    let text = text_of(item(window, ID_LINE));
    let target = TARGET.get();
    if text.is_empty() {
        close(window);
        return;
    }
    if !unsafe { IsWindow(Some(target)) }.as_bool() {
        warn(window, "Cửa sổ nhận chữ đã đóng.");
        return;
    }
    if refuses_input(target) {
        warn(
            window,
            "Cửa sổ kia chạy bằng quyền quản trị nên Windows không cho gửi chữ vào. Hãy chép chữ \
             trong ô này rồi dán sang.",
        );
        return;
    }
    // Còn giữ Enter hay phím bổ trợ thì ứng dụng kia hiểu thành phím tắt.
    let held = [VK_RETURN, VK_CONTROL, VK_SHIFT, VK_MENU, VK_LWIN, VK_RWIN];
    let released = wait(|| {
        held.iter()
            .all(|k| unsafe { GetAsyncKeyState(i32::from(k.0)) } >= 0)
    });
    if let Some(keyboard) = KEYBOARD.take() {
        keyboard.restore();
    }
    unsafe {
        let _ = SetForegroundWindow(target);
    }
    let there = released && wait(|| unsafe { GetForegroundWindow() } == target);
    if there {
        let _ = unsafe { ShowWindow(window, SW_HIDE) };
        // Cho ứng dụng một nhịp để ô nhập của nó nhận lại tiêu điểm.
        std::thread::sleep(Duration::from_millis(80));
        let charset = app_of(target).map(|app| phimmoc_config::output_of(&app).charset());
        let left = deliver(&text, target, charset.unwrap_or(Charset::Unicode));
        if left.is_empty() {
            let _ = unsafe { DestroyWindow(window) };
            return;
        }
        set_text(item(window, ID_LINE), &left);
        let _ = unsafe { ShowWindow(window, SW_SHOW) };
    }
    // Cửa sổ vừa chen ngang không phải nơi nhận phần còn lại.
    SEEN.set(unsafe { GetForegroundWindow() });
    let _ = unsafe { SetForegroundWindow(window) };
    KEYBOARD.set(Keyboard::switch().ok());
    warn(
        window,
        if there {
            "Đang gửi thì cửa sổ khác lên trước, nên đã dừng. Phần chưa gửi còn trong ô này (đoạn \
             đầu có thể đã gửi rồi)."
        } else {
            "Chưa chuyển được sang cửa sổ nhận chữ. Hãy thử lại."
        },
    );
}

fn close(window: HWND) {
    if let Some(keyboard) = KEYBOARD.take() {
        keyboard.restore();
    }
    unsafe {
        let _ = SetForegroundWindow(TARGET.get());
        let _ = DestroyWindow(window);
    }
}

extern "system" fn wndproc(window: HWND, msg: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    match msg {
        WM_COMMAND => {
            if (w.0 >> 16) as u32 == BN_CLICKED {
                match (w.0 & 0xffff) as i32 {
                    ID_SEND => submit(window),
                    ID_CLOSE => close(window),
                    _ => {}
                }
            }
            LRESULT(0)
        }
        WM_TIMER if w.0 == LOOK => {
            let front = unsafe { GetForegroundWindow() } == window;
            if front && !FRONT.replace(front) {
                start_holding(window);
            }
            FRONT.set(front);
            follow_foreground(window);
            LRESULT(0)
        }
        WM_TIMER if w.0 == HOLD => {
            let left = HOLDING.get().saturating_sub(1);
            HOLDING.set(left);
            if left == 0 {
                let _ = unsafe { KillTimer(Some(window), HOLD) };
            }
            if unsafe { GetForegroundWindow() } == window {
                hold();
            }
            LRESULT(0)
        }
        WM_ACTIVATE => {
            let done = common_proc(window, msg, w, l);
            if w.0 & 0xffff != WA_INACTIVE as usize {
                start_holding(window);
            }
            done
        }
        WM_CLOSE => {
            close(window);
            LRESULT(0)
        }
        _ => common_proc(window, msg, w, l),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_utf16_unit_is_pressed_then_released() {
        let sent = inputs("ệ🎉");
        let keys: Vec<(u16, bool)> = sent
            .iter()
            .map(|i| unsafe { i.Anonymous.ki })
            .map(|k| (k.wScan, k.dwFlags.contains(KEYEVENTF_KEYUP)))
            .collect();
        let units: Vec<u16> = "ệ🎉".encode_utf16().collect();
        assert_eq!(units.len(), 3);
        let expected: Vec<(u16, bool)> = units
            .iter()
            .flat_map(|&u| [(u, false), (u, true)])
            .collect();
        assert_eq!(keys, expected);
    }
}
