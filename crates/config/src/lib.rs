//! Cài đặt của người dùng, lưu trong registry `HKCU\Software\PhimMoc`.
//!
//! Text service đọc lại mỗi khi được kích hoạt hoặc ứng dụng nhận focus (vài micro giây,
//! không làm khi đang xử lý phím), nên đổi cài đặt ở một nơi thì ứng dụng khác dùng theo
//! ngay lần focus sau. Ứng dụng sandbox (AppContainer) không đọc được khoá này thì dùng
//! mặc định.
//!
//! - `Config\InputMethod`: kiểu gõ; `OldToneStyle`: đặt dấu kiểu cũ (òa, úy); `SpellCheck`: kiểm
//!   tra chính tả; `FixSpelling`: sửa chữ viết sai (hỏi với ngã…); `ToggleKey`: phím tắt đổi V/E; `VietnameseInPassword`: bỏ dấu cả ở ô mật khẩu, ô email;
//!   `BracketVowels`: Telex, phím `[` `]` ra ơ, ư.
//!   `QuickConsonants`: gõ nhanh phụ âm (cc ra ch, g cuối từ ra ng).
//!   `EscUndoesMarks`: Esc trả lại nguyên phím của từ đang gõ. `UseMacros`: dùng gõ tắt.
//!   `TwiceRescues`: bấm phím đổi V/E hai lần liền thì chữa câu vừa gõ sai chế độ.
//!   `ShowModeAtCaret`: đổi V/E thì hiện phím gỗ V/E cạnh con trỏ.
//!   `Capitalize`: tự viết hoa đầu câu.
//!   Dùng chung mọi nơi.
//! - `Macros\<chữ tắt>`: nội dung gõ tắt (chữ tắt viết thường).
//! - `Output\<tên exe>`: cách đưa chữ vào ứng dụng ([`Output`]). Chỉ có ứng dụng mà người dùng đã tự chọn.
//! - `Capitals\<tên exe>`: 0 = ứng dụng này không tự viết hoa đầu câu, 1 = có, khác với mặc định của nó
//!   ([`capitalizes_by_default`]).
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
mod toggle;

pub use faults::{NAME as FAULTS, faults, now, record_faults};
pub use toggle::ToggleKey;

use std::path::PathBuf;
use std::sync::OnceLock;

use phimmoc_engine::{Charset, InputMethod, Macros, ToneStyle};
use windows::Win32::Foundation::CloseHandle;
use windows::Win32::System::Diagnostics::ToolHelp::{
    CreateToolhelp32Snapshot, PROCESSENTRY32W, Process32FirstW, Process32NextW, TH32CS_SNAPPROCESS,
};
use windows::Win32::System::Registry::HKEY_CURRENT_USER;

use registry::{delete_value, get_dword, last_write, set_dword, set_string};

pub type Result<T> = std::result::Result<T, String>;

/// Khoá cài đặt của người dùng (dưới HKCU).
pub const DEFAULT_KEY: &str = r"Software\PhimMoc";

pub const INPUT_METHOD: &str = "InputMethod";
pub const OLD_TONE_STYLE: &str = "OldToneStyle";
pub const SPELL_CHECK: &str = "SpellCheck";
pub const FIX_SPELLING: &str = "FixSpelling";
pub const BRACKET_VOWELS: &str = "BracketVowels";
pub const QUICK_CONSONANTS: &str = "QuickConsonants";
pub const ESC_UNDOES_MARKS: &str = "EscUndoesMarks";
pub const USE_MACROS: &str = "UseMacros";
pub const TWICE_RESCUES: &str = "TwiceRescues";
pub const SHOW_MODE_AT_CARET: &str = "ShowModeAtCaret";
pub const CAPITALIZE: &str = "Capitalize";
pub const TOGGLE_KEY: &str = "ToggleKey";
pub const VIETNAMESE_IN_PASSWORD: &str = "VietnameseInPassword";

fn root() -> String {
    std::env::var("PHIMMOC_SETTINGS_KEY")
        .ok()
        .filter(|k| !k.is_empty())
        .unwrap_or_else(|| DEFAULT_KEY.to_string())
}

/// Có bật ghi vết chẩn đoán không. Bộ thử dùng cài đặt riêng thì bật ở chỗ nào cũng được: người tìm lỗi bật ở
/// chỗ thật, bài thử quyền riêng tư bật ở khoá của nó.
pub fn trace_enabled() -> bool {
    [format!(r"{DEFAULT_KEY}\Config"), config_key()]
        .iter()
        .any(|key| get_dword(HKEY_CURRENT_USER, key, "Trace").is_some_and(|v| v != 0))
}

/// Tệp ghi vết, trong thư mục riêng của từng tài khoản: tài khoản khác trên máy không đọc được.
/// Ứng dụng đóng gói thì Windows đưa vào bản sao riêng của gói. Tiến trình không có thư mục đó
/// (dịch vụ) thì không ghi.
pub fn trace_path() -> Option<PathBuf> {
    let dir = PathBuf::from(std::env::var_os("LOCALAPPDATA")?);
    dir.is_absolute().then(|| dir.join("phimmoc-trace.log"))
}

/// Phần cũ của tệp ghi vết, tách ra khi tệp đầy.
pub fn old_trace_path() -> Option<PathBuf> {
    Some(trace_path()?.with_extension("cu.log"))
}

/// Xoá các tệp ghi vết.
pub fn delete_traces() -> Result<()> {
    // Các bản trước ghi ở thư mục chung; tệp do tài khoản khác tạo thì không xoá được, đành để lại.
    let _ = std::fs::remove_file(r"C:\Users\Public\phimmoc-trace.log");
    [trace_path(), old_trace_path()]
        .into_iter()
        .flatten()
        .map(|path| match std::fs::remove_file(&path) {
            Err(e) if e.kind() != std::io::ErrorKind::NotFound => {
                Err(format!("Không xoá được {}: {e}", path.display()))
            }
            _ => Ok(()),
        })
        .fold(Ok(()), Result::and)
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

pub fn fix_spelling_setting(on: bool) -> Setting {
    (FIX_SPELLING, u32::from(on))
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

pub fn capitalize_setting(on: bool) -> Setting {
    (CAPITALIZE, u32::from(on))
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
    (TOGGLE_KEY, key.code())
}

/// Cài đặt từ dạng chữ `Tên=số` (dòng lệnh của cửa sổ cài đặt); tên hay số lạ thì `None`.
pub fn parse_setting(text: &str) -> Option<Setting> {
    let (name, value) = text.split_once('=')?;
    let value = value.parse().ok()?;
    if name == TOGGLE_KEY {
        return ToggleKey::from_code(value).map(toggle_setting);
    }
    let (name, max) = [
        (INPUT_METHOD, 2),
        (OLD_TONE_STYLE, 1),
        (SPELL_CHECK, 1),
        (FIX_SPELLING, 1),
        (BRACKET_VOWELS, 1),
        (QUICK_CONSONANTS, 1),
        (ESC_UNDOES_MARKS, 1),
        (USE_MACROS, 1),
        (CAPITALIZE, 1),
        (TWICE_RESCUES, 1),
        (SHOW_MODE_AT_CARET, 1),
        (VIETNAMESE_IN_PASSWORD, 1),
    ]
    .into_iter()
    .find(|(n, _)| *n == name)?;
    (value <= max).then_some((name, value))
}

pub fn save((name, value): Setting) -> Result<()> {
    set_dword(HKEY_CURRENT_USER, &config_key(), name, value)
}

/// Giá trị đang nằm trong registry của một cài đặt chung.
pub fn saved(name: &str) -> Option<u32> {
    get_dword(HKEY_CURRENT_USER, &config_key(), name)
}

/// Các cài đặt chung, đọc từ một lần mở khoá. Chưa lưu gì hay không đọc được thì là mặc định.
pub struct Config {
    key: Option<registry::Key>,
    chosen: Vec<Setting>,
}

impl Config {
    pub fn open() -> Self {
        Self::open_with(Vec::new())
    }

    /// `chosen`: những lựa chọn vừa có, dùng thay cho giá trị trong registry.
    pub fn open_with(chosen: Vec<Setting>) -> Self {
        let key = registry::Key::open(HKEY_CURRENT_USER, &config_key());
        Self { key, chosen }
    }

    fn read(&self, name: &str) -> Option<u32> {
        match self.chosen.iter().find(|(n, _)| *n == name) {
            Some(&(_, value)) => Some(value),
            None => self.key.as_ref()?.dword(name),
        }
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

    /// Sửa chữ viết sai chính tả; chưa lưu thì có. Chỉ có tác dụng khi bật kiểm tra chính tả.
    pub fn fix_spelling(&self) -> bool {
        self.read(FIX_SPELLING) != Some(0)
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

    /// Tự viết hoa đầu câu; chưa lưu thì không.
    pub fn capitalize(&self) -> bool {
        self.read(CAPITALIZE) == Some(1)
    }

    /// Bấm phím đổi V/E hai lần liền thì chữa câu vừa gõ; chưa lưu thì có.
    pub fn twice_rescues(&self) -> bool {
        self.read(TWICE_RESCUES) != Some(0)
    }

    /// Đổi V/E thì hiện phím gỗ cạnh con trỏ; chưa lưu thì có.
    pub fn show_mode_at_caret(&self) -> bool {
        self.read(SHOW_MODE_AT_CARET) != Some(0)
    }

    /// Bỏ dấu cả ở ô mật khẩu, ô email; chưa lưu thì không (gõ thẳng).
    pub fn vietnamese_in_password(&self) -> bool {
        self.read(VIETNAMESE_IN_PASSWORD) == Some(1)
    }

    /// Phím tắt đổi V/E; chưa lưu hoặc giá trị lạ thì là Ctrl+Shift.
    pub fn toggle_key(&self) -> ToggleKey {
        self.read(TOGGLE_KEY)
            .and_then(ToggleKey::from_code)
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

/// Tên ứng dụng để nhớ chế độ V/E. Hai chương trình của Windows đứng ra nhận phím thay cho nhiều ứng dụng: phần
/// web nhúng (WebView2) và cửa sổ dòng lệnh. Nhớ chung một tên thì đổi ở ứng dụng này lại đổi luôn ứng dụng kia.
pub fn mode_owner() -> Option<&'static str> {
    static NAME: OnceLock<Option<String>> = OnceLock::new();
    NAME.get_or_init(|| {
        let own = app_name()?;
        let owner = match own {
            "msedgewebview2.exe" => {
                webview_owner(std::env::args_os().filter_map(|a| a.into_string().ok()))
            }
            // Có người tự gõ `conhost.exe lệnh` thì tiến trình mẹ không phải chương trình chạy trong đó.
            CONSOLE
                if std::env::args_os()
                    .nth(1)
                    .is_some_and(|a| a.to_string_lossy().starts_with("0x")) =>
            {
                parent_name().as_deref().and_then(parse_app)
            }
            _ => None,
        };
        Some(owner.unwrap_or_else(|| own.to_owned()))
    })
    .as_deref()
}

/// Cửa sổ dòng lệnh kiểu cũ của Windows.
const CONSOLE: &str = "conhost.exe";

/// WebView2 ghi tên ứng dụng dùng nó trong chính dòng lệnh của mình.
fn webview_owner(mut args: impl Iterator<Item = String>) -> Option<String> {
    args.find_map(|a| parse_app(a.strip_prefix("--webview-exe-name=")?))
}

/// Tên file của tiến trình đã mở tiến trình này: với cửa sổ dòng lệnh là chương trình chạy trong đó.
fn parent_name() -> Option<String> {
    let mut entry = PROCESSENTRY32W {
        dwSize: size_of::<PROCESSENTRY32W>() as u32,
        ..Default::default()
    };
    let mut all = Vec::new();
    unsafe {
        let list = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0).ok()?;
        let mut more = Process32FirstW(list, &mut entry).is_ok();
        while more {
            all.push((
                entry.th32ProcessID,
                entry.th32ParentProcessID,
                entry.szExeFile,
            ));
            more = Process32NextW(list, &mut entry).is_ok();
        }
        let _ = CloseHandle(list);
    }
    let own = std::process::id();
    let parent = all.iter().find(|p| p.0 == own)?.1;
    let name = &all.iter().find(|p| p.0 == parent)?.2;
    let end = name.iter().position(|&c| c == 0).unwrap_or(name.len());
    Some(String::from_utf16_lossy(&name[..end]))
}

/// Cách đưa chữ vào một ứng dụng.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Output {
    #[default]
    Normal,
    /// Gõ thẳng: thay chữ ngay trong hàng đợi của ứng dụng, cho nơi tắt bộ gõ (game…).
    Direct,
    /// Chữ ra theo bảng mã cũ TCVN3, cho font .VnTime.
    Tcvn3,
    /// Chữ ra theo bảng mã cũ VNI Windows, cho font VNI-Times.
    Vni,
}

impl Output {
    pub const ALL: [Self; 4] = [Self::Normal, Self::Direct, Self::Tcvn3, Self::Vni];

    /// Bảng mã của chữ nằm trong ứng dụng.
    pub fn charset(self) -> Charset {
        match self {
            Self::Normal | Self::Direct => Charset::Unicode,
            Self::Tcvn3 => Charset::Tcvn3,
            Self::Vni => Charset::Vni,
        }
    }

    fn from_code(code: u32) -> Self {
        Self::ALL
            .into_iter()
            .find(|o| *o as u32 == code)
            .unwrap_or_default()
    }
}

fn output_key() -> String {
    format!(r"{}\Output", root())
}

/// Cách đưa chữ vào `app`; chưa chọn hoặc giá trị lạ thì như thường.
pub fn output_of(app: &str) -> Output {
    get_dword(HKEY_CURRENT_USER, &output_key(), app).map_or(Output::Normal, Output::from_code)
}

/// Cách đưa chữ vào ứng dụng hiện tại.
pub fn app_output() -> Output {
    mode_owner().map_or(Output::Normal, output_of)
}

/// `app`: như ở [`save_app_mode`].
pub fn save_app_output(app: &str, output: Output) -> Result<()> {
    match output {
        Output::Normal => delete_value(HKEY_CURRENT_USER, &output_key(), app),
        _ => set_dword(HKEY_CURRENT_USER, &output_key(), app, output as u32),
    }
}

fn capitals_key() -> String {
    format!(r"{}\Capitals", root())
}

/// Nơi viết mã, gõ lệnh: dòng mới không phải là câu mới.
const CODE_APPS: [&str; 9] = [
    "code.exe",
    "code - insiders.exe",
    "vscodium.exe",
    "cursor.exe",
    "windsurf.exe",
    "zed.exe",
    "devenv.exe",
    "windowsterminal.exe",
    "wezterm-gui.exe",
];

/// Người dùng chưa chọn riêng cho `app` thì có tự viết hoa đầu câu ở đó không.
pub fn capitalizes_by_default(app: &str) -> bool {
    !CODE_APPS.contains(&app)
}

/// Có tự viết hoa đầu câu ở `app` không, khi đã bật cài đặt chung ([`Config::capitalize`]).
pub fn capitalizes_in(app: &str) -> bool {
    get_dword(HKEY_CURRENT_USER, &capitals_key(), app)
        .map_or_else(|| capitalizes_by_default(app), |v| v != 0)
}

/// `app`: như ở [`save_app_mode`].
pub fn save_app_capitals(app: &str, on: bool) -> Result<()> {
    if on == capitalizes_by_default(app) {
        delete_value(HKEY_CURRENT_USER, &capitals_key(), app)
    } else {
        set_dword(HKEY_CURRENT_USER, &capitals_key(), app, u32::from(on))
    }
}

fn modes_key() -> String {
    format!(r"{}\Modes", root())
}

/// Chế độ đã nhớ cho ứng dụng này (`true`: tiếng Anh); `None` nếu chưa từng đổi.
pub fn app_english() -> Option<bool> {
    let (own, owner) = (app_name()?, mode_owner()?);
    let read = |app: &str| get_dword(HKEY_CURRENT_USER, &modes_key(), app).map(|v| v != 0);
    // Người đã đặt E cho mọi cửa sổ dòng lệnh thì chương trình chưa đổi lần nào vẫn theo đó.
    read(owner).or_else(|| (own == CONSOLE).then(|| read(own)).flatten())
}

/// Những gì đang nhớ về một ứng dụng.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct App {
    pub name: String,
    pub english: bool,
    pub output: Output,
    /// Tự viết hoa đầu câu, khi đã bật cài đặt chung.
    pub capitals: bool,
}

/// Các ứng dụng đã nhớ chế độ hay cách gõ, xếp theo tên.
pub fn apps() -> Vec<App> {
    let names = |key: String| registry::value_names(HKEY_CURRENT_USER, &key);
    let mut all = names(modes_key());
    all.extend(names(output_key()));
    all.extend(names(capitals_key()));
    all.sort();
    all.dedup();
    all.into_iter()
        .map(|name| App {
            english: get_dword(HKEY_CURRENT_USER, &modes_key(), &name).is_some_and(|v| v != 0),
            output: output_of(&name),
            capitals: capitalizes_in(&name),
            name,
        })
        .collect()
}

/// `app`: tên file chạy viết thường (từ [`app_name`] hoặc [`parse_app`]).
pub fn save_app_mode(app: &str, english: bool) -> Result<()> {
    set_dword(HKEY_CURRENT_USER, &modes_key(), app, u32::from(english))
}

/// Quên một ứng dụng: lần mở sau nó bắt đầu bằng tiếng Việt, gõ như thường.
pub fn forget_app(app: &str) -> Result<()> {
    save_app_output(app, Output::Normal)?;
    delete_value(HKEY_CURRENT_USER, &capitals_key(), app)?;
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
    fn toggle_keys_are_checked() {
        for key in [ToggleKey::CTRL_SHIFT, ToggleKey::CTRL_SPACE, ToggleKey::OFF] {
            let setting = toggle_setting(key);
            assert_eq!(
                parse_setting(&format!("ToggleKey={}", setting.1)),
                Some(setting)
            );
        }
        // Alt+Z, và Ctrl+C.
        assert_eq!(parse_setting("ToggleKey=602"), Some((TOGGLE_KEY, 602)));
        assert_eq!(parse_setting("ToggleKey=323"), None);
    }

    #[test]
    fn a_web_view_belongs_to_the_app_that_shows_it() {
        let owner = |args: &[&str]| webview_owner(args.iter().map(|a| (*a).to_owned()));
        assert_eq!(
            owner(&[
                "msedgewebview2.exe",
                "--webview-exe-name=ms-Teams.exe",
                "--lang=vi"
            ]),
            Some("ms-teams.exe".to_owned())
        );
        assert_eq!(owner(&["msedgewebview2.exe", "--type=gpu-process"]), None);
        assert_eq!(owner(&["--webview-exe-name="]), None);
    }

    #[test]
    fn an_ordinary_app_keeps_its_own_name() {
        assert_eq!(mode_owner(), app_name());
        // Bài thử luôn do một chương trình khác chạy.
        assert!(parent_name().is_some_and(|n| n.to_lowercase().ends_with(".exe")));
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
