//! Kiểm thử đầu-cuối Phím Mộc qua TSF thật.
//!
//! Chương trình tạo một cửa sổ có hai ô RichEdit (bật TSF), kích hoạt bộ gõ
//! Phím Mộc **chỉ cho chính tiến trình này**, rồi đưa phím vào qua
//! `ITfKeystrokeMgr` giống như vòng lặp thông điệp của một ứng dụng thật:
//! phím nào text service không "ăn" thì chuyển tiếp cho ô nhập (WM_KEYDOWN/WM_CHAR).
//! Cuối mỗi ca, chữ trong ô được so với mô hình tham chiếu dựng trên engine.
//!
//! Không dùng `SendInput`, không cần cửa sổ ở tiền cảnh: không đụng tới bàn phím
//! hay cửa sổ khác của người dùng. Cần DLL đã đăng ký (xem `scripts/e2e.ps1`).
//!
//! Cách chạy: `phimmoc-e2e [số ca ngẫu nhiên] [hạt giống]`, hoặc `phimmoc-e2e stress [phần]` (đo độ trễ
//! và rò tài nguyên; phần: `do-tre`, `ro`, `ngam`, `go-tat`).

#![allow(clippy::expect_used)]

mod ansi;
mod capitals;
mod charsets;
mod privacy;
mod rescue;
mod slip;
mod slow;
mod stress;
mod wide;

use std::process::ExitCode;

use phimmoc_engine::Engine;
use phimmoc_tsf::{CLSID_PHIMMOC, LANGID_VIETNAMESE, PROFILE_PHIMMOC};
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, AtomicIsize, Ordering};
use windows::Win32::Foundation::{E_FAIL, HINSTANCE, HWND, LPARAM, LRESULT, WPARAM};
use windows::Win32::Foundation::{POINT, POINTL, RECT};
use windows::Win32::Graphics::Gdi::HBITMAP;
use windows::Win32::Graphics::Gdi::{
    BI_RGB, BITMAPINFO, BITMAPINFOHEADER, BitBlt, CAPTUREBLT, CreateCompatibleBitmap,
    CreateCompatibleDC, DIB_RGB_COLORS, DeleteDC, DeleteObject, GetDC, GetDIBits, ReleaseDC,
    SRCCOPY, SelectObject,
};
use windows::Win32::System::Com::{
    CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED, CoCreateInstance, CoInitializeEx,
    CoUninitialize,
};
use windows::Win32::System::LibraryLoader::{
    GET_MODULE_HANDLE_EX_FLAG_FROM_ADDRESS, GET_MODULE_HANDLE_EX_FLAG_UNCHANGED_REFCOUNT,
    GetModuleHandleExW, GetModuleHandleW, GetProcAddress, LoadLibraryW,
};
use windows::Win32::System::Registry::{
    HKEY_CURRENT_USER, REG_DWORD, RRF_RT_REG_DWORD, RegDeleteTreeW, RegGetValueW, RegSetKeyValueW,
};
use windows::Win32::System::SystemInformation::GetLocalTime;
use windows::Win32::System::SystemServices::{MK_LBUTTON, MK_SHIFT};
use windows::Win32::System::Threading::{AttachThreadInput, GetCurrentThreadId};
use windows::Win32::UI::Controls::EM_POSFROMCHAR;
use windows::Win32::UI::Controls::RichEdit::{EM_SETEDITSTYLE, SES_CTFALLOWEMBED, SES_USECTF};
use windows::Win32::UI::Controls::{EM_SETREADONLY, EM_SETSEL};
use windows::Win32::UI::Input::KeyboardAndMouse::GetKeyboardLayout;
use windows::Win32::UI::Input::KeyboardAndMouse::VK_SPACE;
use windows::Win32::UI::Input::KeyboardAndMouse::{GetFocus, GetKeyState};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    INPUT, INPUT_0, INPUT_KEYBOARD, KEYBD_EVENT_FLAGS, KEYBDINPUT, KEYEVENTF_EXTENDEDKEY,
    KEYEVENTF_KEYUP, KEYEVENTF_UNICODE, SendInput, VIRTUAL_KEY, VK_LCONTROL, VK_LMENU, VK_LSHIFT,
    VK_MENU, VK_RCONTROL, VK_RMENU, VK_RSHIFT,
};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    INPUT_MOUSE, MOUSE_EVENT_FLAGS, MOUSEEVENTF_ABSOLUTE, MOUSEEVENTF_LEFTDOWN, MOUSEEVENTF_LEFTUP,
    MOUSEEVENTF_MOVE, MOUSEEVENTF_RIGHTDOWN, MOUSEEVENTF_RIGHTUP, MOUSEEVENTF_WHEEL, MOUSEINPUT,
    VK_ESCAPE, VK_LEFT, VK_RETURN, VK_RIGHT,
};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    MAPVK_VK_TO_VSC, MapVirtualKeyW, SetFocus, SetKeyboardState, VK_BACK, VK_CAPITAL, VK_CONTROL,
    VK_DELETE, VK_DOWN, VK_PACKET, VK_SHIFT, VK_UP, VkKeyScanW,
};
use windows::Win32::UI::TextServices::ITfContextOwnerCompositionServices;
use windows::Win32::UI::TextServices::{
    CLSID_TF_InputProcessorProfiles, CLSID_TF_ThreadMgr, GUID_TFCAT_TIP_KEYBOARD,
    ITfInputProcessorProfileMgr, ITfKeystrokeMgr, ITfThreadMgr, TF_INPUTPROCESSORPROFILE,
    TF_IPPMF_DONTCARECURRENTINPUTLANGUAGE, TF_PROFILETYPE_INPUTPROCESSOR,
};
use windows::Win32::UI::TextServices::{
    GUID_LBI_INPUTMODE, ITfLangBarItemButton, ITfLangBarItemMgr, TF_LBI_CLK_LEFT,
};
use windows::Win32::UI::TextServices::{
    IS_DEFAULT, IS_EMAIL_SMTPEMAILADDRESS, IS_EMAIL_USERNAME, IS_EMAILNAME_OR_ADDRESS,
    IS_LOGINNAME, IS_PASSWORD, InputScope,
};
use windows::Win32::UI::TextServices::{
    ITfContext, ITfEditSession, ITfEditSession_Impl, TF_CONTEXT_EDIT_CONTEXT_FLAGS,
    TF_ES_READWRITE, TF_ES_SYNC, TF_SELECTION, TF_SELECTIONSTYLE,
};
use windows::Win32::UI::TextServices::{
    ITfMenu, ITfMenu_Impl, TF_LBMENUF_CHECKED, TF_LBMENUF_RADIOCHECKED,
};
use windows::Win32::UI::TextServices::{
    TF_LANGBARITEMINFO, TF_MOD_ALT, TF_MOD_CONTROL, TF_MOD_ON_KEYUP, TF_MOD_SHIFT, TF_PRESERVEDKEY,
    TF_PROFILETYPE_KEYBOARDLAYOUT,
};
use windows::Win32::UI::WindowsAndMessaging::GetClassNameW;
use windows::Win32::UI::WindowsAndMessaging::WM_ACTIVATEAPP;
use windows::Win32::UI::WindowsAndMessaging::{
    CallWindowProcW, DestroyWindow, GWLP_WNDPROC, GetMessageW, GetWindowLongPtrW, GetWindowTextW,
    PostQuitMessage, SetTimer, SetWindowLongPtrW, WM_ACTIVATE, WM_CHAR, WM_DESTROY, WM_IME_CHAR,
    WM_IME_COMPOSITION, WM_IME_ENDCOMPOSITION, WM_IME_STARTCOMPOSITION, WNDPROC,
};
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DispatchMessageW, ES_AUTOVSCROLL, ES_MULTILINE, GetCursorPos,
    MSG, PM_REMOVE, PeekMessageW, RegisterClassW, SW_SHOWNOACTIVATE, SendMessageW, SetCursorPos,
    SetWindowTextW, ShowWindow, TranslateMessage, WINDOW_EX_STYLE, WINDOW_STYLE, WM_GETTEXT,
    WM_GETTEXTLENGTH, WM_KEYDOWN, WM_KEYUP, WM_LBUTTONDOWN, WM_LBUTTONUP, WNDCLASSW, WS_CHILD,
    WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_OVERLAPPEDWINDOW, WS_POPUP, WS_VISIBLE,
};
use windows::Win32::UI::WindowsAndMessaging::{
    DestroyIcon, FindWindowW, GA_ROOT, GW_CHILD, GetAncestor, GetForegroundWindow,
    GetSystemMetrics, GetWindow, GetWindowRect, GetWindowThreadProcessId, SM_CXSCREEN, SM_CYSCREEN,
    SW_SHOW, SetForegroundWindow, SetProcessDPIAware, WindowFromPoint,
};
use windows::Win32::UI::WindowsAndMessaging::{ES_AUTOHSCROLL, ES_PASSWORD};
use windows::core::GUID;
use windows::core::HSTRING;
use windows::core::{IUnknown, Interface, PCWSTR, Result, w};

/// Một thao tác của người gõ.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Key {
    Char(char),
    Back,
    /// Ctrl+Shift: chuyển Việt / Anh.
    Toggle,
    /// Không phải phím: ứng dụng tự chốt từ đang gõ, con trỏ vẫn ở đó.
    Cut,
    /// Esc, khi đang bật tuỳ chọn cho nó bỏ dấu.
    Esc,
}

/// Mô hình tham chiếu: điều người dùng phải thấy trong ô nhập.
#[derive(Default)]
struct Model {
    doc: String,
    composed: String,
    engine: Engine,
    /// Phím gốc của từ vừa chốt bằng dấu cách, dấu câu; và phím gần nhất có phải xoá lùi.
    recent: Option<String>,
    went_back: bool,
    /// `recent` là từ vừa bị ứng dụng chốt ngang.
    cut_short: bool,
    /// Ký tự vừa gõ mà không thuộc từ nào.
    last: Option<char>,
    /// Ô không cho đọc lại chữ đứng trước, không cho sửa từ đã chốt (IMM32).
    blind: bool,
}

impl Model {
    /// Xoá lùi về từ vừa chốt (hoặc từ bị chốt ngang) rồi gõ tiếp: từ đó mở lại.
    fn reopen(&mut self) {
        let went_back = std::mem::take(&mut self.went_back);
        let cut_short = std::mem::take(&mut self.cut_short);
        let Some(keys) = self.recent.clone() else {
            return;
        };
        if !self.composed.is_empty() || !(went_back || cut_short) {
            return;
        }
        let glued = |c: &char| phimmoc_engine::glues_word(*c);
        let len = self.doc.chars().rev().take_while(glued).count();
        let at = self.doc.chars().count() - len;
        let word: String = self.doc.chars().skip(at).collect();
        if self.engine.resume(&keys, &word) {
            self.doc = self.doc.chars().take(at).collect();
            self.composed = word;
            self.read_sentence();
        }
    }

    /// Bộ gõ chỉ thấy 128 đơn vị UTF-16 đứng trước từ đang gõ.
    fn read_sentence(&mut self) {
        if self.blind {
            return;
        }
        let units: Vec<u16> = self.doc.encode_utf16().collect();
        let cut = units.len() >= 128;
        let before = String::from_utf16_lossy(&units[units.len().saturating_sub(128)..]);
        // Trống có thể là đầu văn bản, cũng có thể là ô giấu chữ: bộ gõ không dám coi là đầu văn bản, nên "củng," đứng
        // một mình ở đó thì không sửa.
        self.engine.set_final(before.is_empty());
        self.engine
            .read_before(&before, cut, self.recent.as_deref());
    }

    /// Từ sắp chốt vì `c` cho thấy từ ngay trước là tiếng Anh: thay luôn từ đó.
    fn settle_earlier(&mut self, c: char) {
        let raw = self.engine.restored(Some(c)).as_ref() == Some(&self.composed);
        if self.engine.current_keys().is_empty()
            || !raw && self.composed != self.engine.current_word()
        {
            return;
        }
        if let Some(earlier) = self.engine.end_word(c).filter(|_| !self.blind)
            && let Some(text) = earlier.replaces(&self.doc)
        {
            // Từ đang hiện và ký tự ngăn; "í" ngắn hơn "is".
            for _ in 0..=earlier.shown.chars().count() {
                self.doc.pop();
            }
            self.doc.push_str(&text);
        }
    }

    fn commit(&mut self) {
        let composed = std::mem::take(&mut self.composed);
        self.doc.push_str(&composed);
        self.engine.reset();
    }

    fn key(&mut self, key: Key, english: bool) {
        match key {
            Key::Char(c) if !english && self.engine.accepts_key(c) => {
                self.reopen();
                let digit = |c: char| c.is_ascii_digit();
                // Ô không cho đọc lại chữ thì chỉ biết phím vừa gõ.
                let known = !self.blind || self.last.is_some_and(digit);
                if self.composed.is_empty()
                    && known
                    && self.doc.chars().next_back().is_some_and(digit)
                {
                    self.engine.follows_digit();
                }
                if self.composed.is_empty() {
                    self.read_sentence();
                }
                self.engine.push_key(c).apply_to(&mut self.composed);
            }
            Key::Char(c) => {
                self.last = Some(c);
                self.went_back = false;
                self.cut_short = false;
                if !self.composed.is_empty() {
                    let keys = self.engine.current_keys();
                    self.recent = (!keys.is_empty()).then_some(keys);
                    if c == '(' && phimmoc_engine::is_function_name(&self.doc) {
                        // Từ quá dài (`composed` dài hơn từ của engine): để nguyên.
                        if self.composed == self.engine.current_word() {
                            self.composed = self.engine.current_keys();
                            if self.engine.restored(Some(c)).is_none()
                                && self.composed != self.engine.current_word()
                            {
                                self.recent = None;
                            }
                        }
                    } else if let Some(raw) = self.engine.restored(Some(c)) {
                        self.composed = raw;
                    }
                    self.settle_earlier(c);
                } else {
                    self.engine.reset();
                    // Người gõ đã đụng tới chỗ sau từ trước: từ đó không còn được tự sửa nữa.
                    if c.is_alphabetic() {
                        self.engine.forget_sentence();
                    } else {
                        let _ = self.engine.end_word(c);
                    }
                }
                self.commit();
                self.doc.push(c);
            }
            Key::Back if self.composed.is_empty() => {
                self.last = None;
                self.went_back = true;
                self.cut_short = false;
                self.engine.reset();
                let _ = self.engine.backspace();
                self.doc.pop();
            }
            Key::Back => {
                match self.engine.backspace() {
                    Some(edit) => edit.apply_to(&mut self.composed),
                    None => {
                        self.composed.pop();
                    }
                }
                if self.composed.is_empty() {
                    self.commit();
                }
            }
            Key::Toggle => {
                self.recent = None;
                self.commit();
            }
            Key::Esc => {
                if !english
                    && self.composed == self.engine.current_word()
                    && let Some(edit) = self.engine.undo_marks()
                {
                    edit.apply_to(&mut self.composed);
                    return;
                }
                // Esc cũng kết thúc từ như dấu câu: từ ngay trước có thể được sửa lại.
                const ESC: char = '\u{1b}';
                if let Some(raw) = self.engine.restored(Some(ESC)) {
                    self.composed = raw;
                }
                self.settle_earlier(ESC);
                self.commit();
                (self.went_back, self.cut_short) = (false, false);
                (self.last, self.recent) = (None, None);
            }
            Key::Cut => {
                if !self.composed.is_empty() {
                    let keys = self.engine.current_keys();
                    self.recent = (!keys.is_empty()).then_some(keys);
                    self.cut_short = self.recent.is_some();
                }
                self.commit();
            }
        }
    }

    fn text(&self) -> String {
        format!("{}{}", self.doc, self.composed)
    }
}

extern "system" fn wndproc(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    // Tiến trình khác giành tiền cảnh, dù chỉ thoáng qua giữa hai phím: `watch_foreground`
    // không kịp thấy, nhưng TSF đã ngừng đưa phím cho bộ gõ.
    if msg == WM_ACTIVATEAPP {
        mark_trace(&format!("cửa sổ thử: ACTIVATEAPP {}", wparam.0));
    }
    if msg == WM_ACTIVATEAPP && wparam.0 == 0 {
        THIEF.set(Some("một cửa sổ thoáng qua".into()));
    }
    unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) }
}

struct Host {
    main: HWND,
    edits: [HWND; 2],
    focus: usize,
    keystroke: ITfKeystrokeMgr,
    /// Chế độ tiếng Anh mà text service đang giữ (theo dõi để đặt lại giữa các ca).
    english: bool,
    profiles: ITfInputProcessorProfileMgr,
    thread_mgr: ITfThreadMgr,
    /// Mã khách TSF của chính ứng dụng thử.
    client: u32,
    /// Phím được bấm gần nhất (để mô phỏng preserved key "khi nhả" như TSF thật).
    last_down: std::cell::Cell<u16>,
    /// Mô phỏng ứng dụng tin TestKeyDown (Word…): text service báo nhận phím thì ứng
    /// dụng không tự xử lý phím đó nữa, dù KeyDown trả FALSE.
    trust_test: std::cell::Cell<bool>,
    /// Bộ gõ vừa nhận một phím, không để nó tới ứng dụng.
    eaten: std::cell::Cell<bool>,
    /// Dời con trỏ bằng lệnh của ứng dụng (tìm kiếm, tự nhảy…) thay vì bấm chuột.
    app_moves: std::cell::Cell<bool>,
    /// Engine của mô hình trong `run_case`.
    taught: Engine,
}

fn is_modifier_vk(vk: u16) -> bool {
    [
        VK_CONTROL,
        VK_LCONTROL,
        VK_RCONTROL,
        VK_SHIFT,
        VK_LSHIFT,
        VK_RSHIFT,
        VK_MENU,
    ]
    .iter()
    .any(|k| k.0 == vk)
}

fn pump() {
    let mut msg = MSG::default();
    unsafe {
        while PeekMessageW(&mut msg, None, 0, 0, PM_REMOVE).as_bool() {
            let _ = TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
    }
}

fn lparam_for(vk: u16, up: bool) -> LPARAM {
    let scan = unsafe { MapVirtualKeyW(u32::from(vk), MAPVK_VK_TO_VSC) } as isize;
    let mut l = 1 | (scan << 16);
    if up {
        l |= (1 << 30) | (1 << 31);
    }
    LPARAM(l)
}

fn set_held(keys: &[u16]) {
    let mut state = [0u8; 256];
    for &k in keys {
        state[usize::from(k)] = 0x80;
    }
    state[usize::from(VK_CAPITAL.0)] = u8::from(CAPS.get());
    unsafe { SetKeyboardState(&state).expect("SetKeyboardState") };
}

impl Host {
    fn new() -> Result<Self> {
        unsafe {
            CoInitializeEx(None, COINIT_APARTMENTTHREADED).ok()?;
            LoadLibraryW(w!("msftedit.dll"))?;
            let instance = HINSTANCE(GetModuleHandleW(None)?.0);
            let class = WNDCLASSW {
                lpfnWndProc: Some(wndproc),
                hInstance: instance,
                lpszClassName: w!("PhimMocE2E"),
                ..Default::default()
            };
            RegisterClassW(&class);

            let thread_mgr: ITfThreadMgr =
                CoCreateInstance(&CLSID_TF_ThreadMgr, None, CLSCTX_INPROC_SERVER)?;
            let client = thread_mgr.Activate()?;

            let main = CreateWindowExW(
                WINDOW_EX_STYLE::default(),
                w!("PhimMocE2E"),
                w!("Phím Mộc — kiểm thử tự động"),
                WS_OVERLAPPEDWINDOW,
                0,
                0,
                640,
                240,
                None,
                None,
                Some(instance),
                None,
            )?;
            let mut edits = [HWND::default(); 2];
            for (i, edit) in edits.iter_mut().enumerate() {
                *edit = CreateWindowExW(
                    WINDOW_EX_STYLE::default(),
                    w!("RICHEDIT50W"),
                    PCWSTR::null(),
                    WS_CHILD | WS_VISIBLE | WINDOW_STYLE((ES_MULTILINE | ES_AUTOVSCROLL) as u32),
                    10,
                    10 + 100 * i as i32,
                    600,
                    90,
                    Some(main),
                    None,
                    Some(instance),
                    None,
                )?;
                let style = SES_USECTF | SES_CTFALLOWEMBED;
                SendMessageW(
                    *edit,
                    EM_SETEDITSTYLE,
                    Some(WPARAM(style as usize)),
                    Some(LPARAM(style as isize)),
                );
            }
            let _ = ShowWindow(main, SW_SHOWNOACTIVATE);

            let profiles: ITfInputProcessorProfileMgr =
                CoCreateInstance(&CLSID_TF_InputProcessorProfiles, None, CLSCTX_INPROC_SERVER)?;
            profiles.ActivateProfile(
                TF_PROFILETYPE_INPUTPROCESSOR,
                LANGID_VIETNAMESE,
                &CLSID_PHIMMOC,
                &PROFILE_PHIMMOC,
                Default::default(),
                TF_IPPMF_DONTCARECURRENTINPUTLANGUAGE,
            )?;
            let mut active = TF_INPUTPROCESSORPROFILE::default();
            profiles.GetActiveProfile(&GUID_TFCAT_TIP_KEYBOARD, &mut active)?;
            if active.clsid != CLSID_PHIMMOC {
                eprintln!("Phím Mộc chưa được kích hoạt (đã đăng ký DLL chưa?)");
                return Err(E_FAIL.into());
            }

            let host = Self {
                main,
                edits,
                focus: 0,
                keystroke: thread_mgr.cast()?,
                profiles,
                english: false,
                thread_mgr,
                client,
                last_down: std::cell::Cell::new(0),
                trust_test: std::cell::Cell::new(false),
                eaten: std::cell::Cell::new(false),
                app_moves: std::cell::Cell::new(false),
                taught: Engine::default(),
            };
            host.focus_edit(0);
            Ok(host)
        }
    }

    fn focus_edit(&self, i: usize) {
        unsafe {
            let _ = SetFocus(Some(self.edits[i]));
        }
        pump();
    }

    fn switch_to(&mut self, i: usize) {
        self.focus = i;
        self.focus_edit(i);
    }

    /// Một lần bấm/thả phím, đi qua TSF như vòng lặp thông điệp của ứng dụng.
    /// Như TSF thật làm trong móc bàn phím: phím (kèm phím bổ trợ đang giữ) trùng một
    /// preserved key thì gọi OnPreservedKey của text service thay vì đưa phím đi tiếp.
    /// Preserved key "khi nhả" chỉ khớp nếu từ lúc bấm tới giờ không có phím thường nào.
    fn preserved_key(&self, vk: u16, up: bool, held: &[u16]) -> bool {
        let has = |ks: &[VIRTUAL_KEY]| ks.iter().any(|k| held.contains(&k.0) && k.0 != vk);
        let mut mods = 0;
        if has(&[VK_CONTROL, VK_LCONTROL, VK_RCONTROL]) {
            mods |= TF_MOD_CONTROL;
        }
        if has(&[VK_SHIFT, VK_LSHIFT, VK_RSHIFT]) {
            mods |= TF_MOD_SHIFT;
        }
        if has(&[VK_MENU, VK_LMENU, VK_RMENU]) {
            mods |= TF_MOD_ALT;
        }
        if up {
            if !is_modifier_vk(self.last_down.get()) {
                return false;
            }
            mods |= TF_MOD_ON_KEYUP;
        }
        let key = TF_PRESERVEDKEY {
            uVKey: u32::from(vk),
            uModifiers: mods,
        };
        let Ok(ctx) = (unsafe { self.thread_mgr.GetFocus().and_then(|d| d.GetTop()) }) else {
            return false;
        };
        let Ok(guid) = (unsafe { self.keystroke.GetPreservedKey(&ctx, &key) }) else {
            return false;
        };
        guid != GUID::zeroed()
            && unsafe { self.keystroke.SimulatePreservedKey(&ctx, &guid) }
                .is_ok_and(|b| b.as_bool())
    }

    fn key_event(&self, vk: u16, up: bool, held: &[u16]) {
        self.watch_foreground();
        set_held(held);
        let wparam = WPARAM(usize::from(vk));
        let lparam = lparam_for(vk, up);
        let preserved = self.preserved_key(vk, up, held);
        if !up {
            self.last_down.set(vk);
        }
        if preserved {
            pump();
            return;
        }
        let eaten = unsafe {
            if up {
                self.keystroke
                    .TestKeyUp(wparam, lparam)
                    .is_ok_and(|b| b.as_bool())
                    && self
                        .keystroke
                        .KeyUp(wparam, lparam)
                        .is_ok_and(|b| b.as_bool())
            } else if self.trust_test.get() {
                let test = self
                    .keystroke
                    .TestKeyDown(wparam, lparam)
                    .is_ok_and(|b| b.as_bool());
                if test {
                    let _ = self.keystroke.KeyDown(wparam, lparam);
                }
                test
            } else {
                self.keystroke
                    .TestKeyDown(wparam, lparam)
                    .is_ok_and(|b| b.as_bool())
                    && self
                        .keystroke
                        .KeyDown(wparam, lparam)
                        .is_ok_and(|b| b.as_bool())
            }
        };
        if eaten {
            self.eaten.set(true);
        } else {
            let msg = MSG {
                hwnd: self.edits[self.focus],
                message: if up { WM_KEYUP } else { WM_KEYDOWN },
                wParam: wparam,
                lParam: lparam,
                ..Default::default()
            };
            unsafe {
                let _ = TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }
        }
        pump();
    }

    /// Cửa sổ khác giành tiền cảnh giữa chừng: ghi lại là ai, rồi lấy lại chỗ cho ca sau.
    fn watch_foreground(&self) {
        let fg = unsafe { GetForegroundWindow() };
        if fg == self.main {
            return;
        }
        let mut class = [0u16; 64];
        let mut title = [0u16; 64];
        let (c, t) = unsafe {
            (
                GetClassNameW(fg, &mut class),
                GetWindowTextW(fg, &mut title),
            )
        };
        let text = |buf: &[u16], n: i32| String::from_utf16_lossy(&buf[..n.max(0) as usize]);
        THIEF.set(Some(format!("{} {:?}", text(&class, c), text(&title, t))));
        bring_to_front(self.main);
    }

    fn press(&mut self, key: Key) {
        match key {
            Key::Char(c) => {
                let mut buf = [0u16; 2];
                let Some(&unit) = c.encode_utf16(&mut buf).first() else {
                    return;
                };
                let scan = unsafe { VkKeyScanW(unit) };
                if scan == -1 {
                    return;
                }
                let vk = (scan & 0xff) as u16;
                let shift = (scan & 0x100 != 0) != (CAPS.get() && c.is_ascii_alphabetic());
                let mods: &[u16] = if shift { &[VK_SHIFT.0] } else { &[] };
                let mut down: Vec<u16> = mods.to_vec();
                down.push(vk);
                self.key_event(vk, false, &down);
                self.key_event(vk, true, mods);
                set_held(&[]);
            }
            Key::Back => {
                self.key_event(VK_BACK.0, false, &[VK_BACK.0]);
                self.key_event(VK_BACK.0, true, &[]);
            }
            Key::Toggle => {
                let (c, s) = (VK_CONTROL.0, VK_SHIFT.0);
                self.key_event(c, false, &[c]);
                self.key_event(s, false, &[c, s]);
                self.key_event(s, true, &[c]);
                self.key_event(c, true, &[]);
                self.english = !self.english;
            }
            Key::Cut => terminate_composition(self),
            Key::Esc => {
                self.key_event(VK_ESCAPE.0, false, &[VK_ESCAPE.0]);
                self.key_event(VK_ESCAPE.0, true, &[]);
            }
        }
    }

    fn text(&self, i: usize) -> String {
        unsafe {
            let len = SendMessageW(self.edits[i], WM_GETTEXTLENGTH, None, None).0 as usize;
            let mut buf = vec![0u16; len + 1];
            let n = SendMessageW(
                self.edits[i],
                WM_GETTEXT,
                Some(WPARAM(buf.len())),
                Some(LPARAM(buf.as_mut_ptr() as isize)),
            )
            .0 as usize;
            String::from_utf16_lossy(&buf[..n.min(len)])
        }
    }

    /// Bắt đầu ca mới: chốt chữ đang gõ (đổi ô qua lại), xoá hai ô, về tiếng Việt.
    fn reset(&mut self) {
        THIEF.take();
        let other = 1 - self.focus;
        self.focus_edit(other);
        for &e in &self.edits {
            unsafe {
                let _ = SetWindowTextW(e, w!(""));
            }
        }
        self.switch_to(0);
        // Dời con trỏ: bộ gõ thôi nhớ chữ của ca trước, và rằng vừa xoá lùi.
        self.key_event(0x24, false, &[]);
        self.key_event(0x24, true, &[]);
        if self.english {
            self.press(Key::Toggle);
        }
    }
}

fn keys_of(text: &str) -> Vec<Key> {
    text.chars().map(Key::Char).collect()
}

fn show(keys: &[Key]) -> String {
    keys.iter()
        .map(|k| match k {
            Key::Char(c) => c.to_string(),
            Key::Back => "⌫".into(),
            Key::Toggle => "⇄".into(),
            Key::Cut => "✂".into(),
            Key::Esc => "⎋".into(),
        })
        .collect()
}

thread_local! {
    /// Cửa sổ đã giành tiền cảnh trong lúc gõ.
    static THIEF: std::cell::Cell<Option<String>> = const { std::cell::Cell::new(None) };
    /// Đèn Caps Lock đang sáng.
    static CAPS: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// Cửa sổ khác vừa giành tiền cảnh trong ca này.
fn stolen() -> bool {
    let thief = THIEF.take();
    let yes = thief.is_some();
    THIEF.set(thief);
    yes
}

struct Report {
    passed: usize,
    failed: usize,
}

impl Report {
    fn check(&mut self, name: &str, keys: &[Key], expected: &str, actual: &str) {
        self.check_text(name, &show(keys), expected, actual);
    }

    fn check_text(&mut self, name: &str, keys: &str, expected: &str, actual: &str) {
        if expected == actual {
            self.passed += 1;
        } else {
            self.failed += 1;
            mark_trace(&format!("SAI [{name}]"));
            if self.failed <= 25 {
                println!("SAI [{name}] phím: {keys:?}");
                println!("     mong đợi: {expected:?}");
                println!("     thực tế : {actual:?}");
                // TSF chỉ đưa phím cho tiến trình ở tiền cảnh: mất tiền cảnh thì chữ ra thô.
                if let Some(thief) = THIEF.take() {
                    println!("     bị cướp tiền cảnh bởi {thief}");
                }
            }
        }
    }
}

/// Ghi chữ của ô thử ra tệp cho script đọc. Script đang đọc thì Windows từ chối lần ghi này: ghi lại, không
/// thì mất chữ cuối mà trông như lỗi của bộ gõ.
fn save_text(path: &str, text: &str) {
    for _ in 0..50 {
        if std::fs::write(path, text).is_ok() {
            return;
        }
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
}

/// Đang bật ghi vết của DLL thì đánh dấu ca sai vào cùng file, để biết đọc từ đâu.
fn mark_trace(line: &str) {
    let Some(path) = phimmoc_config::trace_path() else {
        return;
    };
    if let Ok(mut file) = std::fs::OpenOptions::new().append(true).open(path) {
        let _ = std::io::Write::write_all(
            &mut file,
            format!(
                "{} {line}\n",
                std::time::UNIX_EPOCH
                    .elapsed()
                    .map_or(0, |t| t.as_millis() % 1_000_000)
            )
            .as_bytes(),
        );
    }
}

/// Gõ một dãy phím vào ô đang chọn và so với mô hình.
fn run_case(host: &mut Host, report: &mut Report, name: &str, keys: &[Key]) {
    run_case_in(host, report, name, keys, str::to_owned);
}

/// `encode`: chữ của mô hình như nó phải nằm trong ô.
fn run_case_in(
    host: &mut Host,
    report: &mut Report,
    name: &str,
    keys: &[Key],
    encode: impl Fn(&str) -> String,
) {
    host.reset();
    // Bộ gõ nhớ những gì người dùng đã dạy tới khi đóng ứng dụng, nên engine của mô hình cũng sống qua các ca.
    let mut engine = std::mem::take(&mut host.taught);
    engine.reset();
    engine.forget_sentence();
    let mut model = Model {
        engine,
        ..Model::default()
    };
    let mut english = false;
    for &k in keys {
        if k == Key::Toggle {
            english = !english;
        }
        model.key(k, english);
        host.press(k);
    }
    let failed = report.failed;
    report.check(name, keys, &encode(&model.text()), &host.text(0));
    host.taught = std::mem::take(&mut model.engine);
    if report.failed > failed && report.failed <= 25 {
        // Phân biệt lỗi của bộ gõ với việc Windows đã chuyển sang bộ gõ khác.
        let fg = unsafe { GetForegroundWindow() };
        println!(
            "     bộ gõ đang bật: {}; cửa sổ thử ở tiền cảnh: {}; TSF đưa phím cho Phím Mộc: {}",
            active_profile(host),
            fg == host.main,
            unsafe { host.keystroke.GetForeground() }.is_ok_and(|c| c == CLSID_PHIMMOC)
        );
    }
}

/// Đổi ô nhập giữa lúc gõ: chữ ở ô cũ phải được chốt nguyên vẹn, ô mới bắt đầu sạch.
fn run_focus_case(host: &mut Host, report: &mut Report, first: &[Key], second: &[Key]) {
    host.reset();
    let mut m0 = Model::default();
    let mut m1 = Model::default();
    for &k in first {
        m0.key(k, false);
        host.press(k);
    }
    m0.commit();
    host.switch_to(1);
    for &k in second {
        m1.key(k, false);
        host.press(k);
    }
    let mut all = first.to_vec();
    all.push(Key::Char('|'));
    all.extend_from_slice(second);
    report.check("đổi ô: ô cũ", &all, &m0.text(), &host.text(0));
    report.check("đổi ô: ô mới", &all, &m1.text(), &host.text(1));
}

/// Toạ độ (trong ô nhập) của ký tự thứ `index` (đơn vị UTF-16).
fn char_pos(host: &Host, index: usize) -> (i32, i32) {
    let mut pt = POINTL::default();
    unsafe {
        SendMessageW(
            host.edits[host.focus],
            EM_POSFROMCHAR,
            Some(WPARAM(&mut pt as *mut POINTL as usize)),
            Some(LPARAM(index as isize)),
        );
    }
    (pt.x, pt.y + 2)
}

fn mouse(host: &Host, msg: u32, buttons: usize, (x, y): (i32, i32)) {
    let lparam = ((y as u16 as isize) << 16) | (x as u16 as isize);
    unsafe {
        SendMessageW(
            host.edits[host.focus],
            msg,
            Some(WPARAM(buttons)),
            Some(LPARAM(lparam)),
        );
    }
    pump();
}

struct SameThread(ITfContext);
// SAFETY: edit session đồng bộ chạy ngay trên luồng gọi, đối tượng không rời luồng đó.
unsafe impl Send for SameThread {}
// SAFETY: như trên.
unsafe impl Sync for SameThread {}

/// Ứng dụng tự đặt vùng chọn `[start, end)` mà không kết thúc composition.
#[windows::core::implement(ITfEditSession)]
struct MoveSelection {
    ctx: SameThread,
    start: i32,
    end: i32,
}

impl ITfEditSession_Impl for MoveSelection_Impl {
    fn DoEditSession(&self, ec: u32) -> Result<()> {
        unsafe {
            let range = self.ctx.0.GetStart(ec)?;
            let mut moved = 0;
            range.ShiftEnd(ec, self.end, &mut moved, std::ptr::null())?;
            range.ShiftStart(ec, self.start, &mut moved, std::ptr::null())?;
            let selection = TF_SELECTION {
                range: std::mem::ManuallyDrop::new(Some(range)),
                style: TF_SELECTIONSTYLE::default(),
            };
            let done = self
                .ctx
                .0
                .SetSelection(ec, std::slice::from_ref(&selection));
            drop(std::mem::ManuallyDrop::into_inner(selection.range));
            done
        }
    }
}

/// Ứng dụng đang giữ văn bản (đang chèn chữ trước, tự lưu…) mà phím vẫn tới bộ gõ.
#[windows::core::implement(ITfEditSession)]
struct WhileBusy(BusyWork);
struct BusyWork(*const (), unsafe fn(*const ()));
// SAFETY: edit session đồng bộ chạy ngay trên luồng gọi, đối tượng không rời luồng đó.
unsafe impl Send for BusyWork {}
// SAFETY: như trên.
unsafe impl Sync for BusyWork {}

impl ITfEditSession_Impl for WhileBusy_Impl {
    fn DoEditSession(&self, _ec: u32) -> Result<()> {
        // SAFETY: `while_busy` giữ hàm sống suốt lời gọi đồng bộ này.
        unsafe { (self.0.1)(self.0.0) };
        Ok(())
    }
}

/// Chạy `work` trong lúc ứng dụng giữ khoá văn bản của ô đang gõ.
fn while_busy<F: Fn()>(host: &Host, work: F) -> Result<()> {
    unsafe fn call<F: Fn()>(f: *const ()) {
        unsafe { (*f.cast::<F>())() }
    }
    let session: ITfEditSession = WhileBusy(BusyWork((&raw const work).cast(), call::<F>)).into();
    let flags = TF_CONTEXT_EDIT_CONTEXT_FLAGS(TF_ES_SYNC.0 | TF_ES_READWRITE.0);
    let done = unsafe {
        let ctx = host.thread_mgr.GetFocus()?.GetTop()?;
        ctx.RequestEditSession(host.client, &session, flags)?.ok()
    };
    pump();
    done
}

/// Phím tới lúc ứng dụng đang bận: bộ gõ phải xếp hàng các lần sửa, không lặp, không mất chữ.
fn run_busy_case(host: &mut Host, report: &mut Report) {
    for (before, during, after, expected) in [
        ("", "Vieejt", " nam", "Việt nam"),
        ("Vie", "ejt", " nam", "Việt nam"),
        ("Vieejt ", "nam", " ddi", "Việt nam đi"),
        ("dd", "aa", "y", "đây"),
        ("Vie⇄⇄", "e", "jt", "Vieẹt"),
        ("ddd", "a", "a nha", "ddaa nha"),
        ("Vie", "e⇄", "jt", "Viêjt"),
        ("", "Vie⇄", "ejt", "Vieejt"),
    ] {
        host.reset();
        for k in parse_keys(before) {
            host.press(k);
        }
        let ptr: *mut Host = host;
        // SAFETY: mọi lời gọi ở cùng luồng, lần lượt; `while_busy` chỉ đọc hai trường mà `press`
        // không đụng tới.
        let shown = while_busy(unsafe { &*ptr }, || {
            for k in parse_keys(during) {
                unsafe { (*ptr).press(k) };
            }
        });
        if let Err(e) = shown {
            println!("Không giữ được văn bản: {e}");
        }
        for k in parse_keys(after) {
            host.press(k);
        }
        report.check(
            &format!("ứng dụng đang bận: {before}[{during}]{after}"),
            &[],
            expected,
            &host.text(0),
        );
    }
    host.reset();
}

/// Giữ lì một phím chữ: từ dài hàng trăm chữ vẫn đủ chữ, và từ sau vẫn gõ được dấu.
fn run_long_word_case(host: &mut Host, report: &mut Report) {
    for (text, expected) in [
        (
            format!("{} Vieejt", "k".repeat(300)),
            format!("{} Việt", "k".repeat(300)),
        ),
        (
            format!("{} Vieejt", "dd".repeat(100)),
            format!("{} Việt", "d".repeat(199)),
        ),
        (
            format!("{}⌫⌫ ddi", "k".repeat(130)),
            format!("{} đi", "k".repeat(128)),
        ),
    ] {
        for trust in [false, true] {
            host.trust_test.set(trust);
            host.reset();
            for k in parse_keys(&text) {
                host.press(k);
            }
            report.check("từ rất dài", &[], &expected, &host.text(0));
        }
    }
    host.trust_test.set(false);
    host.reset();
}

/// Ứng dụng tự kết thúc composition đang mở, không dời con trỏ.
fn terminate_composition(host: &Host) {
    let done = unsafe { host.thread_mgr.GetFocus().and_then(|d| d.GetTop()) }
        .and_then(|c| c.cast::<ITfContextOwnerCompositionServices>())
        .and_then(|s| unsafe { s.TerminateComposition(None) });
    if let Err(e) = done {
        println!("Không kết thúc được composition: {e}");
    }
    pump();
}

/// Click chuột tới `start`, rồi (nếu `end != start`) Shift+click tới `end` để bôi
/// đen `[start, end)` trong ô đang gõ, như người dùng thật.
fn select(host: &Host, start: usize, end: usize) {
    if host.app_moves.get() {
        // RichEdit bỏ qua EM_SETSEL khi đang có composition: dời qua TSF.
        let moved = unsafe { host.thread_mgr.GetFocus().and_then(|d| d.GetTop()) }.and_then(|c| {
            let session: ITfEditSession = MoveSelection {
                ctx: SameThread(c.clone()),
                start: start as i32,
                end: end as i32,
            }
            .into();
            let flags = TF_CONTEXT_EDIT_CONTEXT_FLAGS(TF_ES_SYNC.0 | TF_ES_READWRITE.0);
            unsafe { c.RequestEditSession(host.client, &session, flags)? }.ok()
        });
        if let Err(e) = moved {
            println!("Không dời được con trỏ: {e}");
        }
        pump();
        return;
    }
    let from = char_pos(host, start);
    mouse(host, WM_LBUTTONDOWN, MK_LBUTTON.0 as usize, from);
    mouse(host, WM_LBUTTONUP, 0, from);
    if start != end {
        let to = char_pos(host, end);
        set_held(&[VK_SHIFT.0]);
        let buttons = (MK_LBUTTON.0 | MK_SHIFT.0) as usize;
        mouse(host, WM_LBUTTONDOWN, buttons, to);
        mouse(host, WM_LBUTTONUP, MK_SHIFT.0 as usize, to);
        set_held(&[]);
    }
}

/// Đổi vị trí con trỏ / vùng chọn giữa lúc gõ: từ đang gõ phải được chốt tại chỗ
/// cũ, phần gõ tiếp đi vào đúng vị trí mới.
fn run_selection_case(
    host: &mut Host,
    report: &mut Report,
    name: &str,
    first: &str,
    sel: (usize, usize),
    second: &str,
    expected: &str,
) {
    host.reset();
    for k in keys_of(first) {
        host.press(k);
    }
    if std::env::var_os("E2E_DEBUG").is_some() {
        println!("  [{name}] sau phần đầu: {:?}", host.text(0));
    }
    select(host, sel.0, sel.1);
    if std::env::var_os("E2E_DEBUG").is_some() {
        let (mut a, mut b) = (0u32, 0u32);
        unsafe {
            SendMessageW(
                host.edits[host.focus],
                windows::Win32::UI::Controls::EM_GETSEL,
                Some(WPARAM(&mut a as *mut u32 as usize)),
                Some(LPARAM(&mut b as *mut u32 as isize)),
            );
        }
        println!("  [{name}] sau khi chọn: {:?} sel=({a},{b})", host.text(0));
    }
    for k in keys_of(second) {
        host.press(k);
        if std::env::var_os("E2E_DEBUG").is_some() {
            println!("  [{name}] sau {k:?}: {:?}", host.text(0));
        }
    }
    let keys = keys_of(&format!("{first}|{second}"));
    report.check(name, &keys, expected, &host.text(0));
}

/// Nút V/E của Phím Mộc trong khay ngôn ngữ của tiến trình này.
fn indicator(host: &Host) -> Result<ITfLangBarItemButton> {
    let mgr: ITfLangBarItemMgr = host.thread_mgr.cast()?;
    unsafe { mgr.GetItem(&GUID_LBI_INPUTMODE)?.cast() }
}

/// Chữ trên nút V/E: chế độ thật của bộ gõ.
fn label(host: &Host) -> String {
    indicator(host)
        .and_then(|b| unsafe { b.GetText() })
        .map(|t| String::from_utf16_lossy(&t))
        .unwrap_or_else(|_| "(không có nút)".into())
}

/// Nút V/E phải khớp chế độ đang gõ, có icon, và click vào thì đổi chế độ.
fn run_indicator_case(host: &mut Host, report: &mut Report) {
    host.reset();
    let read = |host: &Host| -> String {
        match indicator(host) {
            Ok(button) => unsafe {
                let text = button
                    .GetText()
                    .map(|b| String::from_utf16_lossy(&b))
                    .unwrap_or_default();
                match button.GetIcon() {
                    Ok(icon) if !icon.is_invalid() => {
                        let _ = DestroyIcon(icon);
                        text
                    }
                    _ => format!("{text} (không có icon)"),
                }
            },
            Err(e) => format!("không thấy nút: {e}"),
        }
    };
    report.check("nút V/E lúc đầu", &[], "V", &read(host));
    host.press(Key::Toggle);
    report.check("nút V/E sau Ctrl+Shift", &[Key::Toggle], "E", &read(host));
    host.press(Key::Toggle);
    report.check(
        "nút V/E sau 2 lần Ctrl+Shift",
        &[Key::Toggle, Key::Toggle],
        "V",
        &read(host),
    );

    // Click trái vào nút: sang tiếng Anh, gõ phải ra chữ thô.
    if let Ok(button) = indicator(host) {
        let _ = unsafe { button.OnClick(TF_LBI_CLK_LEFT, POINT::default(), &RECT::default()) };
        pump();
        host.english = !host.english;
    }
    report.check("nút V/E sau khi click", &[], "E", &read(host));
    for k in keys_of("Vieejt") {
        host.press(k);
    }
    report.check(
        "gõ sau khi click nút",
        &keys_of("Vieejt"),
        "Vieejt",
        &host.text(0),
    );
}

impl Host {
    /// Đổi bàn phím của luồng sang Tiếng Việt, như Alt+Shift. `ActivateProfile` một mình chỉ
    /// chọn bộ gõ: ô nhập nhận tiêu điểm là TSF trả lại ngôn ngữ của luồng.
    fn switch_language(&self) -> Result<()> {
        phimmoc_keyboard::switch_thread_to(LANGID_VIETNAMESE)?;
        wait_pumping(200);
        self.switch_to_phimmoc()
    }

    /// Như Alt+Shift: sang bàn phím English (US), Phím Mộc bị tắt.
    fn switch_to_english_language(&self) -> Result<()> {
        unsafe {
            let hkl = phimmoc_keyboard::switch_thread_to(0x0409)?;
            self.profiles.ActivateProfile(
                TF_PROFILETYPE_KEYBOARDLAYOUT,
                0x0409,
                &GUID::zeroed(),
                &GUID::zeroed(),
                hkl,
                TF_IPPMF_DONTCARECURRENTINPUTLANGUAGE,
            )?;
        }
        pump();
        Ok(())
    }

    /// Như Alt+Shift lần nữa: quay lại Tiếng Việt, bộ gõ Phím Mộc.
    fn switch_to_phimmoc(&self) -> Result<()> {
        unsafe {
            self.profiles.ActivateProfile(
                TF_PROFILETYPE_INPUTPROCESSOR,
                LANGID_VIETNAMESE,
                &CLSID_PHIMMOC,
                &PROFILE_PHIMMOC,
                Default::default(),
                TF_IPPMF_DONTCARECURRENTINPUTLANGUAGE,
            )?;
        }
        pump();
        Ok(())
    }
}

/// Số nút V/E (GUID_LBI_INPUTMODE) đang có trong khay ngôn ngữ của luồng này.
fn langbar_items(host: &Host) -> usize {
    let Ok(mgr) = host.thread_mgr.cast::<ITfLangBarItemMgr>() else {
        return 0;
    };
    let Ok(items) = (unsafe { mgr.EnumItems() }) else {
        return 0;
    };
    let mut count = 0;
    loop {
        let mut item = [None];
        let mut fetched = 0u32;
        if unsafe { items.Next(&mut item, &mut fetched) }.is_err() || fetched == 0 {
            break;
        }
        let mut info = TF_LANGBARITEMINFO::default();
        if let Some(item) = &item[0]
            && unsafe { item.GetInfo(&mut info) }.is_ok()
            && info.guidItem == GUID_LBI_INPUTMODE
        {
            count += 1;
        }
    }
    count
}

/// ITfMenu giả: ghi lại các mục mà nút V/E thêm vào menu chuột phải.
#[windows_core::implement(ITfMenu)]
struct MenuRecorder {
    items: std::sync::Arc<std::sync::Mutex<Vec<(u32, u32, String)>>>,
}

impl ITfMenu_Impl for MenuRecorder_Impl {
    fn AddMenuItem(
        &self,
        uid: u32,
        dwflags: u32,
        _hbmp: HBITMAP,
        _hbmpmask: HBITMAP,
        pch: &PCWSTR,
        cch: u32,
        _ppmenu: windows_core::OutRef<ITfMenu>,
    ) -> Result<()> {
        let text = if pch.is_null() {
            String::new()
        } else {
            // SAFETY: TSF/text service truyền chuỗi dài đúng `cch` ký tự UTF-16.
            String::from_utf16_lossy(unsafe { std::slice::from_raw_parts(pch.0, cch as usize) })
        };
        if let Ok(mut items) = self.items.lock() {
            items.push((uid, dwflags, text));
        }
        Ok(())
    }
}

/// Menu chuột phải: (mã mục, cờ, chữ) theo thứ tự.
fn menu_items(host: &Host) -> Vec<(u32, u32, String)> {
    let Ok(button) = indicator(host) else {
        return Vec::new();
    };
    let items = std::sync::Arc::new(std::sync::Mutex::new(Vec::new()));
    let menu: ITfMenu = MenuRecorder {
        items: items.clone(),
    }
    .into();
    if unsafe { button.InitMenu(&menu) }.is_err() {
        return Vec::new();
    }
    items.lock().map(|i| i.clone()).unwrap_or_default()
}

fn checked_method(items: &[(u32, u32, String)]) -> String {
    items
        .iter()
        .filter(|(_, flags, _)| flags & TF_LBMENUF_RADIOCHECKED != 0)
        .map(|(_, _, text)| text.clone())
        .collect::<Vec<_>>()
        .join("+")
}

/// Menu chọn kiểu gõ trên nút V/E: chọn VNI thì gõ VNI, lưu vào registry, chọn lại Telex.
fn run_menu_case(host: &mut Host, report: &mut Report) {
    host.reset();
    let items = menu_items(host);
    report.check(
        "menu: mặc định Telex",
        &[],
        "Telex",
        &checked_method(&items),
    );
    let select = |host: &Host, id: u32| {
        if let Ok(button) = indicator(host) {
            let _ = unsafe { button.OnMenuSelect(id) };
        }
        pump();
    };
    // Gõ dở rồi đổi kiểu gõ: từ đang gõ được chốt nguyên.
    for k in keys_of("Vieej") {
        host.press(k);
    }
    select(host, 3);
    report.check(
        "menu: đổi kiểu gõ chốt từ đang gõ",
        &keys_of("Vieej"),
        "Việ",
        &host.text(0),
    );
    host.reset();
    for k in keys_of("Viet65 nam") {
        host.press(k);
    }
    report.check(
        "menu: gõ VNI",
        &keys_of("Viet65 nam"),
        "Việt nam",
        &host.text(0),
    );
    let items = menu_items(host);
    report.check("menu: dấu chọn ở VNI", &[], "VNI", &checked_method(&items));
    report.check(
        "menu: lưu VNI vào registry",
        &[],
        "2",
        &saved_input_method().map_or("(không có)".into(), |v| v.to_string()),
    );
    select(host, 1);
    host.reset();
    for k in keys_of("Vieejt") {
        host.press(k);
    }
    report.check("menu: về Telex", &keys_of("Vieejt"), "Việt", &host.text(0));
    // Kiểu đặt dấu: bật kiểu cũ rồi tắt lại.
    for (name, expected, saved) in [("cũ", "hòa thúy", 1), ("mới", "hoà thuý", 0)] {
        select(host, 20);
        host.reset();
        for k in keys_of("hoaf thuys") {
            host.press(k);
        }
        report.check(
            &format!("menu: đặt dấu kiểu {name}"),
            &keys_of("hoaf thuys"),
            expected,
            &host.text(0),
        );
        report.check(
            &format!("menu: lưu kiểu dấu {name}"),
            &[],
            &format!("{:?}", Some(saved)),
            &format!("{:?}", saved_dword(r"\Config", "OldToneStyle")),
        );
    }
    // Mục "Tiếng Việt": bỏ chọn là sang E, phím đi thẳng.
    host.reset();
    select(host, 10);
    host.english = !host.english;
    for k in keys_of("Vieejt") {
        host.press(k);
    }
    report.check(
        "menu: tắt tiếng Việt",
        &keys_of("Vieejt"),
        "Vieejt",
        &host.text(0),
    );
    select(host, 10);
    host.english = !host.english;
    host.reset();
}

/// Ứng dụng tin TestKeyDown (như Word): phím di chuyển và Ctrl+A bấm lúc đang gõ dở
/// vẫn phải tới được ứng dụng.
fn run_trust_test_case(host: &mut Host, report: &mut Report) {
    host.trust_test.set(true);
    let tap = |host: &Host, vk: u16, held: &[u16]| {
        let mut down = held.to_vec();
        down.push(vk);
        host.key_event(vk, false, &down);
        host.key_event(vk, true, held);
        set_held(&[]);
    };
    host.reset();
    for k in keys_of("Vieej") {
        host.press(k);
    }
    tap(host, VK_LEFT.0, &[]);
    host.press(Key::Char('s'));
    report.check(
        "tin TestKeyDown: mũi tên trái",
        &keys_of("Vieej←s"),
        "Visệ",
        &host.text(0),
    );
    host.reset();
    for k in keys_of("xin chaof") {
        host.press(k);
    }
    host.key_event(VK_CONTROL.0, false, &[VK_CONTROL.0]);
    tap(host, u16::from(b'A'), &[VK_CONTROL.0]);
    host.key_event(VK_CONTROL.0, true, &[]);
    for k in keys_of("Tooi") {
        host.press(k);
    }
    report.check(
        "tin TestKeyDown: Ctrl+A",
        &keys_of("xin chaofⒶTooi"),
        "Tôi",
        &host.text(0),
    );
    host.reset();
    for k in keys_of("Vieejt Nam") {
        host.press(k);
    }
    report.check(
        "tin TestKeyDown: gõ thường",
        &keys_of("Vieejt Nam"),
        "Việt Nam",
        &host.text(0),
    );
    // Vặn âm lượng, chuyển bài, Num Lock, phím Fn của laptop giữa một từ: gõ tiếp từ đó.
    for trust in [true, false] {
        host.trust_test.set(trust);
        host.reset();
        for (c, vk) in "vieejt".chars().zip([0xAD, 0xAF, 0xB0, 0xB3, 0x90, 0xFF]) {
            host.press(Key::Char(c));
            tap(host, vk, &[]);
        }
        report.check(
            "phím âm lượng giữa từ",
            &keys_of("vieejt"),
            "việt",
            &host.text(0),
        );
    }
    host.trust_test.set(false);
    host.reset();
}

/// Khoá registry riêng của bộ kiểm thử (DLL trong tiến trình này đọc qua biến môi trường).
fn test_settings_key() -> String {
    format!(r"Software\PhimMoc\E2E-{}", std::process::id())
}

/// Tên file chạy của bộ kiểm thử, đúng như bộ gõ ghi lại (chữ thường).
fn own_exe_name() -> String {
    std::env::current_exe()
        .ok()
        .and_then(|p| Some(p.file_name()?.to_string_lossy().to_lowercase()))
        .unwrap_or_default()
}

fn saved_input_method() -> Option<u32> {
    saved_dword(r"\Config", "InputMethod")
}

/// Giá trị DWORD trong khoá cài đặt của bộ kiểm thử (`subkey` rỗng hoặc dạng `\Modes`).
fn saved_dword(subkey: &str, name: &str) -> Option<u32> {
    let key = windows_core::HSTRING::from(format!("{}{subkey}", test_settings_key()));
    let mut value = 0u32;
    let mut size = 4u32;
    let err = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            &key,
            &windows_core::HSTRING::from(name),
            RRF_RT_REG_DWORD,
            None,
            Some((&raw mut value).cast()),
            Some(&mut size),
        )
    };
    err.is_ok().then_some(value)
}

/// Chọn phím tắt đổi V/E: Ctrl+Space đổi được và không để lại dấu cách; phím tắt không chọn
/// thì không đổi, và Ctrl+Space vẫn tới ứng dụng.
fn run_toggle_key_case(host: &mut Host, report: &mut Report) {
    let choose = |host: &mut Host, code: u32| {
        let saved = unsafe {
            RegSetKeyValueW(
                HKEY_CURRENT_USER,
                &HSTRING::from(format!(r"{}\Config", test_settings_key())),
                w!("ToggleKey"),
                REG_DWORD.0,
                Some((&raw const code).cast()),
                4,
            )
        };
        saved.is_ok()
            && host
                .switch_to_english_language()
                .and_then(|()| host.switch_to_phimmoc())
                .is_ok()
    };
    /// Trả về bộ gõ có nhận phím cách hay không. `repeats`: số lần phím tự lặp.
    fn ctrl_space(host: &Host, extra: &[u16], repeats: usize) -> bool {
        let ctrl = VK_CONTROL.0;
        let mut held = vec![ctrl];
        host.key_event(ctrl, false, &held);
        for &vk in extra {
            held.push(vk);
            host.key_event(vk, false, &held);
        }
        let mut down = held.clone();
        down.push(VK_SPACE.0);
        set_held(&down);
        let first = LPARAM(0x0039_0001);
        let again = LPARAM(0x4039_0001);
        let mut eaten = true;
        for i in 0..=repeats {
            let l = if i == 0 { first } else { again };
            let w = WPARAM(usize::from(VK_SPACE.0));
            eaten &= unsafe {
                host.keystroke.TestKeyDown(w, l).is_ok_and(|b| b.as_bool())
                    && host.keystroke.KeyDown(w, l).is_ok_and(|b| b.as_bool())
            };
        }
        host.key_event(VK_SPACE.0, true, &held);
        while let Some(vk) = held.pop() {
            host.key_event(vk, true, &held);
        }
        set_held(&[]);
        eaten
    }
    host.reset();
    // Ctrl+Space, đang gõ dở một từ.
    let ready = choose(host, 1);
    report.check("chọn Ctrl+Space", &[], "true", &ready.to_string());
    for k in keys_of("Vieejt") {
        host.press(k);
    }
    let eaten = ctrl_space(host, &[], 0);
    for k in keys_of("aa") {
        host.press(k);
    }
    let got = format!("{eaten} {} {}", label(host), host.text(host.focus));
    report.check("Ctrl+Space giữa từ", &[], "true E Việtaa", &got);
    ctrl_space(host, &[], 3);
    report.check("giữ Ctrl+Space chỉ đổi một lần", &[], "V", &label(host));
    let eaten = ctrl_space(host, &[VK_SHIFT.0], 0);
    let got = format!("{eaten} {}", label(host));
    report.check("Ctrl+Shift+Space không đổi", &[], "false V", &got);
    host.press(Key::Toggle);
    host.english = false;
    report.check(
        "chọn Ctrl+Space thì Ctrl+Shift không đổi",
        &[],
        "V",
        &label(host),
    );
    // Không dùng phím tắt nào.
    let ready = choose(host, 2);
    let eaten = ctrl_space(host, &[], 0);
    host.press(Key::Toggle);
    host.english = false;
    let got = format!("{ready} {eaten} {}", label(host));
    report.check("tắt phím tắt", &[], "true false V", &got);
    run_custom_toggle_keys(host, report, choose);
    // Về mặc định.
    let ready = choose(host, 0);
    let eaten = ctrl_space(host, &[], 0);
    let space = format!("{ready} {eaten} {}", label(host));
    report.check(
        "mặc định: Ctrl+Space thuộc về ứng dụng",
        &[],
        "true false V",
        &space,
    );
    host.press(Key::Toggle);
    report.check("mặc định: Ctrl+Shift đổi được", &[], "E", &label(host));
    host.press(Key::Toggle);
    host.reset();
}

/// Phím tắt người dùng tự ghép: đổi đúng một lần giữa từ đang gõ, không để lại ký tự nào, và phím gần giống
/// thì không đổi.
fn run_custom_toggle_keys(
    host: &mut Host,
    report: &mut Report,
    choose: impl Fn(&mut Host, u32) -> bool,
) {
    const Z: u16 = 0x5A;
    let (ctrl, alt, shift) = (VK_CONTROL.0, VK_MENU.0, VK_SHIFT.0);
    // Bấm lần lượt rồi thả ngược lại; trả về phím cuối có bị bộ gõ nhận không.
    let press = |host: &Host, keys: &[u16]| {
        let mut eaten = false;
        for n in 1..=keys.len() {
            set_held(&keys[..n]);
            // Như Windows thật: phím kèm Alt chỉ tới bộ gõ nếu đã đăng ký giữ.
            // Có thêm Ctrl thì nó là phím thường, có thể tới qua cả hai đường.
            let with_alt = keys[..n - 1].contains(&alt) && !is_modifier_vk(keys[n - 1]);
            if with_alt {
                eaten = host.preserved_key(keys[n - 1], false, &keys[..n]);
                if !keys[..n - 1].contains(&ctrl) {
                    wait_pumping(40);
                    continue;
                }
            }
            let (w, l) = (
                WPARAM(usize::from(keys[n - 1])),
                lparam_for(keys[n - 1], false),
            );
            eaten |= unsafe {
                host.keystroke.TestKeyDown(w, l).is_ok_and(|b| b.as_bool())
                    && host.keystroke.KeyDown(w, l).is_ok_and(|b| b.as_bool())
            };
            pump();
        }
        wait_pumping(40);
        for n in (0..keys.len()).rev() {
            host.key_event(keys[n], true, &keys[..n]);
        }
        set_held(&[]);
        eaten
    };
    type Case<'a> = (u32, &'a str, &'a [u16], &'a [&'a [u16]]);
    let cases: [Case; 9] = [
        (602, "Alt+Z", &[alt, Z], &[&[ctrl, alt, Z], &[alt, shift]]),
        (0x200 | 0xC0, "Alt+~", &[alt, 0xC0], &[&[ctrl, 0xC0]]),
        (
            0x500 | 0x5A,
            "Ctrl+Shift+Z",
            &[ctrl, shift, Z],
            &[&[ctrl, Z], &[ctrl, shift]],
        ),
        (0x78, "F9", &[0x78], &[&[ctrl, 0x78], &[0x77]]),
        (0x79, "F10", &[0x79], &[&[ctrl, 0x79], &[0x78]]),
        (
            0x300 | 0x5A,
            "Ctrl+Alt+Z",
            &[ctrl, alt, Z],
            &[&[alt, Z], &[ctrl, Z]],
        ),
        (
            0x600,
            "Alt+Shift",
            &[alt, shift],
            &[&[ctrl, shift], &[alt, shift, 0x25]],
        ),
        (
            0x100,
            "Ctrl",
            &[ctrl],
            &[&[ctrl, shift], &[ctrl, 0x25], &[shift]],
        ),
        (0x400, "Shift", &[shift], &[&[ctrl, shift], &[ctrl]]),
    ];
    for (code, name, keys, others) in cases {
        let ready = choose(host, code);
        host.reset();
        for k in keys_of("Vieejt") {
            host.press(k);
        }
        let eaten = press(host, keys);
        let english = label(host);
        for k in keys_of("aa ") {
            host.press(k);
        }
        let got = format!("{ready} {eaten} {english} {}", host.text(host.focus));
        let chord = code & 0xff == 0;
        report.check(
            &format!("{name} giữa từ"),
            &[],
            &format!("true {} E Việtaa ", !chord),
            &got,
        );
        press(host, keys);
        report.check(&format!("{name} lần nữa"), &[], "V", &label(host));
        for other in others {
            press(host, other);
            report.check(
                &format!("{name}: phím {other:x?} không đổi"),
                &[],
                "V",
                &label(host),
            );
        }
        if code & 0x200 != 0 && !chord {
            // Bấm hai lần sát nhau khi ứng dụng đang bận: không kịp có nhịp hẹn giờ nào ở giữa.
            let (&main, mods) = keys.split_last().expect("có phím");
            let mut seen = String::new();
            for _ in 0..2 {
                set_held(keys);
                host.preserved_key(main, false, keys);
                seen += &label(host);
                set_held(mods);
                let (w, l) = (WPARAM(usize::from(main)), lparam_for(main, true));
                unsafe {
                    let _ = host.keystroke.TestKeyUp(w, l);
                    let _ = host.keystroke.KeyUp(w, l);
                }
            }
            set_held(&[]);
            wait_pumping(40);
            report.check(&format!("{name}: bấm hai lần sát nhau"), &[], "EV", &seen);
        }
        // Gõ chữ hoa bằng chính Shift, sát nhau.
        for k in keys_of("Ddaay LAF ") {
            host.press(k);
        }
        report.check(&format!("{name}: gõ chữ hoa"), &[], "V", &label(host));
    }
}

/// Chế độ V/E được nhớ cho ứng dụng: text service mới (như khi mở lại ứng dụng) phải bắt
/// đầu bằng chế độ người dùng chọn lần trước.
fn run_app_memory_case(host: &mut Host, report: &mut Report) {
    host.reset();
    for (mode, saved, typed) in [("E", 1, "Vieejt"), ("V", 0, "Việt")] {
        host.press(Key::Toggle);
        report.check(
            &format!("nhớ {mode}: đã lưu"),
            &[Key::Toggle],
            &format!("{:?}", Some(saved)),
            &format!("{:?}", saved_dword(r"\Modes", &own_exe_name())),
        );
        if host
            .switch_to_english_language()
            .and_then(|()| host.switch_to_phimmoc())
            .is_err()
        {
            report.check("nhớ V/E: bật lại bộ gõ", &[], "ok", "lỗi");
            return;
        }
        report.check(
            &format!("nhớ {mode}: nút sau khi bật lại"),
            &[],
            mode,
            &label(host),
        );
        for &e in &host.edits {
            let _ = unsafe { SetWindowTextW(e, w!("")) };
        }
        for k in keys_of("Vieejt ") {
            host.press(k);
        }
        report.check(
            &format!("nhớ {mode}: gõ sau khi bật lại"),
            &keys_of("Vieejt "),
            &format!("{typed} "),
            &host.text(0),
        );
    }
    // Cửa sổ khác của cùng ứng dụng vừa đổi sang E: text service đọc lại từ registry chứ
    // không chỉ giữ chế độ cũ trong bộ nhớ.
    let key = windows_core::HSTRING::from(format!(r"{}\Modes", test_settings_key()));
    let one = 1u32;
    let _ = unsafe {
        RegSetKeyValueW(
            HKEY_CURRENT_USER,
            &key,
            &windows_core::HSTRING::from(own_exe_name()),
            REG_DWORD.0,
            Some((&raw const one).cast()),
            4,
        )
    };
    let _ = host
        .switch_to_english_language()
        .and_then(|()| host.switch_to_phimmoc());
    report.check("nhớ V/E: đọc từ registry", &[], "E", &label(host));
    host.english = label(host) == "E";
    host.reset();
}

/// Bật lại bộ gõ để nó đọc lại cài đặt (như khi ứng dụng được focus lại).
fn reload_settings(host: &mut Host, report: &mut Report) -> bool {
    let done = host
        .switch_to_english_language()
        .and_then(|()| host.switch_to_phimmoc())
        .is_ok();
    if !done {
        report.check("bật lại bộ gõ", &[], "ok", "lỗi");
    }
    done
}

/// Gõ tắt và tuỳ chọn kiểm tra chính tả, lưu ngoài registry như cửa sổ cài đặt làm.
fn run_macro_case(host: &mut Host, report: &mut Report) {
    let entries = [
        ("vn", "Việt Nam"),
        ("ko", "không"),
        ("đc", "được"),
        ("os", "hệ điều hành"),
        ("nay", "ngày {ngày}"),
        ("mix", "mix"),
        // Có dấu câu hay chữ số: không nằm gọn trong một từ.
        ("g.h", "GitHub"),
        ("l.as", "lát"),
        ("->", "→"),
        ("t7", "thứ Bảy"),
        ("h2o", "nước"),
        ("...", "…"),
        ("1)", "(1)"),
    ];
    for (name, text) in entries {
        let saved = phimmoc_config::save_macro(name, text);
        report.check(
            "gõ tắt: lưu",
            &keys_of(name),
            "Ok(())",
            &format!("{saved:?}"),
        );
    }
    if !reload_settings(host, report) {
        return;
    }
    for trust in [false, true] {
        host.trust_test.set(trust);
        for (typed, expected) in [
            ("vn ", "Việt Nam "),
            ("Ko, KO! ko", "Không, KHÔNG! ko"),
            ("ddc roi.", "được roi."),
            ("os ", "hệ điều hành "),
            ("(vn) \"vn\"", "(Việt Nam) \"Việt Nam\""),
            // Phần đuôi của địa chỉ, đường dẫn, số: không phải gõ tắt.
            ("vnexpress.vn a@vn 2vn ", "vnexpress.vn a@vn 2vn "),
            ("vna Vieejt vn2", "vna Việt vn2"),
            ("mix nayf ", "mix này "),
            ("vn\r", "Việt Nam\r"),
            ("g.h ", "GitHub "),
            ("Laays g.h, G.H.", "Lấy GitHub, GITHUB."),
            ("goij l.as nuwax", "gọi lát nữa"),
            ("a -> b->\r", "a → b→\r"),
            ("T7 naof?", "Thứ Bảy nào?"),
            ("uoongs h2o nhes ", "uống nước nhé "),
            ("H2O. xong", "NƯỚC. xong"),
            ("chowf... ddi", "chờ… đi"),
            ("1) mootj ", "(1) một "),
            // Một phần của chuỗi khác, hay gõ kéo dài.
            ("ag.h ch2o --> ", "ag.h ch2o --> "),
            ("chowf.... ddi", "chờ.... đi"),
        ] {
            host.reset();
            for k in keys_of(typed) {
                host.press(k);
            }
            let got = host.text(0).replace("\r\n", "\r");
            report.check("gõ tắt", &keys_of(typed), expected, &got);
        }
        host.reset();
        for k in keys_of("nay ") {
            host.press(k);
        }
        let t = unsafe { GetLocalTime() };
        let today = format!("ngày {:02}/{:02}/{} ", t.wDay, t.wMonth, t.wYear);
        report.check("gõ tắt: ngày", &keys_of("nay "), &today, &host.text(0));
        // Xoá bớt rồi mới kết thúc từ, và chuyển V/E thì không bung.
        host.reset();
        let mut keys = keys_of("vnn");
        keys.push(Key::Back);
        keys.extend(keys_of(" vn"));
        keys.push(Key::Toggle);
        keys.extend(keys_of(" vn "));
        for &k in &keys {
            host.press(k);
        }
        report.check(
            "gõ tắt: xoá, đổi V/E",
            &keys,
            "Việt Nam vn vn ",
            &host.text(0),
        );
    }
    host.trust_test.set(false);

    // Tắt gõ tắt rồi bật lại: bằng menu của nút V/E, và bằng cài đặt đã lưu.
    let typed = "vn -> t7 ";
    for (by_menu, on, expected) in [
        (true, false, typed),
        (true, true, "Việt Nam → thứ Bảy "),
        (false, false, typed),
        (false, true, "Việt Nam → thứ Bảy "),
    ] {
        if by_menu {
            if let Ok(button) = indicator(host) {
                let _ = unsafe { button.OnMenuSelect(21) };
            }
            pump();
            report.check(
                "gõ tắt: lưu bật/tắt",
                &[],
                &format!("{:?}", Some(u32::from(on))),
                &format!("{:?}", saved_dword(r"\Config", "UseMacros")),
            );
        } else {
            let _ = phimmoc_config::save(phimmoc_config::use_macros_setting(on));
            if !reload_settings(host, report) {
                return;
            }
        }
        let checked = menu_items(host)
            .iter()
            .any(|(id, flags, _)| *id == 21 && flags & TF_LBMENUF_CHECKED != 0);
        report.check(
            "gõ tắt: dấu chọn",
            &[],
            &on.to_string(),
            &checked.to_string(),
        );
        host.reset();
        for k in keys_of(typed) {
            host.press(k);
        }
        report.check("gõ tắt: bật/tắt", &keys_of(typed), expected, &host.text(0));
    }

    let off = phimmoc_config::save(phimmoc_config::spell_setting(false));
    for (name, _) in entries {
        let _ = phimmoc_config::delete_macro(name);
    }
    host.reset();
    if off.is_err() || !reload_settings(host, report) {
        return;
    }
    host.reset();
    for k in keys_of("texts vn ") {
        host.press(k);
    }
    let options = phimmoc_engine::Options {
        spell_check: false,
        ..Default::default()
    };
    report.check(
        "tắt chính tả, xoá gõ tắt",
        &keys_of("texts vn "),
        &phimmoc_engine::convert("texts vn ", &options),
        &host.text(0),
    );
    let _ = phimmoc_config::save(phimmoc_config::spell_setting(true));
    host.reset();
    reload_settings(host, report);
    host.reset();
}

/// Tuỳ chọn phím `[` `]` ra ơ, ư: chữ đang gõ không ghép được với dấu ngoặc thì được chốt nguyên, và
/// gõ đúp ra chính dấu ngoặc.
fn run_bracket_case(host: &mut Host, report: &mut Report) {
    let on = phimmoc_config::save(phimmoc_config::bracket_setting(true));
    host.reset();
    if on.is_ok() && reload_settings(host, report) {
        for (typed, wanted) in [
            ("n][cs dd][ngf ", "nước đường "),
            ("TH{F ", "THỜ "),
            ("vieejt[ [[vieejt] [i ", "việt[ [việt] ơi "),
        ] {
            host.reset();
            for k in keys_of(typed) {
                host.press(k);
            }
            report.check("phím ngoặc", &keys_of(typed), wanted, &host.text(0));
        }
        host.reset();
        for k in keys_of("n][cs").into_iter().chain([Key::Back, Key::Back]) {
            host.press(k);
        }
        report.check(
            "phím ngoặc, xoá lùi",
            &keys_of("n][cs"),
            "nư",
            &host.text(0),
        );
    }
    let _ = phimmoc_config::save(phimmoc_config::bracket_setting(false));
    let on = phimmoc_config::save(phimmoc_config::quick_setting(true));
    host.reset();
    if on.is_ok() && reload_settings(host, report) {
        for (typed, wanted) in [
            ("ccaof nhah ttafh fowr ", "chào nhanh thành phở "),
            ("cc ok ggif, cagf. ", "cc ok gì, càng. "),
        ] {
            host.reset();
            for k in keys_of(typed) {
                host.press(k);
            }
            report.check("gõ nhanh phụ âm", &keys_of(typed), wanted, &host.text(0));
        }
        host.reset();
        for k in keys_of("ttafh").into_iter().chain([Key::Back, Key::Back]) {
            host.press(k);
        }
        let text = host.text(0);
        report.check("gõ nhanh phụ âm, xoá lùi", &keys_of("ttafh"), "thà", &text);
    }
    let _ = phimmoc_config::save(phimmoc_config::quick_setting(false));
    let on = phimmoc_config::save(phimmoc_config::esc_setting(true));
    host.reset();
    if on.is_ok() && reload_settings(host, report) {
        // Esc trả lại phím của từ, gõ tiếp thì nối vào; từ không có dấu thì Esc là của ứng dụng.
        for (typed, wanted) in [
            ("test\u{1b}", "test"),
            ("test\u{1b}s vieetj ", "tests việt "),
            ("vaf test\u{1b} nhes ", "và test nhé "),
            ("vieetj\u{1b}", "vieetj"),
        ] {
            host.reset();
            for k in keys_of(typed) {
                host.press(k);
            }
            report.check("Esc bỏ dấu", &keys_of(typed), wanted, &host.text(0));
        }
    }
    let _ = phimmoc_config::save(phimmoc_config::esc_setting(false));
    host.reset();
    reload_settings(host, report);
    host.reset();
    for k in keys_of("vieetj\u{1b}") {
        host.press(k);
    }
    report.check(
        "Esc như thường",
        &keys_of("vieetj\u{1b}"),
        "việt",
        &host.text(0),
    );
    for (typed, wanted) in [
        ("65w wa 5W ", "65w ưa 5W "),
        ("horror Russia tariff ", "horror Russia tariff "),
        (
            "www.google.com test_a test@b.vn ",
            "www.google.com test_a test@b.vn ",
        ),
    ] {
        host.reset();
        for k in keys_of(typed) {
            host.press(k);
        }
        report.check("tiếng Anh, đơn vị", &keys_of(typed), wanted, &host.text(0));
    }
    host.reset();
    host.reset();
    for k in keys_of("a[0] ") {
        host.press(k);
    }
    report.check("tắt phím ngoặc", &keys_of("a[0] "), "a[0] ", &host.text(0));
    host.reset();
}

/// Ký tự do phần mềm khác bơm vào (VK_PACKET) không phải phím gõ: không được nhận.
fn run_packet_case(host: &mut Host, report: &mut Report) {
    // `U+0161 š` có byte thấp trùng chữ "a": không được cắt thành "a".
    for unit in [u16::from(b's'), 0x0161] {
        host.reset();
        host.press(Key::Char('a'));
        let eaten = unsafe {
            host.keystroke.TestKeyDown(
                WPARAM(usize::from(VK_PACKET.0)),
                LPARAM(1 | (isize::from(unit as i16) << 16)),
            )
        }
        .is_ok_and(|b| b.as_bool());
        report.check(
            &format!("VK_PACKET U+{unit:04X}"),
            &keys_of("a"),
            "không nhận",
            if eaten { "nhận" } else { "không nhận" },
        );
    }
    host.reset();
}

/// Đổi ngôn ngữ qua lại (Alt+Shift) giữa lúc gõ: sang English thì nút V/E biến mất
/// và phím đi thẳng; quay lại thì nút hiện lại, gõ tiếng Việt tiếp được, chế độ giữ nguyên.
fn run_language_switch_case(host: &mut Host, report: &mut Report) {
    for round in 0..3 {
        host.reset();
        for k in keys_of("Vieej") {
            host.press(k);
        }
        if let Err(e) = host.switch_to_english_language() {
            report.check("đổi sang English", &[], "ok", &e.to_string());
            return;
        }
        report.check(
            "English: không còn nút",
            &[],
            "(không có nút)",
            &label(host),
        );
        for k in keys_of(" ddi") {
            host.press(k);
        }
        report.check(
            "English: gõ chữ thô",
            &keys_of("Vieej ddi"),
            "Việ ddi",
            &host.text(0),
        );

        if let Err(e) = host.switch_to_phimmoc() {
            report.check("quay lại Phím Mộc", &[], "ok", &e.to_string());
            return;
        }
        report.check(
            &format!("quay lại lần {round}: nút V"),
            &[],
            "V",
            &label(host),
        );
        // Nút phải là nút sống của text service mới: Ctrl+Shift đổi được nó sang E.
        host.press(Key::Toggle);
        report.check(
            &format!("quay lại lần {round}: Ctrl+Shift → E"),
            &[Key::Toggle],
            "E",
            &label(host),
        );
        let items = langbar_items(host);
        report.check(
            &format!("quay lại lần {round}: đúng một nút"),
            &[],
            "1",
            &items.to_string(),
        );
        host.press(Key::Toggle);
        for k in keys_of(" Vieejt") {
            host.press(k);
        }
        report.check(
            "quay lại: gõ tiếng Việt",
            &keys_of("Vieej ddi Vieejt"),
            "Việ ddi Việt",
            &host.text(0),
        );
    }
}

/// Sinh số giả ngẫu nhiên đơn giản (xorshift), đủ để tái lập ca lỗi bằng hạt giống.
struct Rng(u64);

impl Rng {
    fn next(&mut self) -> u64 {
        let mut x = self.0;
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        self.0 = x;
        x
    }

    fn below(&mut self, n: usize) -> usize {
        (self.next() % n as u64) as usize
    }
}

fn random_keys(rng: &mut Rng, esc: bool) -> Vec<Key> {
    const POOL: &str = "aaeeiioouuyydwwsfrxjzqgnhctmkpblv AEDOUW.,1=(";
    let pool: Vec<char> = POOL.chars().collect();
    let len = 1 + rng.below(24);
    // Từ Anh nguyên vẹn, để có câu Anh thật giữa các phím ngẫu nhiên.
    // Từ Việt viết sai chính tả thì sửa ngay, hoặc đợi gõ xong từ sau mới sửa.
    const WORDS: [&str; 20] = [
        "the ",
        "with ",
        "this ",
        "is ",
        "of ",
        "been ",
        "last ",
        "app ",
        "suy ",
        "nghir ",
        "nghix ",
        "ngowi ",
        "cungr ",
        "coos ",
        "cuxa ",
        "suwr ",
        "lys ",
        "suwax ",
        "chuwax ",
        "Nguyeenr ",
    ];
    let mut keys = Vec::new();
    for _ in 0..len {
        match rng.below(100) {
            0..=9 => keys.push(Key::Back),
            10 => keys.push(Key::Toggle),
            11..=14 => keys.push(Key::Cut),
            15..=18 if esc => keys.push(Key::Esc),
            19..=34 => keys.extend(keys_of(WORDS[rng.below(WORDS.len())])),
            _ => keys.push(Key::Char(pool[rng.below(pool.len())])),
        }
    }
    keys
}

/// Đếm điểm ảnh màu gỗ sáng của nút V ở góc phải taskbar thật.
fn tray_v_pixels() -> usize {
    let (px, ..) = capture_bottom_right(700, 90);
    px.iter().filter(|&&p| is_v_wood(p)).count()
}

/// Màu mặt phím V (RGB 227,176,113, xem `tsf/src/icon.rs`); nút E không có màu này.
fn is_v_wood(p: u32) -> bool {
    is_near(p, [227, 176, 113])
}

fn is_e_wood(p: u32) -> bool {
    is_near(p, [112, 74, 48])
}

fn is_near(pixel: u32, want: [u32; 3]) -> bool {
    let parts = [pixel >> 16 & 0xff, pixel >> 8 & 0xff, pixel & 0xff];
    parts.iter().zip(want).all(|(a, b)| a.abs_diff(b) <= 6)
}

/// Chụp vùng `width` x `height` ở góc dưới phải màn hình: (điểm ảnh 0x00RRGGBB, rộng,
/// cao, x gốc, y gốc).
fn capture_bottom_right(width: i32, height: i32) -> (Vec<u32>, i32, i32, i32, i32) {
    let (w, h) = unsafe { (GetSystemMetrics(SM_CXSCREEN), GetSystemMetrics(SM_CYSCREEN)) };
    let (cw, ch) = (w.min(width), h.min(height));
    let px = capture((w - cw, h - ch), (cw, ch));
    (px, cw, ch, w - cw, h - ch)
}

/// Chụp một vùng màn hình, kể cả cửa sổ trong suốt.
fn capture((x, y): (i32, i32), (cw, ch): (i32, i32)) -> Vec<u32> {
    unsafe {
        let screen = GetDC(None);
        let mem = CreateCompatibleDC(Some(screen));
        let bmp = CreateCompatibleBitmap(screen, cw, ch);
        let old = SelectObject(mem, bmp.into());
        let _ = BitBlt(mem, 0, 0, cw, ch, Some(screen), x, y, SRCCOPY | CAPTUREBLT);
        SelectObject(mem, old);
        let mut info = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: cw,
                biHeight: -ch,
                biPlanes: 1,
                biBitCount: 32,
                biCompression: BI_RGB.0,
                ..Default::default()
            },
            ..Default::default()
        };
        let mut px = vec![0u32; (cw * ch) as usize];
        GetDIBits(
            mem,
            bmp,
            0,
            ch as u32,
            Some(px.as_mut_ptr().cast()),
            &mut info,
            DIB_RGB_COLORS,
        );
        let _ = DeleteObject(bmp.into());
        let _ = DeleteDC(mem);
        ReleaseDC(None, screen);
        px
    }
}

/// Ghi ảnh 32 bit (từ trên xuống) ra tệp BMP.
fn save_bmp(path: &str, px: &[u32], w: i32, h: i32) -> std::io::Result<()> {
    let data = px.len() * 4;
    let mut out = Vec::with_capacity(54 + data);
    out.extend_from_slice(b"BM");
    out.extend_from_slice(&((54 + data) as u32).to_le_bytes());
    out.extend_from_slice(&0u32.to_le_bytes());
    out.extend_from_slice(&54u32.to_le_bytes());
    out.extend_from_slice(&40u32.to_le_bytes());
    out.extend_from_slice(&w.to_le_bytes());
    out.extend_from_slice(&(-h).to_le_bytes());
    out.extend_from_slice(&1u16.to_le_bytes());
    out.extend_from_slice(&32u16.to_le_bytes());
    out.extend_from_slice(&[0u8; 24]);
    for p in px {
        out.extend_from_slice(&p.to_le_bytes());
    }
    std::fs::write(path, out)
}

/// Bấm chuột phải vào nút V trên taskbar thật (cửa sổ thử ở tiền cảnh), chụp menu hiện
/// ra vào `path`, rồi bấm Esc đóng menu.
fn run_tray_menu(path: &str, target: Option<HWND>, keys: &str) -> ExitCode {
    unsafe {
        let _ = SetProcessDPIAware();
    }
    let previous = unsafe { GetForegroundWindow() };
    // Không có cửa sổ đích thì dùng cửa sổ thử của chính mình.
    let mut host = None;
    let front = match target {
        Some(hwnd) => hwnd,
        None => match Host::new() {
            Ok(h) => host.insert(h).main,
            Err(e) => {
                eprintln!("Không dựng được môi trường kiểm thử: {e}");
                return ExitCode::from(2);
            }
        },
    };
    eprintln!("[menu khay] dựng xong cửa sổ");
    // Mỗi `◉` là một lần bấm chuột trái (đổi V/E) thay cho mở menu.
    let clicks = keys.matches('◉').count();
    bring_to_front(front);
    if let Some(h) = host.as_mut() {
        h.switch_to(0);
    }
    wait_pumping(1500);
    let (px, cw, _ch, ox, oy) = capture_bottom_right(700, 90);
    let wood: Vec<(i32, i32)> = px
        .iter()
        .enumerate()
        .filter(|(_, p)| is_v_wood(**p) || clicks > 0 && is_e_wood(**p))
        .map(|(i, _)| (i as i32 % cw, i as i32 / cw))
        .collect();
    if wood.len() < 20 || unsafe { GetForegroundWindow() } != front {
        println!("[menu khay] không thấy nút V hoặc mất tiền cảnh");
        return ExitCode::FAILURE;
    }
    eprintln!("[menu khay] thấy {} điểm màu gỗ", wood.len());
    // Chỉ lấy cụm màu gỗ dày nhất (cửa sổ rộng 40 px): màu tương tự trên màn hình
    // (viền ô nhập của trình duyệt, biểu tượng khác) không kéo lệch điểm bấm.
    let best = (0..cw)
        .max_by_key(|&x0| wood.iter().filter(|p| (x0..x0 + 40).contains(&p.0)).count())
        .unwrap_or(0);
    let wood: Vec<(i32, i32)> = wood
        .into_iter()
        .filter(|p| (best..best + 40).contains(&p.0))
        .collect();
    let n = wood.len().max(1) as i32;
    let x = ox + wood.iter().map(|p| p.0).sum::<i32>() / n;
    let y = oy + wood.iter().map(|p| p.1).sum::<i32>() / n;
    let (sw, sh) = unsafe { (GetSystemMetrics(SM_CXSCREEN), GetSystemMetrics(SM_CYSCREEN)) };
    let abs = |v: i32, size: i32| (v * 65535 + size / 2) / (size - 1).max(1);
    let mouse = |flags: MOUSE_EVENT_FLAGS| INPUT {
        r#type: INPUT_MOUSE,
        Anonymous: INPUT_0 {
            mi: MOUSEINPUT {
                dx: abs(x, sw),
                dy: abs(y, sh),
                dwFlags: flags | MOUSEEVENTF_ABSOLUTE,
                ..Default::default()
            },
        },
    };
    if clicks > 0 {
        let press = |flags| {
            unsafe { SendInput(&[mouse(flags)], std::mem::size_of::<INPUT>() as i32) };
            wait_pumping(40);
        };
        press(MOUSEEVENTF_MOVE);
        for _ in 0..clicks {
            press(MOUSEEVENTF_LEFTDOWN);
            press(MOUSEEVENTF_LEFTUP);
            wait_pumping(60);
        }
        wait_pumping(400);
        println!("[menu khay] đã bấm trái {clicks} lần tại ({x},{y})");
        return ExitCode::SUCCESS;
    }
    // Menu chạy vòng lặp riêng ngay trên luồng này (TrackPopupMenu) cho tới khi đóng:
    // chụp màn hình và bấm Esc phải làm từ luồng khác.
    // Đã chọn một mục thì để nguyên cửa sổ mà mục đó mở ra.
    let esc = keys.contains('⎋');
    let shot_path = path.to_string();
    let keys: Vec<VIRTUAL_KEY> = keys
        .chars()
        .map(|c| match c {
            '↑' => VK_UP,
            '↓' => VK_DOWN,
            '⏎' => VK_RETURN,
            _ => VK_ESCAPE,
        })
        .collect();
    let closer = std::thread::spawn(move || {
        std::thread::sleep(std::time::Duration::from_millis(1500));
        let (shot, w, h, ..) = capture_bottom_right(700, 600);
        let saved = save_bmp(&shot_path, &shot, w, h);
        let key = |vk: VIRTUAL_KEY, flags: KEYBD_EVENT_FLAGS| INPUT {
            r#type: INPUT_KEYBOARD,
            Anonymous: INPUT_0 {
                ki: KEYBDINPUT {
                    wVk: vk,
                    dwFlags: flags,
                    ..Default::default()
                },
            },
        };
        for vk in keys {
            let press = [key(vk, KEYBD_EVENT_FLAGS(0)), key(vk, KEYEVENTF_KEYUP)];
            unsafe { SendInput(&press, std::mem::size_of::<INPUT>() as i32) };
            std::thread::sleep(std::time::Duration::from_millis(80));
        }
        saved
    });
    for flags in [MOUSEEVENTF_MOVE, MOUSEEVENTF_RIGHTDOWN, MOUSEEVENTF_RIGHTUP] {
        unsafe {
            SendInput(&[mouse(flags)], std::mem::size_of::<INPUT>() as i32);
        }
        std::thread::sleep(std::time::Duration::from_millis(60));
    }
    eprintln!("[menu khay] đã bấm chuột phải");
    wait_pumping(2500);
    eprintln!("[menu khay] chờ xong");
    let saved = closer.join().ok();
    wait_pumping(500);
    drop(host);
    if esc && !previous.is_invalid() {
        bring_to_front(previous);
    }
    println!("[menu khay] đã chuột phải tại ({x},{y}), ảnh: {path} ({saved:?})");
    ExitCode::SUCCESS
}

fn wait_pumping(ms: u64) {
    let until = std::time::Instant::now() + std::time::Duration::from_millis(ms);
    while std::time::Instant::now() < until {
        pump();
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
}

/// Đưa cửa sổ kiểm thử lên trước (hoặc trả lại cửa sổ cũ) để taskbar hiện bộ gõ của nó.
fn bring_to_front(hwnd: HWND) {
    unsafe {
        let fg = GetForegroundWindow();
        if fg == hwnd {
            // Kích hoạt lại cửa sổ đang ở trước làm File Explorer mất con trỏ của ô bên trong.
            return;
        }
        let fg_thread = GetWindowThreadProcessId(fg, None);
        let me = GetCurrentThreadId();
        let attached = fg_thread != me && AttachThreadInput(me, fg_thread, true).as_bool();
        let _ = ShowWindow(hwnd, SW_SHOW);
        let _ = SetForegroundWindow(hwnd);
        if GetForegroundWindow() != hwnd {
            // Windows chỉ cho tiến trình vừa có thao tác phím đổi tiền cảnh: bấm một mã phím
            // không gán cho phím nào (0xE8) rồi xin lại.
            let tap = |flags| INPUT {
                r#type: INPUT_KEYBOARD,
                Anonymous: INPUT_0 {
                    ki: KEYBDINPUT {
                        wVk: VIRTUAL_KEY(0xE8),
                        dwFlags: flags,
                        ..Default::default()
                    },
                },
            };
            let keys = [tap(KEYBD_EVENT_FLAGS(0)), tap(KEYEVENTF_KEYUP)];
            SendInput(&keys, size_of::<INPUT>() as i32);
            let _ = SetForegroundWindow(hwnd);
        }
        if attached {
            let _ = AttachThreadInput(me, fg_thread, false);
        }
    }
}

/// Bấm Alt+Shift thật (SendInput), chỉ khi cửa sổ kiểm thử đang ở tiền cảnh: không
/// bao giờ gửi phím vào cửa sổ của người dùng.
fn press_alt_shift(host: &Host) -> bool {
    press_alt_shift_in(host.main)
}

fn press_alt_shift_in(window: HWND) -> bool {
    press_chord_in(window, VK_LMENU.0, VK_LSHIFT.0)
}

/// Bấm thật `first` rồi `second`, thả `second` rồi `first`; chỉ khi `window` ở tiền cảnh.
fn press_chord_in(window: HWND, first: u16, second: u16) -> bool {
    press_sequence_in(
        window,
        &[
            (first, false),
            (second, false),
            (second, true),
            (first, true),
        ],
    )
}

/// Bấm/nhả thật một dãy phím `(vk, nhả?)`; chỉ khi `window` ở tiền cảnh.
fn press_sequence_in(window: HWND, keys: &[(u16, bool)]) -> bool {
    press_sequence_timed(window, keys, 80)
}

fn press_sequence_timed(window: HWND, keys: &[(u16, bool)], gap_ms: u64) -> bool {
    if unsafe { GetForegroundWindow() } != window {
        return false;
    }
    let key = |vk: u16, up: bool| INPUT {
        r#type: INPUT_KEYBOARD,
        Anonymous: INPUT_0 {
            ki: KEYBDINPUT {
                wVk: VIRTUAL_KEY(vk),
                // Thiếu cờ "extended" thì Windows coi mũi tên là phím NumPad và tự nhả
                // Shift: Shift+← thành ← thường.
                dwFlags: if up {
                    KEYEVENTF_KEYUP
                } else {
                    KEYBD_EVENT_FLAGS(0)
                } | if [VK_LEFT.0, VK_RIGHT.0, VK_DELETE.0, VK_RCONTROL.0].contains(&vk) {
                    KEYEVENTF_EXTENDEDKEY
                } else {
                    KEYBD_EVENT_FLAGS(0)
                },
                ..Default::default()
            },
        },
    };
    let inputs: Vec<INPUT> = keys.iter().map(|&(vk, up)| key(vk, up)).collect();
    // Từng phím một, cách nhau như tay người bấm (gửi dồn cả 4 phím cùng lúc thì vài
    // ứng dụng như Windows Terminal nhận lẫn thứ tự, không giống bàn phím thật).
    inputs.iter().all(|input| {
        let sent = unsafe { SendInput(&[*input], std::mem::size_of::<INPUT>() as i32) };
        // Cửa sổ của chính bộ kiểm thử cũng phải xử lý thông điệp (bộ đếm giờ của bộ gõ).
        pump();
        std::thread::sleep(std::time::Duration::from_millis(gap_ms));
        pump();
        sent == 1
    })
}

/// Giữ Ctrl (và Shift), lăn chuột một nấc rồi thả ngay. `beside`: con trỏ chuột nằm trên một cửa sổ nhỏ của
/// chính tiến trình này, không phải của ứng dụng đang nhận phím.
fn wheel_with_ctrl(window: HWND, beside: bool, shift: bool) -> bool {
    let mut old = POINT::default();
    let mut area = RECT::default();
    let small = unsafe {
        let _ = GetCursorPos(&mut old);
        let _ = GetWindowRect(window, &mut area);
        if beside {
            CreateWindowExW(
                WS_EX_NOACTIVATE | WS_EX_TOPMOST | WS_EX_TOOLWINDOW,
                w!("STATIC"),
                w!(""),
                WS_POPUP | WS_VISIBLE,
                area.left + 20,
                area.top + 60,
                60,
                60,
                None,
                None,
                None,
                None,
            )
            .ok()
        } else {
            None
        }
    };
    let (x, y) = if beside {
        (area.left + 50, area.top + 90)
    } else {
        ((area.left + area.right) / 2, (area.top + area.bottom) / 2)
    };
    unsafe {
        let _ = SetCursorPos(x, y);
    }
    wait_pumping(60);
    let mut keys = vec![VK_LCONTROL.0];
    if shift {
        keys.push(VK_LSHIFT.0);
    }
    let down: Vec<_> = keys.iter().map(|&vk| (vk, false)).collect();
    let up: Vec<_> = keys.iter().rev().map(|&vk| (vk, true)).collect();
    let mut ok = press_sequence_timed(window, &down, 50);
    if ok {
        // Người ta không lăn được ngay lúc vừa chạm phím.
        wait_pumping(if shift { 200 } else { 0 });
        let wheel = INPUT {
            r#type: INPUT_MOUSE,
            Anonymous: INPUT_0 {
                mi: MOUSEINPUT {
                    mouseData: 120,
                    dwFlags: MOUSEEVENTF_WHEEL,
                    ..Default::default()
                },
            },
        };
        // Lăn trên cửa sổ khác thì bộ gõ chỉ biết nhờ nhìn bàn phím mỗi 10 ms. Lăn một nấc rồi nhả ngay thì máy khựng
        // một chút là không ai thấy; tay người lăn nhiều nấc.
        for _ in 0..if beside { 3 } else { 1 } {
            ok &= unsafe { SendInput(&[wheel], size_of::<INPUT>() as i32) } == 1;
            wait_pumping(60);
        }
    }
    // Đã bấm xuống thì phải nhả ra, dù cửa sổ vừa mất tiền cảnh.
    ok &= press_sequence_timed(unsafe { GetForegroundWindow() }, &up, 30);
    unsafe {
        let _ = SetCursorPos(old.x, old.y);
        if let Some(small) = small {
            let _ = DestroyWindow(small);
        }
    }
    std::thread::sleep(std::time::Duration::from_millis(150));
    ok
}

/// Bơm một ký tự như phần mềm khác làm (SendInput Unicode, thành phím VK_PACKET).
fn send_unicode_in(window: HWND, c: char, gap_ms: u64) -> bool {
    if unsafe { GetForegroundWindow() } != window {
        return false;
    }
    let mut buf = [0u16; 2];
    let mut inputs = Vec::new();
    for &unit in c.encode_utf16(&mut buf).iter() {
        for up in [KEYBD_EVENT_FLAGS(0), KEYEVENTF_KEYUP] {
            inputs.push(INPUT {
                r#type: INPUT_KEYBOARD,
                Anonymous: INPUT_0 {
                    ki: KEYBDINPUT {
                        wScan: unit,
                        dwFlags: KEYEVENTF_UNICODE | up,
                        ..Default::default()
                    },
                },
            });
        }
    }
    let sent = unsafe { SendInput(&inputs, std::mem::size_of::<INPUT>() as i32) };
    std::thread::sleep(std::time::Duration::from_millis(gap_ms.max(30)));
    sent as usize == inputs.len()
}

/// Tên bộ gõ đang bật của luồng kiểm thử.
fn active_profile(host: &Host) -> String {
    let mut p = TF_INPUTPROCESSORPROFILE::default();
    if unsafe {
        host.profiles
            .GetActiveProfile(&GUID_TFCAT_TIP_KEYBOARD, &mut p)
    }
    .is_err()
    {
        return "?".into();
    }
    if p.clsid == CLSID_PHIMMOC {
        "PhimMoc".into()
    } else {
        format!("{:04x}", p.langid)
    }
}

/// Kiểm tra nút V/E trên taskbar thật khi đổi ngôn ngữ qua lại (như Alt+Shift).
fn run_tray_check() -> ExitCode {
    unsafe {
        let _ = SetProcessDPIAware();
    }
    let previous = unsafe { GetForegroundWindow() };
    let mut host = match Host::new() {
        Ok(h) => h,
        Err(e) => {
            eprintln!("Không dựng được môi trường kiểm thử: {e}");
            return ExitCode::from(2);
        }
    };
    bring_to_front(host.main);
    host.switch_to(0);
    wait_pumping(1500);
    let in_front = unsafe { GetForegroundWindow() } == host.main;
    let mut ok = in_front;
    let mut line = vec![
        format!("tiền cảnh={in_front}"),
        format!("Việt={}", tray_v_pixels()),
    ];
    let real_keys = std::env::args().nth(2).as_deref() == Some("altshift");
    for round in 0..3 {
        let (en, en_name, vi, vi_name);
        if real_keys {
            if !press_alt_shift(&host) {
                line.push("mất tiền cảnh, dừng".into());
                ok = false;
                break;
            }
            wait_pumping(1500);
            (en, en_name) = (tray_v_pixels(), active_profile(&host));
            if !press_alt_shift(&host) {
                line.push("mất tiền cảnh, dừng".into());
                ok = false;
                break;
            }
            wait_pumping(1500);
            (vi, vi_name) = (tray_v_pixels(), active_profile(&host));
        } else {
            let _ = host.switch_to_english_language();
            wait_pumping(1200);
            (en, en_name) = (tray_v_pixels(), active_profile(&host));
            let _ = host.switch_to_phimmoc();
            wait_pumping(1200);
            (vi, vi_name) = (tray_v_pixels(), active_profile(&host));
        }
        line.push(format!("vòng {round}: {en_name}={en} {vi_name}={vi}"));
        if vi < 20 || en >= vi {
            ok = false;
        }
    }
    if !previous.is_invalid() {
        bring_to_front(previous);
    }
    println!("[khay ngôn ngữ] {}", line.join(", "));
    if ok {
        println!("[khay ngôn ngữ] nút V hiện lại sau mỗi lần đổi ngôn ngữ ✔");
        ExitCode::SUCCESS
    } else {
        println!("[khay ngôn ngữ] SAI: nút V không hiện lại trên taskbar");
        ExitCode::FAILURE
    }
}

/// Bấm Alt+Shift thật trong cửa sổ `title` tới khi bàn phím là ngôn ngữ `wanted` (mã hex).
/// In ra ngôn ngữ lúc đầu để script trả lại khi xong.
fn run_language(title: &str, wanted: &str) -> ExitCode {
    let Ok(wanted) = u16::from_str_radix(wanted, 16) else {
        return ExitCode::from(2);
    };
    let Some(window) = wait_for_window(title) else {
        return ExitCode::from(2);
    };
    let language =
        || unsafe { GetKeyboardLayout(GetWindowThreadProcessId(window, None)).0 as usize as u16 };
    bring_to_front(window);
    wait_pumping(500);
    println!("{:04x}", language());
    for _ in 0..10 {
        if language() == wanted {
            return ExitCode::SUCCESS;
        }
        if !press_alt_shift_in(window) {
            bring_to_front(window);
        }
        wait_pumping(400);
    }
    ExitCode::FAILURE
}

/// In ra bàn phím đang bật của phiên. `off`: trước đó tắt Phím Mộc cho cả phiên, như Windows vẫn làm lúc mở
/// khoá; máy chỉ có Phím Mộc thì còn lại "VIE" mà không có bộ gõ.
fn run_keyboard(off: bool) -> ExitCode {
    if off {
        let done = unsafe {
            CoInitializeEx(None, COINIT_APARTMENTTHREADED)
                .ok()
                .and_then(|()| {
                    CoCreateInstance::<_, ITfInputProcessorProfileMgr>(
                        &CLSID_TF_InputProcessorProfiles,
                        None,
                        CLSCTX_INPROC_SERVER,
                    )
                })
                .and_then(|profiles| {
                    profiles.DeactivateProfile(
                        TF_PROFILETYPE_INPUTPROCESSOR,
                        LANGID_VIETNAMESE,
                        &CLSID_PHIMMOC,
                        &PROFILE_PHIMMOC,
                        Default::default(),
                        windows::Win32::UI::TextServices::TF_IPPMF_FORSESSION,
                    )
                })
        };
        if let Err(e) = done {
            eprintln!("Không tắt được Phím Mộc: {e}");
            return ExitCode::from(2);
        }
        wait_pumping(500);
    }
    println!("{}", phimmoc_keyboard::describe());
    ExitCode::SUCCESS
}

/// Như `tray altshift` nhưng trên cửa sổ của ứng dụng khác (tìm theo tiêu đề), ví dụ
/// Edge mở bằng hồ sơ tạm: chỉ bấm phím khi đúng cửa sổ đó ở tiền cảnh.
fn run_tray_window_check(title: &str) -> ExitCode {
    unsafe {
        let _ = SetProcessDPIAware();
    }
    let previous = unsafe { GetForegroundWindow() };
    let wide: Vec<u16> = title.encode_utf16().chain(std::iter::once(0)).collect();
    let Ok(window) = (unsafe { FindWindowW(PCWSTR::null(), PCWSTR(wide.as_ptr())) }) else {
        println!("[khay ngôn ngữ] không thấy cửa sổ {title:?}");
        return ExitCode::from(2);
    };
    bring_to_front(window);
    wait_pumping(1500);
    let mut counts = vec![tray_v_pixels()];
    for _ in 0..6 {
        if !press_alt_shift_in(window) {
            println!("[khay ngôn ngữ] cửa sổ kiểm thử mất tiền cảnh, dừng để không gõ nhầm");
            break;
        }
        wait_pumping(1500);
        counts.push(tray_v_pixels());
    }
    if !previous.is_invalid() {
        bring_to_front(previous);
    }
    println!("[khay ngôn ngữ] điểm màu gỗ sau mỗi lần Alt+Shift: {counts:?}");
    let shown = counts.iter().filter(|&&c| c >= 20).count();
    // Đổi qua lại 6 lần: đúng thì nút V hiện ở một nửa số lần đo.
    if counts.len() == 7 && shown >= 3 {
        println!("[khay ngôn ngữ] nút V hiện lại đều ✔");
        ExitCode::SUCCESS
    } else {
        println!(
            "[khay ngôn ngữ] SAI: nút V hiện {shown}/{} lần",
            counts.len()
        );
        ExitCode::FAILURE
    }
}

/// Bấm Ctrl+Shift thật (cả hai thứ tự) và xem nút trên taskbar có đổi V <-> E không.
/// `title` rỗng: dùng cửa sổ RichEdit của bộ kiểm thử; có: cửa sổ ứng dụng khác.
fn run_ctrl_shift_tray_check(title: &str) -> ExitCode {
    unsafe {
        let _ = SetProcessDPIAware();
    }
    let previous = unsafe { GetForegroundWindow() };
    let mut host_keep = None;
    let window = if title.is_empty() {
        let mut host = match Host::new() {
            Ok(h) => h,
            Err(e) => {
                eprintln!("Không dựng được môi trường kiểm thử: {e}");
                return ExitCode::from(2);
            }
        };
        let w = host.main;
        bring_to_front(w);
        host.switch_to(0);
        host_keep = Some(host);
        w
    } else {
        let wide: Vec<u16> = title.encode_utf16().chain(std::iter::once(0)).collect();
        match unsafe { FindWindowW(PCWSTR::null(), PCWSTR(wide.as_ptr())) } {
            Ok(w) => w,
            Err(_) => {
                println!("[Ctrl+Shift] không thấy cửa sổ {title:?}");
                return ExitCode::from(2);
            }
        }
    };
    bring_to_front(window);
    wait_pumping(1500);
    let mut counts = vec![tray_v_pixels()];
    let orders = [
        (VK_LCONTROL.0, VK_LSHIFT.0),
        (VK_LSHIFT.0, VK_LCONTROL.0),
        (VK_RCONTROL.0, VK_RSHIFT.0),
        (VK_LCONTROL.0, VK_LSHIFT.0),
    ];
    for (a, b) in orders {
        if !press_chord_in(window, a, b) {
            println!("[Ctrl+Shift] cửa sổ kiểm thử mất tiền cảnh, dừng để không gõ nhầm");
            break;
        }
        wait_pumping(1000);
        counts.push(tray_v_pixels());
        if let Some(host) = &host_keep {
            let label = indicator(host)
                .and_then(|b| unsafe { b.GetText() })
                .map(|t| String::from_utf16_lossy(&t))
                .unwrap_or_else(|_| "(không có nút)".into());
            println!("[Ctrl+Shift] sau {a:#x}+{b:#x}: nút {label}");
        }
    }
    // Ctrl+Shift+T (phím tắt của ứng dụng) không được đổi chế độ: chỉ thử trong cửa sổ
    // của bộ kiểm thử, nơi Ctrl+Shift+T không làm gì.
    let mut chord_with_key_ok = true;
    if host_keep.is_some() {
        let (c, sh, t) = (VK_LCONTROL.0, VK_LSHIFT.0, 0x54);
        let seq = [
            (c, false),
            (sh, false),
            (t, false),
            (t, true),
            (sh, true),
            (c, true),
        ];
        if press_sequence_in(window, &seq) {
            wait_pumping(1000);
            let after = tray_v_pixels();
            chord_with_key_ok = after * 2 >= counts[0];
            println!("[Ctrl+Shift] sau Ctrl+Shift+T: điểm màu gỗ {after} (phải vẫn là V)");
        }
    }
    drop(host_keep);
    if !previous.is_invalid() {
        bring_to_front(previous);
    }
    println!("[Ctrl+Shift] điểm màu gỗ (V) sau mỗi lần bấm: {counts:?}");
    let alternates = counts.len() == 5
        && counts
            .iter()
            .enumerate()
            // Màn hình có thể còn vài điểm màu gỗ khác: so với lúc đầu (đang V).
            .all(|(i, &c)| {
                if i % 2 == 0 {
                    c * 2 >= counts[0] && c >= 20
                } else {
                    c * 2 < counts[0]
                }
            });
    if alternates && chord_with_key_ok {
        println!("[Ctrl+Shift] nút đổi V <-> E đúng mỗi lần bấm ✔");
        ExitCode::SUCCESS
    } else {
        println!("[Ctrl+Shift] SAI: nút không đổi theo Ctrl+Shift");
        ExitCode::FAILURE
    }
}

/// Chuỗi phím kiểu bộ kiểm thử: chữ thường, `⌫` là Backspace, `⇄` là Ctrl+Shift.
fn parse_keys(text: &str) -> Vec<Key> {
    text.chars()
        .map(|c| match c {
            '⌫' => Key::Back,
            '⇄' => Key::Toggle,
            c => Key::Char(c),
        })
        .collect()
}

/// Cửa sổ có tiêu đề này, đợi một lúc nếu ứng dụng còn đang mở.
fn wait_for_window(title: &str) -> Option<HWND> {
    let wide: Vec<u16> = title.encode_utf16().chain([0]).collect();
    (0..25).find_map(|_| {
        let found = unsafe { FindWindowW(PCWSTR::null(), PCWSTR(wide.as_ptr())) };
        if found.is_err() {
            wait_pumping(200);
        }
        found.ok()
    })
}

/// Gõ thật (SendInput, từng phím như tay người) vào cửa sổ có tiêu đề `title`. Dừng ngay
/// nếu cửa sổ đó không còn ở tiền cảnh, để không bao giờ gõ vào cửa sổ khác.
/// `keep`: để cửa sổ đó ở tiền cảnh khi xong (đang gõ nhiều ca liên tiếp, khỏi chuyển qua lại).
fn run_type_window(title: &str, text: &str, gap_ms: u64, keep: bool) -> ExitCode {
    let previous = unsafe { GetForegroundWindow() };
    let started = std::time::Instant::now();
    // `hwnd:<số>`: chỉ đích danh cửa sổ (tiêu đề Notepad đổi khi có chữ).
    let window = match title.strip_prefix("hwnd:").map(str::parse::<isize>) {
        Some(Ok(h)) => HWND(h as *mut _),
        Some(Err(_)) => return ExitCode::from(2),
        None => {
            let Some(window) = wait_for_window(title) else {
                println!("[gõ thật] không thấy cửa sổ {title:?}");
                return ExitCode::from(2);
            };
            window
        }
    };
    if previous == window {
        wait_pumping(60);
    } else {
        // Máy bận thì cửa sổ vừa mở có khi chưa giành được tiền cảnh ngay.
        for _ in 0..5 {
            bring_to_front(window);
            wait_pumping(800);
            if unsafe { GetForegroundWindow() } == window {
                break;
            }
        }
        // Phải đợi nó mở thì nó còn đang nạp: gõ ngay là phím rơi mất, Alt+Shift lọt ra cho Windows đổi bàn phím.
        if started.elapsed() > std::time::Duration::from_millis(1200) {
            wait_pumping(2500);
        }
    }
    let mut ok = true;
    // `⌦` ở đầu: xoá sạch ô trước khi gõ (Ctrl+A rồi Delete).
    let text = match text.strip_prefix('⌦') {
        Some(rest) => {
            let clear = [
                (VK_LCONTROL.0, false),
                (0x41, false),
                (0x41, true),
                (VK_LCONTROL.0, true),
                (VK_DELETE.0, false),
                (VK_DELETE.0, true),
            ];
            if !press_sequence_in(window, &clear) {
                return ExitCode::FAILURE;
            }
            rest
        }
        None => text,
    };
    let mut chars = text.chars();
    while let Some(ch) = chars.next() {
        // Ⓤ: ký tự ngay sau được bơm bằng SendInput Unicode.
        if ch == 'Ⓤ' {
            let Some(c) = chars.next() else { break };
            if !send_unicode_in(window, c, gap_ms) {
                println!("[gõ thật] cửa sổ mất tiền cảnh, dừng để không gõ nhầm");
                ok = false;
                break;
            }
            continue;
        }
        // Giữ Shift, thả nó đúng lúc bộ gõ đang phát lại một phím.
        if ch == 'Ⓢ' {
            if let Err(why) = slip::release_shift_in_the_middle(window) {
                println!("[gõ thật] {why}");
                ok = false;
                break;
            }
            continue;
        }
        // Ctrl hay Ctrl+Shift kèm lăn chuột (phóng to): con trỏ chuột trên chính cửa sổ này, trên cửa sổ khác.
        if matches!(ch, '◎' | '◉' | '◍') {
            if !wheel_with_ctrl(window, ch == '◉', ch == '◍') {
                println!("[gõ thật] cửa sổ mất tiền cảnh, dừng để không gõ nhầm");
                ok = false;
                break;
            }
            continue;
        }
        // Ngừng tay một lúc.
        if ch == '…' {
            wait_pumping(450);
            continue;
        }
        // Phím đặc biệt: Ⓐ = Ctrl+A, ← → = mũi tên, ⏎ = Enter, ⇦ = Ctrl+Shift+← (thả
        // mũi tên trước, như người bôi đen một từ).
        let tap = |vk: u16| vec![(vk, false), (vk, true)];
        let special = match ch {
            // Ctrl+A; File Explorer: Ctrl+E tới ô tìm kiếm, Ctrl+L tới thanh địa chỉ.
            'Ⓐ' | 'Ⓔ' | 'Ⓛ' => {
                let vk = match ch {
                    'Ⓐ' => 0x41,
                    'Ⓔ' => 0x45,
                    _ => 0x4C,
                };
                Some(vec![
                    (VK_LCONTROL.0, false),
                    (vk, false),
                    (vk, true),
                    (VK_LCONTROL.0, true),
                ])
            }
            '⎋' => Some(tap(0x1B)),
            '⇥' => Some(tap(0x09)),
            // F12: bắt đầu ca mới trong cửa sổ của `run_host_keys`.
            '⌂' => Some(tap(0x7B)),
            // Giữ lì phím W (chạy trong game): 20 lần bấm liền rồi mới nhả.
            '⇓' => Some((0..=20).map(|i| (0x57, i == 20)).collect()),
            // Ctrl+Backspace: xoá cả từ.
            '⊠' => Some(vec![
                (VK_LCONTROL.0, false),
                (VK_BACK.0, false),
                (VK_BACK.0, true),
                (VK_LCONTROL.0, true),
            ]),
            // F2: đổi tên file trong File Explorer.
            '✎' => Some(tap(0x71)),
            // Ctrl+F7: trang thử của `o-nhap.ps1` đứng khựng một lúc.
            'Ⓚ' => Some(vec![
                (VK_LCONTROL.0, false),
                (0x76, false),
                (0x76, true),
                (VK_LCONTROL.0, true),
            ]),
            // Ctrl+Space, phím tắt đổi V/E tự chọn.
            '␣' => Some(vec![
                (VK_LCONTROL.0, false),
                (VK_SPACE.0, false),
                (VK_SPACE.0, true),
                (VK_LCONTROL.0, true),
            ]),
            // Các phím tắt đổi V/E tự ghép khác: Alt+X, Alt+Shift, F9, một mình Ctrl, một mình Shift.
            '⎇' | '⇅' => {
                let vk = if ch == '⎇' { 0x58 } else { VK_LSHIFT.0 };
                Some(vec![
                    (VK_LMENU.0, false),
                    (vk, false),
                    (vk, true),
                    (VK_LMENU.0, true),
                ])
            }
            '⑨' => Some(tap(0x78)),
            '⑩' => Some(tap(0x79)),
            // Ctrl+Alt+Z.
            '⌘' => Some(vec![
                (VK_LCONTROL.0, false),
                (VK_LMENU.0, false),
                (0x5A, false),
                (0x5A, true),
                (VK_LMENU.0, true),
                (VK_LCONTROL.0, true),
            ]),
            '⎈' => Some(tap(VK_LCONTROL.0)),
            '⇧' => Some(tap(VK_LSHIFT.0)),
            // Ctrl+Shift hai lần liền: chữa câu vừa gõ.
            '⇆' => {
                let once = [
                    (VK_LCONTROL.0, false),
                    (VK_LSHIFT.0, false),
                    (VK_LSHIFT.0, true),
                    (VK_LCONTROL.0, true),
                ];
                Some(once.repeat(2))
            }
            '←' => Some(tap(VK_LEFT.0)),
            '→' => Some(tap(VK_RIGHT.0)),
            '⏎' => Some(tap(VK_RETURN.0)),
            '⇦' => Some(vec![
                (VK_LCONTROL.0, false),
                (VK_LSHIFT.0, false),
                (VK_LEFT.0, false),
                (VK_LEFT.0, true),
                (VK_LSHIFT.0, true),
                (VK_LCONTROL.0, true),
            ]),
            _ => None,
        };
        if let Some(seq) = special {
            if !press_sequence_timed(window, &seq, if ch == '⇆' { 45 } else { gap_ms.max(30) }) {
                println!("[gõ thật] cửa sổ mất tiền cảnh, dừng để không gõ nhầm");
                ok = false;
                break;
            }
            // Để bộ dò Ctrl+Shift (nếu nhầm) kịp đổi chế độ trước phím sau.
            if matches!(ch, '⇦' | '⇆' | '⎇' | '⇅' | '⑨' | '⑩' | '⌘' | '⎈' | '⇧') {
                std::thread::sleep(std::time::Duration::from_millis(150));
            }
            continue;
        }
        let Some(&key) = parse_keys(&ch.to_string()).first() else {
            continue;
        };
        let seq: Vec<(u16, bool)> = match key {
            Key::Back => vec![(VK_BACK.0, false), (VK_BACK.0, true)],
            Key::Esc => vec![(VK_ESCAPE.0, false), (VK_ESCAPE.0, true)],
            Key::Cut => continue,
            Key::Toggle => vec![
                (VK_LCONTROL.0, false),
                (VK_LSHIFT.0, false),
                (VK_LSHIFT.0, true),
                (VK_LCONTROL.0, true),
            ],
            Key::Char(c) => {
                let mut buf = [0u16; 2];
                let Some(&unit) = c.encode_utf16(&mut buf).first() else {
                    continue;
                };
                let scan = unsafe { VkKeyScanW(unit) };
                if scan == -1 {
                    continue;
                }
                let vk = (scan & 0xff) as u16;
                if scan & 0x100 != 0 {
                    vec![
                        (VK_LSHIFT.0, false),
                        (vk, false),
                        (vk, true),
                        (VK_LSHIFT.0, true),
                    ]
                } else {
                    vec![(vk, false), (vk, true)]
                }
            }
        };
        // Ctrl+Shift luôn bấm như người (bộ dò đọc bàn phím thật mỗi 10 ms).
        let gap = if matches!(key, Key::Toggle) {
            80
        } else {
            gap_ms
        };
        if !press_sequence_timed(window, &seq, gap) {
            println!("[gõ thật] cửa sổ mất tiền cảnh, dừng để không gõ nhầm");
            ok = false;
            break;
        }
        // Chờ thêm sau Ctrl+Shift: bộ dò đọc bàn phím thật cần vài nhịp 10 ms.
        if matches!(key, Key::Toggle) {
            std::thread::sleep(std::time::Duration::from_millis(150));
        }
    }
    if !keep {
        wait_pumping(500);
        if !previous.is_invalid() {
            bring_to_front(previous);
        }
    }
    if ok {
        ExitCode::SUCCESS
    } else {
        ExitCode::FAILURE
    }
}

/// Click chuột trái thật vào toạ độ màn hình `(x, y)`, chỉ khi cửa sổ thử đang ở tiền cảnh và điểm đó
/// nằm trong chính nó. Chỉ cửa sổ bằng tiêu đề thì toạ độ tính từ góc ô nhập bên trong.
fn run_click_window(target: &str, x: i32, y: i32) -> ExitCode {
    // Toạ độ từ UI Automation là điểm ảnh thật: phải tắt co giãn DPI cho tiến trình này.
    unsafe {
        let _ = SetProcessDPIAware();
    }
    let (window, x, y) = match target.strip_prefix("hwnd:").map(str::parse::<isize>) {
        Some(Ok(h)) => (HWND(h as *mut _), x, y),
        Some(Err(_)) => return ExitCode::from(2),
        None => {
            let title: Vec<u16> = target.encode_utf16().chain(std::iter::once(0)).collect();
            let mut corner = RECT::default();
            let found = unsafe {
                FindWindowW(PCWSTR::null(), PCWSTR(title.as_ptr())).and_then(|window| {
                    GetWindowRect(GetWindow(window, GW_CHILD)?, &mut corner)?;
                    Ok(window)
                })
            };
            let Ok(window) = found else {
                println!("[click] không thấy ô nhập trong cửa sổ {target:?}");
                return ExitCode::from(2);
            };
            (window, corner.left + x, corner.top + y)
        }
    };
    let previous = unsafe { GetForegroundWindow() };
    bring_to_front(window);
    wait_pumping(300);
    let at = unsafe { WindowFromPoint(POINT { x, y }) };
    let root = unsafe { GetAncestor(at, GA_ROOT) };
    if unsafe { GetForegroundWindow() } != window || root != window {
        println!("[click] điểm ({x},{y}) không thuộc cửa sổ thử, không click");
        return ExitCode::FAILURE;
    }
    let (sw, sh) = unsafe { (GetSystemMetrics(SM_CXSCREEN), GetSystemMetrics(SM_CYSCREEN)) };
    let abs = |v: i32, size: i32| (v * 65535 + size / 2) / (size - 1).max(1);
    let mouse = |flags: MOUSE_EVENT_FLAGS| INPUT {
        r#type: INPUT_MOUSE,
        Anonymous: INPUT_0 {
            mi: MOUSEINPUT {
                dx: abs(x, sw),
                dy: abs(y, sh),
                dwFlags: flags | MOUSEEVENTF_ABSOLUTE,
                ..Default::default()
            },
        },
    };
    for flags in [MOUSEEVENTF_MOVE, MOUSEEVENTF_LEFTDOWN, MOUSEEVENTF_LEFTUP] {
        unsafe {
            SendInput(&[mouse(flags)], std::mem::size_of::<INPUT>() as i32);
        }
        std::thread::sleep(std::time::Duration::from_millis(60));
    }
    wait_pumping(300);
    let _ = previous;
    ExitCode::SUCCESS
}

/// Ô mật khẩu: mặc định gõ thẳng; tắt mục đó trong cài đặt thì bỏ dấu như ô thường.
fn run_password_case(host: &mut Host, report: &mut Report) {
    let edit = host.edits[0];
    if let Err(e) = unsafe { set_input_scope(edit, IS_PASSWORD) } {
        report.check("ô mật khẩu: đánh dấu ô", &[], "Ok", &e.to_string());
        return;
    }
    for (vietnamese, expected) in [(false, "Vieejt1"), (true, "Việt1"), (false, "Vieejt1")] {
        let saved = phimmoc_config::save(phimmoc_config::password_setting(vietnamese));
        report.check("ô mật khẩu: lưu", &[], "Ok(())", &format!("{saved:?}"));
        if !reload_settings(host, report) {
            break;
        }
        host.reset();
        let keys = keys_of("Vieejt1");
        for &k in &keys {
            host.press(k);
        }
        report.check("ô mật khẩu", &keys, expected, &host.text(0));
    }
    let _ = unsafe { set_input_scope(edit, IS_DEFAULT) };
}

/// Ô email, tên đăng nhập: gõ thẳng như ô mật khẩu và theo cùng tuỳ chọn, nhưng chữ thấy được nên gõ tắt và Chữa
/// câu vẫn dùng được.
fn run_address_case(host: &mut Host, report: &mut Report) {
    let edit = host.edits[0];
    let macros = [
        phimmoc_config::save_macro("dc", "ten@vi.du"),
        phimmoc_config::save_macro("d2", "ten2@vi.du"),
    ];
    let rescues = phimmoc_config::save(phimmoc_config::rescue_setting(true));
    let saved = rescues.is_ok() && macros.iter().all(|saved| saved.is_ok());
    report.check("ô email: lưu gõ tắt", &[], "true", &saved.to_string());
    for (name, scope) in [
        ("email", IS_EMAIL_SMTPEMAILADDRESS),
        ("tên email", IS_EMAIL_USERNAME),
        ("tên hay email", IS_EMAILNAME_OR_ADDRESS),
        ("tên đăng nhập", IS_LOGINNAME),
    ] {
        if let Err(e) = unsafe { set_input_scope(edit, scope) } {
            report.check(name, &[], "Ok", &e.to_string());
            continue;
        }
        for (vietnamese, typed, expected) in [
            (false, "vieejt.nam@vi.du", "vieejt.nam@vi.du"),
            // Sửa chính tả cũng không chạy.
            (false, "thawm quan suy nghir ", "thawm quan suy nghir "),
            (false, "dc ", "ten@vi.du "),
            (false, "Dc, d2 adc a.dc ", "Ten@vi.du, ten2@vi.du adc a.dc "),
            // Dấu chấm là một phần của địa chỉ, chưa hết chữ tắt.
            (false, "dc.nam@vi.du d2.nam ", "dc.nam@vi.du d2.nam "),
            (false, "dc; dc\r", "ten@vi.du; ten@vi.du\r"),
            (false, "xin chaof⇄⇄", "xin chào"),
            (true, "vieejt dc ", "việt ten@vi.du "),
        ] {
            let saved = phimmoc_config::save(phimmoc_config::password_setting(vietnamese));
            if saved.is_err() || !reload_settings(host, report) {
                break;
            }
            host.reset();
            let keys = parse_keys(typed);
            for &k in &keys {
                host.press(k);
            }
            let got = host.text(0).replace("\r\n", "\r");
            report.check(&format!("ô {name}"), &keys, expected, &got);
        }
    }
    let _ = unsafe { set_input_scope(edit, IS_PASSWORD) };
    let _ = phimmoc_config::save(phimmoc_config::password_setting(false));
    reload_settings(host, report);
    host.reset();
    let keys = parse_keys("dc d2 ");
    for &k in &keys {
        host.press(k);
    }
    report.check("ô mật khẩu: không gõ tắt", &keys, "dc d2 ", &host.text(0));
    let _ = unsafe { set_input_scope(edit, IS_DEFAULT) };
    host.reset();
    let _ = phimmoc_config::save(phimmoc_config::rescue_setting(false));
    for name in ["dc", "d2"] {
        let _ = phimmoc_config::delete_macro(name);
    }
    reload_settings(host, report);
}

/// Ô chỉ đọc: chữ cái phải tới ứng dụng (có thể là phím tắt), chữ trong ô giữ nguyên.
fn run_read_only_case(host: &mut Host, report: &mut Report) {
    let edit = host.edits[0];
    host.reset();
    let typed = keys_of("chuwx ");
    for &k in &typed {
        host.press(k);
    }
    let read_only = |on: bool| unsafe {
        SendMessageW(edit, EM_SETREADONLY, Some(WPARAM(on.into())), None);
    };
    read_only(true);
    let keys = keys_of("vieetj jk");
    let passed = keys
        .iter()
        .filter(|&&k| {
            host.eaten.set(false);
            host.press(k);
            !host.eaten.get()
        })
        .count();
    report.check("ô chỉ đọc: chữ giữ nguyên", &keys, "chữ ", &host.text(0));
    report.check(
        "ô chỉ đọc: phím tới ứng dụng",
        &keys,
        "9",
        &passed.to_string(),
    );
    read_only(false);
    let keys = keys_of("vieetj");
    for &k in &keys {
        host.press(k);
    }
    report.check("hết chỉ đọc", &keys, "chữ việt", &host.text(0));
}

/// `SetInputScope` của msctf.dll (crate windows không có sẵn).
unsafe fn set_input_scope(hwnd: HWND, scope: InputScope) -> Result<()> {
    type SetInputScope = unsafe extern "system" fn(HWND, InputScope) -> windows::core::HRESULT;
    unsafe {
        let lib = LoadLibraryW(w!("msctf.dll"))?;
        let f = GetProcAddress(lib, windows::core::s!("SetInputScope"))
            .ok_or_else(|| windows::core::Error::from(E_FAIL))?;
        // SAFETY: chữ ký theo tài liệu: HRESULT SetInputScope(HWND, InputScope).
        let f: SetInputScope = std::mem::transmute(f);
        f(hwnd, scope).ok()
    }
}

/// Ô nhập EDIT cổ điển: không biết gì về TSF, Windows phải giả lập IMM32 cho nó. Rất nhiều
/// phần mềm cũ và hộp thoại dùng loại ô này. Cửa sổ tên `PhimMocEdit`, ghi chữ ra `path` sau
/// mỗi lần đổi, tự đóng khi bị yêu cầu hoặc sau 5 phút.
fn run_host_edit(path: &str, kind: &str) -> ExitCode {
    extern "system" fn proc(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
        if msg == WM_DESTROY {
            unsafe { PostQuitMessage(0) };
            return LRESULT(0);
        }
        unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) }
    }
    static ORIGINAL: AtomicIsize = AtomicIsize::new(0);
    static LOG: Mutex<String> = Mutex::new(String::new());
    // Ghi thứ tự thông điệp tới ô EDIT: phím, ký tự, chữ do bộ gõ chốt.
    extern "system" fn spy(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
        let name = match msg {
            WM_KEYDOWN => "KEYDOWN",
            WM_CHAR => "CHAR",
            WM_IME_CHAR => "IME_CHAR",
            WM_IME_STARTCOMPOSITION => "IME_START",
            WM_IME_COMPOSITION => "IME_COMP",
            WM_IME_ENDCOMPOSITION => "IME_END",
            _ => "",
        };
        if !name.is_empty()
            && let Ok(mut log) = LOG.lock()
        {
            log.push_str(&format!("{name}({:x},{:x}) ", wparam.0, lparam.0 & 0xffff));
        }
        unsafe {
            let original: WNDPROC = std::mem::transmute(ORIGINAL.load(Ordering::Relaxed));
            CallWindowProcW(original, hwnd, msg, wparam, lparam)
        }
    }
    // `kind`: rỗng = ô thường; `password` = ô mật khẩu (dấu chấm); `scope` = ô chỉ khai báo
    // với Windows rằng nội dung là mật khẩu; `motdong` = ô một dòng.
    let style = match kind {
        "password" => ES_PASSWORD | ES_AUTOHSCROLL,
        "motdong" => ES_AUTOHSCROLL,
        _ => ES_MULTILINE | ES_AUTOVSCROLL,
    };
    let run = || -> Result<()> {
        unsafe {
            let instance = HINSTANCE(GetModuleHandleW(None)?.0);
            RegisterClassW(&WNDCLASSW {
                lpfnWndProc: Some(proc),
                hInstance: instance,
                lpszClassName: w!("PhimMocEditHost"),
                ..Default::default()
            });
            let main = CreateWindowExW(
                WINDOW_EX_STYLE::default(),
                w!("PhimMocEditHost"),
                &HSTRING::from(format!("PhimMocEdit{kind}")),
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
            let edit = CreateWindowExW(
                WINDOW_EX_STYLE::default(),
                w!("EDIT"),
                PCWSTR::null(),
                WS_CHILD | WS_VISIBLE | WINDOW_STYLE(style as u32),
                10,
                10,
                600,
                180,
                Some(main),
                None,
                Some(instance),
                None,
            )?;
            if kind == "scope" {
                set_input_scope(edit, IS_PASSWORD)?;
            }
            let hook = spy as extern "system" fn(HWND, u32, WPARAM, LPARAM) -> LRESULT;
            ORIGINAL.store(
                GetWindowLongPtrW(edit, GWLP_WNDPROC) as _,
                Ordering::Relaxed,
            );
            SetWindowLongPtrW(edit, GWLP_WNDPROC, hook as usize as _);
            let _ = SetFocus(Some(edit));
            let started = std::time::Instant::now();
            SetTimer(Some(main), 1, 50, None);
            let mut last = String::from("\0");
            let mut msg = MSG::default();
            while GetMessageW(&mut msg, None, 0, 0).as_bool() {
                // EDIT nhiều dòng không tự xử lý Ctrl+A.
                if msg.message == WM_KEYDOWN
                    && msg.wParam.0 == 0x41
                    && GetKeyState(i32::from(VK_CONTROL.0)) < 0
                {
                    SendMessageW(edit, EM_SETSEL, Some(WPARAM(0)), Some(LPARAM(-1)));
                    continue;
                }
                let _ = TranslateMessage(&msg);
                DispatchMessageW(&msg);
                if msg.message == WM_ACTIVATE || GetFocus() == main {
                    let _ = SetFocus(Some(edit));
                }
                if started.elapsed().as_secs() > 300 {
                    let _ = DestroyWindow(main);
                }
                let mut buf = [0u16; 8192];
                let n = GetWindowTextW(edit, &mut buf);
                let text = String::from_utf16_lossy(&buf[..n.max(0) as usize]);
                if text != last {
                    save_text(path, &text);
                    if let Ok(log) = LOG.lock() {
                        save_text(&format!("{path}.log"), &log);
                    }
                    last = text;
                }
            }
        }
        Ok(())
    };
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("{e}");
            ExitCode::FAILURE
        }
    }
}

/// Cửa sổ tự vẽ, không có ô nhập nào của Windows, ghi mọi phím và chữ nhận được ra `path`.
/// `kind`: `game` = chỉ dùng phím (game, trình phát video, phím tắt một chữ cái); `ve-chu` = tự
/// vẽ chữ, đặt chỗ hiện chữ khi bộ gõ bắt đầu ghép, không có con trỏ của Windows; `con-tro` = tự vẽ
/// chữ, có con trỏ của Windows; `tu-lo` = tự hiện chữ đang ghép mà không cho biết chỗ; `tro-chuyen` = `game`, bấm
/// Enter thì mở, đóng khung trò chuyện, như `tu-lo`; `tat-go` = game tắt bộ gõ, chỉ đọc `WM_CHAR`; `menu` = chuột
/// phải (hay phím M) mở menu có phím chọn nhanh.
fn run_host_keys(path: &str, kind: &str) -> ExitCode {
    use windows::Win32::UI::Input::Ime::{
        CFS_POINT, COMPOSITIONFORM, HIMC, ImmAssociateContext, ImmGetContext, ImmReleaseContext,
        ImmSetCompositionWindow,
    };
    use windows::Win32::UI::WindowsAndMessaging::{
        AppendMenuW, CreateCaret, CreatePopupMenu, DestroyCaret, DestroyMenu, MF_STRING,
        PostMessageW, SetCaretPos, ShowCaret, TPM_LEFTALIGN, TrackPopupMenu, WM_APP, WM_COMMAND,
        WM_KILLFOCUS, WM_SETFOCUS,
    };
    static LOG: Mutex<String> = Mutex::new(String::new());
    static KIND: Mutex<String> = Mutex::new(String::new());
    static CHATTING: AtomicBool = AtomicBool::new(false);
    fn note(text: &str) {
        if let Ok(mut log) = LOG.lock() {
            log.push_str(text);
        }
    }
    extern "system" fn proc(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
        let kind = KIND.lock().map(|k| k.clone()).unwrap_or_default();
        if kind == "tro-chuyen" && msg == WM_KEYDOWN && wparam.0 == usize::from(VK_RETURN.0) {
            CHATTING.fetch_xor(true, Ordering::SeqCst);
        }
        match msg {
            WM_DESTROY => unsafe { PostQuitMessage(0) },
            WM_KEYDOWN => note(&format!("+{:X} ", wparam.0)),
            WM_KEYUP => note(&format!("-{:X} ", wparam.0)),
            WM_CHAR => note(&format!(
                "'{}' ",
                char::from_u32(wparam.0 as u32)
                    .unwrap_or('?')
                    .escape_default()
            )),
            WM_COMMAND => note(&format!("#{} ", wparam.0)),
            WM_SETFOCUS if kind == "con-tro" => unsafe {
                let _ = CreateCaret(hwnd, None, 2, 20);
                let _ = SetCaretPos(30, 30);
                let _ = ShowCaret(Some(hwnd));
            },
            WM_KILLFOCUS if kind == "con-tro" => unsafe {
                let _ = DestroyCaret();
            },
            WM_IME_STARTCOMPOSITION => {
                note("[ghép] ");
                // Nhận việc tự hiện chữ nhưng không cho biết chỗ.
                if kind == "tu-lo" || CHATTING.load(Ordering::SeqCst) {
                    return LRESULT(0);
                }
                if kind == "ve-chu" {
                    unsafe {
                        let imc = ImmGetContext(hwnd);
                        let form = COMPOSITIONFORM {
                            dwStyle: CFS_POINT,
                            ptCurrentPos: POINT { x: 30, y: 30 },
                            ..Default::default()
                        };
                        let _ = ImmSetCompositionWindow(imc, &form);
                        let _ = ImmReleaseContext(hwnd, imc);
                    }
                }
            }
            WM_APP => unsafe {
                if let Ok(menu) = CreatePopupMenu() {
                    let _ = AppendMenuW(menu, MF_STRING, 1, w!("&Dán"));
                    let _ = AppendMenuW(menu, MF_STRING, 2, w!("&Sao chép"));
                    let _ = AppendMenuW(menu, MF_STRING, 3, w!("&Abc"));
                    let _ = AppendMenuW(menu, MF_STRING, 4, w!("&Open"));
                    let _ = TrackPopupMenu(menu, TPM_LEFTALIGN, 200, 200, None, hwnd, None);
                    let _ = DestroyMenu(menu);
                }
            },
            _ => {}
        }
        unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) }
    }
    if let Ok(mut k) = KIND.lock() {
        *k = kind.into();
    }
    let run = || -> Result<()> {
        unsafe {
            let instance = HINSTANCE(GetModuleHandleW(None)?.0);
            RegisterClassW(&WNDCLASSW {
                lpfnWndProc: Some(proc),
                hInstance: instance,
                lpszClassName: w!("PhimMocKeysHost"),
                ..Default::default()
            });
            if kind == "tat-tsf" {
                CoInitializeEx(None, COINIT_APARTMENTTHREADED).ok()?;
            }
            let main = CreateWindowExW(
                WINDOW_EX_STYLE::default(),
                w!("PhimMocKeysHost"),
                &HSTRING::from(format!("PhimMocKeys-{kind}")),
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
            if kind == "tat-go" {
                ImmAssociateContext(main, HIMC::default());
            }
            if kind == "game-mk" {
                set_input_scope(main, IS_PASSWORD)?;
            }
            if kind == "tat-tsf" {
                let mgr: ITfThreadMgr =
                    CoCreateInstance(&CLSID_TF_ThreadMgr, None, CLSCTX_INPROC_SERVER)?;
                mgr.Activate()?;
                let doc = mgr.CreateDocumentMgr()?;
                mgr.AssociateFocus(main, &doc)?;
                std::mem::forget((mgr, doc));
            }
            let started = std::time::Instant::now();
            SetTimer(Some(main), 1, 50, None);
            let mut last = String::from("\0");
            let mut msg = MSG::default();
            while GetMessageW(&mut msg, None, 0, 0).as_bool() {
                if msg.message == WM_KEYDOWN && msg.wParam.0 == 0x7B {
                    // F12: xoá nhật ký để bắt đầu ca mới; menu thì mở menu.
                    if let Ok(mut log) = LOG.lock() {
                        log.clear();
                    }
                    if kind == "menu" {
                        let _ = PostMessageW(Some(main), WM_APP, WPARAM(0), LPARAM(0));
                    }
                    continue;
                }
                let _ = TranslateMessage(&msg);
                DispatchMessageW(&msg);
                if started.elapsed().as_secs() > 300 {
                    let _ = DestroyWindow(main);
                }
                let log = LOG.lock().map(|l| l.clone()).unwrap_or_default();
                if log != last {
                    save_text(path, &log);
                    last = log;
                }
            }
        }
        Ok(())
    };
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("{e}");
            ExitCode::FAILURE
        }
    }
}

const LIFETIMES: [&str; 5] = [
    "luồng thoát",
    "luồng TSF thoát",
    "luồng thoát lúc phím gỗ đang hiện",
    "ứng dụng thoát lúc phím gỗ đang hiện",
    "gỡ COM",
];

/// Ứng dụng dọn dẹp ẩu không được sập vì bộ gõ. Mỗi ca chạy trong một tiến trình riêng
/// (`phimmoc-e2e lifetime <ca>`), vì hỏng ở đây là chết cả tiến trình.
fn run_lifetime_cases(report: &mut Report) {
    for case in LIFETIMES {
        let status = std::env::current_exe()
            .and_then(|exe| {
                std::process::Command::new(exe)
                    .args(["lifetime", case])
                    .status()
            })
            .map_or_else(|e| e.to_string(), |s| s.to_string());
        report.check(case, &[], "exit code: 0", &status);
    }
}

/// Đổi chế độ rồi bỏ mặc mọi thứ ngay lúc phím gỗ V/E đang hiện. Trả về: nó có hiện thật không.
fn leave_with_mode_shown() -> Result<bool> {
    let mut host = Host::new()?;
    bring_to_front(host.main);
    host.switch_language()?;
    host.switch_to(0);
    host.press(Key::Toggle);
    wait_pumping(150);
    std::mem::forget(host);
    Ok(rescue::bubble().is_some())
}

/// Địa chỉ này nằm trong một DLL đang nạp.
fn is_loaded(code: *const u16) -> bool {
    let flags =
        GET_MODULE_HANDLE_EX_FLAG_FROM_ADDRESS | GET_MODULE_HANDLE_EX_FLAG_UNCHANGED_REFCOUNT;
    let mut module = Default::default();
    unsafe { GetModuleHandleExW(flags, PCWSTR(code), &mut module) }.is_ok()
}

fn run_lifetime(case: &str) -> ExitCode {
    thread_local! {
        /// Đối tượng của bộ gõ mà ứng dụng chỉ thả lúc luồng kết thúc, sau khi mọi DLL đã
        /// dọn dữ liệu riêng của luồng.
        static LEFT: std::cell::RefCell<Vec<IUnknown>> = const { std::cell::RefCell::new(Vec::new()) };
    }
    let start = || unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED).ok() };
    let service = || -> Result<IUnknown> {
        unsafe { CoCreateInstance(&CLSID_PHIMMOC, None, CLSCTX_INPROC_SERVER) }
    };
    let done = match case {
        "luồng thoát" => std::thread::spawn(move || -> Result<()> {
            start()?;
            let left = service()?;
            LEFT.with_borrow_mut(|l| l.push(left));
            Ok(())
        })
        .join()
        .is_ok_and(|r| r.is_ok()),
        // Thoát luồng mà không `Deactivate`.
        "luồng TSF thoát" => std::thread::spawn(|| -> Result<()> {
            let mut host = Host::new()?;
            host.press(Key::Char('a'));
            LEFT.with_borrow_mut(|l| {
                l.extend(host.keystroke.cast::<IUnknown>());
                l.extend(indicator(&host).and_then(|i| i.cast::<IUnknown>()));
            });
            std::mem::forget(host);
            Ok(())
        })
        .join()
        .is_ok_and(|r| r.is_ok()),
        "luồng thoát lúc phím gỗ đang hiện" => {
            let shown = std::thread::spawn(|| leave_with_mode_shown().is_ok_and(|shown| shown));
            shown.join().is_ok_and(|shown| shown)
        }
        "ứng dụng thoát lúc phím gỗ đang hiện" => {
            let shown = leave_with_mode_shown().is_ok_and(|shown| shown);
            std::process::exit(i32::from(!shown));
        }
        // `CoUninitialize` cuối cùng của tiến trình gỡ mọi DLL của COM, không hỏi
        // `DllCanUnloadNow`; TSF và bộ đếm giờ thì vẫn có thể gọi vào bộ gõ. Trên máy ARM64, DLL đã đăng ký chỉ trỏ tới
        // DLL thật nên hỏi theo địa chỉ của mã, không theo tên.
        "gỡ COM" => {
            // SAFETY: mọi đối tượng COM bắt đầu bằng con trỏ tới bảng hàm của nó.
            let code = start()
                .and_then(|()| service())
                .map(|made| unsafe { **made.as_raw().cast::<*const *const u16>() });
            unsafe { CoUninitialize() };
            code.is_ok_and(is_loaded)
        }
        _ => false,
    };
    if done {
        ExitCode::SUCCESS
    } else {
        ExitCode::FAILURE
    }
}

fn main() -> ExitCode {
    if std::env::args().nth(1).as_deref() == Some("host-edit") {
        let arg = |n| std::env::args().nth(n).unwrap_or_default();
        return run_host_edit(&arg(2), &arg(3));
    }
    if std::env::args().nth(1).as_deref() == Some("host-ansi") {
        let arg = |n| std::env::args().nth(n).unwrap_or_default();
        return ansi::run_host(&arg(2), &arg(3));
    }
    if std::env::args().nth(1).as_deref() == Some("host-cham") {
        let arg = |n| std::env::args().nth(n).unwrap_or_default();
        return slow::run_host(&arg(2), &arg(3));
    }
    if std::env::args().nth(1).as_deref() == Some("host-keys") {
        let arg = |n| std::env::args().nth(n).unwrap_or_default();
        return run_host_keys(&arg(2), &arg(3));
    }
    if std::env::args().nth(1).as_deref() == Some("tray-menu") {
        let path = std::env::args()
            .nth(2)
            .unwrap_or_else(|| "tray-menu.bmp".into());
        let target = std::env::args()
            .nth(3)
            .and_then(|a| {
                a.strip_prefix("hwnd:")
                    .and_then(|n| n.parse::<isize>().ok())
            })
            .map(|n| HWND(n as *mut _));
        let keys = std::env::args().nth(4).unwrap_or_else(|| "⎋".into());
        return run_tray_menu(&path, target, &keys);
    }
    if std::env::args().nth(1).as_deref() == Some("click-window") {
        let target = std::env::args().nth(2).unwrap_or_default();
        let x = std::env::args()
            .nth(3)
            .and_then(|v| v.parse().ok())
            .unwrap_or(-1);
        let y = std::env::args()
            .nth(4)
            .and_then(|v| v.parse().ok())
            .unwrap_or(-1);
        // Màn hình tắt thì Windows giữ cú click tới khi bật lại: đừng treo theo.
        std::thread::spawn(|| {
            std::thread::sleep(std::time::Duration::from_secs(10));
            eprintln!("Không click được sau 10 giây (màn hình tắt hoặc Windows đang kẹt?)");
            std::process::exit(3);
        });
        return run_click_window(&target, x, y);
    }
    if std::env::args().nth(1).as_deref() == Some("type-window") {
        let title = std::env::args().nth(2).unwrap_or_default();
        let text = std::env::args().nth(3).unwrap_or_default();
        let gap = std::env::args()
            .nth(4)
            .and_then(|g| g.parse().ok())
            .unwrap_or(80);
        let keep = std::env::args().nth(5).as_deref() == Some("keep");
        return run_type_window(&title, &text, gap, keep);
    }
    if std::env::args().nth(1).as_deref() == Some("language") {
        let arg = |n| std::env::args().nth(n).unwrap_or_default();
        return run_language(&arg(2), &arg(3));
    }
    if std::env::args().nth(1).as_deref() == Some("tray-ctrlshift") {
        let title = std::env::args().nth(2).unwrap_or_default();
        return run_ctrl_shift_tray_check(&title);
    }
    if std::env::args().nth(1).as_deref() == Some("ban-phim") {
        return run_keyboard(std::env::args().nth(2).as_deref() == Some("tat"));
    }
    if std::env::args().nth(1).as_deref() == Some("tray") {
        return run_tray_check();
    }
    if std::env::args().nth(1).as_deref() == Some("tray-window") {
        let title = std::env::args().nth(2).unwrap_or_default();
        return run_tray_window_check(&title);
    }
    if std::env::args().nth(1).as_deref() == Some("lifetime") {
        return run_lifetime(&std::env::args().nth(2).unwrap_or_default());
    }
    if std::env::args().nth(1).as_deref() == Some("sinh-ca") {
        let arg = |n| std::env::args().nth(n).unwrap_or_default();
        let method = match arg(4).as_str() {
            "vni" => phimmoc_engine::InputMethod::Vni,
            "don-gian" => phimmoc_engine::InputMethod::SimpleTelex,
            _ => phimmoc_engine::InputMethod::Telex,
        };
        return wide::print_cases(
            arg(2).parse().unwrap_or(40),
            arg(3).parse().unwrap_or(7),
            method,
        );
    }
    // Tiến trình con của `privacy::check`, dùng khoá cài đặt của tiến trình gọi nó.
    if std::env::args().nth(1).as_deref() == Some("dau-vet") {
        return privacy::type_marks();
    }
    let mut args = std::env::args().skip(1);
    let random_cases: usize = args.next().and_then(|a| a.parse().ok()).unwrap_or(2000);
    let seed: u64 = args
        .next()
        .and_then(|a| a.parse().ok())
        .unwrap_or(0x9e37_79b9_7f4a_7c15);

    // Cài đặt của DLL trong tiến trình này nằm ở khoá riêng, xoá khi xong: không đụng
    // kiểu gõ thật của người dùng.
    // SAFETY: đặt trước khi tạo luồng hay nạp DLL nào đọc biến môi trường.
    unsafe { std::env::set_var("PHIMMOC_SETTINGS_KEY", test_settings_key()) };
    let code = match std::env::args().nth(1).as_deref() {
        Some("stress") => stress::run(std::env::args().nth(2).as_deref()),
        Some("rieng-tu") => ExitCode::SUCCESS,
        // Chỉ một nhóm: `phimmoc-e2e bang-ma 200`, `phimmoc-e2e viet-hoa 200 [hạt giống]`, `phimmoc-e2e rong 400`.
        Some(name @ ("bang-ma" | "viet-hoa" | "rong")) => {
            let arg = |n| std::env::args().nth(n).and_then(|a| a.parse::<u64>().ok());
            let (random, seed) = (arg(2).unwrap_or(60) as usize, arg(3).unwrap_or(7));
            let written = match name {
                "bang-ma" => run_random_group("bang-ma-san", 0, 0),
                "viet-hoa" => run_random_group("viet-hoa-san", 0, 0),
                _ => ExitCode::SUCCESS,
            };
            worse(written, run_random_group(name, random, seed))
        }
        // Tiến trình con của `run_random_group`.
        Some("ngau-nhien") => {
            let arg = |n| std::env::args().nth(n).unwrap_or_default();
            let random: usize = arg(3).parse().unwrap_or(60);
            let seed: u64 = arg(4).parse().unwrap_or(7);
            let from: usize = arg(5).parse().unwrap_or(0);
            let name = arg(2);
            run_all(
                &|host, report| match name.as_str() {
                    "san" => run_groups(host, report),
                    "bang-ma-san" => charsets::run(host, report),
                    "viet-hoa-san" => capitals::run(host, report),
                    "bang-ma" => charsets::random(host, report, random, seed),
                    "viet-hoa" => capitals::random(host, report, random, seed),
                    "rong" => wide::run(host, report, random, seed, from),
                    _ => random_keys_group(host, report, random, seed),
                },
                seed,
            )
        }
        _ => {
            // Tiến trình này không mở cửa sổ nào: nó đứng đợi, cửa sổ của nó sẽ bị Windows coi là treo và giành tiền cảnh.
            [
                ("san", 0),
                ("phim", random_cases),
                ("bang-ma", random_cases / 4),
                ("viet-hoa", random_cases),
                ("rong", random_cases),
            ]
            .into_iter()
            .fold(ExitCode::SUCCESS, |code, (name, count)| {
                worse(code, run_random_group(name, count, seed))
            })
        }
    };
    // Sau mọi lượt gõ, kể cả lượt sai: chữ đã gõ không được nằm lại ở đâu.
    // Tiến trình con thì để tiến trình mẹ xét.
    let code = if std::env::args().nth(1).as_deref() == Some("ngau-nhien") {
        code
    } else {
        worse(code, privacy::check())
    };
    let key = windows_core::HSTRING::from(test_settings_key());
    let _ = unsafe { RegDeleteTreeW(HKEY_CURRENT_USER, &key) };
    code
}

fn worse(a: ExitCode, b: ExitCode) -> ExitCode {
    if a == ExitCode::SUCCESS { b } else { a }
}

/// Bộ gõ nhớ điều người dùng dạy (từ vừa sửa lại, chữ vừa đòi giữ) tới khi ứng dụng đóng, và các ca viết sẵn thì dạy nó
/// nhiều điều mà mô hình không biết. Nên mỗi nhóm ngẫu nhiên chạy trong một tiến trình mới, bộ gõ và mô hình cùng bắt
/// đầu từ chưa biết gì. Nhóm "rộng" dừng ở lượt đầu tiên có ca sai: chạy tiếp các lượt sau bằng một tiến trình mới nữa.
fn run_random_group(name: &str, random: usize, seed: u64) -> ExitCode {
    let mut code = ExitCode::SUCCESS;
    let mut from = 0;
    let mut traced = 0;
    loop {
        let (said, good) = run_apart(name, random, seed, from, None);
        print!("{said}");
        if !good {
            code = ExitCode::FAILURE;
        }
        let stopped = said.lines().find_map(|line| {
            let (round, case) = line.strip_prefix(wide::STOPPED)?.split_once(',')?;
            Some((round.parse().ok()?, case.trim().parse().ok()?))
        });
        let Some((round, case)) = stopped else {
            return code;
        };
        if traced < 4 {
            traced += 1;
            println!("{}", find_cause(random, seed, round, case));
        }
        from = round + 1;
    }
}

/// Chạy một nhóm ngẫu nhiên bằng tiến trình mới. Trả về mọi dòng nó in, và nó có đạt không.
fn run_apart(
    name: &str,
    random: usize,
    seed: u64,
    from: usize,
    only: Option<&str>,
) -> (String, bool) {
    let out = std::env::current_exe().and_then(|exe| {
        let mut child = std::process::Command::new(exe);
        child
            .args(["ngau-nhien", name])
            .args([random.to_string(), seed.to_string(), from.to_string()])
            .stderr(std::process::Stdio::inherit());
        if let Some(only) = only {
            child.env(wide::ONLY, only);
        }
        child.output()
    });
    match out {
        Ok(out) => (
            String::from_utf8_lossy(&out.stdout).into_owned(),
            out.status.success(),
        ),
        Err(e) => (format!("LỖI: không chạy được nhóm {name}: {e}\n"), false),
    }
}

/// Ca sai của nhóm "rộng" có cần ca nào đứng trước không: gõ lại một mình nó, rồi kèm từng ca trước nó.
fn find_cause(random: usize, seed: u64, round: usize, case: usize) -> String {
    let fails = |cases: &str| {
        let (said, _) = run_apart("rong", random, seed, round, Some(cases));
        let typed = said.lines().filter(|l| l.contains("  ca "));
        said.contains(wide::STILL)
            .then(|| typed.collect::<Vec<_>>().join("\n"))
    };
    if fails(&case.to_string()).is_some() {
        return "       gõ một mình ca này cũng sai".into();
    }
    for before in (0..case).rev() {
        if let Some(typed) = fails(&format!("{before},{case}")) {
            return format!("       chỉ sai khi gõ sau một ca khác:\n{typed}");
        }
    }
    let all: Vec<String> = (0..=case).map(|n| n.to_string()).collect();
    match fails(&all.join(",")) {
        Some(typed) => format!("       cần nhiều ca trước nó:\n{typed}"),
        None => "       cần cả những lượt trước".into(),
    }
}

/// Dựng ô thử, bật bộ gõ rồi chạy `groups`.
fn run_all(groups: &dyn Fn(&mut Host, &mut Report), seed: u64) -> ExitCode {
    // Mô hình tham chiếu không biết chữa câu: các ca khác bấm Ctrl+Shift hai lần liền chỉ là đổi hai lần.
    let _ = phimmoc_config::save(phimmoc_config::rescue_setting(false));
    let mut host = match Host::new() {
        Ok(h) => h,
        Err(e) => {
            eprintln!("Không dựng được môi trường kiểm thử: {e}");
            return ExitCode::from(2);
        }
    };
    let mut report = Report {
        passed: 0,
        failed: 0,
    };
    let started = std::time::Instant::now();
    // TSF chỉ đưa phím cho tiến trình ở tiền cảnh. Lúc lên tiền cảnh, Windows có thể đổi
    // sang ngôn ngữ đang dùng chung (tiếng Anh): chọn lại Phím Mộc sau đó.
    if unsafe { GetForegroundWindow() } != host.main {
        bring_to_front(host.main);
    }
    wait_pumping(200);
    if let Err(e) = host.switch_language() {
        println!("Không chuyển được sang Tiếng Việt: {e}");
        return ExitCode::FAILURE;
    }
    host.switch_to(0);

    groups(&mut host, &mut report);
    // Bộ gõ chặn được mọi panic, nên gõ ra đúng chưa chắc là không có lỗi bên trong.
    let faults = phimmoc_config::faults().join("; ");
    report.check("lỗi nội bộ", &[], "", &faults);

    let arch = if cfg!(target_pointer_width = "64") {
        "x64"
    } else {
        "x86"
    };
    println!(
        "[{arch}] {} ca đúng, {} ca sai ({:.1}s, hạt giống {seed})",
        report.passed,
        report.failed,
        started.elapsed().as_secs_f64()
    );
    if report.failed == 0 {
        ExitCode::SUCCESS
    } else {
        ExitCode::FAILURE
    }
}

fn run_groups(host: &mut Host, report: &mut Report) {
    let sentences = [
        "Tieengs Vieejt ddepj quas",
        "Hoaf binhf, thuyr thur, khoer khoawns",
        "nguwowif Phims Mocj",
        "Gox tiengs Vieetj tren Windows, nhanh vaf awn toanf.",
        "DDaay laf caau thuwr 123 cos soos.",
        "text windows email khoong bij ddooir",
        "ass aaa ww ddd",
        "QUAS ddEEP, Truowngf Sa",
        "Quynhf cuuws quyts, thuowr dduwocj luuw",
        "yes, user lies. ddejppp quas",
        "=if(max(1,if(3 x=as(2 ) Haf Nooij(VN)",
        // Viết sai chính tả: sửa ngay, sửa từ trước, rồi xoá đi gõ lại thì để yên.
        "em suy nghir cuxng cungr vaayj, nghix ngowi ddi. Suwax chuwax xong, cungr coos",
        "Nguyeenr Vawn A suwr lys, NGHIX NGOWI ",
        // Câu tiếng Anh quên đổi sang E, rồi câu Việt chen từ Anh.
        "What is this? The list of all tests is here, as it was. This must be last ",
        "Thank you for your email, been em last nuwax goij. App is ddepj as ",
        // Từ đầu câu chỉ biết là tiếng Anh khi gõ xong từ sau.
        "This option is new. If you see it, ok. This one ",
        "There's a way. how to do ",
        "This sinh ddoox. As em, these thif sao. now hoa ",
        "Music of the world. Tokyo is the capital, he was with them ",
        // Ba từ đáng ngờ liền nhau, từ thứ tư mới cho biết: sửa cả ba.
        "anh nois this is most of his work. Cuj theer is, George W. Bush ",
        // Gõ lỡ tay: thiếu dấu mũ, phím w tới sớm, thừa phím thanh.
        "Vietj Nam, chwua nhieuf. looxix (benhj) ngwoif,truwownfg",
        "won't is_valid muons Hues hoxcj VIeetj THanh, NGuyeenx",
    ];
    for s in sentences {
        run_case(host, report, "câu", &keys_of(s));
    }

    let mut with_back = keys_of("Vieejt");
    with_back.extend([Key::Back, Key::Back]);
    with_back.extend(keys_of("eejt nam"));
    run_case(host, report, "xoá giữa từ", &with_back);

    let typed = |text: &str| -> Vec<Key> {
        let back = |c| if c == '⌫' { Key::Back } else { Key::Char(c) };
        text.chars().map(back).collect()
    };
    // `PHIMMOC_REPEAT=500`: lặp nhóm này để bắt lỗi thỉnh thoảng mới xảy ra.
    let repeat = std::env::var("PHIMMOC_REPEAT").ok();
    let repeat = repeat.and_then(|n| n.parse().ok()).unwrap_or(1usize);
    let resumed = [
        ("xin Vieet ⌫j nam", "xin Việt nam"),
        ("xin vietj ⌫⌫n nam", "xin viện nam"),
        ("chwua ⌫s cos", "chứa có"),
        ("Vieetj,⌫⌫n nam", "Viện nam"),
        ("tieengs ⌫⌫⌫m", "tiếm"),
        ("ddaua ⌫⌫y", "đây"),
        ("Vieet a⌫⌫j", "Việt"),
        ("hoa-⌫s", "hoá"),
        // Từ đã trả lại nguyên phím lúc chốt.
        ("nguoi ⌫wf", "người"),
        // "nguoif" đã được tự sửa thành "người" lúc bấm dấu cách.
        ("nguoif ⌫⌫i", "người"),
        ("yes ⌫⌫u", "yeu"),
        ("moot ⌫j nam", "một nam"),
        // Lỡ dấu cách giữa từ: "tron" đã thành "trong", "naw" đã trả về phím.
        ("anh tron ⌫g nha", "anh trong nha"),
        ("naw ⌫m nay", "năm nay"),
        // Từ thứ ba cho biết từ thứ nhất không sai: "đặc biệt" về lại "đặt biệt | danh".
        ("cho ddawtj bieetj danh ", "cho đặt biệt danh "),
        ("xin data keep ⌫⌫t", "xin data keet"),
        // Trong câu Anh, xoá đi gõ lại đúng từ đó thì ra chữ Việt.
        ("we go with been ", "we go with been "),
        ("we go with been ⌫⌫⌫⌫⌫been ", "we go with bên "),
        ("we go with been ⌫⌫⌫en ", "we go with bên "),
        ("the end of ⌫f ", "the end off "),
        // Từ đầu câu vừa được sửa lại, rồi xoá lùi vào hai từ đó.
        ("This option ⌫⌫m ", "This optiom "),
        ("This option ⌫⌫⌫⌫⌫⌫⌫sinh ", "This sinh "),
        ("ok. If ⌫⌫if you ", "ok. if you "),
        ("This optiom⌫n ", "This option "),
        // Từ đứng trước không phải từ vừa gõ, hoặc chưa xoá tới nó: bắt đầu từ mới.
        ("Vieet  ⌫j", "Viêt j"),
        ("a.hoa ⌫s", "a.hoas"),
        // Xoá dấu cách gõ lỡ sau chữ số: "w" vẫn là đơn vị watt.
        ("den 65w 60 ⌫w ", "den 65w 60w "),
        ("nam Vieet ⌫⌫⌫⌫⌫⌫s", "nams"),
        // Gõ trùng một từ rồi xoá từ sau: chữ gõ tiếp không phải đợi.
        ("ddi ddi ⌫⌫⌫em", "đi em"),
        ("xin chaof, chaof, ⌫⌫⌫⌫⌫⌫banj", "xin chào, bạn"),
        ("Hai Hai ⌫⌫⌫⌫baf", "Hai bà"),
    ];
    for (text, expected) in resumed.repeat(repeat) {
        for trust in [false, true] {
            host.trust_test.set(trust);
            let keys = typed(text);
            host.reset();
            for &k in &keys {
                host.press(k);
            }
            report.check("quay lại sửa từ", &keys, expected, &host.text(0));
        }
    }
    // "✂": ứng dụng tự chốt chữ đang gõ (tự lưu, mất focus thoáng qua…) mà con trỏ vẫn ở đó.
    for (text, expected) in [
        ("xin Vieet✂j nam", "xin Việt nam"),
        ("Viee✂jt⌫⌫eejt nam", "Việt nam"),
        ("xin Vieet✂ ⌫j nam", "xin Việt nam"),
        ("Vieejt✂⌫c", "Việc"),
        ("V✂i✂e✂e✂t✂j✂", "Việt"),
        ("Vieet✂,j", "Viêt,j"),
        ("ddaa✂ nhaf", "đâ nhà"),
    ] {
        for trust in [false, true] {
            host.trust_test.set(trust);
            host.reset();
            for (i, part) in text.split('✂').enumerate() {
                if i > 0 {
                    terminate_composition(host);
                }
                for k in typed(part) {
                    host.press(k);
                }
            }
            report.check(
                &format!("ứng dụng chốt ngang {text}"),
                &[],
                expected,
                &host.text(0),
            );
        }
    }
    host.trust_test.set(false);

    let mut toggle = keys_of("Vieejt ");
    toggle.push(Key::Toggle);
    toggle.extend(keys_of("Vieejt "));
    toggle.push(Key::Toggle);
    toggle.extend(keys_of("Vieejt"));
    run_case(host, report, "Ctrl+Shift", &toggle);

    let mut toggle_mid = keys_of("Vieej");
    toggle_mid.push(Key::Toggle);
    toggle_mid.extend(keys_of("t"));
    run_case(host, report, "Ctrl+Shift giữa từ", &toggle_mid);

    for (name, text, want) in [
        ("sửa ngay", "em suy nghir cuxa", "em suy nghĩ của"),
        ("sửa từ trước", "nghix ngowi ddi", "nghỉ ngơi đi"),
        (
            "không phải chữ sai",
            "cungr coos, ddang nghir owr nhaf",
            "củng cố, đang nghỉ ở nhà",
        ),
        (
            "tên tỉnh không phải chữ sai",
            "thanhf phoos Hwng Yeen tirnh Hwng Yeen, nhaf yeen tirnh",
            "thành phố Hưng Yên tỉnh Hưng Yên, nhà yên tĩnh",
        ),
        ("từ mượn viết liền", "aloo baloo patee", "alô balô patê"),
        ("chữ viết tắt số nhiều", "cacs CEOs, VIPs", "các CEOs, VIPs"),
        (
            "chữ viết tắt có đ",
            "DDKKD GDDDT HDDBA HDDD",
            "ĐKKD GDĐT HĐBA HDD",
        ),
        (
            "tên và chữ viết tắt quen",
            "mowr Google Docs, kinhs AR, phims Esc, phaanf meemf MISA",
            "mở Google Docs, kính AR, phím Esc, phần mềm MISA",
        ),
        (
            "viết tắt đầu câu",
            "VAR tuwf choois banf thawngs",
            "VAR từ chối bàn thắng",
        ),
        (
            "cụm văn phòng không phải chữ sai",
            "caapj nhaatj bangr gias, cho phesp tawts phims nongs, RAM giuwx max",
            "cập nhật bảng giá, cho phép tắt phím nóng, RAM giữ mã",
        ),
        (
            "đuôi tên file",
            "hinhf.gif backup.tar.gz",
            "hình.gif backup.tar.gz",
        ),
        (
            "từ mượn trong sách",
            "toopoo niutown eetilen Peeru",
            "tôpô niutơn êtilen Pêru",
        ),
    ] {
        host.reset();
        for k in keys_of(&format!("{text} ")) {
            host.press(k);
        }
        report.check(name, &keys_of(text), &format!("{want} "), &host.text(0));
    }
    let slip: Vec<Key> = keys_of("nghix t")
        .into_iter()
        .chain([Key::Back])
        .chain(keys_of("ngowi "))
        .collect();
    run_case(host, report, "lỡ phím rồi xoá", &slip);
    let cut: Vec<Key> = keys_of("cungr va")
        .into_iter()
        .chain([Key::Cut])
        .chain(keys_of("ayj "))
        .collect();
    run_case(host, report, "chữ sai rồi bị chốt ngang", &cut);
    // Xoá chữ vừa được sửa rồi gõ lại y như cũ: người dùng muốn thế.
    host.reset();
    let mut insist = keys_of("hieeux ");
    insist.extend([Key::Back; 5]);
    insist.extend(keys_of("hieeux "));
    for &k in &insist {
        host.press(k);
    }
    report.check("gõ lại thì để yên", &insist, "hiễu ", &host.text(0));

    run_focus_case(host, report, &keys_of("ddaa"), &[Key::Back]);
    run_focus_case(host, report, &keys_of("Vieej"), &keys_of("as"));
    run_focus_case(host, report, &keys_of("thuowr"), &keys_of("nhaf"));

    run_selection_case(
        host,
        report,
        "con trỏ về đầu",
        "Vieej",
        (0, 0),
        "as",
        "áViệ",
    );
    run_selection_case(
        host,
        report,
        "con trỏ giữa câu",
        "an Vieej",
        (2, 2),
        "as",
        "aná Việ",
    );
    run_selection_case(
        host,
        report,
        "bôi đen rồi gõ đè",
        "xin chaof",
        (0, 3),
        "Tooi",
        "Tôi chào",
    );
    run_selection_case(host, report, "bôi đen hết", "abc dde", (0, 6), "ddaa", "đâ");

    run_selection_case(
        host,
        report,
        "bấm về đầu từ rồi dấu cách",
        "Vieej",
        (0, 0),
        " a",
        " aViệ",
    );
    // Bấm chỗ khác rồi bấm phím không phải chữ: phím đó phải vào chỗ mới, con trỏ không
    // được nhảy về từ đang gõ dở. (Ứng dụng tự đặt con trỏ trong chính từ đang gõ thì không
    // coi là đã rời đi, xem `CaretCheck`.)
    for (trust, app_moves) in [(false, false), (true, false), (false, true), (true, true)] {
        host.trust_test.set(trust);
        host.app_moves.set(app_moves);
        for (first, sel, second, expected) in [
            ("an Vieej", (0, 0), " a", " aan Việ"),
            ("an Vieej", (1, 1), "-s", "a-sn Việ"),
            ("xin chaof", (0, 3), " a", " a chào"),
        ] {
            run_selection_case(
                host,
                report,
                "bấm chỗ khác rồi dấu cách",
                first,
                sel,
                second,
                expected,
            );
        }
        // Đổi V/E bằng Ctrl+Shift cũng vậy.
        host.reset();
        for k in keys_of("an Vieej") {
            host.press(k);
        }
        select(host, 0, 0);
        host.press(Key::Toggle);
        host.press(Key::Char('x'));
        report.check("bấm chỗ khác rồi Ctrl+Shift", &[], "xan Việ", &host.text(0));
    }
    host.trust_test.set(false);
    host.app_moves.set(false);

    run_lifetime_cases(report);
    run_indicator_case(host, report);
    run_language_switch_case(host, report);
    run_menu_case(host, report);
    run_trust_test_case(host, report);
    run_app_memory_case(host, report);
    run_toggle_key_case(host, report);
    rescue::run(host, report);
    rescue::run_bubble(host, report);
    run_password_case(host, report);
    run_address_case(host, report);
    run_read_only_case(host, report);
    run_packet_case(host, report);
    run_bracket_case(host, report);
    run_busy_case(host, report);
    run_long_word_case(host, report);
    run_macro_case(host, report);
    charsets::run(host, report);
    capitals::run(host, report);
}

/// Các nhóm ca ngẫu nhiên: đối chiếu bộ gõ với mô hình.
fn random_keys_group(host: &mut Host, report: &mut Report, random_cases: usize, seed: u64) {
    let mut rng = Rng(seed | 1);
    for esc in [false, true] {
        let _ = phimmoc_config::save(phimmoc_config::esc_setting(esc));
        host.reset();
        reload_settings(host, report);
        for _ in 0..random_cases.div_ceil(2) {
            let keys = random_keys(&mut rng, esc);
            run_case(host, report, "ngẫu nhiên", &keys);
        }
    }
}
