//! Cửa sổ cài đặt Phím Mộc (mở từ menu chuột phải của nút V/E).
//!
//! Mọi thay đổi được lưu ngay; ứng dụng khác dùng theo khi được focus lại.
//!
//! Dòng lệnh:
//! - `--convert`: mở cửa sổ chuyển mã ([`convert`]).
//! - `--about`: mở cửa sổ giới thiệu ([`about`]).
//! - `--quick`: mở ô gõ nhanh ([`quick`]).
//! - `--user-default`: chương trình tự gọi mình khi sửa bàn phím ([`doctor`]).
//! - `--sign-in`: chọn lại Phím Mộc sau khi đăng nhập hay mở khoá rồi thoát, không mở cửa sổ (tác vụ của
//!   Windows gọi); `--keep-choice`: bộ cài gọi ngay sau khi cài.
//! - `--set Tên=số`, `--app tên.exe 0|1`: chỉ lưu một cài đặt, hoặc chế độ V/E của một ứng
//!   dụng, rồi thoát. Bộ gõ trong ứng dụng đóng gói (MSIX) nhờ vậy vì registry của ứng dụng đó
//!   là bản sao riêng.
//! - `--msi <bước>`: Windows Installer gọi khi cài, gỡ bằng bộ cài MSI ([`msi`]).

#![windows_subsystem = "windows"]

mod about;
mod convert;
mod doctor;
mod hotkey;
mod layout;
mod msi;
mod quick;
mod transfer;
mod window;

use std::cell::RefCell;
use std::process::ExitCode;

use phimmoc_config::{self as config, App, Output, ToggleKey};
use phimmoc_engine::{InputMethod, MAX_MACRO_NAME, MAX_MACRO_TEXT, MacroError, Macros, ToneStyle};
use windows::Win32::Foundation::{CloseHandle, HWND, LPARAM, LRESULT, WPARAM};
use windows::Win32::Graphics::Gdi::InvalidateRect;
use windows::Win32::System::Threading::{
    OpenProcess, PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION, QueryFullProcessImageNameW,
};
use windows::Win32::UI::Controls::{
    BST_CHECKED, BST_UNCHECKED, EM_SETLIMITTEXT, LIST_VIEW_ITEM_STATE_FLAGS, LVIF_TEXT,
    LVIS_FOCUSED, LVIS_SELECTED, LVITEMW, LVM_DELETEALLITEMS, LVM_ENSUREVISIBLE, LVM_GETNEXTITEM,
    LVM_INSERTITEMW, LVM_SETITEMSTATE, LVM_SETITEMTEXTW, LVN_ITEMCHANGED, LVNI_SELECTED, NM_DBLCLK,
    NMHDR, NMLISTVIEW,
};
use windows::Win32::UI::Input::KeyboardAndMouse::{EnableWindow, GetFocus, SetFocus};
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::{BOOL, HSTRING, PCWSTR, PWSTR, w};

use layout::{Form, Item, Kind, Page, Width, button, check, label, row};
use window::{View, common_proc, mouse_monitor, name_columns, size_columns};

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
const ID_APP_ADD_V: i32 = 135;
const ID_OUTPUT: i32 = 136;
const ID_CHECK: i32 = 140;
const ID_ABOUT: i32 = 141;
const ID_PASSWORD: i32 = 113;
const ID_BRACKET: i32 = 114;
const ID_QUICK: i32 = 115;
const ID_ESC: i32 = 116;
const ID_USE_MACROS: i32 = 117;
const ID_RESCUE: i32 = 118;
const ID_SHOW_MODE: i32 = 119;
const ID_FIX_SPELLING: i32 = 150;
const ID_TOGGLE_CTRL: i32 = 151;
const ID_TOGGLE_ALT: i32 = 152;
const ID_TOGGLE_SHIFT: i32 = 153;
const ID_TOGGLE_NOTE: i32 = 154;
const ID_CAPITALIZE: i32 = 155;
const ID_APP_CAPITALS: i32 = 137;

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
    static APPS: RefCell<Vec<App>> = RefCell::default();
}

fn own_view(window: HWND) -> Option<HWND> {
    unsafe { GetDlgItem(Some(window), window::ID_VIEW) }.ok()
}

fn item(window: HWND, id: i32) -> HWND {
    // Nội dung các trang nằm trong khung cuộn, hàng nút cuối nằm ngay trong cửa sổ.
    let own = |parent| unsafe { GetDlgItem(Some(parent), id) }.ok();
    let inside = || own_view(window).and_then(own);
    own(window).or_else(inside).unwrap_or_default()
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

/// Sửa chữ viết sai cần biết chữ nào là tiếng Việt.
fn allow_fix_spelling(window: HWND) {
    let on = config::Config::open().spell_check();
    let _ = unsafe { EnableWindow(item(window, ID_FIX_SPELLING), on) };
}

/// Các phím ghép được với Ctrl, Alt, Shift, theo thứ tự trong danh sách thả xuống; 0 là không kèm phím nào.
fn toggle_keys() -> impl Iterator<Item = u8> {
    std::iter::once(0).chain(ToggleKey::keys())
}

fn show_toggle(window: HWND, key: ToggleKey) {
    set_check(window, ID_TOGGLE_CTRL, key.ctrl);
    set_check(window, ID_TOGGLE_ALT, key.alt);
    set_check(window, ID_TOGGLE_SHIFT, key.shift);
    let row = toggle_keys().position(|k| k == key.key).unwrap_or(0);
    send(item(window, ID_TOGGLE), CB_SETCURSEL, row, 0);
    note_toggle(window, key, None);
}

/// Dòng dưới phím tắt: đang dùng phím nào, hoặc vì sao tổ hợp vừa chọn không dùng được.
/// `taken`: Windows cũng đang dùng phím này.
fn toggle_note(key: ToggleKey, problem: Option<&str>, taken: bool) -> String {
    match (problem, key.name()) {
        (Some(problem), Some(name)) => format!("Không dùng được: {problem}. Vẫn là {name}."),
        (Some(problem), None) => format!("Không dùng được: {problem}."),
        (None, None) => "Không dùng phím tắt, chỉ bấm nút V/E.".into(),
        (None, Some(name)) if taken => {
            format!("Đang dùng {name}. Windows cũng dùng phím này: bấm Kiểm tra bộ gõ…")
        }
        (None, Some(name)) if key.is_tap() => {
            format!("Đang dùng {name}: bấm một mình rồi thả nhanh.")
        }
        (None, Some(name)) if key.is_chord() => {
            format!("Đang dùng {name}: bấm rồi thả, không kèm phím khác.")
        }
        (None, Some(name)) => format!("Đang dùng {name}."),
    }
}

fn note_toggle(window: HWND, key: ToggleKey, problem: Option<&str>) {
    use phimmoc_keyboard::Problem;
    let taken = problem.is_none()
        && phimmoc_keyboard::find_problems()
            .iter()
            .any(|p| matches!(p, Problem::LayoutHotkey | Problem::LanguageHotkey));
    window::say(window, ID_TOGGLE_NOTE, &toggle_note(key, problem, taken));
}

/// Người dùng vừa đổi một phần của phím tắt. Ghép dở ra tổ hợp không dùng được thì phím cũ vẫn chạy.
fn change_toggle(window: HWND) {
    let row = send(item(window, ID_TOGGLE), CB_GETCURSEL, 0, 0);
    let key = ToggleKey {
        ctrl: is_checked(window, ID_TOGGLE_CTRL),
        alt: is_checked(window, ID_TOGGLE_ALT),
        shift: is_checked(window, ID_TOGGLE_SHIFT),
        key: usize::try_from(row)
            .ok()
            .and_then(|row| toggle_keys().nth(row))
            .unwrap_or(0),
    };
    if let Some(problem) = key.problem() {
        note_toggle(window, config::Config::open().toggle_key(), Some(problem));
    } else if saved(window, config::save(config::toggle_setting(key))) {
        note_toggle(window, key, None);
    }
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
    set_check(window, ID_FIX_SPELLING, saved.fix_spelling());
    allow_fix_spelling(window);
    set_check(window, ID_BRACKET, saved.bracket_vowels());
    allow_bracket(window);
    set_check(window, ID_QUICK, saved.quick_consonants());
    set_check(window, ID_CAPITALIZE, saved.capitalize());
    set_check(window, ID_ESC, saved.esc_undoes_marks());
    set_check(window, ID_USE_MACROS, saved.use_macros());
    set_check(window, ID_RESCUE, saved.twice_rescues());
    set_check(window, ID_SHOW_MODE, saved.show_mode_at_caret());
    set_check(window, ID_PASSWORD, !saved.vietnamese_in_password());
    show_toggle(window, saved.toggle_key());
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
    let apps = config::apps();
    let rows = apps.iter().map(|app| (app.name.as_str(), describe(app)));
    let chosen = apps.iter().position(|app| select == Some(&app.name));
    fill_list(item(window, ID_APPS), rows, chosen);
    APPS.set(apps);
    app_selection_changed(window);
}

/// Cột thứ hai của danh sách.
fn describe(app: &App) -> &'static str {
    match (app.english, app.output) {
        (true, Output::Normal) => "E – tiếng Anh",
        (false, Output::Normal) => "V – tiếng Việt",
        (true, Output::Direct) => "E – tiếng Anh, gõ thẳng",
        (false, Output::Direct) => "V – tiếng Việt, gõ thẳng",
        (true, Output::Tcvn3) => "E – tiếng Anh, TCVN3",
        (false, Output::Tcvn3) => "V – tiếng Việt, TCVN3",
        (true, Output::Vni) => "E – tiếng Anh, VNI Windows",
        (false, Output::Vni) => "V – tiếng Việt, VNI Windows",
    }
}

/// Cách gõ, cùng thứ tự với [`Output::ALL`].
const OUTPUTS: [&str; Output::ALL.len()] = [
    "Như thường",
    "Gõ thẳng, cho game và phần mềm tắt bộ gõ",
    "Bảng mã TCVN3, cho font .VnTime (ABC)",
    "Bảng mã VNI Windows, cho font VNI-Times",
];

fn selected_app(window: HWND) -> Option<App> {
    let row = selected_row(item(window, ID_APPS))?;
    APPS.with_borrow(|apps| apps.get(row).cloned())
}

fn app_selection_changed(window: HWND) {
    let chosen = selected_app(window);
    for id in [ID_APP_SWITCH, ID_APP_FORGET, ID_OUTPUT, ID_APP_CAPITALS] {
        let _ = unsafe { EnableWindow(item(window, id), chosen.is_some()) };
    }
    let plain = chosen.as_ref().is_some_and(|app| !app.capitals);
    set_check(window, ID_APP_CAPITALS, plain);
    let output = chosen.map_or(Output::Normal, |app| app.output);
    let row = Output::ALL.iter().position(|o| *o == output).unwrap_or(0);
    send(item(window, ID_OUTPUT), CB_SETCURSEL, row, 0);
}

/// Người dùng chọn cách gõ cho ứng dụng đang chọn trong danh sách.
fn change_output(window: HWND) {
    let row = send(item(window, ID_OUTPUT), CB_GETCURSEL, 0, 0);
    let output = usize::try_from(row).ok().and_then(|r| Output::ALL.get(r));
    if let (Some(app), Some(&output)) = (selected_app(window), output) {
        saved(window, config::save_app_output(&app.name, output));
        load_apps(window, Some(&app.name));
    }
}

fn change_capitals(window: HWND) {
    if let Some(app) = selected_app(window) {
        let on = !is_checked(window, ID_APP_CAPITALS);
        saved(window, config::save_app_capitals(&app.name, on));
        load_apps(window, Some(&app.name));
        let _ = unsafe { SetFocus(Some(item(window, ID_APP_CAPITALS))) };
    }
}

fn save_app(window: HWND, app: &str, english: bool) -> bool {
    let done = saved(window, config::save_app_mode(app, english));
    if done {
        load_apps(window, Some(app));
    }
    done
}

fn add_app(window: HWND, english: bool) {
    match config::parse_app(&text_of(item(window, ID_APP))) {
        Some(app) => {
            if save_app(window, &app, english) {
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
    if let Some(app) = selected_app(window) {
        save_app(window, &app.name, !app.english);
    }
}

fn forget_app(window: HWND) {
    if let Some(app) = selected_app(window)
        && saved(window, config::forget_app(&app.name))
    {
        load_apps(window, None);
        let _ = unsafe { SetFocus(Some(item(window, ID_APPS))) };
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

/// Tên file chạy của ứng dụng có cửa sổ này.
pub(crate) fn app_of(window: HWND) -> Option<String> {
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
    window::reveal(window);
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
        Err(why) => {
            warn(
                window,
                &match why {
                    MacroError::LongText => {
                        format!("Nội dung dài tối đa {MAX_MACRO_TEXT} ký tự.")
                    }
                    MacroError::ControlText => {
                        "Nội dung không được có phím Tab hay chỗ xuống dòng.".into()
                    }
                    _ => String::from("Hãy nhập nội dung sẽ hiện ra khi gõ tắt."),
                },
            );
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
        change_toggle(window);
    }
    if id == ID_OUTPUT && code == CBN_SELCHANGE {
        change_output(window);
    }
    if code != BN_CLICKED || [ID_APP, ID_TOGGLE, ID_OUTPUT].contains(&id) {
        return;
    }
    match id {
        // Enter: tuỳ trang đang mở.
        ID_ADD if window::current_page() == PAGE_MACROS => add_macro(window),
        ID_ADD if window::current_page() == PAGE_APPS && typing_app(window) => {
            add_app(window, true);
        }
        ID_APP_ADD => add_app(window, true),
        ID_APP_ADD_V => add_app(window, false),
        ID_APP_SWITCH => switch_app(window),
        ID_APP_FORGET => forget_app(window),
        ID_APP_CAPITALS => change_capitals(window),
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
            allow_fix_spelling(window);
        }
        ID_FIX_SPELLING => {
            let setting = config::fix_spelling_setting(is_checked(window, id));
            saved(window, config::save(setting));
        }
        ID_TOGGLE_CTRL | ID_TOGGLE_ALT | ID_TOGGLE_SHIFT => change_toggle(window),
        ID_BRACKET => {
            let setting = config::bracket_setting(is_checked(window, id));
            saved(window, config::save(setting));
        }
        ID_QUICK => {
            let setting = config::quick_setting(is_checked(window, id));
            saved(window, config::save(setting));
        }
        ID_CAPITALIZE => {
            let setting = config::capitalize_setting(is_checked(window, id));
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
            common_proc(window, msg, w, l)
        }
        WM_ACTIVATE => {
            // Lần đầu các nút chưa được tạo: `item` trả về cửa sổ rỗng, không sao.
            if w.0 & 0xffff != WA_INACTIVE as usize {
                load_options(window);
                let chosen = selected_app(window).map(|app| app.name);
                load_apps(window, chosen.as_deref());
            }
            common_proc(window, msg, w, l)
        }
        _ => common_proc(window, msg, w, l),
    }
}

const SETTINGS: View = View {
    class: CLASS,
    title: TITLE,
    icon: 1,
    proc: wndproc,
    form,
    monitor: mouse_monitor,
    dress: |window, px| {
        size_columns(item(window, ID_LIST), [px(110), px(380)]);
        size_columns(item(window, ID_APPS), [px(290), px(200)]);
    },
    ready: |window| {
        name_columns(item(window, ID_LIST), ["Chữ tắt", "Nội dung"]);
        name_columns(item(window, ID_APPS), ["Ứng dụng", "Chế độ"]);
        // Cột vừa có thì mới đặt được bề rộng.
        window::dress(window);
        let keys = item(window, ID_TOGGLE);
        for key in toggle_keys() {
            let text = ToggleKey::key_name(key).unwrap_or_else(|| "(không)".into());
            let text = HSTRING::from(text);
            send(keys, CB_ADDSTRING, 0, text.as_ptr() as isize);
        }
        for text in OUTPUTS {
            let text = HSTRING::from(text);
            send(
                item(window, ID_OUTPUT),
                CB_ADDSTRING,
                0,
                text.as_ptr() as isize,
            );
        }
        send(item(window, ID_NAME), EM_SETLIMITTEXT, MAX_MACRO_NAME, 0);
        send(item(window, ID_TEXT), EM_SETLIMITTEXT, MAX_MACRO_TEXT, 0);
        load_options(window);
        load_macros(window);
        load_apps(window, None);
        let method = (ID_METHOD..).zip(METHODS).map(|(id, _)| id);
        for id in method.filter(|&id| is_checked(window, id)) {
            let _ = unsafe { SetFocus(Some(item(window, id))) };
        }
    },
};

/// Thứ tự các trang; hai trang này có phím Enter riêng.
const PAGE_MACROS: usize = 2;
const PAGE_APPS: usize = 3;

fn form() -> Form {
    let typing = METHODS
        .into_iter()
        .zip(ID_METHOD..)
        .map(|((_, text), id)| row([Item::new(Kind::Radio(id == ID_METHOD), id, text)]))
        .chain([
            row([check(ID_BRACKET, "&Phím [ ra ơ, phím ] ra ư (kiểu Telex)")]).after(12),
            row([check(ID_QUICK, "Gõ n&hanh phụ âm đầu và cuối (cc → ch)")]),
            row([check(
                ID_OLD_TONE,
                "Đặt dấu kiểu &cũ (òa, úy thay vì oà, uý)",
            )]),
            row([check(
                ID_SPELL,
                "&Kiểm tra chính tả (từ không phải tiếng Việt thì giữ nguyên phím đã gõ)",
            )])
            .after(12),
            row([check(
                ID_FIX_SPELLING,
                "Sửa chữ viết sai: su&y nghỉ → suy nghĩ, sử lý → xử lý",
            )])
            .indent(20),
            row([check(ID_CAPITALIZE, "Tự viết h&oa chữ đầu câu")]),
            row([check(
                ID_PASSWORD,
                "Không gõ tiếng Việt t&rong ô mật khẩu, ô email",
            )])
            .after(12),
            row([check(
                ID_ESC,
                "Phím E&sc trả lại các phím đã gõ của từ (tét → test)",
            )]),
        ])
        .collect();
    let switching = vec![
        row([label("Phím tắt đổi V/E, bấm một phím hay ghép vài phím:")]),
        row([
            check(ID_TOGGLE_CTRL, "&Ctrl"),
            check(ID_TOGGLE_ALT, "&Alt"),
            check(ID_TOGGLE_SHIFT, "&Shift"),
            label("&Phím:"),
            Item::new(Kind::Pick, ID_TOGGLE, "").wide(Width::Units(110)),
        ]),
        row([Item::new(Kind::Label(2), ID_TOGGLE_NOTE, "").wide(Width::Fill(120))]),
        row([check(
            ID_RESCUE,
            "Bấm phím hay nút V/E &hai lần liền: chữa câu vừa gõ sai chế độ",
        )])
        .after(12),
        row([check(
            ID_SHOW_MODE,
            "Đổi V/E thì hiện phím gỗ V/E cạnh c&on trỏ",
        )]),
    ];
    let macros = vec![
        row([check(
            ID_USE_MACROS,
            "Dùng gõ tắt: th&ay chữ tắt khi bấm dấu cách, Enter hoặc dấu câu",
        )]),
        row([label(
            "Chữ hoa theo cách gõ: ko → không, Ko → Không, KO → KHÔNG.",
        )]),
        row([Item::new(Kind::List(70, 190), ID_LIST, "Bảng gõ tắt")]).after(8),
        row([
            Item::new(Kind::Edit, ID_NAME, "")
                .wide(Width::Units(110))
                .under("Chữ tắ&t:"),
            Item::new(Kind::Edit, ID_TEXT, "").under("Nội &dung:"),
        ])
        .after(8),
        row([
            Item::new(Kind::DefaultButton, ID_ADD, "Thê&m / Sửa"),
            button(ID_DELETE, "&Xoá"),
            button(ID_IMPORT, "N&hập file…").at_right(),
            button(ID_EXPORT, "Xuất fi&le…"),
        ])
        .after(8),
    ];
    let apps = vec![
        row([label(
            "Mỗi ứng dụng nhớ lần đổi V/E gần nhất. Ứng dụng chưa có ở đây thì bắt đầu bằng V.",
        )
        .wide(Width::Fill(120))]),
        row([Item::new(
            Kind::List(70, 125),
            ID_APPS,
            "V/E của từng ứng dụng",
        )])
        .after(8),
        row([
            button(ID_APP_SWITCH, "Đổ&i V/E"),
            button(ID_APP_FORGET, "&Quên"),
            label("&Cách gõ:").at_right(),
            Item::new(Kind::Pick, ID_OUTPUT, "").wide(Width::Units(260)),
        ])
        .after(8),
        row([check(
            ID_APP_CAPITALS,
            "Không tự viết &hoa đầu câu ở ứng dụng này",
        )]),
        row([
            Item::new(Kind::PickOrType, ID_APP, "")
                .wide(Width::Fill(150))
                .under("Ứng &dụng khác:"),
            button(ID_APP_ADD, "Dùng &E"),
            button(ID_APP_ADD_V, "Dùng &V"),
        ])
        .after(8),
    ];
    let page = |title, rows| Page { title, rows };
    Form {
        width: 540,
        pages: vec![
            page("Kiểu gõ", typing),
            page("Phím tắt V/E", switching),
            page("Gõ tắt", macros),
            page("Từng ứng dụng", apps),
        ],
        footer: vec![row([
            button(ID_CHECK, "Kiểm tra &bộ gõ…"),
            button(ID_ABOUT, "Giới thiệ&u…"),
            button(ID_CLOSE, "Đón&g").at_right(),
        ])],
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
    if args == [phimmoc_keyboard::SIGN_IN_ARG] {
        phimmoc_keyboard::select();
        return ExitCode::SUCCESS;
    }
    if args == [phimmoc_keyboard::KEEP_ARG] {
        phimmoc_keyboard::select_after_install();
        return ExitCode::SUCCESS;
    }
    if let Some(result) = msi::run(&args) {
        return ExitCode::from(u8::from(result.is_err()));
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
    let view: &'static View = match args.as_slice() {
        ["--convert"] => &convert::VIEW,
        ["--about"] => &about::VIEW,
        ["--quick"] => {
            quick::remember_target();
            &quick::VIEW
        }
        _ => &SETTINGS,
    };
    match window::run(view) {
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
