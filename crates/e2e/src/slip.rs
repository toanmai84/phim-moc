//! Người dùng thả Shift đúng lúc bộ gõ đang tạm nhả nó để phát lại một phím. Ép cho xảy ra: nghe bàn phím, thấy
//! bộ gõ nhả Shift thì chen ngay lần thả thật vào.

use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    GetAsyncKeyState, INPUT, INPUT_0, INPUT_KEYBOARD, KEYBD_EVENT_FLAGS, KEYBDINPUT,
    KEYEVENTF_KEYUP, SendInput, VK_LSHIFT,
};
use windows::Win32::UI::WindowsAndMessaging::{
    CallNextHookEx, GetForegroundWindow, KBDLLHOOKSTRUCT, SetWindowsHookExW, UnhookWindowsHookEx,
    WH_KEYBOARD_LL, WM_KEYUP,
};

/// Dấu của phím do bài thử bấm.
const USER: usize = 0x5553_4552;
static SLIPPED: AtomicBool = AtomicBool::new(false);

fn shift(up: bool) {
    let input = INPUT {
        r#type: INPUT_KEYBOARD,
        Anonymous: INPUT_0 {
            ki: KEYBDINPUT {
                wVk: VK_LSHIFT,
                wScan: 0x2A,
                dwFlags: if up {
                    KEYEVENTF_KEYUP
                } else {
                    KEYBD_EVENT_FLAGS(0)
                },
                dwExtraInfo: USER,
                ..Default::default()
            },
        },
    };
    unsafe { SendInput(&[input], size_of::<INPUT>() as i32) };
}

unsafe extern "system" fn watch(code: i32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    if code >= 0 && wparam.0 == WM_KEYUP as usize {
        // SAFETY: Windows đưa con trỏ này cho hàm của `WH_KEYBOARD_LL`.
        let key = unsafe { &*(lparam.0 as *const KBDLLHOOKSTRUCT) };
        let shift_up = key.vkCode == u32::from(VK_LSHIFT.0) && key.dwExtraInfo != USER;
        if shift_up && !SLIPPED.swap(true, Ordering::SeqCst) {
            shift(true);
        }
    }
    unsafe { CallNextHookEx(None, code, wparam, lparam) }
}

/// Giữ Shift cho tới khi bộ gõ tạm nhả nó, thả thật đúng lúc ấy, rồi xem Shift có bị kẹt không.
pub fn release_shift_in_the_middle(window: HWND) -> Result<(), &'static str> {
    let hook = unsafe { SetWindowsHookExW(WH_KEYBOARD_LL, Some(watch), None, 0) }
        .map_err(|_| "không nghe được bàn phím")?;
    SLIPPED.store(false, Ordering::SeqCst);
    let in_front = || unsafe { GetForegroundWindow() } == window;
    let until = Instant::now() + Duration::from_secs(3);
    if in_front() {
        shift(false);
    }
    while in_front() && !SLIPPED.load(Ordering::SeqCst) && Instant::now() < until {
        crate::wait_pumping(20);
    }
    let slipped = SLIPPED.swap(true, Ordering::SeqCst);
    if !slipped {
        shift(true);
    }
    // Bộ gõ chỉ biết khi ứng dụng, có thể đang khựng, đọc tới các phím này.
    crate::wait_pumping(1200);
    let _ = unsafe { UnhookWindowsHookEx(hook) };
    if !slipped {
        return Err("bộ gõ không nhả Shift lần nào, ca này không thử được gì");
    }
    if unsafe { GetAsyncKeyState(i32::from(VK_LSHIFT.0)) } < 0 {
        shift(true);
        return Err("Shift bị kẹt sau khi người dùng đã thả");
    }
    Ok(())
}
