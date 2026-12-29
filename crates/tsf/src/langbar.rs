//! Nút V/E trong khay ngôn ngữ (input indicator) trên taskbar.
//!
//! Từ Windows 8, khay ngôn ngữ chỉ hiện nút của text service có
//! `guidItem = GUID_LBI_INPUTMODE`, và text service phải đăng ký category
//! `GUID_TFCAT_TIPCAP_SYSTRAYSUPPORT` (đã có trong `register.rs`).
//! - Biểu tượng: phím gỗ sáng chữ **V** khi gõ tiếng Việt, gỗ sẫm chữ **E** khi gõ
//!   tiếng Anh ([`crate::icon`]).
//! - Click trái: đổi chế độ, giống phím tắt. Bấm đúp: chữa câu vừa gõ.
//! - Click phải: menu chọn kiểu gõ (Telex, Telex đơn giản, VNI), kiểu đặt dấu thanh
//!   (oà / òa), bật/tắt gõ tắt, bật/tắt tiếng Việt và chữa câu vừa gõ sai chế độ.

use std::cell::Cell;

use windows::Win32::Foundation::{E_INVALIDARG, HWND, LPARAM, LRESULT, POINT, RECT, WPARAM};
use windows::Win32::System::Ole::{
    CONNECT_E_ADVISELIMIT, CONNECT_E_CANNOTCONNECT, CONNECT_E_NOCONNECTION,
};
use windows::Win32::System::Threading::GetCurrentThreadId;
use windows::Win32::UI::HiDpi::{
    DPI_AWARENESS_CONTEXT, DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2, SetThreadDpiAwarenessContext,
};
use windows::Win32::UI::TextServices::{
    GUID_LBI_INPUTMODE, ITfLangBarItem_Impl, ITfLangBarItemButton, ITfLangBarItemButton_Impl,
    ITfLangBarItemSink, ITfMenu, ITfSource, ITfSource_Impl, TF_LANGBARITEMINFO, TF_LBI_CLK_LEFT,
    TF_LBI_CLK_RIGHT, TF_LBI_ICON, TF_LBI_STYLE_BTN_BUTTON, TF_LBI_STYLE_BTN_MENU, TF_LBI_TEXT,
    TF_LBI_TOOLTIP, TF_LBMENUF_CHECKED, TF_LBMENUF_RADIOCHECKED, TF_LBMENUF_SEPARATOR, TfLBIClick,
};
use windows::Win32::UI::WindowsAndMessaging::{
    AppendMenuW, CallNextHookEx, CheckMenuRadioItem, CreatePopupMenu, CreateWindowExW, DestroyMenu,
    DestroyWindow, DispatchMessageW, GetForegroundWindow, HHOOK, HICON, MF_BYCOMMAND, MF_CHECKED,
    MF_SEPARATOR, MF_STRING, MSG, PostMessageW, SetForegroundWindow, SetWindowsHookExW,
    TPM_BOTTOMALIGN, TPM_NONOTIFY, TPM_RETURNCMD, TPM_RIGHTBUTTON, TrackPopupMenuEx,
    UnhookWindowsHookEx, WH_MSGFILTER, WM_CHAR, WM_NULL, WS_EX_TOOLWINDOW, WS_POPUP,
};
use windows::core::{
    BOOL, BSTR, GUID, HSTRING, IUnknown, Interface, PCWSTR, Ref, Result, implement, w,
};

use phimmoc_config::ToggleKey;
use phimmoc_engine::{InputMethod, ToneStyle};

use crate::icon::make_icon;
use crate::service::{
    Shared, choose_input_method, choose_tone_style, choose_use_macros, input_method, rescue_key,
    show_mode, toggle_by_hand, toggle_mode, tone_style, uses_macros,
};
use crate::thread::ThreadBound;
use crate::trace::trace;
use crate::{CLSID_PHIMMOC, guard, launch, rescue};

/// Mã duy nhất cho sink của khay ngôn ngữ (mỗi nút chỉ nhận một sink).
const SINK_COOKIE: u32 = 1;

#[implement(ITfLangBarItemButton, ITfSource)]
pub(crate) struct LangBarButton {
    state: ThreadBound<Shared>,
}

impl LangBarButton {
    pub(crate) fn create(state: &Shared) -> ITfLangBarItemButton {
        Self {
            state: ThreadBound::new(state.clone()),
        }
        .into()
    }
}

/// Chữ ngắn của chế độ hiện tại.
pub(crate) fn label(english: bool) -> &'static str {
    if english { "E" } else { "V" }
}

/// Các mục chọn kiểu gõ trong menu: (mã mục, kiểu gõ, tên).
const METHODS: [(u32, InputMethod, &str); 3] = [
    (1, InputMethod::Telex, "Telex"),
    (
        2,
        InputMethod::SimpleTelex,
        "Telex đơn giản (w không thành ư)",
    ),
    (3, InputMethod::Vni, "VNI"),
];
/// Mã mục "Tiếng Việt" (bật/tắt, như phím tắt).
const MENU_VIETNAMESE: u32 = 10;
/// Mã mục đặt dấu thanh kiểu cũ (bật/tắt).
const MENU_OLD_TONE: u32 = 20;
const OLD_TONE_TEXT: &str = "Đặt dấu kiểu cũ (òa, úy)";
/// Mã mục chữa câu vừa gõ, như bấm phím đổi V/E hai lần liền.
const MENU_RESCUE: u32 = 11;
/// Mã mục bật/tắt gõ tắt.
const MENU_USE_MACROS: u32 = 21;
const USE_MACROS_TEXT: &str = "Dùng gõ tắt";
/// Mã mục mở cửa sổ chuyển mã, cửa sổ cài đặt, cửa sổ giới thiệu; chỉ có khi chương trình cài đặt nằm cạnh DLL.
const MENU_CONVERT: u32 = 31;
const MENU_SETTINGS: u32 = 30;
const MENU_ABOUT: u32 = 32;
const WINDOWS: [(u32, &str); 3] = [
    (MENU_CONVERT, "Chuyển mã văn bản cũ…"),
    (MENU_SETTINGS, "Gõ tắt và cài đặt…"),
    (MENU_ABOUT, "Giới thiệu…"),
];

pub(crate) fn method_name(method: InputMethod) -> &'static str {
    match method {
        InputMethod::Telex => "Telex",
        InputMethod::SimpleTelex => "Telex đơn giản",
        InputMethod::Vni => "VNI",
    }
}

/// Mục "Tiếng Việt" trong menu, kèm phím tắt đang chọn.
fn vietnamese_text(key: ToggleKey) -> String {
    match key.name() {
        Some(key) => format!("Tiếng Việt ({key})"),
        None => "Tiếng Việt".into(),
    }
}

/// Mục chữa câu, kèm cách làm bằng phím.
fn rescue_text(state: &Shared) -> String {
    let text = "Chữa câu vừa gõ";
    match rescue_key(state).map(|key| key.name()) {
        Some(Some(key)) => format!("{text} ({key} hai lần)"),
        Some(None) => format!("{text} (bấm đúp nút này)"),
        None => text.into(),
    }
}

fn tooltip(english: bool, method: InputMethod, key: ToggleKey) -> String {
    let key = key.name().unwrap_or_else(|| "bấm nút này".into());
    if english {
        format!("Phím Mộc: tiếng Anh ({key} để đổi)")
    } else {
        format!(
            "Phím Mộc: tiếng Việt, {} ({key} để đổi, chuột phải để chọn kiểu gõ)",
            method_name(method)
        )
    }
}

/// Báo khay ngôn ngữ vẽ lại nút sau khi đổi chế độ.
pub(crate) fn notify(state: &Shared) {
    let sink = state.borrow().langbar_sink.clone();
    if let Some(sink) = sink {
        // Khay ngôn ngữ đã đóng thì thôi, không ảnh hưởng việc gõ.
        let _ = unsafe { sink.OnUpdate(TF_LBI_ICON | TF_LBI_TEXT | TF_LBI_TOOLTIP) };
    }
}

impl ITfLangBarItem_Impl for LangBarButton_Impl {
    fn GetInfo(&self, pinfo: *mut TF_LANGBARITEMINFO) -> Result<()> {
        guard(|| {
            if pinfo.is_null() {
                return Err(E_INVALIDARG.into());
            }
            let mut description = [0u16; 32];
            for (slot, unit) in description
                .iter_mut()
                .take(31)
                .zip("Phím Mộc: Việt / Anh".encode_utf16())
            {
                *slot = unit;
            }
            let info = TF_LANGBARITEMINFO {
                clsidService: CLSID_PHIMMOC,
                guidItem: GUID_LBI_INPUTMODE,
                dwStyle: TF_LBI_STYLE_BTN_BUTTON | TF_LBI_STYLE_BTN_MENU,
                ulSort: 0,
                szDescription: description,
            };
            // SAFETY: con trỏ khác null, TSF cấp vùng nhớ cho một TF_LANGBARITEMINFO.
            unsafe { pinfo.write(info) };
            Ok(())
        })
    }

    fn GetStatus(&self) -> Result<u32> {
        Ok(0)
    }

    fn Show(&self, _show: BOOL) -> Result<()> {
        Ok(())
    }

    fn GetTooltipString(&self) -> Result<BSTR> {
        guard(|| {
            let state = self.state.get()?;
            let english = state.borrow().english;
            Ok(BSTR::from(tooltip(
                english,
                input_method(state),
                state.borrow().toggle_key,
            )))
        })
    }
}

impl ITfLangBarItemButton_Impl for LangBarButton_Impl {
    fn OnClick(&self, click: TfLBIClick, pt: &POINT, _area: *const RECT) -> Result<()> {
        trace!("LangBar OnClick {}", click.0);
        guard(|| {
            // Giữ riêng một bản: lúc menu đang mở, nút này có thể bị gỡ khỏi khay.
            let state = &self.state.get()?.clone();
            if click == TF_LBI_CLK_LEFT {
                toggle_by_hand(state, None);
            } else if click == TF_LBI_CLK_RIGHT {
                // Khay ngôn ngữ của Windows 8+ không gọi InitMenu: tự hiện menu.
                if let Some(id) = popup_menu(state, *pt) {
                    menu_command(state, id);
                }
            }
            Ok(())
        })
    }

    fn InitMenu(&self, menu: Ref<ITfMenu>) -> Result<()> {
        trace!("LangBar InitMenu");
        guard(|| {
            let menu = menu.ok()?;
            let state = self.state.get()?;
            let current = input_method(state);
            let english = state.borrow().english;
            let add = |id: u32, flags: u32, text: &str| {
                let text: Vec<u16> = text.encode_utf16().collect();
                unsafe {
                    menu.AddMenuItem(
                        id,
                        flags,
                        Default::default(),
                        Default::default(),
                        &text,
                        std::ptr::null_mut(),
                    )
                }
            };
            for (id, method, name) in METHODS {
                let flags = if method == current {
                    TF_LBMENUF_RADIOCHECKED
                } else {
                    0
                };
                add(id, flags, name)?;
            }
            add(0, TF_LBMENUF_SEPARATOR, "")?;
            let flags = if tone_style(state) == ToneStyle::Old {
                TF_LBMENUF_CHECKED
            } else {
                0
            };
            add(MENU_OLD_TONE, flags, OLD_TONE_TEXT)?;
            let flags = if uses_macros(state) {
                TF_LBMENUF_CHECKED
            } else {
                0
            };
            add(MENU_USE_MACROS, flags, USE_MACROS_TEXT)?;
            let flags = if english { 0 } else { TF_LBMENUF_CHECKED };
            let key = state.borrow().toggle_key;
            add(MENU_VIETNAMESE, flags, &vietnamese_text(key))?;
            add(MENU_RESCUE, 0, &rescue_text(state))?;
            if launch::settings_path().is_some() {
                add(0, TF_LBMENUF_SEPARATOR, "")?;
                for (id, text) in WINDOWS {
                    add(id, 0, text)?;
                }
            }
            Ok(())
        })
    }

    fn OnMenuSelect(&self, id: u32) -> Result<()> {
        guard(|| {
            menu_command(self.state.get()?, id);
            Ok(())
        })
    }

    fn GetIcon(&self) -> Result<HICON> {
        guard(|| {
            let english = self.state.get()?.borrow().english;
            make_icon(english)
        })
    }

    fn GetText(&self) -> Result<BSTR> {
        guard(|| {
            let english = self.state.get()?.borrow().english;
            Ok(BSTR::from(label(english)))
        })
    }
}

impl ITfSource_Impl for LangBarButton_Impl {
    fn AdviseSink(&self, riid: *const GUID, punk: Ref<IUnknown>) -> Result<u32> {
        guard(|| {
            // SAFETY: TSF truyền con trỏ tới IID hợp lệ; vẫn kiểm tra null.
            if riid.is_null() || unsafe { *riid } != ITfLangBarItemSink::IID {
                return Err(CONNECT_E_CANNOTCONNECT.into());
            }
            let sink: ITfLangBarItemSink = punk.ok()?.cast()?;
            let mut s = self.state.get()?.borrow_mut();
            if s.langbar_sink.is_some() {
                return Err(CONNECT_E_ADVISELIMIT.into());
            }
            s.langbar_sink = Some(sink);
            Ok(SINK_COOKIE)
        })
    }

    fn UnadviseSink(&self, cookie: u32) -> Result<()> {
        guard(|| {
            if cookie != SINK_COOKIE {
                return Err(CONNECT_E_NOCONNECTION.into());
            }
            // Sink đã được bỏ (text service đang tắt) cũng coi là ngắt thành công.
            let sink = self.state.get()?.borrow_mut().langbar_sink.take();
            drop(sink);
            Ok(())
        })
    }
}

/// Làm theo mục menu `id` (dùng chung cho menu Win32 và ITfMenu).
fn menu_command(state: &Shared, id: u32) {
    if id == MENU_VIETNAMESE {
        toggle_mode(state, None);
    } else if id == MENU_RESCUE {
        if rescue::run(state, None) {
            show_mode(state);
        }
    } else if id == MENU_SETTINGS {
        launch::open_settings("");
    } else if id == MENU_CONVERT {
        launch::open_settings("--convert");
    } else if id == MENU_ABOUT {
        launch::open_settings("--about");
    } else if id == MENU_OLD_TONE {
        let style = match tone_style(state) {
            ToneStyle::Old => ToneStyle::Modern,
            ToneStyle::Modern => ToneStyle::Old,
        };
        choose_tone_style(state, style);
    } else if id == MENU_USE_MACROS {
        choose_use_macros(state, !uses_macros(state));
    } else if let Some(&(_, method, _)) = METHODS.iter().find(|(i, _, _)| *i == id) {
        choose_input_method(state, method);
        notify(state);
    }
}

thread_local! {
    /// Cửa sổ chủ của menu đang mở.
    static MENU_OWNER: Cell<HWND> = const { Cell::new(HWND(std::ptr::null_mut())) };
}

/// Giao chữ của ứng dụng cho đúng ô của nó trong lúc menu đang mở.
///
/// Mở menu lúc đang gõ dở thì từ ấy được chốt, và ở ô kiểu cũ từng chữ thành một `WM_CHAR` nằm chờ.
/// Vòng lặp của menu nhận mọi `WM_CHAR` của luồng làm phím chọn mục: chữ `v` của "việt" chọn luôn
/// "VNI" rồi đóng menu.
struct AppCharacters(Option<HHOOK>);

impl AppCharacters {
    fn new(owner: HWND) -> Self {
        MENU_OWNER.set(owner);
        let thread = unsafe { GetCurrentThreadId() };
        Self(unsafe { SetWindowsHookExW(WH_MSGFILTER, Some(menu_filter), None, thread) }.ok())
    }
}

impl Drop for AppCharacters {
    fn drop(&mut self) {
        if let Some(hook) = self.0 {
            let _ = unsafe { UnhookWindowsHookEx(hook) };
        }
    }
}

unsafe extern "system" fn menu_filter(code: i32, w: WPARAM, l: LPARAM) -> LRESULT {
    // SAFETY: với mã không âm, Windows đưa vào một MSG hợp lệ; vẫn kiểm tra null.
    if code >= 0
        && let Some(msg) = unsafe { (l.0 as *const MSG).as_ref() }
        && msg.message == WM_CHAR
        && msg.hwnd != MENU_OWNER.get()
    {
        let msg = *msg;
        unsafe { DispatchMessageW(&msg) };
        return LRESULT(1);
    }
    unsafe { CallNextHookEx(None, code, w, l) }
}

/// Khay ngôn ngữ đưa toạ độ theo điểm ảnh thật. Ứng dụng không biết phóng to màn hình lại hiểu toạ độ
/// theo mức 100%: menu hiện sai chỗ, có khi ngay dưới con trỏ, nên vừa nhả chuột phải đã chọn nhầm một
/// kiểu gõ. Vì thế luồng này dùng điểm ảnh thật trong lúc mở menu.
struct RealPixels(DPI_AWARENESS_CONTEXT);

impl RealPixels {
    fn new() -> Self {
        Self(unsafe { SetThreadDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2) })
    }
}

impl Drop for RealPixels {
    fn drop(&mut self) {
        // Rỗng nghĩa là lúc đầu không đổi được.
        if !self.0.0.is_null() {
            unsafe { SetThreadDpiAwarenessContext(self.0) };
        }
    }
}

/// Hiện menu chuột phải tại `pt` (toạ độ màn hình) và chờ người dùng chọn; trả về mã mục
/// đã chọn. Menu cần một cửa sổ chủ trong luồng này: dùng cửa sổ ẩn tạm thời, xong thì
/// huỷ và trả focus về cửa sổ trước đó (ô đang gõ của ứng dụng).
fn popup_menu(state: &Shared, pt: POINT) -> Option<u32> {
    let current = input_method(state);
    let english = state.borrow().english;
    let _real_pixels = RealPixels::new();
    unsafe {
        let menu = CreatePopupMenu().ok()?;
        for (id, method, name) in METHODS {
            let text = HSTRING::from(name);
            let _ = AppendMenuW(menu, MF_STRING, id as usize, &text);
            if method == current {
                let _ = CheckMenuRadioItem(menu, METHODS[0].0, METHODS[2].0, id, MF_BYCOMMAND.0);
            }
        }
        let _ = AppendMenuW(menu, MF_SEPARATOR, 0, PCWSTR::null());
        let flags = if tone_style(state) == ToneStyle::Old {
            MF_STRING | MF_CHECKED
        } else {
            MF_STRING
        };
        let _ = AppendMenuW(
            menu,
            flags,
            MENU_OLD_TONE as usize,
            &HSTRING::from(OLD_TONE_TEXT),
        );
        let flags = if uses_macros(state) {
            MF_STRING | MF_CHECKED
        } else {
            MF_STRING
        };
        let _ = AppendMenuW(
            menu,
            flags,
            MENU_USE_MACROS as usize,
            &HSTRING::from(USE_MACROS_TEXT),
        );
        let flags = if english {
            MF_STRING
        } else {
            MF_STRING | MF_CHECKED
        };
        let _ = AppendMenuW(
            menu,
            flags,
            MENU_VIETNAMESE as usize,
            &HSTRING::from(vietnamese_text(state.borrow().toggle_key)),
        );
        let _ = AppendMenuW(
            menu,
            MF_STRING,
            MENU_RESCUE as usize,
            &HSTRING::from(rescue_text(state)),
        );
        if launch::settings_path().is_some() {
            let _ = AppendMenuW(menu, MF_SEPARATOR, 0, PCWSTR::null());
            for (id, text) in WINDOWS {
                let _ = AppendMenuW(menu, MF_STRING, id as usize, &HSTRING::from(text));
            }
        }
        let previous = GetForegroundWindow();
        let owner = CreateWindowExW(
            WS_EX_TOOLWINDOW,
            w!("Static"),
            PCWSTR::null(),
            WS_POPUP,
            pt.x,
            pt.y,
            0,
            0,
            None,
            None,
            None,
            None,
        );
        let chosen = match owner {
            Ok(owner) => {
                // Không có cửa sổ chủ ở tiền cảnh thì menu không tự đóng khi click ra ngoài.
                let _ = SetForegroundWindow(owner);
                let characters = AppCharacters::new(owner);
                let cmd = TrackPopupMenuEx(
                    menu,
                    (TPM_RETURNCMD | TPM_NONOTIFY | TPM_RIGHTBUTTON | TPM_BOTTOMALIGN).0,
                    pt.x,
                    pt.y,
                    owner,
                    None,
                );
                drop(characters);
                let _ = PostMessageW(Some(owner), WM_NULL, WPARAM(0), LPARAM(0));
                let _ = DestroyWindow(owner);
                cmd.0 as u32
            }
            Err(_) => 0,
        };
        let _ = DestroyMenu(menu);
        if !previous.is_invalid() {
            let _ = SetForegroundWindow(previous);
        }
        trace!("LangBar menu chọn {chosen}");
        (chosen != 0).then_some(chosen)
    }
}
