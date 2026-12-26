//! Cửa sổ cài đặt Phím Mộc (mở từ menu chuột phải của nút V/E).
//!
//! Mọi thay đổi được lưu ngay; ứng dụng khác dùng theo khi được focus lại.
//!
//! Dòng lệnh:
//! - `--convert`: mở cửa sổ chuyển mã ([`convert`]).
//! - `--about`: mở cửa sổ giới thiệu ([`about`]).
//! - `--quick`: mở ô gõ nhanh ([`quick`]).
//! - `--user-default`: chương trình tự gọi mình khi sửa bàn phím ([`doctor`]).
//! - `--sign-in`: chạy suốt phiên để nhớ và trả lại bàn phím đang chọn, không mở cửa sổ (tác vụ của
//!   Windows gọi); `--keep-choice`: như vậy, bộ cài gọi ngay sau khi cài.
//! - `--set Tên=số`, `--app tên.exe 0|1`: chỉ lưu một cài đặt, hoặc chế độ V/E của một ứng
//!   dụng, rồi thoát. Bộ gõ trong ứng dụng đóng gói (MSIX) nhờ vậy vì registry của ứng dụng đó
//!   là bản sao riêng.

#![windows_subsystem = "windows"]

mod about;
mod convert;
mod doctor;
mod quick;
mod transfer;

use std::cell::RefCell;
use std::process::ExitCode;

use phimmoc_config::{self as config, ToggleKey};
use phimmoc_engine::{InputMethod, MAX_MACRO_NAME, MAX_MACRO_TEXT, MacroError, Macros, ToneStyle};
use windows::Win32::Foundation::{
    COLORREF, CloseHandle, HINSTANCE, HWND, LPARAM, LRESULT, RECT, WPARAM,
};
use windows::Win32::Graphics::Gdi::{
    COLOR_WINDOW, CreateFontIndirectW, GetSysColorBrush, HBRUSH, HDC, HFONT, InvalidateRect,
    LOGFONTW, SetBkColor,
};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Threading::{
    OpenProcess, PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION, QueryFullProcessImageNameW,
};
use windows::Win32::UI::Controls::{
    BST_CHECKED, BST_UNCHECKED, EM_SETLIMITTEXT, ICC_LISTVIEW_CLASSES, ICC_STANDARD_CLASSES,
    INITCOMMONCONTROLSEX, InitCommonControlsEx, LIST_VIEW_ITEM_STATE_FLAGS, LVCF_TEXT, LVCF_WIDTH,
    LVCOLUMNW, LVIF_TEXT, LVIS_FOCUSED, LVIS_SELECTED, LVITEMW, LVM_DELETEALLITEMS,
    LVM_ENSUREVISIBLE, LVM_GETNEXTITEM, LVM_INSERTCOLUMNW, LVM_INSERTITEMW,
    LVM_SETEXTENDEDLISTVIEWSTYLE, LVM_SETITEMSTATE, LVM_SETITEMTEXTW, LVN_ITEMCHANGED,
    LVNI_SELECTED, LVS_EX_DOUBLEBUFFER, LVS_EX_FULLROWSELECT, LVS_REPORT, LVS_SHOWSELALWAYS,
    LVS_SINGLESEL, NM_DBLCLK, NMHDR, NMLISTVIEW, SetWindowTheme, WC_LISTVIEWW,
};
use windows::Win32::UI::HiDpi::{AdjustWindowRectExForDpi, GetDpiForSystem};
use windows::Win32::UI::Input::KeyboardAndMouse::{EnableWindow, GetFocus, SetFocus};
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::{BOOL, HSTRING, PCWSTR, PWSTR, Result, w};

const CLASS: PCWSTR = w!("PhimMocSettings");
const TITLE: PCWSTR = w!("Cài đặt Phím Mộc");

/// Enter bấm nút này, Esc đóng cửa sổ (quy ước của `IsDialogMessageW`).
const ID_ADD: i32 = IDOK.0;
const ID_CLOSE: i32 = IDCANCEL.0;
const ID_METHOD: i32 = 100; // 100, 101, 102 theo thứ tự `METHODS`
const ID_OLD_TONE: i32 = 110;
const ID_SPELL: i32 = 111;
const ID_TOGGLE: i32 = 112;
const ID_LIST: i32 = 120;
const ID_NAME: i32 = 121;
const ID_TEXT: i32 = 122;
const ID_DELETE: i32 = 123;
const ID_IMPORT: i32 = 124;
const ID_EXPORT: i32 = 125;
const ID_APPS: i32 = 130;
const ID_APP: i32 = 131;
const ID_APP_ADD: i32 = 132;
const ID_APP_SWITCH: i32 = 133;
const ID_APP_FORGET: i32 = 134;
const ID_CHECK: i32 = 140;
const ID_ABOUT: i32 = 141;
const ID_PASSWORD: i32 = 113;
const ID_BRACKET: i32 = 114;
const ID_QUICK: i32 = 115;
const ID_ESC: i32 = 116;
const ID_USE_MACROS: i32 = 117;
const ID_RESCUE: i32 = 118;
const ID_SHOW_MODE: i32 = 119;

const METHODS: [(InputMethod, &str); 3] = [
    (InputMethod::Telex, "&Telex"),
    (
        InputMethod::SimpleTelex,
        "Telex đơ&n giản (w không thành ư)",
    ),
    (InputMethod::Vni, "&VNI"),
];

thread_local! {
    /// Bảng gõ tắt đang hiện, cùng thứ tự với danh sách trên cửa sổ.
    static SHOWN: RefCell<Macros> = RefCell::default();
    /// Chế độ các ứng dụng đang hiện, cùng thứ tự với danh sách trên cửa sổ.
    static APPS: RefCell<Vec<(String, bool)>> = RefCell::default();
}

fn item(window: HWND, id: i32) -> HWND {
    unsafe { GetDlgItem(Some(window), id) }.unwrap_or_default()
}

fn send(hwnd: HWND, msg: u32, w: usize, l: isize) -> isize {
    unsafe { SendMessageW(hwnd, msg, Some(WPARAM(w)), Some(LPARAM(l))) }.0
}

fn text_of(hwnd: HWND) -> String {
    let len = unsafe { GetWindowTextLengthW(hwnd) }.max(0) as usize;
    let mut buf = vec![0u16; len + 1];
    let n = unsafe { GetWindowTextW(hwnd, &mut buf) }.max(0) as usize;
    String::from_utf16_lossy(buf.get(..n).unwrap_or_default())
}

fn set_text(hwnd: HWND, text: &str) {
    let _ = unsafe { SetWindowTextW(hwnd, &HSTRING::from(text)) };
}

fn set_check(window: HWND, id: i32, on: bool) {
    let state = if on { BST_CHECKED } else { BST_UNCHECKED };
    send(item(window, id), BM_SETCHECK, state.0 as usize, 0);
}

fn is_checked(window: HWND, id: i32) -> bool {
    send(item(window, id), BM_GETCHECK, 0, 0) == BST_CHECKED.0 as isize
}

fn warn(window: HWND, text: &str) {
    unsafe { MessageBoxW(Some(window), &HSTRING::from(text), TITLE, MB_ICONWARNING) };
}

/// Báo lỗi nếu không lưu được; trả về `true` nếu đã lưu.
fn saved(window: HWND, result: config::Result<()>) -> bool {
    if let Err(e) = &result {
        warn(window, &format!("Không lưu được cài đặt.\n\n{e}"));
    }
    result.is_ok()
}

/// Tuỳ chọn dấu ngoặc chỉ có nghĩa với Telex.
fn allow_bracket(window: HWND) {
    let telex = config::Config::open().input_method() != InputMethod::Vni;
    let _ = unsafe { EnableWindow(item(window, ID_BRACKET), telex) };
}

/// Hiện lại các lựa chọn theo registry (có thể vừa đổi bằng menu của nút V/E).
fn load_options(window: HWND) {
    let saved = config::Config::open();
    let current = saved.input_method();
    for (id, (method, _)) in (ID_METHOD..).zip(METHODS) {
        set_check(window, id, method == current);
    }
    set_check(window, ID_OLD_TONE, saved.tone_style() == ToneStyle::Old);
    set_check(window, ID_SPELL, saved.spell_check());
    set_check(window, ID_BRACKET, saved.bracket_vowels());
    allow_bracket(window);
    set_check(window, ID_QUICK, saved.quick_consonants());
    set_check(window, ID_ESC, saved.esc_undoes_marks());
    set_check(window, ID_USE_MACROS, saved.use_macros());
    set_check(window, ID_RESCUE, saved.twice_rescues());
    set_check(window, ID_SHOW_MODE, saved.show_mode_at_caret());
    set_check(window, ID_PASSWORD, !saved.vietnamese_in_password());
    let (_, row) = config::toggle_setting(saved.toggle_key());
    send(item(window, ID_TOGGLE), CB_SETCURSEL, row as usize, 0);
}

/// Điền lại một danh sách hai cột, chọn dòng `chosen`.
fn fill_list<'a>(
    list: HWND,
    rows: impl Iterator<Item = (&'a str, &'a str)>,
    chosen: Option<usize>,
) {
    // Bảng vài nghìn mục mà vẽ lại sau từng dòng thì cửa sổ đứng hình.
    send(list, WM_SETREDRAW, 0, 0);
    send(list, LVM_DELETEALLITEMS, 0, 0);
    for (row, (first, second)) in rows.enumerate() {
        for (column, value) in [first, second].into_iter().enumerate() {
            let mut value: Vec<u16> = value.encode_utf16().chain([0]).collect();
            let cell = LVITEMW {
                mask: LVIF_TEXT,
                iItem: row as i32,
                iSubItem: column as i32,
                pszText: PWSTR(value.as_mut_ptr()),
                ..Default::default()
            };
            let (msg, w) = if column == 0 {
                (LVM_INSERTITEMW, 0)
            } else {
                (LVM_SETITEMTEXTW, row)
            };
            send(list, msg, w, &raw const cell as isize);
        }
    }
    if let Some(row) = chosen {
        let chosen = LIST_VIEW_ITEM_STATE_FLAGS(LVIS_SELECTED.0 | LVIS_FOCUSED.0);
        let state = LVITEMW {
            state: chosen,
            stateMask: chosen,
            ..Default::default()
        };
        send(list, LVM_SETITEMSTATE, row, &raw const state as isize);
        send(list, LVM_ENSUREVISIBLE, row, 0);
    }
    send(list, WM_SETREDRAW, 1, 0);
    let _ = unsafe { InvalidateRect(Some(list), None, true) };
}

fn selected_row(list: HWND) -> Option<usize> {
    let row = send(list, LVM_GETNEXTITEM, usize::MAX, LVNI_SELECTED as isize);
    usize::try_from(row).ok()
}

/// Đọc lại bảng gõ tắt.
fn load_macros(window: HWND) {
    let table = config::macros();
    fill_list(item(window, ID_LIST), table.iter(), None);
    SHOWN.set(table);
    selection_changed(window);
}

/// Đọc lại chế độ các ứng dụng (có thể vừa đổi bằng Ctrl+Shift); chọn `select` nếu có.
fn load_apps(window: HWND, select: Option<&str>) {
    let apps = config::app_modes();
    let rows = apps.iter().map(|(name, english)| {
        let mode = if *english {
            "E – tiếng Anh"
        } else {
            "V – tiếng Việt"
        };
        (name.as_str(), mode)
    });
    let chosen = apps.iter().position(|(name, _)| select == Some(name));
    fill_list(item(window, ID_APPS), rows, chosen);
    APPS.set(apps);
    app_selection_changed(window);
}

fn selected_app(window: HWND) -> Option<(String, bool)> {
    let row = selected_row(item(window, ID_APPS))?;
    APPS.with_borrow(|apps| apps.get(row).cloned())
}

fn app_selection_changed(window: HWND) {
    let chosen = selected_app(window).is_some();
    for id in [ID_APP_SWITCH, ID_APP_FORGET] {
        let _ = unsafe { EnableWindow(item(window, id), chosen) };
    }
}

fn save_app(window: HWND, app: &str, english: bool) -> bool {
    let done = saved(window, config::save_app_mode(app, english));
    if done {
        load_apps(window, Some(app));
    }
    done
}

fn add_app(window: HWND) {
    match config::parse_app(&text_of(item(window, ID_APP))) {
        // Ứng dụng lạ vốn đã bắt đầu bằng V, nên thêm vào bảng là để dùng E.
        Some(app) => {
            if save_app(window, &app, true) {
                set_text(item(window, ID_APP), "");
            }
        }
        None => warn(
            window,
            "Hãy chọn ứng dụng đang mở trong danh sách, hoặc nhập tên file chạy của nó. Ví dụ: code.exe",
        ),
    }
    let _ = unsafe { SetFocus(Some(item(window, ID_APP))) };
}

fn switch_app(window: HWND) {
    if let Some((app, english)) = selected_app(window) {
        save_app(window, &app, !english);
    }
}

fn forget_app(window: HWND) {
    if let Some((app, _)) = selected_app(window) {
        if saved(window, config::forget_app(&app)) {
            load_apps(window, None);
            let _ = unsafe { SetFocus(Some(item(window, ID_APPS))) };
        }
    }
}

/// Tên file chạy của các ứng dụng đang có cửa sổ, cho danh sách thả xuống.
fn running_apps() -> Vec<String> {
    extern "system" fn each(window: HWND, found: LPARAM) -> BOOL {
        unsafe {
            if IsWindowVisible(window).as_bool() && GetWindowTextLengthW(window) > 0 {
                // SAFETY: `found` là con trỏ tới `apps` bên dưới, còn sống suốt EnumWindows.
                let apps = &mut *(found.0 as *mut Vec<String>);
                apps.extend(app_of(window));
            }
        }
        true.into()
    }
    let mut apps: Vec<String> = Vec::new();
    let _ = unsafe { EnumWindows(Some(each), LPARAM(&raw mut apps as isize)) };
    apps.sort();
    apps.dedup();
    apps.retain(|app| Some(app.as_str()) != config::app_name());
    apps
}

fn app_of(window: HWND) -> Option<String> {
    let mut pid = 0;
    let mut path = [0u16; 1024];
    let mut len = path.len() as u32;
    unsafe {
        GetWindowThreadProcessId(window, Some(&mut pid));
        let process = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid).ok()?;
        let read = QueryFullProcessImageNameW(
            process,
            PROCESS_NAME_WIN32,
            PWSTR(path.as_mut_ptr()),
            &mut len,
        );
        let _ = CloseHandle(process);
        read.ok()?;
    }
    config::parse_app(&String::from_utf16_lossy(path.get(..len as usize)?))
}

fn fill_running_apps(window: HWND) {
    let combo = item(window, ID_APP);
    // Xoá các mục cũ mà không đụng chữ đang nhập.
    while send(combo, CB_GETCOUNT, 0, 0) > 0 {
        send(combo, CB_DELETESTRING, 0, 0);
    }
    for app in running_apps() {
        let text = HSTRING::from(app);
        send(combo, CB_ADDSTRING, 0, text.as_ptr() as isize);
    }
}

fn selected(window: HWND) -> Option<(String, String)> {
    let row = selected_row(item(window, ID_LIST))?;
    SHOWN.with_borrow(|m| {
        m.iter()
            .nth(row)
            .map(|(k, v)| (k.to_string(), v.to_string()))
    })
}

fn selection_changed(window: HWND) {
    let chosen = selected(window);
    let _ = unsafe { EnableWindow(item(window, ID_DELETE), chosen.is_some()) };
    if let Some((name, text)) = chosen {
        set_text(item(window, ID_NAME), &name);
        set_text(item(window, ID_TEXT), &text);
    }
}

fn focus(window: HWND, id: i32) {
    let field = item(window, id);
    let _ = unsafe { SetFocus(Some(field)) };
    send(field, windows::Win32::UI::Controls::EM_SETSEL, 0, -1);
}

fn add_macro(window: HWND) {
    let text = text_of(item(window, ID_TEXT));
    match Macros::default().insert(&text_of(item(window, ID_NAME)), &text) {
        Ok(name) => {
            if saved(window, config::save_macro(&name, text.trim())) {
                load_macros(window);
                set_text(item(window, ID_NAME), "");
                set_text(item(window, ID_TEXT), "");
                focus(window, ID_NAME);
            }
        }
        Err(MacroError::Name) => {
            warn(
                window,
                &format!(
                    "Chữ tắt phải viết liền, tối đa {MAX_MACRO_NAME} ký tự, không có dấu hai chấm ở giữa và không bắt đầu bằng dấu chấm phẩy. Ví dụ: ko, đc, g.h, ->."
                ),
            );
            focus(window, ID_NAME);
        }
        Err(MacroError::Text) => {
            warn(window, "Hãy nhập nội dung sẽ hiện ra khi gõ tắt.");
            focus(window, ID_TEXT);
        }
    }
}

fn delete_macro(window: HWND) {
    let Some((name, _)) = selected(window) else {
        return;
    };
    if saved(window, config::delete_macro(&name)) {
        load_macros(window);
        // Để nguyên hai ô nhập: xoá nhầm thì bấm "Thêm" là có lại.
        focus(window, ID_NAME);
    }
}

fn typing_app(window: HWND) -> bool {
    let combo = item(window, ID_APP);
    let focused = unsafe { GetFocus() };
    focused == combo || unsafe { IsChild(combo, focused) }.as_bool()
}

/// Mỗi cửa sổ là một tiến trình riêng, như khi mở từ menu của nút V/E.
fn open_about(window: HWND) {
    let opened = std::env::current_exe()
        .and_then(|exe| std::process::Command::new(exe).arg("--about").spawn());
    if let Err(e) = opened {
        warn(window, &format!("Không mở được cửa sổ giới thiệu.\n\n{e}"));
    }
}

fn command(window: HWND, id: i32, code: u32) {
    if id == ID_APP && code == CBN_DROPDOWN {
        fill_running_apps(window);
    }
    if id == ID_TOGGLE && code == CBN_SELCHANGE {
        let row = send(item(window, ID_TOGGLE), CB_GETCURSEL, 0, 0);
        let key = usize::try_from(row)
            .ok()
            .and_then(|r| ToggleKey::ALL.get(r));
        if let Some(&key) = key {
            saved(window, config::save(config::toggle_setting(key)));
        }
    }
    if code != BN_CLICKED || id == ID_APP || id == ID_TOGGLE {
        return;
    }
    match id {
        // Enter khi đang nhập tên ứng dụng: thêm ứng dụng chứ không phải gõ tắt.
        ID_ADD if typing_app(window) => add_app(window),
        ID_ADD => add_macro(window),
        ID_APP_ADD => add_app(window),
        ID_APP_SWITCH => switch_app(window),
        ID_APP_FORGET => forget_app(window),
        ID_CLOSE => {
            let _ = unsafe { DestroyWindow(window) };
        }
        ID_DELETE => delete_macro(window),
        ID_IMPORT => transfer::import(window),
        ID_EXPORT => transfer::export(window),
        ID_CHECK => doctor::run(window),
        ID_ABOUT => open_about(window),
        ID_OLD_TONE => {
            let style = if is_checked(window, id) {
                ToneStyle::Old
            } else {
                ToneStyle::Modern
            };
            saved(window, config::save(config::tone_setting(style)));
        }
        ID_SPELL => {
            let setting = config::spell_setting(is_checked(window, id));
            saved(window, config::save(setting));
        }
        ID_BRACKET => {
            let setting = config::bracket_setting(is_checked(window, id));
            saved(window, config::save(setting));
        }
        ID_QUICK => {
            let setting = config::quick_setting(is_checked(window, id));
            saved(window, config::save(setting));
        }
        ID_ESC => {
            let setting = config::esc_setting(is_checked(window, id));
            saved(window, config::save(setting));
        }
        ID_USE_MACROS => {
            let setting = config::use_macros_setting(is_checked(window, id));
            saved(window, config::save(setting));
        }
        ID_RESCUE => {
            let setting = config::rescue_setting(is_checked(window, id));
            saved(window, config::save(setting));
        }
        ID_SHOW_MODE => {
            let setting = config::show_mode_setting(is_checked(window, id));
            saved(window, config::save(setting));
        }
        ID_PASSWORD => {
            let setting = config::password_setting(!is_checked(window, id));
            saved(window, config::save(setting));
        }
        _ => {
            let index = usize::try_from(id - ID_METHOD).unwrap_or(usize::MAX);
            // Nút tròn cũng báo "click" khi chỉ nhận focus bằng phím Tab: chỉ lưu nút đang chọn.
            if let Some(&(method, _)) = METHODS.get(index).filter(|_| is_checked(window, id)) {
                saved(window, config::save(config::method_setting(method)));
                allow_bracket(window);
            }
        }
    }
}

extern "system" fn wndproc(window: HWND, msg: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    match msg {
        WM_COMMAND => {
            command(window, (w.0 & 0xffff) as i32, (w.0 >> 16) as u32);
            LRESULT(0)
        }
        WM_NOTIFY => {
            // SAFETY: với WM_NOTIFY, lParam luôn trỏ tới NMHDR; LVN_ITEMCHANGED thì là NMLISTVIEW.
            unsafe {
                let header = &*(l.0 as *const NMHDR);
                if header.code == LVN_ITEMCHANGED {
                    let change = &*(l.0 as *const NMLISTVIEW);
                    if (change.uNewState ^ change.uOldState) & LVIS_SELECTED.0 != 0 {
                        match header.idFrom as i32 {
                            ID_LIST => selection_changed(window),
                            ID_APPS => app_selection_changed(window),
                            _ => {}
                        }
                    }
                } else if header.code == NM_DBLCLK && header.idFrom as i32 == ID_APPS {
                    switch_app(window);
                }
            }
            LRESULT(0)
        }
        WM_ACTIVATE => {
            // Lần đầu các nút chưa được tạo: `item` trả về cửa sổ rỗng, không sao.
            if w.0 & 0xffff != WA_INACTIVE as usize {
                load_options(window);
                let chosen = selected_app(window).map(|(app, _)| app);
                load_apps(window, chosen.as_deref());
            }
            common_proc(window, msg, w, l)
        }
        _ => common_proc(window, msg, w, l),
    }
}

thread_local! {
    /// Ô đang nhập lúc rời cửa sổ.
    static LAST_FIELD: std::cell::Cell<HWND> = std::cell::Cell::default();
}

/// Phần giống nhau của mọi cửa sổ.
fn common_proc(window: HWND, msg: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    match msg {
        // Nhãn và nút trên nền trắng như mọi cửa sổ cài đặt của Windows.
        WM_CTLCOLORSTATIC | WM_CTLCOLORBTN => unsafe {
            SetBkColor(HDC(w.0 as _), COLORREF(GetSysColor(COLOR_WINDOW_INDEX)));
            LRESULT(GetSysColorBrush(COLOR_WINDOW).0 as isize)
        },
        // Windows không nhớ ô nào đang nhập: rời cửa sổ rồi quay lại thì chữ gõ rơi vào chính cửa
        // sổ, tức là mất.
        WM_ACTIVATE => {
            if w.0 & 0xffff == 0 {
                let field = unsafe { GetFocus() };
                if unsafe { IsChild(window, field) }.as_bool() {
                    LAST_FIELD.set(field);
                }
                return unsafe { DefWindowProcW(window, msg, w, l) };
            }
            let done = unsafe { DefWindowProcW(window, msg, w, l) };
            let field = LAST_FIELD.get();
            if unsafe { IsChild(window, field) }.as_bool() {
                let _ = unsafe { SetFocus(Some(field)) };
            }
            done
        }
        WM_DESTROY => {
            unsafe { PostQuitMessage(0) };
            LRESULT(0)
        }
        _ => unsafe { DefWindowProcW(window, msg, w, l) },
    }
}

const COLOR_WINDOW_INDEX: SYS_COLOR_INDEX = SYS_COLOR_INDEX(COLOR_WINDOW.0);
use windows::Win32::Graphics::Gdi::{GetSysColor, SYS_COLOR_INDEX};

/// Đặt các nút theo toạ độ ở mức phóng 100%, tự nhân theo DPI.
struct Builder {
    window: HWND,
    instance: HINSTANCE,
    font: HFONT,
    /// Kiểu chữ của `font`, để tạo cỡ khác.
    face: LOGFONTW,
    dpi: i32,
}

impl Builder {
    fn px(&self, v: i32) -> i32 {
        v * self.dpi / 96
    }

    fn add(
        &self,
        class: PCWSTR,
        text: &str,
        style: u32,
        id: i32,
        (x, y, width, height): (i32, i32, i32, i32),
    ) -> Result<HWND> {
        let edge = if class == w!("EDIT") || class == WC_LISTVIEWW {
            WS_EX_CLIENTEDGE
        } else {
            WINDOW_EX_STYLE::default()
        };
        let hwnd = unsafe {
            CreateWindowExW(
                edge,
                class,
                &HSTRING::from(text),
                WS_CHILD | WS_VISIBLE | WINDOW_STYLE(style),
                self.px(x),
                self.px(y),
                self.px(width),
                self.px(height),
                Some(self.window),
                Some(HMENU(id as usize as _)),
                Some(self.instance),
                None,
            )?
        };
        send(hwnd, WM_SETFONT, self.font.0 as usize, 1);
        Ok(hwnd)
    }

    /// Danh sách hai cột, chọn từng dòng.
    fn list(
        &self,
        name: &str,
        id: i32,
        place: (i32, i32, i32, i32),
        columns: [(&str, i32); 2],
    ) -> Result<()> {
        let style = LVS_REPORT | LVS_SINGLESEL | LVS_SHOWSELALWAYS | WS_TABSTOP.0;
        let list = self.add(WC_LISTVIEWW, name, style, id, place)?;
        let _ = unsafe { SetWindowTheme(list, w!("Explorer"), None) };
        let extended = LVS_EX_FULLROWSELECT | LVS_EX_DOUBLEBUFFER;
        send(list, LVM_SETEXTENDEDLISTVIEWSTYLE, 0, extended as isize);
        for (i, (title, width)) in columns.into_iter().enumerate() {
            let mut title: Vec<u16> = title.encode_utf16().chain([0]).collect();
            let column = LVCOLUMNW {
                mask: LVCF_TEXT | LVCF_WIDTH,
                cx: self.px(width),
                pszText: PWSTR(title.as_mut_ptr()),
                ..Default::default()
            };
            send(list, LVM_INSERTCOLUMNW, i, &raw const column as isize);
        }
        Ok(())
    }
}

/// Một cửa sổ của chương trình này.
struct View {
    class: PCWSTR,
    title: PCWSTR,
    /// Kích thước phần trong, ở mức phóng 100%.
    size: (i32, i32),
    /// Biểu tượng số mấy trong tài nguyên do `build.rs` nhúng.
    icon: usize,
    proc: extern "system" fn(HWND, u32, WPARAM, LPARAM) -> LRESULT,
    build: fn(&Builder) -> Result<()>,
    /// Điền nội dung sau khi mọi nút đã có.
    ready: fn(HWND),
}

const SETTINGS: View = View {
    class: CLASS,
    title: TITLE,
    size: (812, 636),
    icon: 1,
    proc: wndproc,
    build,
    ready: |window| {
        load_options(window);
        load_macros(window);
        load_apps(window, None);
        focus(window, ID_NAME);
    },
};

fn build(b: &Builder) -> Result<()> {
    let tab = WS_TABSTOP.0;
    let group = WS_GROUP.0;
    let (button, label, edit) = (w!("BUTTON"), w!("STATIC"), w!("EDIT"));

    b.add(button, "Kiểu gõ", BS_GROUPBOX as u32, -1, (16, 10, 448, 98))?;
    for (i, (_, text)) in METHODS.into_iter().enumerate() {
        let i = i as i32;
        let first = if i == 0 { group | tab } else { 0 };
        let style = BS_AUTORADIOBUTTON as u32 | first;
        b.add(
            button,
            text,
            style,
            ID_METHOD + i,
            // Chừa chỗ bên phải hàng Telex và VNI cho hai tuỳ chọn.
            (30, 32 + 23 * i, if i == 1 { 420 } else { 120 }, 21),
        )?;
    }
    let check = BS_AUTOCHECKBOX as u32 | tab | group;
    b.add(
        button,
        "Phím [ ra &ơ, phím ] ra ư",
        check,
        ID_BRACKET,
        (250, 32, 206, 21),
    )?;
    b.add(
        button,
        "Gõ nhanh phụ &âm (cc → ch)",
        check,
        ID_QUICK,
        (250, 78, 206, 21),
    )?;
    b.add(
        button,
        "Đặt dấu kiểu &cũ (òa, úy thay vì oà, uý)",
        check,
        ID_OLD_TONE,
        (30, 118, 420, 21),
    )?;
    b.add(
        button,
        "&Kiểm tra chính tả (từ không phải tiếng Việt thì giữ nguyên phím đã gõ)",
        check,
        ID_SPELL,
        (30, 142, 434, 21),
    )?;

    b.add(
        button,
        "Không gõ tiếng Việt t&rong ô mật khẩu",
        check,
        ID_PASSWORD,
        (30, 166, 420, 21),
    )?;
    b.add(
        button,
        "Phím E&sc trả lại các phím đã gõ của từ (tét → test)",
        check,
        ID_ESC,
        (30, 190, 420, 21),
    )?;

    b.add(label, "&Phím tắt đổi V/E:", 0, -1, (30, 219, 112, 18))?;
    let toggle = b.add(
        w!("COMBOBOX"),
        "",
        CBS_DROPDOWNLIST as u32 | WS_VSCROLL.0 | tab,
        ID_TOGGLE,
        (146, 215, 304, 200),
    )?;
    for key in ToggleKey::ALL {
        let text = HSTRING::from(match key {
            ToggleKey::CtrlShift => "Ctrl+Shift (bấm rồi thả)",
            ToggleKey::CtrlSpace => "Ctrl+Space",
            ToggleKey::Off => "Không dùng, chỉ bấm nút V/E",
        });
        send(toggle, CB_ADDSTRING, 0, text.as_ptr() as isize);
    }

    b.add(
        button,
        "Bấm phím hay nút V/E hai lần liền: chữa câu v&ừa gõ sai chế độ",
        check,
        ID_RESCUE,
        (30, 244, 420, 21),
    )?;
    b.add(
        button,
        "Đổi V/E thì hiện phím gỗ V/E cạnh c&on trỏ",
        check,
        ID_SHOW_MODE,
        (30, 268, 420, 21),
    )?;

    b.add(
        button,
        "Gõ tắt",
        BS_GROUPBOX as u32 | group,
        -1,
        (16, 296, 448, 290),
    )?;
    b.add(
        button,
        "Dùng gõ tắt: th&ay chữ tắt khi bấm dấu cách, Enter hoặc dấu câu",
        check,
        ID_USE_MACROS,
        (30, 313, 420, 21),
    )?;
    b.add(
        label,
        "Chữ hoa theo cách gõ: ko → không, Ko → Không, KO → KHÔNG.",
        0,
        -1,
        (30, 335, 420, 18),
    )?;
    b.list(
        "Bảng gõ tắt",
        ID_LIST,
        (30, 356, 420, 130),
        [("Chữ tắt", 96), ("Nội dung", 300)],
    )?;

    b.add(label, "Chữ tắ&t:", 0, -1, (30, 496, 90, 18))?;
    b.add(label, "Nội &dung:", 0, -1, (128, 496, 300, 18))?;
    let scroll = ES_AUTOHSCROLL as u32 | tab;
    let name = b.add(edit, "", scroll, ID_NAME, (30, 516, 90, 24))?;
    let text = b.add(edit, "", scroll, ID_TEXT, (128, 516, 322, 24))?;
    send(name, EM_SETLIMITTEXT, MAX_MACRO_NAME, 0);
    send(text, EM_SETLIMITTEXT, MAX_MACRO_TEXT, 0);
    b.add(
        button,
        "Thê&m / Sửa",
        BS_DEFPUSHBUTTON as u32 | tab,
        ID_ADD,
        (30, 548, 110, 28),
    )?;
    b.add(button, "&Xoá", tab, ID_DELETE, (148, 548, 70, 28))?;
    b.add(button, "N&hập file…", tab, ID_IMPORT, (246, 548, 98, 28))?;
    b.add(button, "Xuất fi&le…", tab, ID_EXPORT, (352, 548, 98, 28))?;

    b.add(
        button,
        "V/E của từng ứng dụng",
        BS_GROUPBOX as u32 | group,
        -1,
        (480, 10, 316, 576),
    )?;
    b.add(
        label,
        "Mỗi ứng dụng nhớ lần đổi V/E gần nhất. Ứng dụng chưa có ở đây thì bắt đầu bằng V.",
        0,
        -1,
        (494, 32, 290, 36),
    )?;
    b.list(
        "V/E của từng ứng dụng",
        ID_APPS,
        (494, 74, 288, 412),
        [("Ứng dụng", 160), ("Chế độ", 106)],
    )?;
    b.add(label, "Ứn&g dụng khác:", 0, -1, (494, 496, 280, 18))?;
    b.add(
        w!("COMBOBOX"),
        "",
        (CBS_DROPDOWN | CBS_AUTOHSCROLL) as u32 | WS_VSCROLL.0 | tab,
        ID_APP,
        (494, 516, 190, 240),
    )?;
    b.add(button, "Dùng &E", tab, ID_APP_ADD, (692, 515, 90, 26))?;
    b.add(button, "Đổ&i V/E", tab, ID_APP_SWITCH, (494, 548, 90, 28))?;
    b.add(button, "&Quên", tab, ID_APP_FORGET, (592, 548, 90, 28))?;
    b.add(
        button,
        "Kiểm tra &bộ gõ…",
        tab | group,
        ID_CHECK,
        (16, 596, 140, 28),
    )?;
    b.add(button, "Giới thiệ&u…", tab, ID_ABOUT, (164, 596, 110, 28))?;
    b.add(button, "Đó&ng", tab | group, ID_CLOSE, (706, 596, 90, 28))?;
    Ok(())
}

/// Mức phóng để cửa sổ cỡ `size` (ở 100%) nằm gọn trong `room` điểm ảnh: màn hình nhỏ mà Windows
/// phóng to nhiều (laptop Full HD ở 175%) thì hàng nút cuối bị rơi ra ngoài màn hình.
fn fitting_dpi(size: (i32, i32), room: (i32, i32), system: i32) -> i32 {
    let fit = (room.0 * 96 / size.0).min(room.1 * 96 / size.1);
    // Nhỏ hơn 100% nữa thì không đọc được.
    system.min(fit.max(96))
}

fn run(view: &View) -> Result<()> {
    unsafe {
        // Đang mở sẵn thì chỉ đưa lên trước.
        if let Ok(open) = FindWindowW(view.class, None) {
            let _ = ShowWindow(open, SW_RESTORE);
            let _ = SetForegroundWindow(open);
            return Ok(());
        }
        let controls = INITCOMMONCONTROLSEX {
            dwSize: size_of::<INITCOMMONCONTROLSEX>() as u32,
            dwICC: ICC_LISTVIEW_CLASSES | ICC_STANDARD_CLASSES,
        };
        let _ = InitCommonControlsEx(&controls);
        let instance = HINSTANCE(GetModuleHandleW(None)?.0);
        // Cỡ nhỏ (thanh tiêu đề) và cỡ lớn (Alt+Tab).
        let icon = |width, height| {
            let size = (GetSystemMetrics(width), GetSystemMetrics(height));
            let name = PCWSTR(std::ptr::without_provenance(view.icon));
            LoadImageW(Some(instance), name, IMAGE_ICON, size.0, size.1, LR_SHARED)
                .map(|handle| HICON(handle.0))
                .unwrap_or_default()
        };
        let class = WNDCLASSEXW {
            cbSize: size_of::<WNDCLASSEXW>() as u32,
            lpfnWndProc: Some(view.proc),
            hInstance: instance,
            lpszClassName: view.class,
            hbrBackground: HBRUSH(GetSysColorBrush(COLOR_WINDOW).0),
            hCursor: LoadCursorW(None, IDC_ARROW)?,
            hIcon: icon(SM_CXICON, SM_CYICON),
            hIconSm: icon(SM_CXSMICON, SM_CYSMICON),
            ..Default::default()
        };
        RegisterClassExW(&class);

        let system_dpi = GetDpiForSystem();
        let style = WS_CAPTION | WS_SYSMENU | WS_MINIMIZEBOX | WS_CLIPCHILDREN;
        let mut work = RECT::default();
        SystemParametersInfoW(
            SPI_GETWORKAREA,
            0,
            Some((&raw mut work).cast()),
            Default::default(),
        )?;
        let mut frame = RECT::default();
        AdjustWindowRectExForDpi(&mut frame, style, false, WS_EX_CONTROLPARENT, system_dpi)?;
        let frame = (frame.right - frame.left, frame.bottom - frame.top);
        let room = (
            work.right - work.left - frame.0,
            work.bottom - work.top - frame.1,
        );
        let dpi = fitting_dpi(view.size, room, system_dpi as i32);
        let (width, height) = (
            view.size.0 * dpi / 96 + frame.0,
            view.size.1 * dpi / 96 + frame.1,
        );
        let window = CreateWindowExW(
            WS_EX_CONTROLPARENT,
            view.class,
            view.title,
            style,
            work.left + (work.right - work.left - width) / 2,
            (work.top + (work.bottom - work.top - height) / 2).max(work.top),
            width,
            height,
            None,
            None,
            Some(instance),
            None,
        )?;
        let mut metrics = NONCLIENTMETRICSW {
            cbSize: size_of::<NONCLIENTMETRICSW>() as u32,
            ..Default::default()
        };
        SystemParametersInfoW(
            SPI_GETNONCLIENTMETRICS,
            metrics.cbSize,
            Some((&raw mut metrics).cast()),
            Default::default(),
        )?;
        metrics.lfMessageFont.lfHeight =
            metrics.lfMessageFont.lfHeight * dpi / system_dpi.max(1) as i32;
        (view.build)(&Builder {
            window,
            instance,
            font: CreateFontIndirectW(&metrics.lfMessageFont),
            face: metrics.lfMessageFont,
            dpi,
        })?;
        let _ = ShowWindow(window, SW_SHOW);
        let _ = SetForegroundWindow(window);
        (view.ready)(window);

        let mut msg = MSG::default();
        while GetMessageW(&mut msg, None, 0, 0).0 > 0 {
            if !IsDialogMessageW(window, &msg).as_bool() {
                let _ = TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }
        }
        Ok(())
    }
}

fn main() -> ExitCode {
    config::record_faults(true);
    let args: Vec<String> = std::env::args_os()
        .skip(1)
        .map(|a| a.to_string_lossy().into_owned())
        .collect();
    let args: Vec<&str> = args.iter().map(String::as_str).collect();
    if args == [phimmoc_keyboard::MAKE_DEFAULT_ARG] {
        return ExitCode::from(u8::from(phimmoc_keyboard::make_default().is_err()));
    }
    if args == [phimmoc_keyboard::SIGN_IN_ARG] || args == [phimmoc_keyboard::KEEP_ARG] {
        phimmoc_keyboard::keep_choice(args == [phimmoc_keyboard::SIGN_IN_ARG]);
        return ExitCode::SUCCESS;
    }
    let done = match args.as_slice() {
        ["--set", setting] => {
            Some(config::parse_setting(setting).is_some_and(|s| config::save(s).is_ok()))
        }
        ["--app", app, mode @ ("0" | "1")] => Some(
            config::parse_app(app).is_some_and(|a| config::save_app_mode(&a, *mode == "1").is_ok()),
        ),
        _ => None,
    };
    match done {
        Some(true) => return ExitCode::SUCCESS,
        Some(false) => return ExitCode::FAILURE,
        None => {}
    }
    let view = match args.as_slice() {
        ["--convert"] => &convert::VIEW,
        ["--about"] => &about::VIEW,
        ["--quick"] => {
            quick::remember_target();
            &quick::VIEW
        }
        _ => &SETTINGS,
    };
    match run(view) {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            unsafe {
                MessageBoxW(
                    None,
                    &HSTRING::from(format!("Không mở được cửa sổ.\n\n{e}")),
                    TITLE,
                    MB_ICONERROR,
                )
            };
            ExitCode::FAILURE
        }
    }
}

#[cfg(test)]
mod tests {
    use super::fitting_dpi;

    #[test]
    fn windows_shrink_only_when_the_screen_is_too_small() {
        let size = (812, 588);
        // Full HD: 150% vừa, 175% thì thu lại cho vừa chiều cao.
        assert_eq!(fitting_dpi(size, (1900, 980), 144), 144);
        let dpi = fitting_dpi(size, (1900, 960), 168);
        assert!(dpi < 168 && size.1 * dpi / 96 <= 960, "{dpi}");
        assert_eq!(fitting_dpi(size, (640, 400), 96), 96);
    }
}
