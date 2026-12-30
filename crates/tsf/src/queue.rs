//! Đưa một phím tới ô kiểu cũ (IMM32) ngay sau chữ vừa chốt, trước mọi phím bấm sau nó.
//!
//! Ở ô kiểu cũ, chữ chốt đi bằng thông điệp xếp hàng, nên Enter kết thúc một từ phải tới sau chữ ấy. Phát lại
//! phím bằng `SendInput` thì nó xuống cuối hàng đợi bàn phím: ứng dụng đang khựng mà người dùng đã gõ tiếp thì
//! "ok⏎đi" thành "okđi⏎". Thông điệp xếp hàng luôn đi trước bàn phím thật, nên phím được gửi bằng thông điệp;
//! phím bổ trợ lúc ứng dụng nhận cũng đúng như lúc bấm. Nhưng Windows chỉ gửi chữ chốt khi bộ gõ đã trả lời
//! xong phím, ô nhập lại đổi nó thành từng `WM_CHAR` xếp hàng lần nữa: phím phải nhường vài lượt.
//!
//! Có ứng dụng lại lấy phím trước mọi thông điệp khác: phím bấm sau tới khi phím trước còn đang chờ. Nó đứng vào
//! hàng của [`late`](crate::late), tới lượt khi phím trước đã đi.

use std::cell::Cell;

use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
use windows::Win32::System::Threading::GetCurrentThreadId;
use windows::Win32::UI::Input::KeyboardAndMouse::GetFocus;
use windows::Win32::UI::WindowsAndMessaging::{
    CallNextHookEx, HHOOK, HOOKPROC, IsWindow, MSG, PM_REMOVE, PostMessageW,
    RegisterWindowMessageW, SetWindowsHookExW, UnhookWindowsHookEx, WH_GETMESSAGE, WM_KEYDOWN,
    WM_NULL, WM_SYSKEYDOWN,
};
use windows::core::w;

use crate::backlog;
use crate::guard;
use crate::late;
use crate::trace::trace;

/// Đủ cho hai chặng của chữ chốt, dư một.
const TURNS: u32 = 3;

/// Được xem mọi thông điệp luồng này lấy ra, cho tới khi bỏ đi.
pub(crate) struct MessageHook(HHOOK);

impl MessageHook {
    pub(crate) fn new(callback: HOOKPROC) -> Option<Self> {
        let thread = unsafe { GetCurrentThreadId() };
        let hook = unsafe { SetWindowsHookExW(WH_GETMESSAGE, callback, None, thread) };
        hook.ok().map(Self)
    }
}

impl Drop for MessageHook {
    fn drop(&mut self) {
        let _ = unsafe { UnhookWindowsHookEx(self.0) };
    }
}

/// Thông điệp mà [`MessageHook`] vừa báo, nếu ứng dụng đang lấy hẳn nó ra.
///
/// # Safety
/// `lparam` phải đúng là thứ Windows đưa cho hàm của `WH_GETMESSAGE`.
pub(crate) unsafe fn taken<'a>(code: i32, wparam: WPARAM, lparam: LPARAM) -> Option<&'a mut MSG> {
    if code < 0 || wparam.0 != PM_REMOVE.0 as usize {
        return None;
    }
    unsafe { (lparam.0 as *mut MSG).as_mut() }
}

/// Phím đang chờ tới lượt.
struct Waiting {
    _hook: MessageHook,
    /// Thông điệp dùng để đếm lượt.
    signal: u32,
    turns: u32,
    window: HWND,
    vk: u32,
    lparam: LPARAM,
}

thread_local! {
    static WAITING: Cell<Option<Waiting>> = const { Cell::new(None) };
}

/// Xếp phím `vk` vào sau chữ vừa chốt. `false`: không xếp được, phím vẫn thuộc về người gọi.
pub(crate) fn send_after_text(vk: u32, lparam: LPARAM) -> bool {
    let window = unsafe { GetFocus() };
    let signal = unsafe { RegisterWindowMessageW(w!("PhimMoc.Queue")) };
    if window.is_invalid() || signal == 0 {
        return false;
    }
    let Some(hook) = MessageHook::new(Some(on_message)) else {
        return false;
    };
    if unsafe { PostMessageW(Some(window), signal, WPARAM(0), LPARAM(0)) }.is_err() {
        return false;
    }
    WAITING.set(Some(Waiting {
        _hook: hook,
        signal,
        turns: TURNS,
        window,
        vk,
        lparam,
    }));
    true
}

/// Còn phím chưa tới lượt không. Cửa sổ đã huỷ thì thông điệp đếm lượt mất theo nó: thôi không đợi.
pub(crate) fn is_waiting() -> bool {
    let waiting = WAITING.take();
    let still = waiting.filter(|w| unsafe { IsWindow(Some(w.window)) }.as_bool());
    let answer = still.is_some();
    WAITING.set(still);
    answer
}

/// Thông điệp đếm lượt không tới: người gọi phải tự gửi phím này.
pub(crate) fn give_up() -> Option<(u32, LPARAM)> {
    WAITING.take().map(|w| (w.vk, w.lparam))
}

unsafe extern "system" fn on_message(code: i32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    // SAFETY: đúng tham số Windows đưa cho hàm này.
    if let Some(msg) = unsafe { taken(code, wparam, lparam) } {
        let _ = guard(|| {
            take_turn(msg);
            Ok(())
        });
    }
    unsafe { CallNextHookEx(None, code, wparam, lparam) }
}

fn take_turn(msg: &mut MSG) {
    let Some(mut waiting) = WAITING.take() else {
        return;
    };
    if msg.message != waiting.signal {
        WAITING.set(Some(waiting));
        return;
    }
    waiting.turns -= 1;
    let again = waiting.turns > 0
        && unsafe { PostMessageW(Some(msg.hwnd), msg.message, WPARAM(0), LPARAM(0)) }.is_ok();
    if again {
        msg.message = WM_NULL;
        WAITING.set(Some(waiting));
        return;
    }
    // Tới lượt: chính thông điệp này thành phím.
    let focus: HWND = unsafe { GetFocus() };
    if !focus.is_invalid() {
        msg.hwnd = focus;
    }
    let alt = waiting.lparam.0 & (1 << 29) != 0;
    msg.message = if alt { WM_SYSKEYDOWN } else { WM_KEYDOWN };
    msg.wParam = WPARAM(waiting.vk as usize);
    msg.lParam = waiting.lparam;
    trace!("phím đã tới sau chữ vừa chốt");
    backlog::passed();
    late::resume();
}
