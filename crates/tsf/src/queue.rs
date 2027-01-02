//! Đưa một phím tới ô kiểu cũ (IMM32) ngay sau chữ vừa chốt, trước mọi phím bấm sau nó.
//!
//! Ở ô kiểu cũ, chữ chốt đi bằng thông điệp xếp hàng, nên Enter kết thúc một từ phải tới sau chữ ấy. Phát lại
//! phím bằng `SendInput` thì nó xuống cuối hàng đợi bàn phím: ứng dụng đang khựng mà người dùng đã gõ tiếp thì
//! "ok⏎đi" thành "okđi⏎". Thông điệp xếp hàng luôn đi trước bàn phím thật, nên phím được gửi bằng thông điệp;
//! phím bổ trợ lúc ứng dụng nhận cũng đúng như lúc bấm. Nhưng Windows chỉ gửi chữ chốt khi bộ gõ đã trả lời
//! xong phím, ô nhập lại đổi nó thành từng `WM_CHAR` xếp hàng lần nữa: phím phải nhường vài lượt.
//!
//! Có ứng dụng lại lấy phím trước mọi thông điệp khác: phím bấm sau tới khi phím trước còn đang chờ. Nó đứng vào
//! hàng của [`late`](crate::late), tới lượt khi phím trước đã đi. Phím bổ trợ thì không đứng đợi được: Enter rồi Ctrl+Shift
//! mà để vậy thì ứng dụng nhận Ctrl+Enter, mất dấu xuống dòng. Nên lúc trả phím, luồng thấy lại đúng các phím bổ trợ lúc
//! bấm nó, tới thông điệp sau thì thôi ([`lend`]).

use std::cell::Cell;

use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
use windows::Win32::System::Threading::GetCurrentThreadId;
use windows::Win32::UI::Input::KeyboardAndMouse::{
    GetFocus, GetKeyboardState, SetKeyboardState, VK_CONTROL, VK_LCONTROL, VK_LMENU, VK_LSHIFT,
    VK_MENU, VK_RCONTROL, VK_RMENU, VK_RSHIFT, VK_SHIFT,
};
use windows::Win32::UI::WindowsAndMessaging::{
    CallNextHookEx, HHOOK, HOOKPROC, IsWindow, MSG, PM_REMOVE, PostMessageW,
    RegisterWindowMessageW, SetWindowsHookExW, UnhookWindowsHookEx, WH_GETMESSAGE, WM_KEYDOWN,
    WM_KEYUP, WM_NULL, WM_SYSKEYDOWN, WM_SYSKEYUP,
};
use windows::core::w;

use crate::backlog;
use crate::guard;
use crate::late;
use crate::service::held;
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
    /// Các phím bổ trợ lúc bấm nó, theo thứ tự của [`held`].
    held: [bool; 3],
}

/// Các mã của một phím bổ trợ: chung, trái, phải.
type Codes = [u16; 3];
const MODIFIERS: [Codes; 3] = [
    [VK_CONTROL.0, VK_LCONTROL.0, VK_RCONTROL.0],
    [VK_SHIFT.0, VK_LSHIFT.0, VK_RSHIFT.0],
    [VK_MENU.0, VK_LMENU.0, VK_RMENU.0],
];

/// Trạng thái thật của các phím bổ trợ mà [`lend`] đã đổi: mã phím và trạng thái.
struct Lent {
    _hook: MessageHook,
    keys: Vec<(u16, u8)>,
}

thread_local! {
    static WAITING: Cell<Option<Waiting>> = const { Cell::new(None) };
    static LENT: Cell<Option<Lent>> = const { Cell::new(None) };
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
        held: held(),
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
    lend(waiting.held);
    backlog::passed();
    late::resume();
}

/// Cho luồng thấy đúng các phím bổ trợ `pressed`, tới khi nó lấy thông điệp kế tiếp.
fn lend(pressed: [bool; 3]) {
    let mut keyboard = [0; 256];
    if held() == pressed || unsafe { GetKeyboardState(&mut keyboard) }.is_err() {
        return;
    }
    let keys = press_only(&mut keyboard, pressed);
    if let Some(hook) = MessageHook::new(Some(on_next_message))
        && unsafe { SetKeyboardState(&keyboard) }.is_ok()
    {
        LENT.set(Some(Lent { _hook: hook, keys }));
    }
}

/// Sửa `keyboard` cho chỉ còn các phím bổ trợ `pressed`. Trả về trạng thái cũ của những phím đã đổi.
fn press_only(keyboard: &mut [u8; 256], pressed: [bool; 3]) -> Vec<(u16, u8)> {
    const DOWN: u8 = 0x80;
    let mut old = Vec::new();
    for (codes, pressed) in MODIFIERS.iter().zip(pressed) {
        let was = codes.map(|code| keyboard[usize::from(code)]);
        if (was[0] & DOWN != 0) == pressed {
            continue;
        }
        old.extend(codes.iter().copied().zip(was));
        for (&code, down) in codes.iter().zip([pressed, pressed, false]) {
            let key = &mut keyboard[usize::from(code)];
            *key = if down { *key | DOWN } else { *key & !DOWN };
        }
    }
    old
}

unsafe extern "system" fn on_next_message(code: i32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    // SAFETY: đúng tham số Windows đưa cho hàm này.
    if let Some(msg) = unsafe { taken(code, wparam, lparam) } {
        let _ = guard(|| {
            if let Some(lent) = LENT.take() {
                give_back(&lent.keys, msg);
            }
            Ok(())
        });
    }
    unsafe { CallNextHookEx(None, code, wparam, lparam) }
}

/// `msg`: thông điệp kế tiếp. Nó là chính phím bổ trợ ấy thì Windows vừa ghi trạng thái mới rồi.
fn give_back(keys: &[(u16, u8)], msg: &MSG) {
    let is_key = matches!(
        msg.message,
        WM_KEYDOWN | WM_SYSKEYDOWN | WM_KEYUP | WM_SYSKEYUP
    );
    let fresh = |code: u16| {
        let same = |codes: &&Codes| codes.iter().any(|&c| usize::from(c) == msg.wParam.0);
        is_key
            && MODIFIERS
                .iter()
                .find(same)
                .is_some_and(|m| m.contains(&code))
    };
    let mut keyboard = [0; 256];
    if unsafe { GetKeyboardState(&mut keyboard) }.is_err() {
        return;
    }
    for &(code, state) in keys.iter().filter(|(code, _)| !fresh(*code)) {
        keyboard[usize::from(code)] = state;
    }
    let _ = unsafe { SetKeyboardState(&keyboard) };
}

#[cfg(test)]
mod tests {
    use super::{VK_CONTROL, VK_LCONTROL, VK_LSHIFT, VK_RCONTROL, VK_SHIFT, press_only};

    #[test]
    fn a_key_sees_only_the_modifiers_held_when_it_was_pressed() {
        let at = |key: windows::Win32::UI::Input::KeyboardAndMouse::VIRTUAL_KEY| usize::from(key.0);
        // Enter, rồi giữ Ctrl phải.
        let mut keyboard = [0; 256];
        (
            keyboard[at(VK_CONTROL)],
            keyboard[at(VK_RCONTROL)],
            keyboard[0x0D],
        ) = (0x81, 0x80, 0x80);
        let old = press_only(&mut keyboard, [false; 3]);
        assert_eq!(
            (keyboard[at(VK_CONTROL)], keyboard[at(VK_RCONTROL)]),
            (0x01, 0)
        );
        assert_eq!(keyboard[0x0D], 0x80);
        assert!(old.contains(&(VK_CONTROL.0, 0x81)) && old.contains(&(VK_RCONTROL.0, 0x80)));
        // Shift+Enter, đã thả Shift.
        let mut keyboard = [0; 256];
        press_only(&mut keyboard, [false, true, false]);
        assert_eq!(
            (keyboard[at(VK_SHIFT)], keyboard[at(VK_LSHIFT)]),
            (0x80, 0x80)
        );
        assert_eq!(keyboard[at(VK_LCONTROL)], 0);
        // Không có gì khác thì không đổi gì.
        assert!(press_only(&mut keyboard, [false, true, false]).is_empty());
    }
}
