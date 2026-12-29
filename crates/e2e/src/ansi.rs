//! Cửa sổ kiểu cũ (ANSI): mỗi ký tự tới nó là một mã trong bảng mã của Windows, chữ nào bảng mã không
//! có thì thành "?". Trình soạn VBA của Office, phần mềm viết bằng VB6, MFC cũ là loại này.

use crate::save_text;
use std::process::ExitCode;
use std::sync::Mutex;
use std::sync::atomic::{AtomicIsize, Ordering};

use windows::Win32::Foundation::HLOCAL;
use windows::Win32::Foundation::{HINSTANCE, HWND, LPARAM, LRESULT, WPARAM};
use windows::Win32::System::LibraryLoader::{GetModuleHandleW, LoadLibraryW};
use windows::Win32::System::Memory::{LocalLock, LocalSize, LocalUnlock};
use windows::Win32::UI::Controls::EM_GETHANDLE;
use windows::Win32::UI::Controls::RichEdit::{EM_GETTEXTEX, GETTEXTEX};
use windows::Win32::UI::Input::Ime::{
    GCS_RESULTSTR, ImmGetCompositionStringA, ImmGetCompositionStringW, ImmGetContext,
    ImmReleaseContext,
};
use windows::Win32::UI::Input::KeyboardAndMouse::{GetFocus, SetFocus};
use windows::Win32::UI::WindowsAndMessaging::{
    CallWindowProcA, CallWindowProcW, CreateCaret, CreateWindowExA, CreateWindowExW,
    DefWindowProcA, DestroyWindow, DispatchMessageW, ES_AUTOVSCROLL, ES_MULTILINE, GWLP_WNDPROC,
    GetMessageW, GetWindowLongPtrA, GetWindowLongPtrW, IsWindowUnicode, MSG, PostQuitMessage,
    RegisterClassA, SendMessageA, SetTimer, SetWindowLongPtrA, TranslateMessage, WINDOW_EX_STYLE,
    WINDOW_STYLE, WM_CHAR, WM_DESTROY, WM_GETTEXT, WM_IME_COMPOSITION, WM_KILLFOCUS, WM_SETFOCUS,
    WNDCLASSA, WNDPROC, WS_CHILD, WS_OVERLAPPEDWINDOW, WS_VISIBLE,
};
use windows::core::{PCSTR, PCWSTR, Result, s, w};

static TEXT: Mutex<String> = Mutex::new(String::new());
static KIND: Mutex<String> = Mutex::new(String::new());
static ORIGINAL: AtomicIsize = AtomicIsize::new(0);
/// Thủ tục Unicode gốc của ô bị thay.
static UNDER: AtomicIsize = AtomicIsize::new(0);

fn kind_is(kind: &str) -> bool {
    KIND.lock().is_ok_and(|k| *k == kind)
}

fn add(text: &str) {
    if let Ok(mut t) = TEXT.lock() {
        for c in text.chars() {
            if c == '\u{8}' {
                t.pop();
            } else {
                t.push(c);
            }
        }
    }
}

extern "system" fn main_proc(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    if msg == WM_DESTROY {
        unsafe { PostQuitMessage(0) };
    }
    unsafe { DefWindowProcA(hwnd, msg, wparam, lparam) }
}

/// Ô chữ tự vẽ.
extern "system" fn draw_proc(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    match msg {
        WM_CHAR => add(&char::from(wparam.0 as u8).to_string()),
        WM_SETFOCUS if !kind_is("khong-con-tro") => {
            let _ = unsafe { CreateCaret(hwnd, None, 2, 20) };
        }
        WM_KILLFOCUS if !kind_is("khong-con-tro") => {
            let _ = unsafe { windows::Win32::UI::WindowsAndMessaging::DestroyCaret() };
        }
        // Tự lấy chữ của bộ gõ, như các cửa sổ dòng lệnh: đọc bằng hàm Unicode thì đủ chữ.
        WM_IME_COMPOSITION
            if lparam.0 as u32 & GCS_RESULTSTR.0 != 0 && (kind_is("doc-w") || kind_is("doc-a")) =>
        unsafe {
            let imc = ImmGetContext(hwnd);
            let mut buf = [0u16; 256];
            let room = size_of_val(&buf) as u32;
            let at = Some(buf.as_mut_ptr().cast());
            if kind_is("doc-w") {
                let n = ImmGetCompositionStringW(imc, GCS_RESULTSTR, at, room).max(0) as usize / 2;
                add(&String::from_utf16_lossy(&buf[..n]));
            } else {
                let n = ImmGetCompositionStringA(imc, GCS_RESULTSTR, at, room).max(0) as usize;
                let bytes = buf.iter().flat_map(|u| u.to_le_bytes()).take(n);
                add(&bytes.map(char::from).collect::<String>());
            }
            let _ = ImmReleaseContext(hwnd, imc);
            return LRESULT(1);
        },
        _ => {}
    }
    unsafe { DefWindowProcA(hwnd, msg, wparam, lparam) }
}

/// Thay thủ tục của một ô Unicode bằng bản ANSI, như phần mềm MFC cũ.
extern "system" fn sub_proc(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    unsafe {
        let original: WNDPROC = std::mem::transmute(ORIGINAL.load(Ordering::Relaxed));
        CallWindowProcA(original, hwnd, msg, wparam, lparam)
    }
}

/// Chữ đang nằm trong ô EDIT, đọc thẳng bộ nhớ của nó: hỏi bằng `GetWindowTextW` thì Windows lại đổi qua
/// bảng mã một lần nữa, không biết chữ mất lúc gõ hay lúc hỏi.
unsafe fn edit_text(field: HWND) -> String {
    unsafe {
        let handle = SendMessageA(field, EM_GETHANDLE, WPARAM(0), LPARAM(0)).0;
        let memory = HLOCAL(handle as *mut _);
        let at = LocalLock(memory).cast::<u8>();
        if at.is_null() {
            return String::new();
        }
        // SAFETY: khối nhớ dài `LocalSize`, đang khoá.
        let bytes = std::slice::from_raw_parts(at, LocalSize(memory));
        let text = if bytes.get(1) == Some(&0) {
            let units = bytes
                .as_chunks::<2>()
                .0
                .iter()
                .map(|b| u16::from_le_bytes([b[0], b[1]]));
            String::from_utf16_lossy(&units.take_while(|u| *u != 0).collect::<Vec<_>>())
        } else {
            bytes
                .iter()
                .take_while(|b| **b != 0)
                .map(|b| char::from(*b))
                .collect()
        };
        let _ = LocalUnlock(memory);
        text
    }
}

/// Chữ của ô EDIT Unicode nằm dưới thủ tục ANSI.
unsafe fn under_text(field: HWND) -> String {
    let mut buf = [0u16; 4096];
    let n = unsafe {
        let under: WNDPROC = std::mem::transmute(UNDER.load(Ordering::Relaxed));
        let (room, at) = (WPARAM(buf.len()), LPARAM(buf.as_mut_ptr() as isize));
        CallWindowProcW(under, field, WM_GETTEXT, room, at).0
    };
    String::from_utf16_lossy(&buf[..n.max(0) as usize])
}

unsafe fn rich_text(field: HWND) -> String {
    let mut buf = [0u16; 4096];
    let ask = GETTEXTEX {
        cb: size_of_val(&buf) as u32,
        codepage: 1200,
        ..Default::default()
    };
    let (ask, at) = (&raw const ask as usize, buf.as_mut_ptr() as isize);
    let n = unsafe { SendMessageA(field, EM_GETTEXTEX, WPARAM(ask), LPARAM(at)) }.0;
    String::from_utf16_lossy(&buf[..n.max(0) as usize])
}

/// `kind`: `edit` = ô EDIT tạo bằng hàm ANSI; `lop` = ô EDIT Unicode bị phần mềm ANSI thay thủ tục;
/// `rich`, `rich2`, `rich1` = RichEdit đời mới, đời 2, đời 1 tạo bằng hàm ANSI; `tu-ve` = ô tự vẽ để mặc Windows lo; `khong-con-tro` = như
/// thế mà không có con trỏ của Windows; `doc-w`, `doc-a` = ô tự vẽ tự lấy chữ của bộ gõ bằng hàm
/// Unicode, hàm ANSI. Chữ nhận được ghi ra `path`.
pub fn run_host(path: &str, kind: &str) -> ExitCode {
    if let Ok(mut k) = KIND.lock() {
        *k = kind.into();
    }
    match unsafe { run(path, kind) } {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("{e}");
            ExitCode::FAILURE
        }
    }
}

unsafe fn run(path: &str, kind: &str) -> Result<()> {
    unsafe {
        let instance = HINSTANCE(GetModuleHandleW(None)?.0);
        for (class, proc) in [
            (
                s!("PhimMocAnsiHost"),
                main_proc as extern "system" fn(HWND, u32, WPARAM, LPARAM) -> LRESULT,
            ),
            (s!("PhimMocAnsiDraw"), draw_proc),
        ] {
            RegisterClassA(&WNDCLASSA {
                lpfnWndProc: Some(proc),
                hInstance: instance,
                lpszClassName: class,
                ..Default::default()
            });
        }
        let title = format!("PhimMocAnsi-{kind}\0");
        let main = CreateWindowExA(
            WINDOW_EX_STYLE::default(),
            s!("PhimMocAnsiHost"),
            PCSTR(title.as_ptr()),
            WS_OVERLAPPEDWINDOW | WS_VISIBLE,
            60,
            60,
            640,
            240,
            None,
            None,
            Some(instance),
            None,
        )?;
        let class = match kind {
            "edit" => s!("EDIT"),
            "rich" => {
                LoadLibraryW(w!("msftedit.dll"))?;
                s!("RICHEDIT50W")
            }
            "rich2" => {
                LoadLibraryW(w!("riched20.dll"))?;
                s!("RichEdit20A")
            }
            "rich1" => {
                LoadLibraryW(w!("riched32.dll"))?;
                s!("RICHEDIT")
            }
            _ => s!("PhimMocAnsiDraw"),
        };
        let style = WS_CHILD | WS_VISIBLE | WINDOW_STYLE((ES_MULTILINE | ES_AUTOVSCROLL) as u32);
        let field = if kind == "lop" {
            let field = CreateWindowExW(
                WINDOW_EX_STYLE::default(),
                w!("EDIT"),
                PCWSTR::null(),
                style,
                10,
                10,
                600,
                180,
                Some(main),
                None,
                Some(instance),
                None,
            )?;
            UNDER.store(
                GetWindowLongPtrW(field, GWLP_WNDPROC) as _,
                Ordering::Relaxed,
            );
            ORIGINAL.store(
                GetWindowLongPtrA(field, GWLP_WNDPROC) as _,
                Ordering::Relaxed,
            );
            let hook = sub_proc as extern "system" fn(HWND, u32, WPARAM, LPARAM) -> LRESULT;
            SetWindowLongPtrA(field, GWLP_WNDPROC, hook as usize as _);
            field
        } else {
            CreateWindowExA(
                WINDOW_EX_STYLE::default(),
                class,
                PCSTR::null(),
                style,
                10,
                10,
                600,
                180,
                Some(main),
                None,
                Some(instance),
                None,
            )?
        };
        let _ = SetFocus(Some(field));
        let started = std::time::Instant::now();
        SetTimer(Some(main), 1, 50, None);
        let mut last = String::from("\0");
        let mut msg = MSG::default();
        while GetMessageW(&mut msg, None, 0, 0).as_bool() {
            let _ = TranslateMessage(&msg);
            DispatchMessageW(&msg);
            if GetFocus() == main {
                let _ = SetFocus(Some(field));
            }
            if started.elapsed().as_secs() > 300 {
                let _ = DestroyWindow(main);
            }
            let text = match kind {
                "edit" => edit_text(field),
                "lop" => under_text(field),
                "rich" | "rich1" | "rich2" => rich_text(field),
                _ => TEXT.lock().map(|t| t.clone()).unwrap_or_default(),
            };
            if text != last {
                save_text(path, &text);
                let unicode = IsWindowUnicode(field).as_bool();
                save_text(&format!("{path}.log"), &format!("unicode={unicode}"));
                last = text;
            }
        }

        Ok(())
    }
}
