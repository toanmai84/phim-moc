//! Phím tắt đổi V/E: người dùng tự ghép Ctrl, Alt, Shift với một phím, hoặc chỉ dùng các phím đó.

const CTRL: u32 = 0x100;
const ALT: u32 = 0x200;
const SHIFT: u32 = 0x400;

/// Phím tắt đổi tiếng Việt / tiếng Anh.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ToggleKey {
    pub ctrl: bool,
    pub alt: bool,
    pub shift: bool,
    /// Mã phím ảo; 0: chỉ các phím bổ trợ, bấm rồi thả.
    pub key: u8,
}

impl Default for ToggleKey {
    fn default() -> Self {
        Self::CTRL_SHIFT
    }
}

const SPACE: u8 = 0x20;
const F1: u8 = 0x70;
const F4: u8 = 0x73;
const F12: u8 = 0x7B;

/// Các phím dấu câu ghép được, theo bàn phím kiểu Mỹ.
const SYMBOLS: [(u8, &str); 6] = [
    (0xC0, "~"),
    (0xDC, "\\"),
    (0xBF, "/"),
    (0xBE, "."),
    (0xBC, ","),
    (0xBA, ";"),
];

impl ToggleKey {
    pub const CTRL_SHIFT: Self = Self::new(CTRL | SHIFT);
    pub const CTRL_SPACE: Self = Self::new(CTRL | SPACE as u32);
    /// Chỉ đổi bằng nút V/E (phím tắt vướng game hay phần mềm khác).
    pub const OFF: Self = Self::new(0);

    const fn new(bits: u32) -> Self {
        Self {
            ctrl: bits & CTRL != 0,
            alt: bits & ALT != 0,
            shift: bits & SHIFT != 0,
            key: (bits & 0xff) as u8,
        }
    }

    /// Số lưu trong registry: 0, 1, 2 như các bản cũ, còn lại ghép từ các phím.
    pub fn code(self) -> u32 {
        match self {
            Self::CTRL_SHIFT => 0,
            Self::CTRL_SPACE => 1,
            Self::OFF => 2,
            _ => {
                let bit = |on: bool, bit| if on { bit } else { 0 };
                bit(self.ctrl, CTRL)
                    | bit(self.alt, ALT)
                    | bit(self.shift, SHIFT)
                    | u32::from(self.key)
            }
        }
    }

    /// `None`: số lạ, hay tổ hợp không dùng được.
    pub fn from_code(code: u32) -> Option<Self> {
        let key = match code {
            0 => Self::CTRL_SHIFT,
            1 => Self::CTRL_SPACE,
            2 => Self::OFF,
            _ if code <= CTRL | ALT | SHIFT | 0xff => Self::new(code),
            _ => return None,
        };
        // Mỗi tổ hợp chỉ có một số.
        (key.code() == code && key.problem().is_none()).then_some(key)
    }

    /// Các phím ghép được, theo thứ tự nên hiện.
    pub fn keys() -> impl Iterator<Item = u8> {
        std::iter::once(SPACE)
            .chain(SYMBOLS.into_iter().map(|(key, _)| key))
            .chain(F1..=F12)
            .chain(b'A'..=b'Z')
            .chain(b'0'..=b'9')
    }

    /// Tên của một phím trong [`Self::keys`].
    pub fn key_name(key: u8) -> Option<String> {
        match key {
            SPACE => Some("Space".into()),
            F1..=F12 => Some(format!("F{}", key - F1 + 1)),
            b'A'..=b'Z' | b'0'..=b'9' => Some(char::from(key).to_string()),
            _ => SYMBOLS
                .iter()
                .find(|(k, _)| *k == key)
                .map(|(_, name)| (*name).to_owned()),
        }
    }

    /// Tên tổ hợp phím; `None` nếu không dùng phím tắt.
    pub fn name(self) -> Option<String> {
        let mut parts: Vec<String> = [
            (self.ctrl, "Ctrl"),
            (self.alt, "Alt"),
            (self.shift, "Shift"),
        ]
        .into_iter()
        .filter(|(on, _)| *on)
        .map(|(_, name)| name.to_owned())
        .collect();
        parts.extend(Self::key_name(self.key));
        (!parts.is_empty()).then(|| parts.join("+"))
    }

    /// Chỉ gồm phím bổ trợ: đổi khi thả ra, nếu không kèm phím nào khác.
    pub fn is_chord(self) -> bool {
        self.key == 0 && self != Self::OFF
    }

    /// Chỉ một phím bổ trợ: phải bấm rồi thả nhanh.
    pub fn is_tap(self) -> bool {
        self.is_chord()
            && [self.ctrl, self.alt, self.shift]
                .iter()
                .filter(|on| **on)
                .count()
                == 1
    }

    /// Vì sao tổ hợp này không dùng được.
    pub fn problem(self) -> Option<&'static str> {
        if self == Self::OFF {
            return None;
        }
        if self.key == 0 {
            return (self.alt && self.is_tap())
                .then_some("một mình Alt là phím mở menu của ứng dụng");
        }
        if Self::key_name(self.key).is_none() {
            return Some("phím này không ghép được");
        }
        let is_function = (F1..=F12).contains(&self.key);
        if !self.ctrl && !self.alt && !is_function {
            return Some("phím này còn để gõ chữ, hãy chọn thêm Ctrl hoặc Alt");
        }
        let only_ctrl = self.ctrl && !self.alt && !self.shift;
        let only_alt = self.alt && !self.ctrl && !self.shift;
        if only_ctrl && b"ACSVXYZ".contains(&self.key) {
            return Some("ứng dụng nào cũng dùng phím này để chép, dán, lưu hay hoàn tác");
        }
        if (only_alt && (self.key == SPACE || self.key == F4)) || (only_ctrl && self.key == F4) {
            return Some("Windows dùng phím này cho cửa sổ");
        }
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_usable_combination_has_one_code_and_name() {
        let mut names = std::collections::BTreeSet::new();
        // 1 và 2 là số của các bản cũ; phím có mã ấy là nút chuột, không ghép được.
        for bits in (0..0x800).filter(|bits| ![1, 2].contains(bits)) {
            let key = ToggleKey::new(bits);
            if key.problem().is_some() {
                assert_eq!(ToggleKey::from_code(key.code()), None);
                continue;
            }
            assert_eq!(ToggleKey::from_code(key.code()), Some(key));
            assert!(names.insert(key.name()), "{key:?}");
        }
        for (code, key) in [
            (0, ToggleKey::CTRL_SHIFT),
            (1, ToggleKey::CTRL_SPACE),
            (2, ToggleKey::OFF),
        ] {
            assert_eq!((key.code(), ToggleKey::from_code(code)), (code, Some(key)));
        }
        for bad in [3, 0x20, CTRL | SHIFT, CTRL | 0x20, 0x800, 0xf00, u32::MAX] {
            assert_eq!(ToggleKey::from_code(bad), None, "{bad:x}");
        }
    }

    #[test]
    fn names_and_reasons() {
        for (bits, name, usable) in [
            (CTRL | SHIFT, "Ctrl+Shift", true),
            (ALT | SHIFT, "Alt+Shift", true),
            (CTRL, "Ctrl", true),
            (SHIFT, "Shift", true),
            (ALT, "Alt", false),
            (ALT | 0x5A, "Alt+Z", true),
            (CTRL | 0x5A, "Ctrl+Z", false),
            (CTRL | SHIFT | 0x5A, "Ctrl+Shift+Z", true),
            (CTRL | 0xC0, "Ctrl+~", true),
            (0x79, "F10", true),
            (ALT | 0x73, "Alt+F4", false),
            (ALT | 0x20, "Alt+Space", false),
            (SHIFT | 0x41, "Shift+A", false),
            (0x41, "A", false),
        ] {
            let key = ToggleKey::new(bits);
            assert_eq!(key.name().as_deref(), Some(name));
            assert_eq!(key.problem().is_none(), usable, "{name}");
        }
        assert_eq!(ToggleKey::OFF.name(), None);
        assert!(ToggleKey::keys().all(|k| ToggleKey::key_name(k).is_some()));
    }
}
