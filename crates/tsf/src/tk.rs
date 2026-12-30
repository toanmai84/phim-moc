//! Ô nhập của Tk: IDLE và các phần mềm Python viết bằng tkinter.
//!
//! Tk coi mã của từng ký tự mà bộ gõ chốt là mã phím: "y" thành F10 (mở menu của cửa sổ, ô chữ đứng
//! im), "t" thành F5 (IDLE chạy chương trình), "." thành Delete, "!" thành Page Up. Bộ gõ nào chốt
//! chữ qua IMM32 cũng vậy, từ Tk 8.6.12 tới 9.0.1 vẫn chưa đổi. Chữ tới bằng `WM_CHAR` thì đúng, nên
//! với Tk ta xoá chữ đang ghép rồi tự gửi.

use windows::Win32::Foundation::{HWND, WPARAM};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    GetFocus, GetKeyboardState, SetKeyboardState, VK_CONTROL, VK_LCONTROL, VK_LMENU, VK_MENU,
    VK_RCONTROL, VK_RMENU,
};
use windows::Win32::UI::WindowsAndMessaging::{GetClassNameW, SendMessageW, WM_CHAR, WM_UNICHAR};

use crate::coding;

/// Cửa sổ đang nhận phím, nếu là của Tk ("TkChild", "TkTopLevel").
pub(crate) fn focused() -> Option<HWND> {
    let window = unsafe { GetFocus() };
    let mut class = [0u16; 32];
    let n = unsafe { GetClassNameW(window, &mut class) }.max(0) as usize;
    let class = String::from_utf16_lossy(class.get(..n).unwrap_or_default());
    (class == "TkChild" || class == "TkTopLevel").then_some(window)
}

/// Gõ `text` vào cửa sổ Tk. Tk xếp từng chữ vào hàng đợi của nó rồi trả lời ngay.
pub(crate) fn type_out(window: HWND, text: &str) {
    without_commands(|| {
        for unit in coding::wide(text) {
            // Chữ có dấu trong bảng Latin-1 ("ã", "ý") mà tới bằng WM_CHAR thì Tk giải mã theo bảng
            // mã Windows của bàn phím tiếng Việt, ra chữ khác.
            let message = if (0x80..=0xff).contains(&unit) {
                WM_UNICHAR
            } else {
                WM_CHAR
            };
            unsafe { SendMessageW(window, message, Some(WPARAM(unit.into())), None) };
        }
    });
}

/// Từ được chốt vì Ctrl+S, Alt+F…: Tk không nhận chữ khi thấy Ctrl hay Alt đang giữ.
fn without_commands(work: impl FnOnce()) {
    let mut held = [0u8; 256];
    let known = unsafe { GetKeyboardState(&mut held) }.is_ok();
    let mut free = held;
    for key in [
        VK_CONTROL,
        VK_LCONTROL,
        VK_RCONTROL,
        VK_MENU,
        VK_LMENU,
        VK_RMENU,
    ] {
        free[usize::from(key.0)] = 0;
    }
    let changed = known && free != held && unsafe { SetKeyboardState(&free) }.is_ok();
    work();
    if changed {
        let _ = unsafe { SetKeyboardState(&held) };
    }
}
