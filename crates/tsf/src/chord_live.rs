//! Bộ dò phím tắt đổi V/E với phím thật: bấm bằng `SendInput`, vào một ô nhập của chính bài thử. Ô ấy đưa cho bộ gõ mọi
//! phím như ứng dụng thường, hoặc chỉ một phím bổ trợ như Notepad mới và Windows Terminal: phần còn lại bộ gõ phải
//! tự biết.
//!
//! Phím đi vào cửa sổ đang ở tiền cảnh nên không chạy cùng các bài thử khác. Trên máy không ai đang dùng:
//! `cargo test -p phimmoc-tsf real_keys -- --ignored --test-threads 1 --nocapture`.

use std::cell::RefCell;
use std::rc::Rc;
use std::time::{Duration, Instant};

use phimmoc_config::ToggleKey;
use windows::Win32::UI::Input::KeyboardAndMouse::{
    INPUT, INPUT_0, INPUT_KEYBOARD, INPUT_MOUSE, KEYBDINPUT, KEYEVENTF_KEYUP, MOD_CONTROL,
    MOD_SHIFT, MOUSEEVENTF_LEFTDOWN, MOUSEEVENTF_LEFTUP, MOUSEEVENTF_WHEEL, MOUSEINPUT,
    RegisterHotKey, SendInput, SetFocus, VIRTUAL_KEY, VK_CONTROL, VK_F8, VK_LBUTTON, VK_LEFT,
    VK_MENU, VK_SHIFT,
};
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DispatchMessageW, GetForegroundWindow, MSG, MWMO_INPUTAVAILABLE,
    MsgWaitForMultipleObjectsEx, PM_REMOVE, PeekMessageW, QS_ALLINPUT, SW_SHOWNORMAL, SetCursorPos,
    SetForegroundWindow, ShowWindow, TranslateMessage, WM_KEYDOWN, WM_KEYUP, WM_SYSKEYDOWN,
    WM_SYSKEYUP, WS_POPUP, WS_VISIBLE,
};
use windows::core::w;

use crate::chord::is_mask;
use crate::service::{Shared, State, unheard_down, unheard_up};

const T: VIRTUAL_KEY = VIRTUAL_KEY(0x54);
/// Không phải phím: lăn chuột một nấc.
const WHEEL: VIRTUAL_KEY = VIRTUAL_KEY(0);
/// Bấm và thả.
type Keys<'a> = &'a [(VIRTUAL_KEY, bool)];

fn send((key, up): (VIRTUAL_KEY, bool)) {
    let mut input = INPUT::default();
    if key == VK_LBUTTON || key == WHEEL {
        let dwFlags = match (key, up) {
            (WHEEL, true) => return,
            (WHEEL, false) => MOUSEEVENTF_WHEEL,
            (_, false) => MOUSEEVENTF_LEFTDOWN,
            (_, true) => MOUSEEVENTF_LEFTUP,
        };
        input.r#type = INPUT_MOUSE;
        input.Anonymous = INPUT_0 {
            mi: MOUSEINPUT {
                dwFlags,
                mouseData: if key == WHEEL { 120 } else { 0 },
                ..Default::default()
            },
        };
    } else {
        input.r#type = INPUT_KEYBOARD;
        input.Anonymous = INPUT_0 {
            ki: KEYBDINPUT {
                wVk: key,
                dwFlags: if up {
                    KEYEVENTF_KEYUP
                } else {
                    Default::default()
                },
                ..Default::default()
            },
        };
    }
    unsafe { SendInput(&[input], size_of::<INPUT>() as i32) };
}

/// Lấy thông điệp như một ứng dụng trong `ms` mili giây. `told`: chỉ đưa phím này cho bộ gõ; `None`: đưa hết.
fn pump(state: &Shared, told: Option<VIRTUAL_KEY>, ms: u64) {
    let end = Instant::now() + Duration::from_millis(ms);
    let mut msg = MSG::default();
    while Instant::now() < end {
        while unsafe { PeekMessageW(&mut msg, None, 0, 0, PM_REMOVE) }.as_bool() {
            let vk = msg.wParam.0 as u32;
            if told.map_or(!is_mask(vk), |key| u32::from(key.0) == vk) {
                match msg.message {
                    WM_KEYDOWN | WM_SYSKEYDOWN => {
                        unheard_down(state, msg.wParam, msg.lParam);
                    }
                    WM_KEYUP | WM_SYSKEYUP => unheard_up(state, msg.wParam),
                    _ => {}
                }
            }
            unsafe {
                let _ = TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }
        }
        // Đợi như ứng dụng thật: có thông điệp là dậy ngay. `sleep` thì ngủ trọn một nhịp đồng hồ, bộ dò chạy chậm đi
        // một nửa.
        let left = end.saturating_duration_since(Instant::now()).as_millis() as u32;
        unsafe { MsgWaitForMultipleObjectsEx(None, left, QS_ALLINPUT, MWMO_INPUTAVAILABLE) };
    }
}

#[test]
#[ignore = "bấm phím thật vào cửa sổ ở tiền cảnh"]
fn real_keys_toggle_only_when_nothing_else_is_pressed() -> windows::core::Result<()> {
    let settings = format!(r"Software\PhimMoc-test-phim-{}", std::process::id());
    // SAFETY: bài này chạy một mình, chưa có luồng nào khác đọc biến môi trường.
    unsafe { std::env::set_var("PHIMMOC_SETTINGS_KEY", &settings) };
    let (none, style) = (Default::default(), WS_POPUP | WS_VISIBLE);
    let window = unsafe {
        let class = w!("EDIT");
        CreateWindowExW(
            none, class, None, style, 0, 0, 400, 300, None, None, None, None,
        )?
    };
    // Phím nóng Ctrl+Shift+F8: F8 không thành phím của ô này, như khi phần mềm khác đăng ký nó.
    let hotkey = MOD_CONTROL | MOD_SHIFT;
    unsafe { RegisterHotKey(Some(window), 1, hotkey, u32::from(VK_F8.0)) }?;
    let state: Shared = Rc::new(RefCell::new(State::default()));
    unsafe {
        let _ = ShowWindow(window, SW_SHOWNORMAL);
        let _ = SetForegroundWindow(window);
        let _ = SetFocus(Some(window));
        let _ = SetCursorPos(100, 100);
    }
    pump(&state, None, 500);
    let front = unsafe { GetForegroundWindow() };
    assert_eq!(front, window, "ô thử không ở tiền cảnh");

    let mut wrong = Vec::new();
    // Bấm `keys`, mỗi lần bấm hay thả cách nhau `gap` mili giây, rồi xem V/E đã đổi mấy lần.
    let mut run = |told, name: &str, gap: u64, keys: Keys, expected: u32| {
        let before = state.borrow().english;
        state.borrow_mut().toggled_at = None;
        for &key in keys {
            send(key);
            pump(&state, told, gap);
        }
        pump(&state, told, 200);
        let s = state.borrow();
        let times = match (s.toggled_at.is_some(), s.english != before) {
            (false, _) => 0,
            (true, true) => 1,
            (true, false) => 2,
        };
        let how = told.map_or("ô thường", |_| "ô chỉ báo một phím");
        let line = format!("{how}: {name}, cách {gap} ms: đổi {times} lần");
        println!("{line}");
        if times != expected {
            wrong.push(line);
        }
    };
    let (ctrl, shift, alt) = (VK_CONTROL, VK_SHIFT, VK_MENU);
    let chosen = |key: ToggleKey| state.borrow_mut().toggle_key = key;
    let alt_shift = ToggleKey {
        ctrl: false,
        alt: true,
        ..ToggleKey::CTRL_SHIFT
    };
    for (toggle, a, name) in [
        (ToggleKey::CTRL_SHIFT, ctrl, "Ctrl+Shift"),
        (alt_shift, alt, "Alt+Shift"),
    ] {
        chosen(toggle);
        let b = shift;
        let third = if a == ctrl { alt } else { ctrl };
        for told in [None, Some(a)] {
            for gap in [15, 40, 80] {
                // Ô chỉ báo một phím: phím kia giữ ngắn hơn một nhịp đồng hồ của Windows (15,6 ms) thì bộ dò không
                // thấy được. Tay người bấm không nhanh tới thế.
                let seen = if told.is_some() { gap.max(30) } else { gap };
                let clean = [(a, false), (b, false), (b, true), (a, true)];
                run(told, name, seen, &clean, 1);
                let twice = [&clean[..3], &clean[1..]].concat();
                run(told, &format!("{name} hai lần"), seen, &twice, 2);
                for (key, what) in [
                    (T, "chữ T"),
                    (VK_LEFT, "mũi tên"),
                    (VK_LBUTTON, "bấm chuột"),
                    (WHEEL, "lăn chuột"),
                    (third, "phím bổ trợ thứ ba"),
                ] {
                    let first = [
                        (a, false),
                        (b, false),
                        (key, false),
                        (key, true),
                        (b, true),
                        (a, true),
                    ];
                    run(told, &format!("{name}+{what}"), gap, &first, 0);
                    let last = [first[0], first[1], first[2], first[4], first[3], first[5]];
                    run(told, &format!("{name}+{what}, thả sau"), gap, &last, 0);
                }
            }
            let still = [
                (T, false),
                (a, false),
                (b, false),
                (b, true),
                (a, true),
                (T, true),
            ];
            run(told, &format!("chữ chưa kịp nhả rồi {name}"), 40, &still, 1);
            let late = [
                (T, false),
                (a, false),
                (b, false),
                (T, true),
                (b, true),
                (a, true),
            ];
            run(told, &format!("chữ nhả giữa lúc {name}"), 40, &late, 1);
        }
    }
    chosen(ToggleKey::CTRL_SHIFT);
    // Ứng dụng khựng ngay sau một phím tắt khác: cả chữ gõ trước Ctrl+Shift lẫn Ctrl+Shift tới dồn một lượt, lúc bàn phím
    // thật vẫn đang giữ Ctrl+Shift.
    let mut stalled = Vec::new();
    for (capital, last) in [(false, 80), (false, 5), (true, 80), (true, 5)] {
        let before = state.borrow().english;
        state.borrow_mut().toggled_at = None;
        send((ctrl, false));
        pump(&state, None, 30);
        let mut keys = vec![
            ((VK_LEFT, false), 20),
            ((VK_LEFT, true), 20),
            ((ctrl, true), 20),
        ];
        keys.extend(capital.then_some(((shift, false), 5)));
        keys.extend([((T, false), 5), ((T, true), 5)]);
        keys.extend(capital.then_some(((shift, true), 5)));
        keys.extend([((ctrl, false), last), ((shift, false), last)]);
        for (key, wait) in keys {
            send(key);
            std::thread::sleep(Duration::from_millis(wait));
        }
        pump(&state, None, 40);
        for key in [(shift, true), (ctrl, true)] {
            send(key);
            pump(&state, None, 80);
        }
        pump(&state, None, 200);
        let once = state.borrow().english != before;
        let line = format!("ô đang khựng: chữ T (hoa: {capital}) rồi Ctrl+Shift, cách {last} ms");
        println!("{line}: đổi đúng một lần: {once}");
        if !once {
            stalled.push(line);
        }
    }
    chosen(ToggleKey::CTRL_SHIFT);
    let hot = [
        (ctrl, false),
        (shift, false),
        (VK_F8, false),
        (VK_F8, true),
        (shift, true),
        (ctrl, true),
    ];
    for gap in [40, 80] {
        run(Some(ctrl), "phím nóng của phần mềm khác", gap, &hot, 0);
    }
    for (key, name) in [(ctrl, "Ctrl"), (shift, "Shift")] {
        chosen(ToggleKey {
            ctrl: key == ctrl,
            shift: key == shift,
            ..ToggleKey::OFF
        });
        let other = if key == ctrl { shift } else { ctrl };
        for told in [None, Some(key)] {
            for gap in [15, 40, 80] {
                let what = format!("một mình {name}");
                run(told, &what, gap, &[(key, false), (key, true)], 1);
                for with in [T, VK_LEFT, VK_LBUTTON, WHEEL, other] {
                    let keys = [(key, false), (with, false), (with, true), (key, true)];
                    run(
                        told,
                        &format!("{what}, kèm phím {:x}", with.0),
                        gap,
                        &keys,
                        0,
                    );
                }
            }
        }
    }
    let _ = phimmoc_config::registry::delete_tree(
        windows::Win32::System::Registry::HKEY_CURRENT_USER,
        &settings,
    );
    wrong.extend(stalled);
    assert!(wrong.is_empty(), "SAI:\n{}", wrong.join("\n"));
    Ok(())
}
