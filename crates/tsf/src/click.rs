//! Bấm chuột trong lúc đang gõ dở một từ ở ô kiểu cũ (EDIT cổ điển, WinForms, Delphi…).
//!
//! Các ô này không kết thúc việc ghép chữ khi được bấm chuột: con trỏ sang chỗ mới mà chữ đang ghép vẫn
//! còn, nên từ gõ dở chạy theo con trỏ. Chốt từ khi phím sau tới thì đã muộn, vì chữ chốt vào chỗ con trỏ
//! đang đứng. Phải chốt trước khi ô nhận được lần bấm: chặn thông điệp chuột lại, chốt từ, rồi xếp thông
//! điệp ấy vào sau các chữ vừa chốt.

use std::cell::RefCell;
use std::rc::{Rc, Weak};

use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
use windows::Win32::System::Threading::GetCurrentThreadId;
use windows::Win32::UI::Input::KeyboardAndMouse::GetFocus;
use windows::Win32::UI::WindowsAndMessaging::{
    CallNextHookEx, HHOOK, MSG, PM_REMOVE, PostMessageW, SetWindowsHookExW, UnhookWindowsHookEx,
    WH_GETMESSAGE, WM_LBUTTONDBLCLK, WM_LBUTTONDOWN, WM_MBUTTONDBLCLK, WM_MBUTTONDOWN, WM_NULL,
    WM_RBUTTONDBLCLK, WM_RBUTTONDOWN,
};

use crate::guard;
use crate::service::{Shared, State, leave_for_click};
use crate::trace::trace;

/// Đang canh ô `field`; bỏ đi là thôi canh. Không giữ `state` sống: luồng có thể kết thúc giữa lúc đang canh,
/// khi đó không được thả các đối tượng COM trong ấy.
struct Watch {
    hook: HHOOK,
    field: HWND,
    state: Weak<RefCell<State>>,
}

impl Drop for Watch {
    fn drop(&mut self) {
        let _ = unsafe { UnhookWindowsHookEx(self.hook) };
    }
}

thread_local! {
    static WATCH: RefCell<Option<Watch>> = const { RefCell::new(None) };
}

/// Canh chuột ở ô đang gõ cho tới khi hết từ ([`stop`]).
pub(crate) fn watch(state: &Shared) {
    let field = unsafe { GetFocus() };
    WATCH.with(|watch| {
        let Ok(mut watch) = watch.try_borrow_mut() else {
            return;
        };
        if watch.as_ref().is_some_and(|w| w.field == field) {
            return;
        }
        let thread = unsafe { GetCurrentThreadId() };
        let hook = unsafe { SetWindowsHookExW(WH_GETMESSAGE, Some(on_message), None, thread) };
        *watch = hook.ok().map(|hook| Watch {
            hook,
            field,
            state: Rc::downgrade(state),
        });
    });
}

pub(crate) fn stop() {
    let _ = WATCH.try_with(|watch| watch.try_borrow_mut().ok().and_then(|mut w| w.take()));
}

unsafe extern "system" fn on_message(code: i32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    if code >= 0 && wparam.0 == PM_REMOVE.0 as usize {
        // SAFETY: với mã không âm, Windows đưa vào một MSG hợp lệ và cho sửa; vẫn kiểm tra null.
        if let Some(msg) = unsafe { (lparam.0 as *mut MSG).as_mut() } {
            let _ = guard(|| {
                hold_click(msg);
                Ok(())
            });
        }
    }
    unsafe { CallNextHookEx(None, code, wparam, lparam) }
}

fn hold_click(msg: &mut MSG) {
    const CLICKS: [u32; 6] = [
        WM_LBUTTONDOWN,
        WM_LBUTTONDBLCLK,
        WM_RBUTTONDOWN,
        WM_RBUTTONDBLCLK,
        WM_MBUTTONDOWN,
        WM_MBUTTONDBLCLK,
    ];
    if !CLICKS.contains(&msg.message) {
        return;
    }
    let state = WATCH.with(|watch| {
        let watch = watch.try_borrow().ok()?;
        let watch = watch.as_ref().filter(|w| w.field == msg.hwnd)?;
        watch.state.upgrade()
    });
    let Some(state) = state else { return };
    trace!("bấm chuột lúc đang gõ dở: chốt từ trước");
    leave_for_click(&state);
    stop();
    // Chữ vừa chốt đang nằm trong hàng đợi: lần bấm phải tới sau chúng. Lần nhả chuột thật vẫn tới sau,
    // vì thông điệp xếp hàng đi trước chuột và bàn phím.
    let (window, wparam, lparam) = (msg.hwnd, msg.wParam, msg.lParam);
    if unsafe { PostMessageW(Some(window), msg.message, wparam, lparam) }.is_ok() {
        msg.message = WM_NULL;
    }
}
