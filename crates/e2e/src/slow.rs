//! Ô chat của một ứng dụng hay khựng: Enter gửi tin và xoá ô, rồi cả luồng giao diện đứng một lúc, trong
//! khi người dùng vẫn gõ. Mọi phím phải tới đúng tin, đúng thứ tự.
//!
//! `kind` = `<ô>-<đứng sau Enter, ms>`; ô: `edit` (cổ điển), `rich` (RichEdit), `doi` (cổ điển, gửi xong thì bỏ
//! con trỏ ra rồi mới trả lại, như Zalo), `phim` (cổ điển, vòng lặp luôn lấy phím trước mọi thông điệp khác). Cửa sổ tên `PhimMocCham-<kind>`; `path` nhận các tin đã gửi và
//! chữ đang có trong ô, ngăn bằng `|`.

use crate::save_text;
use std::process::ExitCode;
use std::time::{Duration, Instant};

use windows::Win32::Foundation::{HINSTANCE, HWND, LPARAM, LRESULT, WPARAM};
use windows::Win32::System::LibraryLoader::{GetModuleHandleW, LoadLibraryW};
use windows::Win32::UI::Input::KeyboardAndMouse::{GetFocus, SetFocus, VK_RETURN};
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyWindow, DispatchMessageW, ES_AUTOHSCROLL, GetMessageW,
    GetWindowTextW, MSG, PM_REMOVE, PeekMessageW, PostQuitMessage, RegisterClassW, SetTimer,
    SetWindowTextW, TranslateMessage, WINDOW_EX_STYLE, WINDOW_STYLE, WM_ACTIVATE, WM_CHAR,
    WM_DESTROY, WM_KEYDOWN, WM_KEYFIRST, WM_KEYLAST, WNDCLASSW, WS_CHILD, WS_OVERLAPPEDWINDOW,
    WS_VISIBLE,
};
use windows::core::{HSTRING, PCWSTR, Result, w};

extern "system" fn main_proc(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    if msg == WM_DESTROY {
        unsafe { PostQuitMessage(0) };
        return LRESULT(0);
    }
    unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) }
}

pub fn run_host(path: &str, kind: &str) -> ExitCode {
    match unsafe { run(path, kind) } {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("{e}");
            ExitCode::FAILURE
        }
    }
}

unsafe fn text_of(field: HWND) -> String {
    let mut buf = [0u16; 4096];
    let n = unsafe { GetWindowTextW(field, &mut buf) };
    String::from_utf16_lossy(&buf[..n.max(0) as usize])
}

unsafe fn run(path: &str, kind: &str) -> Result<()> {
    let (class, stall) = kind.split_once('-').unwrap_or((kind, "0"));
    let stall = Duration::from_millis(stall.parse().unwrap_or(0));
    unsafe {
        let instance = HINSTANCE(GetModuleHandleW(None)?.0);
        RegisterClassW(&WNDCLASSW {
            lpfnWndProc: Some(main_proc),
            hInstance: instance,
            lpszClassName: w!("PhimMocSlowHost"),
            ..Default::default()
        });
        let main = CreateWindowExW(
            WINDOW_EX_STYLE::default(),
            w!("PhimMocSlowHost"),
            &HSTRING::from(format!("PhimMocCham-{kind}")),
            WS_OVERLAPPEDWINDOW | WS_VISIBLE,
            60,
            60,
            640,
            120,
            None,
            None,
            Some(instance),
            None,
        )?;
        let rich = class == "rich";
        if rich {
            LoadLibraryW(w!("msftedit.dll"))?;
        }
        let field = CreateWindowExW(
            WINDOW_EX_STYLE::default(),
            if rich { w!("RICHEDIT50W") } else { w!("EDIT") },
            PCWSTR::null(),
            WS_CHILD | WS_VISIBLE | WINDOW_STYLE(ES_AUTOHSCROLL as u32),
            10,
            10,
            600,
            30,
            Some(main),
            None,
            Some(instance),
            None,
        )?;
        let _ = SetFocus(Some(field));
        SetTimer(Some(main), 1, 50, None);
        let started = Instant::now();
        let (mut sent, mut last) = (String::new(), String::from("\0"));
        // Lúc nào thì trả con trỏ lại cho ô.
        let mut away: Option<Instant> = None;
        let mut msg = MSG::default();
        let keys_first = class == "phim";
        while keys_first
            && PeekMessageW(&mut msg, None, WM_KEYFIRST, WM_KEYLAST, PM_REMOVE).as_bool()
            || GetMessageW(&mut msg, None, 0, 0).as_bool()
        {
            let enter = msg.wParam.0 == usize::from(VK_RETURN.0);
            if msg.message == WM_KEYDOWN && enter && msg.hwnd == field {
                sent.push_str(&text_of(field));
                sent.push('|');
                let _ = SetWindowTextW(field, w!(""));
                if class == "doi" {
                    let _ = SetFocus(Some(main));
                    away = Some(Instant::now() + Duration::from_millis(40));
                }
                std::thread::sleep(stall);
            } else if !(msg.message == WM_CHAR && enter) {
                let _ = TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }
            let back = away.is_none_or(|at| Instant::now() >= at);
            if msg.message == WM_ACTIVATE || back && GetFocus() == main {
                away = None;
                let _ = SetFocus(Some(field));
            }
            if started.elapsed().as_secs() > 300 {
                let _ = DestroyWindow(main);
            }
            let text = format!("{sent}{}", text_of(field));
            if text != last {
                save_text(path, &text);
                last = text;
            }
        }
    }
    Ok(())
}
