//! Lăn chuột trong lúc giữ phím tắt đổi V/E chỉ gồm phím bổ trợ (Ctrl+lăn để phóng to): không phải là đổi V/E.
//!
//! `GetAsyncKeyState` không thấy bánh xe. Chuột nằm trên cửa sổ của luồng này thì thấy qua thông điệp; nằm
//! trên ứng dụng khác thì Windows đưa bánh xe sang bên ấy, chỉ còn cách nhìn lần nhập cuối: vừa có thêm một
//! lần nhập mà không phím nào đổi, chuột không dời, thì là lăn chuột.

use std::cell::{Cell, RefCell};
use std::rc::{Rc, Weak};

use windows::Win32::Foundation::{LPARAM, LRESULT, POINT, WPARAM};
use windows::Win32::UI::Input::KeyboardAndMouse::{GetLastInputInfo, LASTINPUTINFO};
use windows::Win32::UI::WindowsAndMessaging::{
    CallNextHookEx, GetCursorPos, SPI_GETKEYBOARDDELAY, SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS,
    SystemParametersInfoW, WM_MOUSEHWHEEL, WM_MOUSEWHEEL, WM_POINTERHWHEEL, WM_POINTERWHEEL,
};

use crate::guard;
use crate::queue::{MessageHook, taken};
use crate::service::{Shared, State};

struct Watch {
    _hook: MessageHook,
    state: Weak<RefCell<State>>,
}

/// Lúc có lần nhập cuối, và chỗ con trỏ chuột khi đó.
type Seen = (u32, POINT);

thread_local! {
    static WATCH: RefCell<Option<Watch>> = const { RefCell::new(None) };
    static SEEN: Cell<Option<Seen>> = const { Cell::new(None) };
}

/// Canh bánh xe cho tới khi thả hết phím ([`stop`]).
pub(crate) fn watch(state: &Shared) {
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
        if wheels.contains(&msg.message) {
            let _ = guard(|| {
                let state = WATCH.with(|w| w.try_borrow().ok()?.as_ref()?.state.upgrade());
                if let Some(mut state) = state.as_ref().and_then(|s| s.try_borrow_mut().ok()) {
                    state.poll.scrolled();
                }
                Ok(())
            });
        }
    }
    unsafe { CallNextHookEx(None, code, wparam, lparam) }
}
