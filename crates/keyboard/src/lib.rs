//! Phần của người dùng đang đăng nhập: danh sách bàn phím và phím nóng Ctrl+Shift. Bộ cài dùng
//! để cài và gỡ, cửa sổ cài đặt dùng để kiểm tra và sửa ([`check`]).

mod builtin;
mod check;
mod layout;
mod signin;
pub mod task;

pub use builtin::{has_windows_keyboards, hide_windows_keyboards};
pub use check::{Problem, find_problems};
pub use layout::{session_layouts, switch_thread_to};
pub use signin::{
    KEEP_ARG, SIGN_IN_ARG, describe, is_per_window, select, select_after_install, stop_keeping,
};

use std::process::Command;
use std::time::Duration;

use windows::Win32::Foundation::{FreeLibrary, HMODULE};
use windows::Win32::Globalization::GetUserDefaultUILanguage;
use windows::Win32::System::Com::{
    CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED, CoCreateInstance, CoInitializeEx,
    CoUninitialize,
};
use windows::Win32::System::LibraryLoader::{
    GetProcAddress, LOAD_LIBRARY_SEARCH_SYSTEM32, LoadLibraryExW,
};
use windows::Win32::System::Registry::HKEY_CURRENT_USER;
use windows::Win32::UI::TextServices::{
    CLSID_TF_InputProcessorProfiles, ITfInputProcessorProfiles,
};
use windows::Win32::UI::WindowsAndMessaging::{
    SPI_SETLANGTOGGLE, SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS, SystemParametersInfoW,
};
use windows::core::{BOOL, HSTRING, PCSTR, PCWSTR, s, w};

use phimmoc_config::DEFAULT_KEY as SETTINGS;
use phimmoc_tsf::{CLSID_PHIMMOC, LANGID_VIETNAMESE, PROFILE_PHIMMOC};

use phimmoc_config::Result;
use phimmoc_config::registry::{
    delete_tree, delete_value, get_first, get_string, set_string, subkeys, value_names,
};

const TOGGLE: &str = r"Keyboard Layout\Toggle";
const PRELOAD: &str = r"Keyboard Layout\Preload";
const SUBSTITUTES: &str = r"Keyboard Layout\Substitutes";
/// Bàn phím Tiếng Việt gốc của Windows: hàng số gõ ra "ăâê". Phím Mộc nằm trên bàn phím Mỹ.
const PLAIN_VIETNAMESE: &str = "0000042a";
const US: &str = "00000409";
const LANGUAGES: &str = r"Control Panel\International\User Profile";
/// Bàn phím mặc định của Tiếng Việt, do Windows ghi.
const VIETNAMESE_DEFAULT: &str =
    r"Software\Microsoft\CTF\Assemblies\0x0000042a\{34745C63-B2F0-4784-8B67-5E12C8701A31}";
const LAYOUT_HOTKEY: &str = "Layout Hotkey";
/// "3" nghĩa là không dùng phím nóng nào.
const NO_HOTKEY: &str = "3";
/// Giá trị cũ của `Layout Hotkey`, để trả lại khi gỡ ("" nghĩa là trước đó không có).
const SAVED_HOTKEY: &str = "PreviousLayoutHotkey";

/// Bàn phím Windows dùng lúc đăng nhập trước khi cài Phím Mộc, để trả lại khi gỡ.
const SAVED_STARTUP: &str = "PreviousStartup";

/// Tham số để chương trình này tự gọi lại [`make_default`] trong tiến trình mới.
pub const MAKE_DEFAULT_ARG: &str = "--user-default";

const ILOT_UNINSTALL: u32 = 1;

/// input.dll: hàm có trong tài liệu của Microsoft nhưng không có thư viện liên kết.
struct InputDll(HMODULE);

impl InputDll {
    fn load() -> Result<Self> {
        unsafe { LoadLibraryExW(w!("input.dll"), None, LOAD_LIBRARY_SEARCH_SYSTEM32) }
            .map(Self)
            .map_err(|e| e.to_string())
    }

    /// Thêm (`flags` = 0) hoặc bớt một bàn phím cho người dùng hiện tại.
    fn install(&self, id: PCWSTR, flags: u32) -> bool {
        self.call(s!("InstallLayoutOrTip"), id, flags)
    }

    /// Đặt bàn phím Windows dùng ngay khi đăng nhập.
    fn set_startup(&self, id: PCWSTR) -> bool {
        self.call(s!("SetDefaultLayoutOrTip"), id, 0)
    }

    fn call(&self, name: PCSTR, id: PCWSTR, flags: u32) -> bool {
        type LayoutOrTip = unsafe extern "system" fn(PCWSTR, u32) -> BOOL;
        unsafe {
            GetProcAddress(self.0, name).is_some_and(|f| {
                // SAFETY: hai hàm cùng chữ ký theo tài liệu: BOOL (LPCWSTR psz, DWORD dwFlags).
                let f: LayoutOrTip = std::mem::transmute(f);
                f(id, flags).as_bool()
            })
        }
    }
}

impl Drop for InputDll {
    fn drop(&mut self) {
        let _ = unsafe { FreeLibrary(self.0) };
    }
}

/// Các bàn phím trong danh sách ngôn ngữ của người dùng, dạng `0409:00000409`.
fn current_layouts() -> Vec<String> {
    let mut found: Vec<String> = subkeys(HKEY_CURRENT_USER, LANGUAGES)
        .iter()
        .flat_map(|tag| value_names(HKEY_CURRENT_USER, &format!(r"{LANGUAGES}\{tag}")))
        .filter(|name| name.contains(':'))
        .collect();
    if found.is_empty() {
        // Chưa có danh sách: bàn phím mặc định của ngôn ngữ Windows đang hiển thị.
        let lang = unsafe { GetUserDefaultUILanguage() };
        found.push(format!("{lang:04x}:{lang:08x}"));
    }
    found
}

/// Phím Mộc theo cách ghi của Windows, dạng `042a:{…}{…}`.
fn our_id() -> String {
    format!("{LANGID_VIETNAMESE:04x}:{{{CLSID_PHIMMOC:?}}}{{{PROFILE_PHIMMOC:?}}}")
}

/// Phím Mộc có trong danh sách bàn phím của người dùng.
fn is_listed() -> bool {
    let ours = our_id();
    current_layouts()
        .iter()
        .any(|k| k.eq_ignore_ascii_case(&ours))
}

fn layout_or_tip(flags: u32) -> Result<()> {
    let id = HSTRING::from(our_id());
    let input = InputDll::load()?;
    // Hồ sơ Windows mới tinh có thể chưa ghi danh sách nạp bàn phím (`Preload`). Thêm Phím
    // Mộc lúc đó thì Windows chỉ nạp mỗi tiếng Việt, không chuyển về tiếng Anh được nữa.
    if flags != ILOT_UNINSTALL && get_string(HKEY_CURRENT_USER, PRELOAD, "1").is_none() {
        for layout in current_layouts() {
            input.install(PCWSTR(HSTRING::from(layout).as_ptr()), 0);
        }
    }
    let prepared = flags != ILOT_UNINSTALL && prepare()?;
    if input.install(PCWSTR(id.as_ptr()), flags) {
        return Ok(());
    }
    if prepared {
        undo_prepare()?;
    }
    Err("Windows không cập nhật được danh sách bàn phím.".into())
}

/// Ghi sẵn bàn phím nền (Mỹ) cho Tiếng Việt nếu người dùng chưa có. Phải gọi **trước khi đăng ký** bộ gõ
/// với Windows. Trả về: có ghi không, để [`undo_prepare`] khi việc cài dừng giữa chừng.
///
/// Thêm Phím Mộc thì Windows cũng tự ghi đúng như vậy (kể cả ở máy dùng bàn phím Đức). Nhưng vừa đăng
/// ký xong, có lúc nó đã nạp bàn phím Tiếng Việt vào phiên, mà chưa có dòng này thì đó là bàn phím gốc:
/// tới khi đăng xuất, hàng số gõ ra "ăâê". Lúc bị lúc không, trên cả Windows 10 lẫn 11.
pub fn prepare() -> Result<bool> {
    let known = get_string(HKEY_CURRENT_USER, SUBSTITUTES, PLAIN_VIETNAMESE).is_some();
    if known || loads_vietnamese() {
        return Ok(false);
    }
    set_string(HKEY_CURRENT_USER, SUBSTITUTES, PLAIN_VIETNAMESE, US)?;
    Ok(true)
}

/// Danh sách nạp khi đăng nhập có bàn phím Tiếng Việt, kể cả bộ gõ nằm trên bàn phím khác.
fn loads_vietnamese() -> bool {
    value_names(HKEY_CURRENT_USER, PRELOAD)
        .iter()
        .filter_map(|name| get_string(HKEY_CURRENT_USER, PRELOAD, name))
        .any(|layout| layout.eq_ignore_ascii_case(PLAIN_VIETNAMESE))
}

/// Bỏ bàn phím nền do [`prepare`] ghi, nếu không còn bàn phím Tiếng Việt nào cần. Windows không tự xoá.
pub fn undo_prepare() -> Result<()> {
    let ours = get_string(HKEY_CURRENT_USER, SUBSTITUTES, PLAIN_VIETNAMESE).as_deref() == Some(US);
    if ours && !loads_vietnamese() {
        return delete_value(HKEY_CURRENT_USER, SUBSTITUTES, PLAIN_VIETNAMESE);
    }
    Ok(())
}

/// Đặt Phím Mộc làm bàn phím mặc định của Tiếng Việt. Người từng dùng Tiếng Việt với bàn phím
/// khác thì mặc định cũ vẫn còn: không đổi thì Alt+Shift chọn bàn phím cũ, không phải Phím Mộc.
///
/// Vừa thêm bàn phím xong thì Windows cần một lát mới nhận, mà mỗi tiến trình chỉ đọc danh sách
/// một lần: đã nhận `E_FAIL` thì thử lại trong tiến trình đó bao lâu cũng vậy. Vì thế phải gọi
/// trong tiến trình mới, và gọi lại bằng tiến trình khác tới khi được.
pub fn make_default() -> windows::core::Result<()> {
    unsafe {
        CoInitializeEx(None, COINIT_APARTMENTTHREADED).ok()?;
        let result = CoCreateInstance::<_, ITfInputProcessorProfiles>(
            &CLSID_TF_InputProcessorProfiles,
            None,
            CLSCTX_INPROC_SERVER,
        )
        .and_then(|p| {
            p.SetDefaultLanguageProfile(LANGID_VIETNAMESE, &CLSID_PHIMMOC, &PROFILE_PHIMMOC)
        });
        CoUninitialize();
        result
    }
}

/// Gỡ xong thì Windows vẫn ghi Phím Mộc là mặc định của Tiếng Việt: bỏ đi để Windows tự chọn.
fn forget_default() -> Result<()> {
    let ours = format!("{{{CLSID_PHIMMOC:?}}}");
    match get_string(HKEY_CURRENT_USER, VIETNAMESE_DEFAULT, "Default") {
        Some(id) if id.eq_ignore_ascii_case(&ours) => {
            delete_tree(HKEY_CURRENT_USER, VIETNAMESE_DEFAULT)
        }
        _ => Ok(()),
    }
}

/// Windows đọc lại phím nóng ngay, không cần đăng xuất.
fn reload_hotkeys() {
    let _ = unsafe {
        SystemParametersInfoW(
            SPI_SETLANGTOGGLE,
            0,
            None,
            SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0),
        )
    };
}

/// Thêm Phím Mộc vào danh sách bàn phím, làm mặc định của Tiếng Việt, và tắt phím nóng
/// Ctrl+Shift của Windows.
pub fn enable() -> Result<()> {
    signin::forget_old_values();
    release_hotkey()?;
    add_as_default()
}

/// Tắt phím nóng đổi bàn phím (Ctrl+Shift) của Windows, nhớ giá trị cũ để trả lại khi gỡ.
fn release_hotkey() -> Result<()> {
    // Cài đè lên bản cũ thì giữ giá trị gốc đã lưu từ lần cài đầu.
    if get_string(HKEY_CURRENT_USER, SETTINGS, SAVED_HOTKEY).is_none() {
        let old = get_string(HKEY_CURRENT_USER, TOGGLE, LAYOUT_HOTKEY).unwrap_or_default();
        set_string(HKEY_CURRENT_USER, SETTINGS, SAVED_HOTKEY, &old)?;
    }
    set_string(HKEY_CURRENT_USER, TOGGLE, LAYOUT_HOTKEY, NO_HOTKEY)?;
    reload_hotkeys();
    Ok(())
}

/// Bàn phím Windows dùng ngay khi đăng nhập, dạng `00000409`.
fn startup_layout() -> Option<String> {
    get_string(HKEY_CURRENT_USER, PRELOAD, "1")
}

fn is_vietnamese(layout: &str) -> bool {
    u32::from_str_radix(layout, 16).is_ok_and(|id| id & 0xffff == u32::from(LANGID_VIETNAMESE))
}

/// Tiếng Việt đứng đầu danh sách ngôn ngữ của người dùng.
fn prefers_vietnamese() -> bool {
    get_first(HKEY_CURRENT_USER, LANGUAGES, "Languages")
        .is_some_and(|tag| tag == "vi" || tag.starts_with("vi-"))
}

/// Đưa Phím Mộc lên đầu danh sách nạp khi đăng nhập. Vẫn cần [`select`]: mở khoá màn hình
/// xong Windows đổi sang bàn phím khác, bất kể cái nào đứng đầu.
fn start_with_us() -> Result<()> {
    let id = HSTRING::from(our_id());
    let input = InputDll::load()?;
    input
        .set_startup(PCWSTR(id.as_ptr()))
        .then_some(())
        .ok_or_else(|| "Windows không đặt được Phím Mộc làm bàn phím khi đăng nhập.".into())
}

/// Chương trình gọi hàm này phải nhận tham số [`MAKE_DEFAULT_ARG`] và chạy [`make_default`].
fn add_as_default() -> Result<()> {
    // Đặt mặc định của Tiếng Việt xong thì Windows đưa bàn phím khác lên đầu danh sách nạp khi đăng
    // nhập, nên phải xem trước và đặt lại sau. Người đã có Phím Mộc mà chọn bắt đầu bằng bàn phím
    // khác thì giữ ý họ.
    let before = startup_layout();
    let is_new = !is_listed();
    let start = is_new || prefers_vietnamese() || before.as_deref().is_some_and(is_vietnamese);
    if let Some(layout) = before.filter(|l| is_new && !is_vietnamese(l)) {
        set_string(HKEY_CURRENT_USER, SETTINGS, SAVED_STARTUP, &layout)?;
    }
    layout_or_tip(0)?;
    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    // Thường được ngay ở lần hai; tối đa khoảng 5 giây cho máy chậm.
    for _ in 0..25 {
        let status = Command::new(&exe).arg(MAKE_DEFAULT_ARG).status();
        if status.map_err(|e| e.to_string())?.success() {
            return if start { start_with_us() } else { Ok(()) };
        }
        std::thread::sleep(Duration::from_millis(200));
    }
    Err(
        "Chưa đặt được Phím Mộc làm bàn phím mặc định của Tiếng Việt. \
         Bấm Win+Space để chọn Phím Mộc."
            .into(),
    )
}

/// Việc trả Windows lại như trước khi cài, từng phần. Phần nào hỏng thì [`forget`] để lại giá trị cũ của
/// phần đó: xoá đi thì không còn cách nào trả đúng nữa.
pub struct Restored {
    keyboards: Result<()>,
    hotkey: Result<()>,
    /// Bàn phím của Windows vừa hiện lại.
    shown: Vec<String>,
}

impl Restored {
    /// Những gì chưa trả lại được, kèm lý do, để nói với người dùng.
    pub fn problem(&self) -> Option<String> {
        let failed: Vec<String> = [
            ("phím nóng đổi bàn phím của Windows", &self.hotkey),
            ("danh sách bàn phím của Windows", &self.keyboards),
        ]
        .into_iter()
        .filter_map(|(what, result)| Some(format!("{what} ({})", result.as_ref().err()?)))
        .collect();
        (!failed.is_empty()).then(|| failed.join(", "))
    }

    /// Việc gỡ dừng giữa chừng mà bộ gõ còn nguyên: đưa mọi thứ lại như lúc chưa gỡ.
    pub fn undo(self) -> Result<()> {
        let enabled = enable();
        // Bước trên hỏng thì vẫn làm bước này, miễn là Tiếng Việt còn bàn phím để gõ.
        let hidden = if is_listed() {
            builtin::hide_again(&self.shown)
        } else {
            Ok(())
        };
        enabled.and(hidden)
    }

    fn still_needed(&self) -> Vec<&'static str> {
        [
            (SAVED_HOTKEY, &self.hotkey),
            (SAVED_STARTUP, &self.keyboards),
            (builtin::HIDDEN, &self.keyboards),
        ]
        .into_iter()
        .filter_map(|(name, result)| result.is_err().then_some(name))
        .collect()
    }
}

/// Trả bàn phím và phím nóng của Windows lại như trước khi cài. Chưa xoá gì của người dùng:
/// [`Restored::undo`] đưa lại được như cũ nếu việc gỡ dừng giữa chừng.
pub fn disable() -> Restored {
    // Trước khi bỏ Phím Mộc: Tiếng Việt mà hết bàn phím thì Windows bỏ luôn ngôn ngữ đó, thêm lại sẽ nằm cuối
    // danh sách.
    let (shown, builtin) = builtin::show_hidden();
    let listed = is_listed();
    let removed = layout_or_tip(ILOT_UNINSTALL);
    // Người dùng đã tự bỏ Phím Mộc khỏi danh sách, hay lần gỡ trước đã bỏ rồi, thì không còn gì để bỏ.
    let tip = if listed { removed } else { Ok(()) }.and(forget_default());
    let hotkey = match get_string(HKEY_CURRENT_USER, SETTINGS, SAVED_HOTKEY) {
        Some(old) if old.is_empty() => delete_value(HKEY_CURRENT_USER, TOGGLE, LAYOUT_HOTKEY),
        Some(old) => set_string(HKEY_CURRENT_USER, TOGGLE, LAYOUT_HOTKEY, &old),
        None => Ok(()),
    };
    reload_hotkeys();
    let startup = restore_startup();
    let base = undo_prepare();
    Restored {
        keyboards: builtin.and(tip).and(startup).and(base),
        hotkey,
        shown,
    }
}

/// Bỏ Phím Mộc thì Windows tự chọn bàn phím đứng đầu, có khi khác lúc chưa cài: trả lại như cũ.
fn restore_startup() -> Result<()> {
    let saved = get_string(HKEY_CURRENT_USER, SETTINGS, SAVED_STARTUP);
    let starts_vietnamese = startup_layout().as_deref().is_some_and(is_vietnamese);
    let id = match saved {
        // Còn bàn phím Tiếng Việt khác thì nó đứng đầu, dù trước kia không phải nó.
        Some(old) if starts_vietnamese => {
            Some(format!("{}:{old}", old.get(4..).unwrap_or_default()))
        }
        // Tiếng Việt vốn đứng đầu mà Windows lại đưa tiếng Anh lên.
        None if !starts_vietnamese && prefers_vietnamese() => {
            let language = format!("{LANGID_VIETNAMESE:04x}:");
            current_layouts()
                .into_iter()
                .find(|id| id.to_ascii_lowercase().starts_with(&language))
        }
        _ => None,
    };
    if let Some(id) = id {
        // Bàn phím đó không còn thì để Windows tự chọn.
        InputDll::load()?.set_startup(PCWSTR(HSTRING::from(id).as_ptr()));
    }
    Ok(())
}

/// [`disable`] cho bộ cài MSI: Windows Installer gọi mỗi bước trong một tiến trình riêng, nên điều cần nhớ phải nằm
/// trong registry. Phần nào trả lại được rồi thì bỏ giá trị cũ của nó: còn giá trị cũ nghĩa là chưa trả được.
pub fn leave() -> Result<()> {
    let restored = disable();
    let done = |result: &Result<()>, name| match result {
        Ok(()) => delete_value(HKEY_CURRENT_USER, SETTINGS, name),
        Err(e) => Err(e.clone()),
    };
    done(&restored.hotkey, SAVED_HOTKEY).and(done(&restored.keyboards, SAVED_STARTUP))
}

/// Windows Installer dừng việc gỡ giữa chừng sau [`leave`]: đưa bàn phím trở lại như lúc chưa gỡ.
pub fn come_back() -> Result<()> {
    let enabled = enable();
    let hidden = if is_listed() {
        builtin::hide_again(&builtin::hidden(SETTINGS))
    } else {
        Ok(())
    };
    enabled.and(hidden)
}

/// [`forget`] cho bộ cài MSI, sau [`leave`].
pub fn forget_after_leaving(keep: bool) -> Result<()> {
    let traces = phimmoc_config::delete_traces();
    if keep {
        signin::forget_old_values();
    }
    let saved = |name: &&str| get_string(HKEY_CURRENT_USER, SETTINGS, name).is_some();
    let mut needed: Vec<&str> = [SAVED_HOTKEY, SAVED_STARTUP]
        .into_iter()
        .filter(saved)
        .collect();
    if builtin::still_hidden() {
        needed.push(builtin::HIDDEN);
    }
    forget_settings(SETTINGS, keep, &needed).and(traces)
}

/// Dọn khoá cài đặt sau khi đã gỡ xong. `keep`: để lại bảng gõ tắt và cài đặt, chỉ bỏ phần ghi nhớ
/// của bộ cài.
pub fn forget(keep: bool, restored: &Restored) -> Result<()> {
    let traces = phimmoc_config::delete_traces();
    if keep {
        signin::forget_old_values();
    }
    forget_settings(SETTINGS, keep, &restored.still_needed()).and(traces)
}

/// `needed`: những giá trị phải để lại dù người dùng chọn gỡ sạch.
fn forget_settings(key: &str, keep: bool, needed: &[&str]) -> Result<()> {
    if !keep && needed.is_empty() {
        return delete_tree(HKEY_CURRENT_USER, key);
    }
    let (values, keys) = if keep {
        let ours = [
            SAVED_HOTKEY,
            SAVED_STARTUP,
            builtin::HIDDEN,
            phimmoc_config::FAULTS,
        ];
        (ours.map(String::from).to_vec(), Vec::new())
    } else {
        (
            value_names(HKEY_CURRENT_USER, key),
            subkeys(HKEY_CURRENT_USER, key),
        )
    };
    let values = values
        .iter()
        .filter(|name| !needed.contains(&name.as_str()))
        .map(|name| delete_value(HKEY_CURRENT_USER, key, name));
    let keys = keys
        .iter()
        .map(|name| delete_tree(HKEY_CURRENT_USER, &format!(r"{key}\{name}")));
    values.chain(keys).fold(Ok(()), Result::and)
}

#[cfg(test)]
mod tests {
    use super::*;

    const HOTKEY_LEFT: Restored = Restored {
        keyboards: Ok(()),
        hotkey: Err(String::new()),
        shown: Vec::new(),
    };
    const KEYBOARDS_LEFT: Restored = Restored {
        keyboards: Err(String::new()),
        hotkey: Ok(()),
        shown: Vec::new(),
    };
    const ALL_DONE: Restored = Restored {
        keyboards: Ok(()),
        hotkey: Ok(()),
        shown: Vec::new(),
    };

    /// Tạo một khoá cài đặt riêng, dọn nó như lúc gỡ, trả về những gì còn lại.
    fn after_forgetting(keep: bool, restored: &Restored) -> Result<(Vec<String>, Vec<String>)> {
        let name = format!("{keep}{}", restored.still_needed().len());
        let key = format!(r"Software\PhimMocThu-{}-{name}", std::process::id());
        for value in [
            SAVED_HOTKEY,
            SAVED_STARTUP,
            builtin::HIDDEN,
            phimmoc_config::FAULTS,
            "ToggleKey",
        ] {
            set_string(HKEY_CURRENT_USER, &key, value, "1")?;
        }
        set_string(
            HKEY_CURRENT_USER,
            &format!(r"{key}\Macros"),
            "vn",
            "Việt Nam",
        )?;
        forget_settings(&key, keep, &restored.still_needed())?;
        let mut values = value_names(HKEY_CURRENT_USER, &key);
        values.sort();
        let left = (values, subkeys(HKEY_CURRENT_USER, &key));
        delete_tree(HKEY_CURRENT_USER, &key)?;
        Ok(left)
    }

    /// Bản 2.2.1 xoá luôn giá trị cũ của phím nóng dù chưa trả lại được: Ctrl+Shift của Windows mất hẳn.
    #[test]
    fn what_could_not_be_restored_is_not_forgotten() -> Result<()> {
        let (values, keys) = after_forgetting(false, &HOTKEY_LEFT)?;
        assert_eq!(values, [SAVED_HOTKEY]);
        assert!(keys.is_empty(), "{keys:?}");
        let (values, keys) = after_forgetting(true, &HOTKEY_LEFT)?;
        assert_eq!(values, [SAVED_HOTKEY, "ToggleKey"]);
        assert_eq!(keys, ["Macros"]);
        let (values, _) = after_forgetting(false, &KEYBOARDS_LEFT)?;
        assert_eq!(values, [builtin::HIDDEN, SAVED_STARTUP]);
        assert!(
            HOTKEY_LEFT
                .problem()
                .is_some_and(|p| p.contains("phím nóng"))
        );
        Ok(())
    }

    #[test]
    fn everything_restored_leaves_nothing_behind() -> Result<()> {
        let (values, keys) = after_forgetting(false, &ALL_DONE)?;
        assert!(values.is_empty() && keys.is_empty(), "{values:?} {keys:?}");
        let (values, keys) = after_forgetting(true, &ALL_DONE)?;
        assert_eq!(values, ["ToggleKey"]);
        assert_eq!(keys, ["Macros"]);
        assert_eq!(ALL_DONE.problem(), None);
        Ok(())
    }
}
