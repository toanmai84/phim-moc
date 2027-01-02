//! Lăn chuột (Ctrl+lăn để phóng to), bấm chuột hay bấm phím khác (Ctrl+Shift+T) trong lúc giữ phím tắt đổi V/E chỉ gồm
//! phím bổ trợ: không phải là đổi V/E.
//!
//! Chỉ xem các thông điệp mà luồng này tự lấy ra, và chỉ trong lúc đang giữ phím tắt: chuột nằm trên cửa sổ của
//! luồng thì thấy bánh xe và nút chuột, ô nhập của luồng nhận phím thì thấy phím. Chuột nằm trên ứng dụng khác, hay phím
//! là phím nóng của phần mềm khác, thì Windows đưa chúng sang bên ấy, chỉ còn cách nhìn lần nhập cuối: vừa có thêm một
//! lần nhập mà không phím bổ trợ nào đổi, chuột không dời.

use std::cell::{Cell, RefCell};
use std::rc::{Rc, Weak};

use windows::Win32::Foundation::{LPARAM, LRESULT, POINT, WPARAM};
use windows::Win32::UI::Input::KeyboardAndMouse::{GetLastInputInfo, LASTINPUTINFO, VK_LBUTTON};
use windows::Win32::UI::WindowsAndMessaging::{
    CallNextHookEx, GetCursorPos, SPI_GETKEYBOARDDELAY, SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS,
    SystemParametersInfoW, WM_KEYDOWN, WM_LBUTTONDBLCLK, WM_LBUTTONDOWN, WM_MBUTTONDBLCLK,
    WM_MBUTTONDOWN, WM_MOUSEHWHEEL, WM_MOUSEWHEEL, WM_NCLBUTTONDBLCLK, WM_NCLBUTTONDOWN,
    WM_NCMBUTTONDBLCLK, WM_NCMBUTTONDOWN, WM_NCRBUTTONDBLCLK, WM_NCRBUTTONDOWN, WM_NCXBUTTONDBLCLK,
    WM_NCXBUTTONDOWN, WM_POINTERDOWN, WM_POINTERHWHEEL, WM_POINTERWHEEL, WM_RBUTTONDBLCLK,
    WM_RBUTTONDOWN, WM_SYSKEYDOWN, WM_XBUTTONDBLCLK, WM_XBUTTONDOWN,
};

use crate::queue::{MessageHook, taken};
use crate::service::{Shared, State, other_key_pressed};
use crate::{guard, late};

/// Một nút chuột vừa được bấm. Bấm nhanh thì cả lần bấm lọt giữa hai nhịp dò, chỉ thông điệp này cho biết.
const CLICKS: [u32; 17] = [
    WM_LBUTTONDOWN,
    WM_LBUTTONDBLCLK,
    WM_RBUTTONDOWN,
    WM_RBUTTONDBLCLK,
    WM_MBUTTONDOWN,
    WM_MBUTTONDBLCLK,
    WM_XBUTTONDOWN,
    WM_XBUTTONDBLCLK,
    WM_NCLBUTTONDOWN,
    WM_NCLBUTTONDBLCLK,
    WM_NCRBUTTONDOWN,
    WM_NCRBUTTONDBLCLK,
    WM_NCMBUTTONDOWN,
    WM_NCMBUTTONDBLCLK,
    WM_NCXBUTTONDOWN,
    WM_NCXBUTTONDBLCLK,
    WM_POINTERDOWN,
];

struct Watch {
    _hook: MessageHook,
    state: Weak<RefCell<State>>,
}

/// Lúc có lần nhập cuối, và chỗ con trỏ chuột khi đó.
type Seen = (u32, POINT);

thread_local! {
    static WATCH: RefCell<Option<Watch>> = const { RefCell::new(None) };
    static SEEN: Cell<Option<Seen>> = const { Cell::new(None) };
    static HEARS: Cell<bool> = const { Cell::new(false) };
}

/// Canh bánh xe và phím khác cho tới khi thả hết phím ([`stop`]).
pub(crate) fn watch(state: &Shared) {
    HEARS.set(false);
    let hook = MessageHook::new(Some(on_message)).map(|hook| Watch {
        _hook: hook,
        state: Rc::downgrade(state),
    });
    let _ = WATCH.try_with(|watch| watch.try_borrow_mut().map(|mut w| *w = hook));
    saw_input();
}

pub(crate) fn stop() {
    let _ = WATCH.try_with(|watch| watch.try_borrow_mut().ok().and_then(|mut w| w.take()));
}

/// Từ lúc canh ([`watch`]) luồng này có lấy ra thông điệp phím: ô nhập của nó nhận phím bằng thông điệp, `GetKeyState` đi
/// đúng theo thứ tự bấm. Ô của Notepad mới, Windows Terminal có thể nhận phím theo đường khác.
pub(crate) fn hears_keys() -> bool {
    HEARS.get()
}

/// Lần nhập vừa rồi là một phím mà bộ gõ đã biết.
pub(crate) fn saw_input() {
    let _ = SEEN.try_with(|seen| seen.set(now()));
}

/// Từ lần hỏi trước có thêm một lần nhập, mà chuột vẫn ở chỗ cũ. Trả về: cách lần nhập trước đó bao nhiêu mili
/// giây.
pub(crate) fn rolled_elsewhere() -> Option<u32> {
    let new = now();
    let old = SEEN.try_with(|seen| seen.replace(new)).ok().flatten();
    let (old, new) = (old?, new?);
    (old.0 != new.0 && old.1 == new.1).then(|| new.0.wrapping_sub(old.0))
}

/// Giữ một phím chừng này mili giây thì nó bắt đầu tự lặp, theo cài đặt của Windows (250 tới 1000), trừ hao một
/// nhịp đồng hồ.
pub(crate) fn first_repeat() -> u64 {
    let mut delay = 0i32;
    let asked = unsafe {
        SystemParametersInfoW(
            SPI_GETKEYBOARDDELAY,
            0,
            Some((&raw mut delay).cast()),
            SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0),
        )
    };
    let steps = if asked.is_ok() { delay.clamp(0, 3) } else { 0 };
    (steps as u64 + 1) * 250 - 16
}

fn now() -> Option<Seen> {
    let mut last = LASTINPUTINFO {
        cbSize: size_of::<LASTINPUTINFO>() as u32,
        dwTime: 0,
    };
    let mut at = POINT::default();
    let read = unsafe { GetLastInputInfo(&mut last) }.as_bool();
    (read && unsafe { GetCursorPos(&mut at) }.is_ok()).then_some((last.dwTime, at))
}

unsafe extern "system" fn on_message(code: i32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    // SAFETY: đúng tham số Windows đưa cho hàm này.
    if let Some(msg) = unsafe { taken(code, wparam, lparam) } {
        let wheels = [
            WM_MOUSEWHEEL,
            WM_MOUSEHWHEEL,
            WM_POINTERWHEEL,
            WM_POINTERHWHEEL,
        ];
        let key = matches!(msg.message, WM_KEYDOWN | WM_SYSKEYDOWN);
        let click = CLICKS.contains(&msg.message);
        if key {
            HEARS.set(true);
        }
        if key || click || wheels.contains(&msg.message) {
            let _ = guard(|| {
                let state = WATCH.with(|w| w.try_borrow().ok()?.as_ref()?.state.upgrade());
                let Some(state) = state else { return Ok(()) };
                if click {
                    // Nút nào cũng như nhau: không phải phím bổ trợ.
                    other_key_pressed(&state, u32::from(VK_LBUTTON.0), false);
                } else if !key {
                    if let Ok(mut state) = state.try_borrow_mut() {
                        state.poll.spoil();
                    }
                } else if !late::is_ours(false) {
                    other_key_pressed(&state, msg.wParam.0 as u32, false);
                }
                Ok(())
            });
        }
    }
    unsafe { CallNextHookEx(None, code, wparam, lparam) }
}
