//! Tìm (và sửa) những chỗ cài đặt của Windows làm Phím Mộc không gõ được.

use std::path::Path;

use phimmoc_config::registry::{get_string, subkeys, value_names};
use phimmoc_config::{Config, Result, ToggleKey};
use phimmoc_tsf::{CLSID_PHIMMOC, LANGID_VIETNAMESE, PROFILE_PHIMMOC};
use windows::Win32::System::Registry::{HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE};

use crate::{
    LANGUAGES, LAYOUT_HOTKEY, TOGGLE, VIETNAMESE_DEFAULT, add_as_default, is_vietnamese,
    prefers_vietnamese, release_hotkey, start_with_us, startup_layout,
};

/// Phím nóng của Windows.
const ALT_SHIFT: &str = "1";
const CTRL_SHIFT: &str = "2";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Problem {
    /// Windows không còn biết bộ gõ, hoặc file DLL đã mất.
    NotInstalled,
    /// Không có trong danh sách bàn phím của người dùng.
    NotListed,
    /// Tiếng Việt đang mặc định dùng một bàn phím khác.
    NotDefault,
    /// Đăng nhập xong Windows dùng bàn phím khác trước, một lúc sau mới tới Phím Mộc.
    NotAtStartup,
    /// Windows cũng dùng phím đổi V/E (Ctrl+Shift, Alt+Shift) để đổi bàn phím.
    LayoutHotkey,
    /// Windows cũng dùng phím đổi V/E để đổi ngôn ngữ.
    LanguageHotkey,
}

impl Problem {
    pub fn text(self) -> &'static str {
        match self {
            Self::NotInstalled => {
                "Windows không tìm thấy bộ gõ Phím Mộc. Hãy chạy lại bộ cài phimmoc-setup.exe."
            }
            Self::NotListed => "Phím Mộc không có trong danh sách bàn phím của Windows.",
            Self::NotDefault => {
                "Tiếng Việt đang dùng một bàn phím khác, nên Alt+Shift không chọn Phím Mộc."
            }
            Self::NotAtStartup => {
                "Khi vừa đăng nhập, Windows dùng bàn phím khác trước, một lúc sau mới tới Phím Mộc."
            }
            Self::LayoutHotkey => {
                "Windows cũng dùng phím đổi V/E đang chọn để đổi bàn phím, nên đổi V/E có thể tắt luôn Phím Mộc."
            }
            Self::LanguageHotkey => {
                "Windows đang dùng chính phím đổi V/E đang chọn để đổi ngôn ngữ. Hãy chọn \
                 phím tắt khác trong cửa sổ này, ví dụ Ctrl+Space."
            }
        }
    }

    /// Sửa được từ đây không (không thì `text` đã nói phải làm gì).
    pub fn can_fix(self) -> bool {
        matches!(
            self,
            Self::NotListed | Self::NotDefault | Self::NotAtStartup | Self::LayoutHotkey
        )
    }

    pub fn fix(self) -> Result<()> {
        match self {
            Self::NotListed | Self::NotDefault => add_as_default(),
            Self::NotAtStartup => start_with_us(),
            Self::LayoutHotkey => release_hotkey(),
            Self::NotInstalled | Self::LanguageHotkey => Err(self.text().into()),
        }
    }
}

/// Những gì đọc được từ Windows.
#[derive(Debug, Default)]
struct State {
    installed: bool,
    /// Bàn phím của người dùng, dạng `0409:00000409` hoặc `042A:{…}{…}`.
    keyboards: Vec<String>,
    /// CLSID bàn phím mặc định của Tiếng Việt.
    default: Option<String>,
    /// Tiếng Việt đứng đầu danh sách ngôn ngữ, mà lúc đăng nhập Windows dùng bàn phím khác.
    late_at_startup: bool,
    layout_hotkey: Option<String>,
    language_hotkey: Option<String>,
    /// Phím đổi V/E, nếu nó là một phím nóng của Windows.
    ours: Option<&'static str>,
}

impl State {
    fn read() -> Self {
        let toggle = |name| get_string(HKEY_CURRENT_USER, TOGGLE, name);
        Self {
            installed: is_installed(),
            keyboards: subkeys(HKEY_CURRENT_USER, LANGUAGES)
                .iter()
                .flat_map(|tag| value_names(HKEY_CURRENT_USER, &format!(r"{LANGUAGES}\{tag}")))
                .filter(|name| name.contains(':'))
                .collect(),
            default: get_string(HKEY_CURRENT_USER, VIETNAMESE_DEFAULT, "Default"),
            late_at_startup: prefers_vietnamese()
                && startup_layout().is_some_and(|l| !is_vietnamese(&l)),
            layout_hotkey: toggle(LAYOUT_HOTKEY),
            // Windows cũ chỉ ghi "Hotkey".
            language_hotkey: toggle("Language Hotkey").or_else(|| toggle("Hotkey")),
            ours: windows_hotkey(Config::open().toggle_key()),
        }
    }

    fn problems(&self) -> Vec<Problem> {
        if !self.installed {
            // Chưa có bộ gõ thì những chỗ khác sửa cũng vô ích.
            return vec![Problem::NotInstalled];
        }
        let ours = format!("{{{CLSID_PHIMMOC:?}}}");
        let id = format!("{LANGID_VIETNAMESE:04x}:{ours}{{{PROFILE_PHIMMOC:?}}}");
        let vietnamese = format!("{LANGID_VIETNAMESE:04x}:");
        let is_ours = |k: &&String| k.eq_ignore_ascii_case(&id);
        let mut found = Vec::new();
        if !self.keyboards.iter().any(|k| is_ours(&k)) {
            found.push(Problem::NotListed);
        } else {
            let others = self
                .keyboards
                .iter()
                .any(|k| !is_ours(&k) && k.to_ascii_lowercase().starts_with(&vietnamese));
            // Chỉ có Phím Mộc thì Windows luôn chọn nó, dù mặc định cũ còn ghi lại.
            let is_default = self
                .default
                .as_ref()
                .is_some_and(|d| d.eq_ignore_ascii_case(&ours));
            if others && !is_default {
                found.push(Problem::NotDefault);
            }
            if self.late_at_startup {
                found.push(Problem::NotAtStartup);
            }
        }
        if let Some(ours) = self.ours {
            // Không ghi gì thì Windows dùng Ctrl+Shift để đổi bàn phím, Alt+Shift để đổi ngôn ngữ.
            if self.layout_hotkey.as_deref().unwrap_or(CTRL_SHIFT) == ours {
                found.push(Problem::LayoutHotkey);
            }
            if self.language_hotkey.as_deref().unwrap_or(ALT_SHIFT) == ours {
                found.push(Problem::LanguageHotkey);
            }
        }
        found
    }
}

fn windows_hotkey(key: ToggleKey) -> Option<&'static str> {
    match (key.is_chord(), key.ctrl, key.alt, key.shift) {
        (true, true, false, true) => Some(CTRL_SHIFT),
        (true, false, true, true) => Some(ALT_SHIFT),
        _ => None,
    }
}

/// Bộ gõ đã đăng ký với TSF, và file DLL của cả hai kiến trúc còn đó.
fn is_installed() -> bool {
    let clsid = format!("{{{CLSID_PHIMMOC:?}}}");
    let profiles = format!(
        r"SOFTWARE\Microsoft\CTF\TIP\{clsid}\LanguageProfile\0x{:08x}",
        u32::from(LANGID_VIETNAMESE)
    );
    let profile = format!("{{{PROFILE_PHIMMOC:?}}}");
    subkeys(HKEY_LOCAL_MACHINE, &profiles)
        .iter()
        .any(|p| p.eq_ignore_ascii_case(&profile))
        && ["", r"WOW6432Node\"].iter().all(|view| {
            let key = format!(r"SOFTWARE\Classes\{view}CLSID\{clsid}\InprocServer32");
            get_string(HKEY_LOCAL_MACHINE, &key, "").is_some_and(|dll| Path::new(&dll).exists())
        })
}

/// Các chỗ cần sửa, theo thứ tự nên sửa; rỗng nghĩa là ổn cả.
pub fn find_problems() -> Vec<Problem> {
    State::read().problems()
}

#[cfg(test)]
mod tests {
    use super::*;

    const OURS: &str =
        "042A:{470C6CE7-9E50-4E89-95AB-87CB722CA34A}{CC34750A-3A0C-4917-9BB6-1A931D30B740}";
    const ENGLISH: &str = "0409:00000409";

    fn good() -> State {
        State {
            installed: true,
            keyboards: vec![ENGLISH.into(), OURS.into()],
            default: Some("{470C6CE7-9E50-4E89-95AB-87CB722CA34A}".into()),
            layout_hotkey: Some("3".into()),
            language_hotkey: None,
            late_at_startup: false,
            ours: Some(CTRL_SHIFT),
        }
    }

    #[test]
    fn a_working_setup_has_no_problem() {
        assert_eq!(good().problems(), []);
        // Chỉ có Phím Mộc cho Tiếng Việt thì không cần ghi mặc định.
        let state = State {
            default: None,
            ..good()
        };
        assert_eq!(state.problems(), []);
    }

    #[test]
    fn finds_a_missing_or_shadowed_keyboard() {
        let state = State {
            keyboards: vec![ENGLISH.into()],
            ..good()
        };
        assert_eq!(state.problems(), [Problem::NotListed]);
        for default in [None, Some("{00000000-0000-0000-0000-000000000000}".into())] {
            let state = State {
                keyboards: vec!["042a:0000042a".into(), OURS.into()],
                default,
                ..good()
            };
            assert_eq!(state.problems(), [Problem::NotDefault]);
        }
        let state = State {
            installed: false,
            keyboards: Vec::new(),
            ..good()
        };
        assert_eq!(state.problems(), [Problem::NotInstalled]);
    }

    #[test]
    fn finds_another_keyboard_used_at_sign_in() {
        let state = State {
            late_at_startup: true,
            ..good()
        };
        assert_eq!(state.problems(), [Problem::NotAtStartup]);
        assert!(is_vietnamese("0000042a") && is_vietnamese("0001042A"));
        assert!(!is_vietnamese("00000409") && !is_vietnamese(""));
    }

    #[test]
    fn finds_hotkeys_taken_by_windows() {
        for layout_hotkey in [None, Some("2".into())] {
            let state = State {
                layout_hotkey,
                ..good()
            };
            assert_eq!(state.problems(), [Problem::LayoutHotkey]);
        }
        let state = State {
            language_hotkey: Some("2".into()),
            ..good()
        };
        assert_eq!(state.problems(), [Problem::LanguageHotkey]);
        // Không đổi V/E bằng Ctrl+Shift thì để Windows dùng.
        let state = State {
            layout_hotkey: None,
            language_hotkey: Some("2".into()),
            ours: None,
            ..good()
        };
        assert_eq!(state.problems(), []);
        // Alt+Shift: Windows vốn dùng để đổi ngôn ngữ, kể cả khi không ghi gì.
        assert_eq!(
            windows_hotkey(ToggleKey {
                ctrl: false,
                alt: true,
                ..ToggleKey::CTRL_SHIFT
            }),
            Some(ALT_SHIFT)
        );
        for (language, found) in [(None, true), (Some("1"), true), (Some("3"), false)] {
            let state = State {
                language_hotkey: language.map(Into::into),
                ours: Some(ALT_SHIFT),
                ..good()
            };
            assert_eq!(!state.problems().is_empty(), found, "{language:?}");
        }
    }

    /// Đổi thật bàn phím lúc đăng nhập của tài khoản này rồi sửa lại, nên chỉ chạy khi được gọi:
    /// máy phải có Phím Mộc, bàn phím tiếng Anh, và Tiếng Việt đứng đầu danh sách ngôn ngữ.
    #[test]
    #[ignore = "ghi vào danh sách bàn phím của Windows"]
    fn a_late_start_is_found_and_fixed() -> Result<()> {
        let english = windows::core::w!("0409:00000409");
        assert!(crate::InputDll::load()?.set_startup(english));
        let late = State::read().problems().contains(&Problem::NotAtStartup);
        Problem::NotAtStartup.fix()?;
        assert!(late);
        assert!(!State::read().problems().contains(&Problem::NotAtStartup));
        assert!(startup_layout().is_some_and(|l| is_vietnamese(&l)));
        Ok(())
    }
}
