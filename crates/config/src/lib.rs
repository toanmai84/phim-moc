//! Cài đặt của người dùng, lưu trong registry `HKCU\Software\PhimMoc`.
//!
//! Text service đọc lại mỗi khi được kích hoạt hoặc ứng dụng nhận focus (vài micro giây,
//! không làm khi đang xử lý phím), nên đổi cài đặt ở một nơi thì ứng dụng khác dùng theo
//! ngay lần focus sau. Ứng dụng sandbox (AppContainer) không đọc được khoá này thì dùng
//! mặc định.
//!
//! - `Config\InputMethod`: kiểu gõ; `OldToneStyle`: đặt dấu kiểu cũ (òa, úy); `SpellCheck`: kiểm
//!   tra chính tả; `ToggleKey`: phím tắt đổi V/E; `VietnameseInPassword`: bỏ dấu cả ở ô mật khẩu;
//!   `BracketVowels`: Telex, phím `[` `]` ra ơ, ư.
//!   `QuickConsonants`: gõ nhanh phụ âm (cc ra ch, g cuối từ ra ng).
//!   `EscUndoesMarks`: Esc trả lại nguyên phím của từ đang gõ. `UseMacros`: dùng gõ tắt.
//!   `TwiceRescues`: bấm phím đổi V/E hai lần liền thì chữa câu vừa gõ sai chế độ.
//!   `ShowModeAtCaret`: đổi V/E thì hiện phím gỗ V/E cạnh con trỏ.
//!   Dùng chung mọi nơi.
//! - `Macros\<chữ tắt>`: nội dung gõ tắt (chữ tắt viết thường).
//! - `Modes\<tên exe>`: chế độ của từng ứng dụng, 1 = tiếng Anh, 0 = tiếng Việt. Chỉ có
//!   ứng dụng mà người dùng đã từng bấm đổi V/E.
//!
//! Ứng dụng đóng gói (MSIX: Notepad mới…) ghi HKCU vào bản sao riêng, và bản sao đó che mất
//! giá trị thật mãi về sau. Vì vậy không khoá nào ở đây được ghi từ trong gói: bộ gõ nhờ
//! `phimmoc-settings.exe` chạy bên ngoài ghi giúp.
//!
//! Bộ kiểm thử đặt biến môi trường `PHIMMOC_SETTINGS_KEY` để dùng khoá riêng, không đụng
//! cài đặt thật của người dùng.

mod faults;
pub mod registry;

pub use faults::{NAME as FAULTS, faults, now, record_faults};

use std::sync::OnceLock;

use phimmoc_engine::{InputMethod, Macros, ToneStyle};
use windows::Win32::System::Registry::HKEY_CURRENT_USER;

use registry::{delete_value, get_dword, last_write, set_dword, set_string};

pub type Result<T> = std::result::Result<T, String>;

/// Khoá cài đặt của người dùng (dưới HKCU).
pub const DEFAULT_KEY: &str = r"Software\PhimMoc";

pub const INPUT_METHOD: &str = "InputMethod";
pub const OLD_TONE_STYLE: &str = "OldToneStyle";
pub const SPELL_CHECK: &str = "SpellCheck";
pub const BRACKET_VOWELS: &str = "BracketVowels";
pub const QUICK_CONSONANTS: &str = "QuickConsonants";
pub const ESC_UNDOES_MARKS: &str = "EscUndoesMarks";
pub const USE_MACROS: &str = "UseMacros";
pub const TWICE_RESCUES: &str = "TwiceRescues";
pub const SHOW_MODE_AT_CARET: &str = "ShowModeAtCaret";
pub const TOGGLE_KEY: &str = "ToggleKey";
pub const VIETNAMESE_IN_PASSWORD: &str = "VietnameseInPassword";

/// Phím tắt đổi tiếng Việt / tiếng Anh.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum ToggleKey {
    /// Bấm Ctrl+Shift rồi thả.
    #[default]
    CtrlShift,
    CtrlSpace,
    /// Chỉ đổi bằng nút V/E (Ctrl+Shift vướng game hay phần mềm khác).
    Off,
}

impl ToggleKey {
    /// Theo thứ tự số lưu trong registry.
    pub const ALL: [Self; 3] = [Self::CtrlShift, Self::CtrlSpace, Self::Off];

    /// Tên tổ hợp phím; `None` nếu không dùng phím tắt.
    pub fn name(self) -> Option<&'static str> {
        match self {
            Self::CtrlShift => Some("Ctrl+Shift"),
            Self::CtrlSpace => Some("Ctrl+Space"),
            Self::Off => None,
        }
    }
}

fn root() -> String {
    std::env::var("PHIMMOC_SETTINGS_KEY")
        .ok()
        .filter(|k| !k.is_empty())
        .unwrap_or_else(|| DEFAULT_KEY.to_string())
}

/// Có bật ghi vết chẩn đoán không. Luôn đọc ở chỗ thật, kể cả khi bộ thử dùng cài đặt riêng.
pub fn trace_enabled() -> bool {
    get_dword(
        HKEY_CURRENT_USER,
        &format!(r"{DEFAULT_KEY}\Config"),
        "Trace",
    )
    .is_some_and(|v| v != 0)
}

fn config_key() -> String {
    format!(r"{}\Config", root())
}

/// Một cài đặt chung dạng số, đã đổi sang giá trị lưu: (tên, số).
pub type Setting = (&'static str, u32);

pub fn method_setting(method: InputMethod) -> Setting {
    let code = match method {
        InputMethod::Telex => 0,
        InputMethod::SimpleTelex => 1,
        InputMethod::Vni => 2,
    };
    (INPUT_METHOD, code)
}

pub fn tone_setting(style: ToneStyle) -> Setting {
    (OLD_TONE_STYLE, u32::from(style == ToneStyle::Old))
}

pub fn spell_setting(on: bool) -> Setting {
    (SPELL_CHECK, u32::from(on))
}

pub fn bracket_setting(on: bool) -> Setting {
    (BRACKET_VOWELS, u32::from(on))
}

pub fn quick_setting(on: bool) -> Setting {
    (QUICK_CONSONANTS, u32::from(on))
}

pub fn esc_setting(on: bool) -> Setting {
    (ESC_UNDOES_MARKS, u32::from(on))
}

pub fn use_macros_setting(on: bool) -> Setting {
    (USE_MACROS, u32::from(on))
}

pub fn rescue_setting(on: bool) -> Setting {
    (TWICE_RESCUES, u32::from(on))
}

pub fn show_mode_setting(on: bool) -> Setting {
    (SHOW_MODE_AT_CARET, u32::from(on))
}

pub fn password_setting(vietnamese: bool) -> Setting {
    (VIETNAMESE_IN_PASSWORD, u32::from(vietnamese))
}

pub fn toggle_setting(key: ToggleKey) -> Setting {
    let code = match key {
        ToggleKey::CtrlShift => 0,
        ToggleKey::CtrlSpace => 1,
        ToggleKey::Off => 2,
    };
    (TOGGLE_KEY, code)
}

/// Cài đặt từ dạng chữ `Tên=số` (dòng lệnh của cửa sổ cài đặt); tên hay số lạ thì `None`.
pub fn parse_setting(text: &str) -> Option<Setting> {
    let (name, value) = text.split_once('=')?;
    let value = value.parse().ok()?;
    let (name, max) = [
        (INPUT_METHOD, 2),
        (OLD_TONE_STYLE, 1),
        (SPELL_CHECK, 1),
        (BRACKET_VOWELS, 1),
        (QUICK_CONSONANTS, 1),
        (ESC_UNDOES_MARKS, 1),
        (USE_MACROS, 1),
        (TWICE_RESCUES, 1),
        (SHOW_MODE_AT_CARET, 1),
        (TOGGLE_KEY, 2),
        (VIETNAMESE_IN_PASSWORD, 1),
    ]
    .into_iter()
    .find(|(n, _)| *n == name)?;
    (value <= max).then_some((name, value))
}

pub fn save((name, value): Setting) -> Result<()> {
    set_dword(HKEY_CURRENT_USER, &config_key(), name, value)
}

/// Cài đặt này đã nằm trong registry chưa.
pub fn is_saved((name, value): Setting) -> bool {
    get_dword(HKEY_CURRENT_USER, &config_key(), name) == Some(value)
}

/// Các cài đặt chung, đọc từ một lần mở khoá. Chưa lưu gì hay không đọc được thì là mặc định.
pub struct Config(Option<registry::Key>);

impl Config {
    pub fn open() -> Self {
        Self(registry::Key::open(HKEY_CURRENT_USER, &config_key()))
    }

    fn read(&self, name: &str) -> Option<u32> {
        self.0.as_ref()?.dword(name)
    }

    /// Kiểu gõ đã lưu; chưa lưu, không đọc được hoặc giá trị lạ thì là Telex.
    pub fn input_method(&self) -> InputMethod {
        match self.read(INPUT_METHOD) {
            Some(1) => InputMethod::SimpleTelex,
            Some(2) => InputMethod::Vni,
            _ => InputMethod::default(),
        }
    }

    /// Kiểu đặt dấu thanh đã lưu; chưa lưu thì là kiểu mới (oà, uý).
    pub fn tone_style(&self) -> ToneStyle {
        match self.read(OLD_TONE_STYLE) {
            Some(1) => ToneStyle::Old,
            _ => ToneStyle::default(),
        }
    }

    /// Kiểm tra chính tả; chưa lưu thì bật.
    pub fn spell_check(&self) -> bool {
        self.read(SPELL_CHECK) != Some(0)
    }

    /// Telex: phím `[` `]` ra ơ, ư; chưa lưu thì không, vì `[ ]` cần khi viết mã.
    pub fn bracket_vowels(&self) -> bool {
        self.read(BRACKET_VOWELS) == Some(1)
    }

    /// Gõ nhanh phụ âm; chưa lưu thì không, vì "tag", "fan" cũng thành chữ Việt.
    pub fn quick_consonants(&self) -> bool {
        self.read(QUICK_CONSONANTS) == Some(1)
    }

    /// Esc bỏ dấu của từ đang gõ; chưa lưu thì không, vì Esc cần cho Vim, đóng hộp thoại…
    pub fn esc_undoes_marks(&self) -> bool {
        self.read(ESC_UNDOES_MARKS) == Some(1)
    }

    /// Dùng gõ tắt; chưa lưu thì có. Tắt đi thì bảng gõ tắt vẫn còn nguyên.
    pub fn use_macros(&self) -> bool {
        self.read(USE_MACROS) != Some(0)
    }

    /// Bấm phím đổi V/E hai lần liền thì chữa câu vừa gõ; chưa lưu thì có.
    pub fn twice_rescues(&self) -> bool {
        self.read(TWICE_RESCUES) != Some(0)
    }

    /// Đổi V/E thì hiện phím gỗ cạnh con trỏ; chưa lưu thì có.
    pub fn show_mode_at_caret(&self) -> bool {
        self.read(SHOW_MODE_AT_CARET) != Some(0)
    }

    /// Bỏ dấu cả ở ô mật khẩu; chưa lưu thì không (gõ thẳng).
    pub fn vietnamese_in_password(&self) -> bool {
        self.read(VIETNAMESE_IN_PASSWORD) == Some(1)
    }

    /// Phím tắt đổi V/E; chưa lưu hoặc giá trị lạ thì là Ctrl+Shift.
    pub fn toggle_key(&self) -> ToggleKey {
        self.read(TOGGLE_KEY)
            .and_then(|code| ToggleKey::ALL.get(code as usize).copied())
            .unwrap_or_default()
    }
}

fn macros_key() -> String {
    format!(r"{}\Macros", root())
}

/// Dấu thời gian của bảng gõ tắt: khác lần trước thì mới cần đọc lại cả bảng.
pub fn macros_stamp() -> u64 {
    last_write(HKEY_CURRENT_USER, &macros_key()).unwrap_or(0)
}

/// Bảng gõ tắt. Mục không hợp lệ (sửa tay trong registry) bị bỏ qua.
pub fn macros() -> Macros {
    let mut table = Macros::default();
    for (name, text) in registry::strings(HKEY_CURRENT_USER, &macros_key()) {
        let _ = table.insert(&name, &text);
    }
    table
}

/// Lưu một mục (chữ tắt đã viết thường, lấy từ [`Macros::insert`]).
pub fn save_macro(name: &str, text: &str) -> Result<()> {
    set_string(HKEY_CURRENT_USER, &macros_key(), name, text)
}

pub fn delete_macro(name: &str) -> Result<()> {
    delete_value(HKEY_CURRENT_USER, &macros_key(), name)
}

/// Tên file chạy của ứng dụng hiện tại (chữ thường, không kèm đường dẫn).
pub fn app_name() -> Option<&'static str> {
    static NAME: OnceLock<Option<String>> = OnceLock::new();
    NAME.get_or_init(|| {
        let path = std::env::current_exe().ok()?;
        Some(path.file_name()?.to_string_lossy().to_lowercase())
    })
    .as_deref()
}

fn modes_key() -> String {
    format!(r"{}\Modes", root())
}

/// Chế độ đã nhớ cho ứng dụng này (`true`: tiếng Anh); `None` nếu chưa từng đổi.
pub fn app_english() -> Option<bool> {
    get_dword(HKEY_CURRENT_USER, &modes_key(), app_name()?).map(|v| v != 0)
}

/// Các ứng dụng đã nhớ chế độ, xếp theo tên (`true`: tiếng Anh).
pub fn app_modes() -> Vec<(String, bool)> {
    let key = modes_key();
    let mut modes: Vec<_> = registry::value_names(HKEY_CURRENT_USER, &key)
        .into_iter()
        .filter_map(|name| {
            let value = get_dword(HKEY_CURRENT_USER, &key, &name)?;
            Some((name, value != 0))
        })
        .collect();
    modes.sort();
    modes
}

/// `app`: tên file chạy viết thường (từ [`app_name`] hoặc [`parse_app`]).
pub fn save_app_mode(app: &str, english: bool) -> Result<()> {
    set_dword(HKEY_CURRENT_USER, &modes_key(), app, u32::from(english))
}

/// Quên chế độ của một ứng dụng: lần mở sau nó bắt đầu bằng tiếng Việt.
pub fn forget_app(app: &str) -> Result<()> {
    delete_value(HKEY_CURRENT_USER, &modes_key(), app)
}

/// Tên ứng dụng do người dùng nhập: nhận cả đường dẫn, thêm ".exe" nếu thiếu.
pub fn parse_app(text: &str) -> Option<String> {
    let name = text.trim().trim_matches('"').rsplit(['\\', '/']).next()?;
    let mut name = name.trim().to_lowercase();
    let bad = |c: char| c.is_control() || ":*?\"<>|".contains(c);
    if name.is_empty() || name.chars().count() > 120 || name.contains(bad) {
        return None;
    }
    if !name.ends_with(".exe") {
        name.push_str(".exe");
    }
    (name != ".exe").then_some(name)
}

#[cfg(test)]
mod tests {
    use super::registry::get_string;
    use super::*;

    #[test]
    fn settings_parse_only_known_names_and_values() {
        for m in [
            InputMethod::Telex,
            InputMethod::SimpleTelex,
            InputMethod::Vni,
        ] {
            let (name, value) = method_setting(m);
            assert_eq!(
                parse_setting(&format!("{name}={value}")),
                Some((name, value))
            );
        }
        for on in [false, true] {
            for setting in [
                use_macros_setting(on),
                rescue_setting(on),
                show_mode_setting(on),
            ] {
                let text = format!("{}={}", setting.0, setting.1);
                assert_eq!(parse_setting(&text), Some(setting));
            }
        }
        for bad in [
            "InputMethod=3",
            "UseMacros=2",
            "SpellCheck=2",
            "ToggleKey=3",
            "Khac=1",
            "InputMethod",
            "=1",
            "InputMethod=-1",
        ] {
            assert_eq!(parse_setting(bad), None, "{bad}");
        }
    }

    #[test]
    fn toggle_keys_match_their_codes() {
        for (code, key) in (0..).zip(ToggleKey::ALL) {
            let setting = toggle_setting(key);
            assert_eq!(setting, (TOGGLE_KEY, code));
            assert_eq!(parse_setting(&format!("ToggleKey={code}")), Some(setting));
        }
    }

    #[test]
    fn app_names_are_normalized() {
        for (text, app) in [
            ("Code.exe", "code.exe"),
            (" photoshop ", "photoshop.exe"),
            (r#""C:\Program Files\My App\My App.EXE""#, "my app.exe"),
            ("D:/tools/vim", "vim.exe"),
        ] {
            assert_eq!(parse_app(text).as_deref(), Some(app), "{text}");
        }
        for bad in ["", "  ", ".exe", "a|b", r"C:\", "a\nb", &"x".repeat(200)] {
            assert_eq!(parse_app(bad), None, "{bad:?}");
        }
    }

    #[test]
    fn long_strings_and_stamps_round_trip() {
        let key = format!(r"Software\PhimMoc-test-{}", std::process::id());
        let root = HKEY_CURRENT_USER;
        assert_eq!(last_write(root, &key), None);
        let text = "Cộng hoà xã hội chủ nghĩa Việt Nam ".repeat(20);
        assert_eq!(set_string(root, &key, "chxh", &text), Ok(()));
        assert!(last_write(root, &key).is_some_and(|t| t > 0));
        assert_eq!(get_string(root, &key, "chxh"), Some(text));
        assert_eq!(registry::value_names(root, &key), ["chxh"]);
        assert_eq!(
            registry::strings(root, &key),
            [(
                "chxh".into(),
                "Cộng hoà xã hội chủ nghĩa Việt Nam ".repeat(20)
            )]
        );
        // Mục quá dài hoặc không phải chữ nằm giữa: các mục khác vẫn đọc được.
        assert_eq!(set_string(root, &key, &"d".repeat(300), "x"), Ok(()));
        assert_eq!(set_string(root, &key, "e", &"x".repeat(5000)), Ok(()));
        assert_eq!(set_dword(root, &key, "f", 1), Ok(()));
        assert_eq!(set_string(root, &key, "vn", "Việt Nam"), Ok(()));
        assert_eq!(registry::strings(root, &key).len(), 2);
        assert_eq!(registry::value_names(root, &key).len(), 4);
        assert_eq!(registry::delete_tree(root, &key), Ok(()));
    }
}
